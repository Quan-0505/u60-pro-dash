//! Business reachability. No user credentials, no redirects, no redirects to
//! user-supplied destinations. Live observations only keep per-process hashes.
use super::*;
use serde_json::{json, Value};
use std::{
    hash::{BuildHasher, RandomState},
    sync::OnceLock,
    time::Instant,
};
const TARGETS: [(&str, &str); 3] = [
    ("ai", "https://api.openai.com/v1/models"),
    ("google", "https://www.google.com/generate_204"),
    ("tg", "https://telegram.org/"),
];
#[derive(Default)]
struct State {
    hasher: RandomState,
    flows: HashMap<u64, (usize, u64)>,
    last: Option<Instant>,
    growth: [Option<Instant>; 3],
    counts: [u32; 3],
    changed: [u32; 3],
    report: Option<(Instant, Value)>,
}
static SNAP: OnceLock<tokio::sync::Mutex<State>> = OnceLock::new();
static TEST: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
fn state() -> &'static tokio::sync::Mutex<State> {
    SNAP.get_or_init(Default::default)
}
fn role(s: &str) -> Option<usize> {
    let s = s.trim_end_matches('.').to_ascii_lowercase();
    let belongs = |d: &str| s == d || s.strip_suffix(d).is_some_and(|x| x.ends_with('.'));
    [
        [
            "openai.com",
            "chatgpt.com",
            "oaistatic.com",
            "anthropic.com",
            "claude.ai",
            "oaiusercontent.com",
        ]
        .as_slice(),
        &[
            "google.com",
            "googleapis.com",
            "googlevideo.com",
            "gstatic.com",
            "youtube.com",
        ],
        &["t.me", "telegram.org", "telegram.me", "telegram-cdn.org"],
    ]
    .iter()
    .position(|domains| domains.iter().any(|v| belongs(v)))
}
fn update(st: &mut State, list: &[Value], now: Instant) {
    let mut fresh = HashMap::new();
    let mut counts = [0; 3];
    let mut progress = [0; 3];
    let comparable = st
        .last
        .is_some_and(|t| now.saturating_duration_since(t) <= Duration::from_secs(35));
    for c in list.iter().take(4096) {
        let Some(host) = c["metadata"]["host"].as_str().filter(|s| s.len() <= 255) else {
            continue;
        };
        let Some(r) = role(host) else { continue };
        let Some(id) = c["id"].as_str().filter(|x| !x.is_empty() && x.len() < 128) else {
            continue;
        };
        let Some(bytes) = c["download"].as_u64() else {
            continue;
        };
        let Some(chains) = c["chains"].as_array() else {
            continue;
        };
        if chains.is_empty()
            || chains.iter().any(|x| {
                x.as_str()
                    .is_none_or(|p| matches!(p, "DIRECT" | "REJECT" | "REJECT-DROP" | "PASS" | ""))
            })
        {
            continue;
        }
        let key = st.hasher.hash_one((
            id,
            host,
            chains.iter().filter_map(Value::as_str).collect::<Vec<_>>(),
        ));
        if fresh.insert(key, (r, bytes)).is_some() {
            continue;
        }
        counts[r] += 1;
        if comparable
            && st
                .flows
                .get(&key)
                .is_some_and(|&(i, b)| i == r && bytes > b)
        {
            progress[r] += 1;
            st.growth[r] = Some(now)
        }
    }
    st.flows = fresh;
    st.last = Some(now);
    st.counts = counts;
    st.changed = progress;
}
fn code(role: &str, n: u16) -> &'static str {
    match (role, n) {
        ("google", 204) => "expected",
        ("tg", 200) => "web_response",
        ("ai", 401) => "auth_required",
        (_, 401) => "access",
        (_, 403 | 451) => "access",
        (_, 429) => "rate_limit",
        (_, 300..=399) => "redirect",
        (_, 500..=599) => "remote_error",
        _ => "other_response",
    }
}
async fn test_one((name, url): (&'static str, &'static str)) -> Value {
    let start = Instant::now();
    let run = async {
        let through = reqwest::Proxy::all("http://192.0.2.1:7890")?;
        let c = reqwest::Client::builder()
            .no_proxy()
            .proxy(through)
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .http1_only()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(8))
            .build()?;
        c.get(url)
            .header("accept", "*/*")
            .header("user-agent", "U60-probe/3")
            .send()
            .await
    };
    let (result, status) = match tokio::time::timeout(Duration::from_secs(9), run).await {
        Ok(Ok(resp)) => {
            let n = resp.status().as_u16();
            (code(name, n), Some(n))
        }
        Ok(Err(e)) if e.is_timeout() => ("timeout", None),
        Ok(Err(e)) if e.is_connect() => ("connect_tls", None),
        Ok(Err(_)) => ("no_http", None),
        Err(_) => ("timeout", None),
    };
    json!({"role":name,"result":result,"http":status,"ms":start.elapsed().as_millis() as u64})
}
async fn inspect() -> Option<Value> {
    // One local read on demand, only while a user is looking at the panel.
    let c = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(1400))
        .build()
        .ok()?;
    let mut r = c
        .get("http://192.0.2.1:9090/connections")
        .send()
        .await
        .ok()?;
    if r.status().as_u16() != 200 {
        return None;
    }
    let mut b = Vec::new();
    while let Some(x) = r.chunk().await.ok()? {
        if b.len() + x.len() > 2097152 {
            return None;
        }
        b.extend_from_slice(&x)
    }
    let v: Value = serde_json::from_slice(&b).ok()?;
    (v["connections"].as_array()?.len() <= 4096).then_some(v)
}
pub(super) async fn status(fire: bool) -> Value {
    let mut cached = false;
    if fire {
        let _lock = TEST.get_or_init(Default::default).lock().await;
        let reuse = state()
            .lock()
            .await
            .report
            .as_ref()
            .is_some_and(|(t, _)| t.elapsed().as_secs() < 90);
        if !reuse {
            let (ai, g, t) = tokio::join!(
                test_one(TARGETS[0]),
                test_one(TARGETS[1]),
                test_one(TARGETS[2])
            );
            state().lock().await.report = Some((Instant::now(), json!([ai, g, t])));
        } else {
            cached = true
        }
    }
    let mut st = state().lock().await;
    if st
        .last
        .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
    {
        if let Some(s) = inspect().await {
            update(
                &mut st,
                s["connections"].as_array().unwrap(),
                Instant::now(),
            )
        } else {
            st.last = None;
            st.flows.clear();
            st.changed = [0; 3];
            st.counts = [0; 3];
        }
    }
    let age = st.report.as_ref().map(|(t, _)| t.elapsed().as_secs());
    let tests = st
        .report
        .as_ref()
        .filter(|(t, _)| t.elapsed().as_secs() <= 300)
        .map(|(_, v)| v);
    let details:Vec<Value>=TARGETS.iter().enumerate().map(|(i,(name,_))|{
        let test=tests.and_then(|v|v.get(i));
        let progress=st.growth[i].map(|t|t.elapsed().as_secs()).filter(|s|*s<=90);
        let note=match test.and_then(|x|x["result"].as_str()){
            Some("access"|"rate_limit"|"auth_required")=>"restriction",
            Some("expected"|"web_response")=>"responded",
            Some("connect_tls"|"no_http"|"timeout") if progress.is_some()=>"mixed",
            Some("connect_tls"|"no_http"|"timeout")=>"check_path",
            Some(_)=>"check_response",
            None if progress.is_some()=>"activity",
            None=>"unverified",
        };
        json!({"role":name,"active":st.last.map(|_|st.counts[i]),"progress":st.last.map(|_|st.changed[i]),
        "last_progress_s":progress,"test":test,"note":note,"account":"unverified","decision":"hold"})
    }).collect();
    json!({"version":3,"local":st.last.is_some(),"sample_age_s":st.last.map(|t|t.elapsed().as_secs()),
        "test_age_s":age,"cache_hit":cached,"cooldown_s":90u64.saturating_sub(age.unwrap_or(90)),
        "groups":details,"switch":false,"close":false})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classify() {
        for (n, h) in [
            (0, "api.openai.com"),
            (0, "ChatGPT.com."),
            (1, "www.GOOGLE.com"),
            (2, "web.telegram.org"),
        ] {
            assert_eq!(role(h), Some(n))
        }
        for h in [
            "notopenai.com",
            "openai.com.bad",
            "nodomain",
            "127.0.0.1",
            "x.google.com@bad",
        ] {
            assert_eq!(role(h), None)
        }
    }
    #[test]
    fn auth_and_limits_are_not_disconnects() {
        for (r, s, k) in [
            ("ai", 401, "auth_required"),
            ("tg", 200, "web_response"),
            ("google", 204, "expected"),
            ("google", 200, "other_response"),
            ("tg", 429, "rate_limit"),
            ("ai", 403, "access"),
            ("ai", 500, "remote_error"),
            ("google", 302, "redirect"),
        ] {
            assert_eq!(code(r, s), k)
        }
    }
    #[test]
    fn counters_must_advance_on_same_flow() {
        let t = Instant::now();
        let mut a = State::default();
        let item = |id: &str, size: u64, outlet: &str| json!({"metadata":{"host":"www.openai.com"},"id":id,"download":size,"chains":[outlet]});
        for (s, c, delta) in [
            (0, item("a", 100, "PROXY"), 0),
            (5, item("a", 100, "PROXY"), 0),
            (9, item("a", 101, "PROXY"), 1),
            (10, item("a", 0, "PROXY"), 0),
            (12, item("b", 999, "PROXY"), 0),
            (13, item("b", 1024, "DIRECT"), 0),
            (14, item("b", 5000, "PROXY"), 0),
            (55, item("b", 8000, "PROXY"), 0),
        ] {
            update(&mut a, &[c], t + Duration::from_secs(s));
            assert_eq!(a.changed, [delta, 0, 0]);
        }
    }
}
