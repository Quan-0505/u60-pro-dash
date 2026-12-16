//! Four fixed local reads. The data never becomes an argument, disk file, URL or log.
use serde_json::{json, Value};
use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use u60_watch::bytes;
pub const K: [&str; 5] = ["config", "proxies", "providers", "rules", "connections"];
const PARTS: [&str; 4] = ["proxies", "providers/proxies", "rules", "connections"];
const M: usize = 1048576;
const LIMIT: [usize; 5] = [M, M, 2 * M, M, 2 * M];
#[derive(Debug, Default)]
pub struct Item {
    pub value: Option<Value>,
    pub kind: &'static str,
    pub first: &'static str,
    pub http: u16,
    pub first_http: u16,
    pub len: usize,
    pub ms: u64,
    pub tried: bool,
}
impl Item {
    pub fn fault(k: &'static str) -> Self {
        Self {
            kind: k,
            ..Self::default()
        }
    }
    pub fn ok(&self) -> bool {
        self.kind == "ok" && self.value.is_some()
    }
    pub fn info(&self) -> Value {
        json!({"result":self.kind,"first":self.first,"http":self.http,"first_http":self.first_http,"retry":self.tried,"bytes":self.len,"ms":self.ms})
    }
}
pub fn parse(i: usize, raw: &[u8], rc: i32) -> Item {
    let cut = raw.len().saturating_sub(4);
    let (body, code) = if i > 0 && raw.get(cut) == Some(&b'\n') {
        (
            &raw[..cut],
            std::str::from_utf8(&raw[cut + 1..])
                .unwrap_or("")
                .parse()
                .unwrap_or(0u16),
        )
    } else {
        (raw, 0)
    };
    let mut o = Item {
        http: code,
        len: body.len(),
        ..Item::default()
    };
    let fail = if rc == 63 || body.len() > LIMIT[i] {
        "oversize"
    } else if matches!(code, 401 | 403) {
        "auth"
    } else if code >= 500 {
        "server"
    } else if rc == 28 {
        "timeout"
    } else if rc == 7 {
        "connect"
    } else if rc == 18 {
        "truncated"
    } else if rc != 0 {
        "transport"
    } else if i > 0 && code != 200 {
        "http"
    } else if body.is_empty() {
        "empty"
    } else {
        ""
    };
    if !fail.is_empty() {
        o.kind = fail;
        return o;
    }
    let mut value: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            o.kind = if e.is_eof() { "truncated" } else { "json" };
            return o;
        }
    };
    if !value.is_object() {
        o.kind = "shape";
        return o;
    }
    if i == 0 {
        let Some(g) = value["proxy-groups"].as_array() else {
            o.kind = "config";
            return o;
        };
        let mut names = std::collections::HashSet::new();
        if g.is_empty()
            || g.len() > 64
            || !g.iter().all(|p| {
                p["name"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && names.insert(s))
            })
        {
            o.kind = "config";
            return o;
        }
    } else {
        let Some(x) = value.get_mut(K[i]) else {
            o.kind = "missing";
            return o;
        };
        if x.is_null() {
            o.kind = "null";
            return o;
        }
        if match i {
            1 | 2 => {
                !x.is_object()
                    || x.as_object()
                        .is_some_and(|v| v.values().any(|e| !e.is_object()))
            }
            3 => !x.as_array().is_some_and(|v| {
                !v.is_empty()
                    && v.iter()
                        .all(|r| r["type"].is_string() && r["proxy"].is_string())
            }),
            4 => !x.as_array().is_some_and(|v| {
                v.iter().all(|c| {
                    c.is_object()
                        && c["download"].is_u64()
                        && c["chains"]
                            .as_array()
                            .is_some_and(|z| z.iter().all(Value::is_string))
                })
            }),
            _ => true,
        } {
            o.kind = "shape";
            return o;
        }
        value = x.take()
    }
    o.kind = "ok";
    o.value = Some(value);
    o
}
// This build of curl uses SIGALRM. A sub-second resolver budget fails even for an IP literal.
fn get(i: usize) -> Item {
    if i == 0 {
        return match bytes("/data/ufi-tools/mihomo/config.yaml", M + 1) {
            Ok(b) => parse(0, &b, 0),
            Err("limit") => Item::fault("oversize"),
            Err(_) => Item::fault("local"),
        };
    }
    let path = PARTS[i - 1];
    let url = format!("http://192.0.2.1:9090/{path}");
    let mut child = match Command::new("/usr/bin/curl")
        .env_clear()
        .args([
            "-q",
            "-s",
            "--proto",
            "=http",
            "--noproxy",
            "*",
            "--connect-timeout",
            "1.35",
            "--max-time",
            "2",
            "--max-filesize",
            &LIMIT[i].to_string(),
            "-w",
            "\n%{http_code}",
            &url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
    {
        Ok(p) => p,
        Err(_) => return Item::fault("spawn"),
    };
    let mut buf = Vec::new();
    let good = child
        .stdout
        .take()
        .is_some_and(|h| h.take((LIMIT[i] + 5) as u64).read_to_end(&mut buf).is_ok());
    let code = child.wait().ok().and_then(|r| r.code()).unwrap_or(-1);
    if !good {
        return Item::fault("read");
    }
    parse(i, &buf, code)
}
/// Normal path stays at four reads. Only one transient failure per interval
/// may spend a retry token. The first result always survives in diagnostics.
pub fn sample_with<F: FnMut(usize) -> Item>(mut get: F, delay: Duration) -> [Item; 5] {
    let start = Instant::now();
    let mut budget = true;
    std::array::from_fn(|i| {
        let t = Instant::now();
        let mut x = get(i);
        let first = x.kind;
        let code = x.http;
        if i != 0
            && budget
            && matches!(
                first,
                "timeout" | "connect" | "server" | "truncated" | "empty" | "transport" | "read"
            )
            && start.elapsed() < Duration::from_millis(4800)
        {
            budget = false;
            std::thread::sleep(delay);
            x = get(i);
            x.tried = true;
        }
        x.ms = t.elapsed().as_millis() as u64;
        x.first = first;
        x.first_http = code;
        x
    })
}
pub fn collect() -> [Item; 5] {
    sample_with(get, Duration::from_millis(140))
}
