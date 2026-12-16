//! Local panel transport. Only explicit requests issued by 6060 can create a
//! short-lived exchange code. No cookie, cross-origin Authorization or URL key.
use super::*;
use axum::http::{Method, Uri};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::OnceLock,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
const PANEL: &str = "192.0.2.1:9090";
const CONSOLE: &str = "192.0.2.1:6060";
const MAX_ENTRIES: usize = 32;
const SESSION_S: u64 = 3600;
const CODE_S: u64 = 25;
const IDLE_S: u64 = 600;
static STORE: OnceLock<Mutex<HashMap<String, Lease>>> = OnceLock::new();
static CHECKS: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
static STREAMS: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
static PANEL_QUEUE: OnceLock<tokio::sync::Semaphore> = OnceLock::new();
fn store() -> &'static Mutex<HashMap<String, Lease>> {
    STORE.get_or_init(Default::default)
}
#[derive(Clone)]
struct Lease {
    peer: IpAddr,
    auth: HeaderValue,
    created: Instant,
    used: Instant,
    pending: bool,
}
impl Lease {
    fn valid(&self) -> bool {
        self.created.elapsed() < Duration::from_secs(if self.pending { CODE_S } else { SESSION_S })
            && self.used.elapsed() < Duration::from_secs(IDLE_S)
    }
}
fn random() -> Option<String> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).ok()?;
    Some(b.iter().map(|v| format!("{v:02x}")).collect())
}
fn issue(addr: SocketAddr, auth: HeaderValue) -> Option<String> {
    let mut db = store().lock().ok()?;
    db.retain(|_, l| l.valid());
    if db.len() >= MAX_ENTRIES
        || db
            .values()
            .filter(|l| l.pending && l.peer == addr.ip())
            .count()
            >= 3
    {
        return None;
    }
    let code = random()?;
    let t = Instant::now();
    db.insert(
        code.clone(),
        Lease {
            peer: addr.ip(),
            auth,
            created: t,
            used: t,
            pending: true,
        },
    );
    Some(code)
}
fn redeem(k: &str, addr: SocketAddr) -> Option<String> {
    let mut db = store().lock().ok()?;
    let l = db.get(k)?;
    if !l.pending || l.peer != addr.ip() || !l.valid() {
        return None;
    }
    let session = random()?;
    let mut l = db.remove(k)?;
    l.pending = false;
    l.used = Instant::now();
    db.insert(session.clone(), l);
    Some(session)
}
fn lookup(k: &str, addr: SocketAddr, touch: bool) -> Option<HeaderValue> {
    let mut db = store().lock().ok()?;
    db.retain(|_, l| l.valid());
    let l = db.get_mut(k)?;
    if l.pending || l.peer != addr.ip() {
        return None;
    }
    if touch {
        l.used = Instant::now()
    }
    Some(l.auth.clone())
}
fn resolve(k: &str, addr: SocketAddr) -> Option<HeaderValue> {
    lookup(k, addr, true)
}
pub(super) fn revoke(auth: &HeaderValue) {
    if let Ok(mut db) = store().lock() {
        db.retain(|_, lease| &lease.auth != auth);
    }
}
fn forget(k: &str) {
    if let Ok(mut db) = store().lock() {
        db.remove(k);
    }
}
fn respond(status: u16, v: Value) -> Response {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .header("cache-control", "no-store")
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(v.to_string()))
        .unwrap()
}
fn accepted(v: Value) -> Response {
    respond(200, json!({"ok":true,"data":v}))
}
fn single<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    if h.get_all(name).iter().count() != 1 {
        return None;
    }
    h.get(name)?.to_str().ok()
}
fn opaque(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit())
}
fn bearer(h: &HeaderMap) -> Option<&str> {
    single(h, "authorization")?
        .strip_prefix("Bearer ")
        .filter(|x| opaque(x))
}
fn source(h: &HeaderMap, host: &str, requires_origin: bool) -> bool {
    if single(h, "host") != Some(host) {
        return false;
    }
    if h.contains_key("sec-fetch-site")
        && !matches!(single(h, "sec-fetch-site"), Some("same-origin"))
    {
        return false;
    }
    if requires_origin || h.contains_key("origin") {
        return single(h, "origin") == Some(format!("http://{host}").as_str());
    }
    true
}
async fn verified(auth: &HeaderValue, addr: SocketAddr, path: &'static str) -> Result<(), u16> {
    let ping = Request::builder()
        .uri("/api/lan/ping")
        .header("host", CONSOLE)
        .header("authorization", auth.clone())
        .body(Body::empty())
        .unwrap();
    let response = tokio::time::timeout(Duration::from_millis(1600), forward(ping, addr, path))
        .await
        .map_err(|_| 503u16)?
        .map_err(|_| 503u16)?;
    match response.status().as_u16() {
        200 => Ok(()),
        401 | 403 => Err(401),
        _ => Err(503),
    }
}
fn mesh() -> Option<Value> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let p = "/tmp/u60-m2/mesh.json";
    let file = std::fs::File::open(p).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.uid() != 0
        || meta.gid() != 61060
        || meta.mode() & 0o7777 != 0o640
        || meta.len() > 8192
    {
        return None;
    }
    let mut b = String::new();
    file.take(8193).read_to_string(&mut b).ok()?;
    let mut v: Value = serde_json::from_str(&b).ok()?;
    if v["version"] != 3 || v["sites"].as_array()?.len() != 3 {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let dt = now.checked_sub(v["sampled"].as_u64()?)?;
    let u: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_ascii_whitespace()
        .next()?
        .parse()
        .ok()?;
    let elapsed = (u as u64).checked_sub(v["tick"].as_u64()?)?;
    if dt > 25 || elapsed > 25 || dt.abs_diff(elapsed) > 2 {
        return None;
    }
    v["age"] = json!(elapsed.max(dt));
    Some(v)
}
pub(super) async fn console(
    req: Request,
    peer: SocketAddr,
    path: &'static str,
    stage: bool,
) -> Response {
    let uri = req.uri().path();
    let host = if stage { "127.0.0.1:16060" } else { CONSOLE };
    let write = *req.method() == Method::POST;
    if req.uri().query().is_some()
        || !source(req.headers(), host, write)
        || req.headers().contains_key(header::TRANSFER_ENCODING)
        || req.headers().contains_key(header::UPGRADE)
        || req
            .headers()
            .get(header::CONTENT_LENGTH)
            .is_some_and(|s| s != "0")
    {
        return refuse(403);
    }
    if bearer(req.headers()).is_none() {
        return refuse(401);
    }
    let mut auth = req.headers()["authorization"].clone();
    auth.set_sensitive(true);
    let Ok(_guard) = CHECKS
        .get_or_init(|| tokio::sync::Semaphore::new(6))
        .try_acquire()
    else {
        return refuse(429);
    };
    if let Err(status) = verified(&auth, peer, path).await {
        return refuse(status);
    }
    match (req.method(), uri) {
        (&Method::GET, "/api/u60/m5") => super::view::live(true)
            .map(accepted)
            .unwrap_or_else(|| refuse(503)),
        (&Method::GET, "/api/u60/m3/mesh") => mesh().map(accepted).unwrap_or_else(|| refuse(503)),
        (&Method::GET, "/api/u60/m3/business") | (&Method::POST, "/api/u60/m3/business") => {
            let v = super::pulse::status(write).await;
            if let Err(status) = verified(&auth, peer, path).await {
                return refuse(status);
            }
            accepted(v)
        }
        (&Method::POST, "/api/u60/m3/panel") => issue(peer, auth)
            .map(|c| accepted(json!({"code":c,"expires":CODE_S})))
            .unwrap_or_else(|| refuse(429)),
        _ => refuse(404),
    }
}
fn static_page(p: &str) -> Option<Response> {
    let (mime, b) = match p {
        "/" | "/ui" | "/ui/" | "/ui/index.html" => {
            ("text/html; charset=utf-8", include_str!("panel/index.html"))
        }
        "/ui/bridge.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/bridge.js"),
        ),
        "/ui/style.css" => ("text/css; charset=utf-8", include_str!("panel/style.css")),
        "/ui/dashboard.css" => (
            "text/css; charset=utf-8",
            include_str!("panel/dashboard.css"),
        ),
        "/ui/land.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/land.js"),
        ),
        "/ui/app.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/app.js"),
        ),
        "/ui/editor.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/editor.js"),
        ),
        "/ui/dashboard.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/dashboard.js"),
        ),
        "/ui/about.html" => ("text/html; charset=utf-8", include_str!("panel/about.html")),
        "/ui/sw.js" => (
            "text/javascript; charset=utf-8",
            include_str!("panel/sw.js"),
        ),
        _ => return None,
    };
    Some(Response::builder().status(200).header("content-type",mime).header("cache-control","no-store")
       .header("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self' ws://192.0.2.1:9090; img-src 'self' data:; frame-ancestors 'none'; form-action 'none'; base-uri 'none'")
       .header("x-content-type-options","nosniff").header("referrer-policy","no-referrer").header("x-frame-options","DENY")
       .body(Body::from(b)).unwrap())
}
fn segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 768
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"~!()'*._-%".contains(&c))
        && !s.to_ascii_lowercase().contains("%00")
        && !s.to_ascii_lowercase().contains("%5c")
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Service {
    Api,
    WebSocket,
    Editor,
}
fn permit(m: &Method, uri: &Uri, ws: bool) -> Option<Service> {
    if uri.authority().is_some() || uri.scheme().is_some() {
        return None;
    }
    let p = uri.path();
    let query = uri.query();
    if ws {
        return (*m == Method::GET
            && matches!(
                (p, query),
                ("/memory", None)
                    | (
                        "/logs",
                        Some("level=warning" | "level=info" | "level=error" | "level=debug")
                    )
            ))
        .then_some(Service::WebSocket);
    }
    if p == "/v1/providers/edit" {
        return (match *m {
            Method::GET => query
                .and_then(|q| q.strip_prefix("name="))
                .is_some_and(segment),
            Method::POST => query.is_none(),
            _ => false,
        })
        .then_some(Service::Editor);
    }
    if query.is_some() {
        return None;
    }
    let ok = match *m {
        Method::GET => {
            matches!(
                p,
                "/version"
                    | "/configs"
                    | "/proxies"
                    | "/providers/proxies"
                    | "/rules"
                    | "/connections"
            ) || p
                .strip_prefix("/providers/proxies/")
                .and_then(|s| s.strip_suffix("/healthcheck"))
                .is_some_and(segment)
        }
        Method::PATCH => p == "/configs",
        Method::PUT => p
            .strip_prefix("/proxies/")
            .or_else(|| p.strip_prefix("/providers/proxies/"))
            .is_some_and(segment),
        Method::DELETE => p.strip_prefix("/connections/").is_some_and(segment),
        _ => false,
    };
    ok.then_some(Service::Api)
}
fn valid_body(m: &Method, p: &str, b: &[u8]) -> bool {
    if b.is_empty() {
        return *m == Method::GET
            || *m == Method::DELETE
            || (*m == Method::PUT && p.starts_with("/providers/proxies/"));
    }
    let Ok(v) = serde_json::from_slice::<Value>(b) else {
        return false;
    };
    let Some(obj) = v.as_object() else {
        return false;
    };
    if *m == Method::POST && p == "/v1/providers/edit" {
        return obj.len() == 4
            && ["name", "url", "revision", "old_name"]
                .iter()
                .all(|k| obj[*k].is_string());
    }
    if obj.len() != 1 {
        return false;
    }
    match *m {
        Method::PUT => {
            p.starts_with("/proxies/")
                && v["name"]
                    .as_str()
                    .is_some_and(|n| !n.is_empty() && n.len() < 1024)
        }
        Method::PATCH => {
            p == "/configs"
                && matches!(
                    v["mode"].as_str(),
                    Some("global" | "rule" | "direct" | "Global" | "Rule" | "Direct")
                )
        }
        _ => false,
    }
}
async fn live(k: &str, addr: SocketAddr, core: &'static str) -> Result<(), u16> {
    let auth = resolve(k, addr).ok_or(401u16)?;
    if let Err(status) = verified(&auth, addr, core).await {
        if status == 401 {
            forget(k)
        }
        return Err(status);
    }
    Ok(())
}
async fn on_panel(mut req: Request, addr: SocketAddr, core: &'static str, stage: bool) -> Response {
    let host = if stage { "127.0.0.1:19090" } else { PANEL };
    let h = req.headers();
    if single(h, "host") != Some(host)
        || req.uri().scheme().is_some()
        || req.uri().authority().is_some()
    {
        return refuse(403);
    }
    if *req.method() == Method::GET {
        let p = req.uri().path();
        if matches!(p, "/" | "/ui") {
            return Response::builder()
                .status(303)
                .header("location", "/ui/")
                .header("cache-control", "no-store")
                .body(Body::empty())
                .unwrap();
        }
        if p.starts_with("/ui/") {
            return static_page(p).unwrap_or_else(|| refuse(404));
        }
    }
    let ws = single(h, "upgrade").is_some_and(|s| s.eq_ignore_ascii_case("websocket"));
    let needs_origin = ws || *req.method() != Method::GET;
    if !source(h, host, needs_origin) || h.contains_key("transfer-encoding") {
        return refuse(403);
    }
    let k = if ws {
        if h.contains_key("authorization") {
            return refuse(403);
        }
        single(h, "sec-websocket-protocol")
            .and_then(|s| s.split_once(','))
            .filter(|(ver, _)| ver.trim() == "u60.v3")
            .and_then(|(_, token)| token.trim().strip_prefix("m3."))
            .filter(|x| opaque(x))
    } else {
        bearer(h)
    };
    let Some(k) = k.map(str::to_owned) else {
        return refuse(401);
    };
    if req.uri() == "/session" && *req.method() == Method::POST {
        if h.get("content-length").is_some_and(|x| x != "0") {
            return refuse(400);
        }
        let Some(session) = redeem(&k, addr) else {
            return refuse(401);
        };
        if let Err(status) = live(&session, addr, core).await {
            forget(&session);
            return refuse(status);
        }
        return accepted(json!({"session":session,"seconds":SESSION_S}));
    }
    if req.uri() == "/session" && *req.method() == Method::DELETE {
        if resolve(&k, addr).is_none() {
            return refuse(401);
        }
        forget(&k);
        return accepted(json!(true));
    }
    let Some(upstream) = permit(req.method(), req.uri(), ws) else {
        return refuse(403);
    };
    if stage
        && (*req.method() != Method::GET
            || req.uri().path().ends_with("/healthcheck")
            || upstream == Service::Editor)
    {
        return refuse(403);
    }
    if !ws && single(h, "x-u60-panel") != Some("3") {
        return refuse(403);
    }
    let Ok(_guard) = PANEL_QUEUE
        .get_or_init(|| tokio::sync::Semaphore::new(16))
        .try_acquire()
    else {
        return refuse(429);
    };
    if let Err(status) = live(&k, addr, core).await {
        return refuse(status);
    }
    let permit = if ws {
        let Ok(slot) = STREAMS
            .get_or_init(|| tokio::sync::Semaphore::new(12))
            .try_acquire()
        else {
            return refuse(429);
        };
        Some(slot)
    } else {
        None
    };
    let peer = if upstream == Service::Editor {
        "192.0.2.1:9091"
    } else {
        PANEL
    };
    let down = ws.then(|| hyper::upgrade::on(&mut req));
    let mut call = Request::builder()
        .method(req.method().clone())
        .uri(req.uri().clone())
        .header("host", peer);
    if ws {
        let Some(key) = single(req.headers(), "sec-websocket-key") else {
            return refuse(400);
        };
        call = call
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-key", key)
            .header("sec-websocket-version", "13");
    } else if upstream == Service::Editor {
        call = call
            .header("origin", "http://192.0.2.1:9090")
            .header("x-u60-editor", "1");
    }
    let Ok(Ok(b)) = tokio::time::timeout(
        Duration::from_secs(3),
        axum::body::to_bytes(req.into_body(), 8192),
    )
    .await
    else {
        return refuse(413);
    };
    if !valid_body(
        call.method_ref().unwrap(),
        call.uri_ref().unwrap().path(),
        &b,
    ) {
        return refuse(400);
    }
    if !b.is_empty() {
        call = call.header("content-type", "application/json")
    }
    if !ws && call.method_ref() != Some(&Method::GET) {
        if let Err(status) = live(&k, addr, core).await {
            return refuse(status);
        }
    }
    let Ok(Ok(socket)) =
        tokio::time::timeout(Duration::from_secs(2), TcpStream::connect(peer)).await
    else {
        return refuse(503);
    };
    let Ok((mut tx, conn)) =
        hyper::client::conn::http1::handshake::<_, Body>(TokioIo::new(socket)).await
    else {
        return refuse(502);
    };
    tokio::spawn(async move {
        let _ = conn.with_upgrades().await;
    });
    let secs = if upstream == Service::Editor { 91 } else { 16 };
    let Ok(Ok(mut res)) = tokio::time::timeout(
        Duration::from_secs(secs),
        tx.send_request(call.body(Body::from(b)).unwrap()),
    )
    .await
    else {
        return refuse(502);
    };
    let mut reply = Response::builder()
        .status(res.status())
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "no-referrer");
    if res.status() == 101 {
        let Some(down) = down else { return refuse(502) };
        let Some(key) = res.headers().get("sec-websocket-accept").cloned() else {
            return refuse(502);
        };
        let up = hyper::upgrade::on(&mut res);
        tokio::spawn(async move {
            let _slot = permit;
            let Ok(Ok((a, b))) =
                tokio::time::timeout(Duration::from_secs(4), async { tokio::try_join!(down, up) })
                    .await
            else {
                return;
            };
            let (mut front, mut back) = (TokioIo::new(a), TokioIo::new(b));
            tokio::select! {
                _=tokio::io::copy_bidirectional(&mut front,&mut back)=>{},
                _=async{loop{tokio::time::sleep(Duration::from_secs(5)).await;let Some(a)=lookup(&k,addr,false) else{break};if verified(&a,addr,core).await.is_err(){forget(&k);break}}}=>{}
            };
        });
        return reply
            .header("connection", "Upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-protocol", "u60.v3")
            .header("sec-websocket-accept", key)
            .body(Body::empty())
            .unwrap();
    }
    if ws {
        return refuse(502);
    }
    reply = reply.header("content-type", "application/json; charset=utf-8");
    let Ok(Ok(bytes)) = tokio::time::timeout(
        Duration::from_secs(secs),
        axum::body::to_bytes(Body::new(res.into_body()), 8 * 1024 * 1024),
    )
    .await
    else {
        return refuse(502);
    };
    reply.body(Body::from(bytes)).unwrap()
}
use tokio::net::TcpStream;
pub(super) async fn serve(core: &'static str, stage: bool) {
    let bind = if stage {
        "127.0.0.1:19090"
    } else {
        "192.0.2.1:19090"
    };
    let cap = Arc::new(Slots(Mutex::new(HashMap::new())));
    loop {
        let Ok(listener) = TcpListener::bind(bind).await else {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        };
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                break;
            };
            if !stage
                && !matches!(peer.ip(),IpAddr::V4(ip) if ip.is_private() || ip.is_loopback() || ip.octets()[0]==100 && (64..128).contains(&ip.octets()[1]))
            {
                continue;
            }
            let Some(slot) = cap.take(peer.ip()) else {
                continue;
            };
            tokio::spawn(async move {
                let _slot = slot;
                let svc = hyper::service::service_fn(
                    move |r: hyper::Request<hyper::body::Incoming>| async move {
                        Ok::<_, std::convert::Infallible>(
                            on_panel(r.map(Body::new), peer, core, stage).await,
                        )
                    },
                );
                let _ = hyper::server::conn::http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(Duration::from_secs(15))
                    .max_buf_size(24576)
                    .serve_connection(TokioIo::new(stream), svc)
                    .with_upgrades()
                    .await;
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn client_origin() {
        let mut h = HeaderMap::new();
        h.insert("host", PANEL.parse().unwrap());
        assert!(source(&h, PANEL, false));
        assert!(!source(&h, PANEL, true));
        h.insert("origin", "http://192.0.2.1:6060".parse().unwrap());
        assert!(!source(&h, PANEL, true));
        h.insert("origin", "http://192.0.2.1:9090".parse().unwrap());
        assert!(source(&h, PANEL, true));
        h.append("host", PANEL.parse().unwrap());
        assert!(!source(&h, PANEL, true))
    }
    #[test]
    fn routes() {
        for p in [
            "/version",
            "/rules",
            "/proxies",
            "/configs",
            "/connections",
            "/providers/proxies/a/healthcheck",
        ] {
            assert_eq!(
                permit(&Method::GET, &p.parse().unwrap(), false),
                Some(Service::Api)
            )
        }
        for (m, p) in [
            (Method::DELETE, "/connections"),
            (Method::GET, "/version?x=3"),
            (Method::PUT, "/configs"),
            (Method::POST, "/restart"),
            (Method::PUT, "/proxies/.."),
            (Method::GET, "/logs?level=warning"),
        ] {
            assert_eq!(permit(&m, &p.parse().unwrap(), false), None);
        }
        assert!(valid_body(
            &Method::PATCH,
            "/configs",
            br#"{"mode":"rule"}"#
        ));
        assert!(!valid_body(
            &Method::PATCH,
            "/configs",
            br#"{"mode":"rule","anything":1}"#
        ));
    }
    #[test]
    fn logout_invalidates_exact_parent() {
        let a="192.0.2.4:5040".parse().unwrap();
        let x=HeaderValue::from_static("fixture-parent");
        let y=HeaderValue::from_static("other-parent");
        let pending=issue(a,x.clone()).unwrap();
        let lease=redeem(&issue(a,x.clone()).unwrap(),a).unwrap();
        let other=redeem(&issue(a,y.clone()).unwrap(),a).unwrap();
        revoke(&x);
        assert!(redeem(&pending,a).is_none());
        assert!(resolve(&lease,a).is_none());
        assert_eq!(resolve(&other,a),Some(y));
        forget(&other);
    }
    #[test]
    fn scopes() {
        let a = "192.0.2.1:5111".parse().unwrap();
        let b = "192.0.2.2:5111".parse().unwrap();
        let bearer = HeaderValue::from_static("never-printed");
        let k = issue(a, bearer.clone()).unwrap();
        assert!(resolve(&k, a).is_none() && redeem(&k, b).is_none());
        let session = redeem(&k, a).unwrap();
        assert!(redeem(&k, a).is_none() && resolve(&session, b).is_none());
        assert_eq!(resolve(&session, a), Some(bearer.clone()));
        forget(&session);
        assert!(resolve(&session, a).is_none());
        let pending = issue(a, bearer.clone()).unwrap();
        let idle = redeem(&pending, a).unwrap();
        let old = Instant::now() - Duration::from_secs(80);
        store().lock().unwrap().get_mut(&idle).unwrap().used = old;
        assert!(lookup(&idle, a, false).is_some());
        assert_eq!(store().lock().unwrap().get(&idle).unwrap().used, old);
        store().lock().unwrap().get_mut(&idle).unwrap().used =
            Instant::now() - Duration::from_secs(601);
        assert!(resolve(&idle, a).is_none());
        let k = issue(a, HeaderValue::from_static("dummy")).unwrap();
        store().lock().unwrap().get_mut(&k).unwrap().created =
            Instant::now() - Duration::from_secs(60);
        assert!(redeem(&k, a).is_none())
    }
}
