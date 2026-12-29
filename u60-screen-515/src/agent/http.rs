use reqwest::{
    Client, Method, Response,
    header::{AUTHORIZATION, HeaderValue},
};
use serde_json::Value;
use std::{net::SocketAddr, time::Duration};
use zeroize::Zeroizing;

pub const MAX_BODY: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Login,
    Unavailable,
    Unsupported,
    LocalOnly,
    InvalidResponse,
    EsimUnavailable,
    EsimReloading,
    EsimBusy,
    EsimNotConfigured,
    Rejected(u16),
    Busy(u64),
}
impl Error {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Login => crate::i18n::tr("需要重新登录后台"),
            Self::Unavailable => crate::i18n::tr("后台暂时无法连接"),
            Self::Unsupported => crate::i18n::tr("当前后台或固件不支持此功能"),
            Self::LocalOnly => crate::i18n::tr("请在设备屏幕上运行此检测"),
            Self::InvalidResponse => crate::i18n::tr("后台返回了无法识别的数据"),
            Self::EsimUnavailable => crate::i18n::tr("无法访问 eUICC 卡片的管理通道"),
            Self::EsimReloading => crate::i18n::tr("SIM 正在重新加载，请稍后刷新"),
            Self::EsimBusy => crate::i18n::tr("eSIM 卡片正在处理其他操作，请稍后刷新"),
            Self::EsimNotConfigured => crate::i18n::tr("后台的 eSIM 卡槽或通信配置不可用"),
            Self::Rejected(_) => crate::i18n::tr("后台拒绝了请求，请检查设置后重试"),
            Self::Busy(_) => crate::i18n::tr("后台繁忙，请稍后重试"),
        }
    }
}

#[derive(Clone)]
pub struct Api {
    base: String,
    requests: Client,
    streams: Client,
    mihomo: Client,
}
impl Api {
    #[cfg(test)]
    pub fn new(address: SocketAddr) -> anyhow::Result<Self> {
        Self::open(address, false)
    }
    pub fn open(address: SocketAddr, local: bool) -> anyhow::Result<Self> {
        // Physical UI connects on the device; desktop uses an ADB/SSH tunnel.
        // Never transmit the admin password over an unencrypted LAN connection.
        anyhow::ensure!(
            address.ip().is_loopback() && address.port() != 0,
            "agent must be a loopback address with a port; use an ADB/SSH tunnel"
        );
        #[cfg(not(unix))]
        anyhow::ensure!(!local, "local credentials require the private Unix socket");
        let builder = || {
            let client = Client::builder().no_proxy();
            #[cfg(unix)]
            let client = if local {
                client.unix_socket("/tmp/u60-m2/screen.sock")
            } else { client };
            client
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(3))
                .pool_max_idle_per_host(1)
        };
        Ok(Self {
            base: if local { "http://localhost".into() } else { format!("http://{address}") },
            requests: builder().timeout(Duration::from_secs(30)).build()?,
            streams: builder().read_timeout(Duration::from_secs(45)).build()?,
            mihomo: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(5))
                .build()?,
        })
    }
    fn authorized(
        &self,
        client: &Client,
        method: Method,
        path: &str,
        token: &str,
    ) -> Result<reqwest::RequestBuilder, Error> {
        if !path.starts_with("/api/") || path.contains(['\r', '\n', '#']) {
            return Err(Error::InvalidResponse);
        }
        let mut header =
            HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| Error::Login)?;
        header.set_sensitive(true);
        Ok(client
            .request(method, format!("{}{path}", self.base))
            .header(AUTHORIZATION, header))
    }
    pub async fn login(&self, password: Zeroizing<String>) -> Result<Zeroizing<String>, Error> {
        let reply = self
            .requests
            .post(format!("{}/api/auth/login", self.base))
            .json(&serde_json::json!({"password": password.as_str()}))
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        let mut data = data(reply, "/api/auth/login").await?;
        let token = data["token"].take().as_str().unwrap_or("").to_owned();
        if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidResponse);
        }
        Ok(Zeroizing::new(token))
    }
    pub async fn call(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, Error> {
        if path == "/api/ufi-mihomo/groups" && method == Method::GET {
            return self.ufi_mihomo_groups().await;
        }
        if path == "/api/ufi-mihomo/select" && method == Method::POST {
            return self.ufi_mihomo_select(body).await;
        }
        let request = self.authorized(&self.requests, method, path, token)?;
        let timeout = match path {
            "/api/update/check" | "/api/update/download" => 360,
            "/api/tailscale/setup" | "/api/tailscale/login-url" => 65,
            "/api/at/send" => 35,
            "/api/wifi/settings/async" | "/api/wifi/guest/async" => 15,
            "/api/wifi/apply" => 6,
            "/api/wifi/settings" | "/api/wifi/guest" => 90,
            "/api/proxy/enable" | "/api/proxy/restart" => 600,
            "/api/proxy/disable" | "/api/proxy/mihomo/disable" => 120,
            "/api/proxy/reload"
            | "/api/proxy/mihomo/enable"
            | "/api/proxy/mihomo/restart"
            | "/api/proxy/mihomo/reload" => 600,
            _ => 30,
        };
        let request = request.timeout(Duration::from_secs(timeout));
        let request = if let Some(body) = body {
            request.json(&body)
        } else {
            request
        };
        data(request.send().await.map_err(|_| Error::Unavailable)?, path).await
    }
    fn ufi_mihomo_secret() -> Option<String> {
        let raw = std::fs::read("/data/ufi-tools/mihomo/config.yaml").ok()?;
        if let Ok(v) = serde_json::from_slice::<Value>(&raw) {
            if let Some(s) = v.get("secret").and_then(|x| x.as_str()) {
                let s = s.trim();
                if !s.is_empty() && !s.contains(['\r', '\n']) {
                    return Some(s.to_string());
                }
                return None;
            }
        }
        let text = String::from_utf8_lossy(&raw);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("secret:") {
                let s = rest.trim().trim_matches('"').trim_matches('\'').trim();
                if !s.is_empty() && s != "null" && !s.contains(['\r', '\n']) {
                    return Some(s.to_string());
                }
            }
        }
        None
    }
    async fn ufi_mihomo_groups(&self) -> Result<Value, Error> {
        let mut resp = None;
        for base in ["http://192.168.0.1:9090", "http://127.0.0.1:9090"] {
            let mut req = self
                .mihomo
                .get(format!("{base}/proxies"))
                .timeout(Duration::from_secs(5));
            if let Some(sec) = Self::ufi_mihomo_secret() {
                req = req.bearer_auth(sec);
            }
            if let Ok(r) = req.send().await
            {
                if r.status().is_success() {
                    resp = Some(r);
                    break;
                }
            }
        }
        let resp = resp.ok_or(Error::Unavailable)?;
        let raw: Value = resp.json().await.map_err(|_| Error::InvalidResponse)?;
        let proxies = raw
            .get("proxies")
            .and_then(|v| v.as_object())
            .ok_or(Error::InvalidResponse)?;
        let mut out = Vec::new();
        for target in ["proxy", "ai", "tg"] {
            if let Some((name, info)) = proxies
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(target))
            {
                let choices: Vec<Value> = info
                    .get("all")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                let selected = info
                    .get("now")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let selectable = info
                    .get("type")
                    .and_then(|v| v.as_str())
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("Selector"));
                out.push(serde_json::json!({
                    "name": name,
                    "selected": selected,
                    "selectable": selectable,
                    "choices": choices,
                }));
            }
        }
        Ok(Value::Array(out))
    }
    async fn ufi_mihomo_select(&self, body: Option<Value>) -> Result<Value, Error> {
        let body = body.ok_or(Error::InvalidResponse)?;
        let group = body
            .get("group")
            .and_then(|v| v.as_str())
            .ok_or(Error::InvalidResponse)?;
        let choice = body
            .get("choice")
            .and_then(|v| v.as_str())
            .ok_or(Error::InvalidResponse)?;
        let mut encoded = String::new();
        for b in group.as_bytes() {
            if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
                encoded.push(*b as char);
            } else {
                encoded.push_str(&format!("%{:02X}", b));
            }
        }
        let payload = serde_json::json!({ "name": choice });
        for base in ["http://192.168.0.1:9090", "http://127.0.0.1:9090"] {
            let mut req = self
                .mihomo
                .put(format!("{base}/proxies/{encoded}"))
                .timeout(Duration::from_secs(5))
                .json(&payload);
            if let Some(sec) = Self::ufi_mihomo_secret() {
                req = req.bearer_auth(sec);
            }
            if let Ok(r) = req.send().await
            {
                if r.status().is_success() {
                    return Ok(serde_json::json!({ "ok": true }));
                }
                return Err(Error::InvalidResponse);
            }
        }
        Err(Error::Unavailable)
    }
    pub async fn events(&self, token: &str, topics: &[String]) -> Result<Response, Error> {
        if topics.is_empty()
            || topics
                .iter()
                .any(|t| !t.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
        {
            return Err(Error::InvalidResponse);
        }
        let response = self
            .authorized(
                &self.streams,
                Method::GET,
                &format!("/api/events?topics={}&signal_ms=2000", topics.join(",")),
                token,
            )?
            .header("Accept", "text/event-stream")
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        status(&response)?;
        if !response
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|h| h.split(';').next() == Some("text/event-stream"))
        {
            return Err(Error::InvalidResponse);
        }
        Ok(response)
    }
}
fn status(response: &Response) -> Result<(), Error> {
    match response.status().as_u16() {
        200..=299 => Ok(()),
        401 => Err(Error::Login),
        403 | 404 => Err(Error::Unsupported),
        429 | 503 => Err(Error::Busy(
            response
                .headers()
                .get("retry-after")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.parse().ok())
                .unwrap_or(3)
                .clamp(1, 300),
        )),
        code => Err(Error::Rejected(code)),
    }
}
fn esim_error(envelope: &Value) -> Option<Error> {
    let message = envelope["error"]
        .as_str()
        .unwrap_or("")
        .to_ascii_lowercase();
    match envelope["kind"].as_str() {
        Some("sim_reloading") => Some(Error::EsimReloading),
        Some("management_unavailable") => Some(Error::EsimUnavailable),
        Some("not_configured") => Some(Error::EsimNotConfigured),
        Some("busy") => Some(Error::EsimBusy),
        _ if message.contains("sim is still reloading") => Some(Error::EsimReloading),
        _ if message.contains("euicc_init")
            || message.contains("open logical channel")
            || message.contains("simfilenotfound") =>
        {
            Some(Error::EsimUnavailable)
        }
        _ if message.contains("esim manager busy") => Some(Error::EsimBusy),
        _ => None,
    }
}
async fn data(mut response: Response, path: &str) -> Result<Value, Error> {
    let status_result = status(&response);
    let code = response.status().as_u16();
    // Translate only known capability/card failures; raw backend errors can
    // contain credentials or profile identifiers and never reach the screen.
    let inspect_error =
        code == 503 || (path.starts_with("/api/esim/") && matches!(code, 409 | 500 | 502));
    if !inspect_error {
        status_result.clone()?;
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Unavailable)? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(Error::InvalidResponse);
        }
        body.extend_from_slice(&chunk);
    }
    if inspect_error {
        let envelope = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
        if path.starts_with("/api/esim/")
            && let Some(error) = esim_error(&envelope)
        {
            return Err(error);
        }
        let message = envelope["error"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase();
        if code == 503
            && (message.contains("method not found") || message.contains("ubus status 3"))
        {
            return Err(Error::Unsupported);
        }
        status_result?;
    }
    let mut envelope: Value = serde_json::from_slice(&body).map_err(|_| Error::InvalidResponse)?;
    if envelope["ok"] != true {
        return Err(Error::InvalidResponse);
    }
    // Several command endpoints acknowledge with {ok:true} and no data.
    // Readers still validate their required fields before offering edits.
    Ok(envelope["data"].take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    #[test]
    fn authenticated_requests_do_not_follow_redirects_or_leak_errors() {
        assert!(Api::new("192.168.0.1:9090".parse().unwrap()).is_err());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Api::new(listener.local_addr().unwrap()).unwrap();
        let server = std::thread::spawn(move || {
            for (code, body) in [
                (200, r#"{"ok":true,"data":{"capacity":73}}"#),
                (401, "private response"),
                (302, "private response"),
                (200, r#"{"ok":true}"#),
                (
                    503,
                    r#"{"ok":false,"error":"ubus status 3 (method not found)"}"#,
                ),
                (503, r#"{"ok":false,"error":"agent busy, retry"}"#),
                (
                    502,
                    r#"{"ok":false,"kind":"management_unavailable","error":"private card details"}"#,
                ),
                (
                    502,
                    r#"{"ok":false,"error":"euicc_init: open logical channel failed: QMI error 80 SimFileNotFound"}"#,
                ),
                (
                    409,
                    r#"{"ok":false,"error":"the SIM is still reloading after the last switch; try again in a moment"}"#,
                ),
                (
                    409,
                    r#"{"ok":false,"error":"eSIM manager busy; retry shortly"}"#,
                ),
                (
                    503,
                    r#"{"ok":false,"kind":"not_configured","error":"private configuration"}"#,
                ),
                (502, r#"{"ok":false,"error":"private unrelated failure"}"#),
                (
                    502,
                    r#"{"ok":false,"error":"euicc_init: private unrelated failure"}"#,
                ),
            ] {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut request = vec![];
                let mut byte = [0];
                while !request.ends_with(b"\r\n\r\n") {
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                let request = String::from_utf8(request).unwrap();
                assert!(
                    request
                        .to_lowercase()
                        .contains("authorization: bearer test-token")
                );
                assert!(!request.lines().next().unwrap().contains("test-token"));
                write!(socket, "HTTP/1.1 {code} Test\r\nContent-Length: {}\r\nConnection: close\r\nLocation: http://192.0.2.1/private\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                assert_eq!(
                    api.call("test-token", Method::GET, "/api/battery", None)
                        .await
                        .unwrap()["capacity"],
                    73
                );
                assert_eq!(
                    api.call("test-token", Method::GET, "/api/battery", None)
                        .await,
                    Err(Error::Login)
                );
                assert_eq!(
                    api.call("test-token", Method::GET, "/api/battery", None)
                        .await,
                    Err(Error::Rejected(302))
                );
                assert_eq!(
                    api.call("test-token", Method::POST, "/api/dns/cache/clear", None)
                        .await
                        .unwrap(),
                    Value::Null
                );
                assert_eq!(
                    api.call("test-token", Method::GET, "/api/router/qos", None)
                        .await,
                    Err(Error::Unsupported)
                );
                assert_eq!(
                    api.call("test-token", Method::GET, "/api/router/qos", None)
                        .await,
                    Err(Error::Busy(3))
                );
                for (path, error) in [
                    ("/api/esim/profiles", Error::EsimUnavailable),
                    ("/api/esim/chip", Error::EsimUnavailable),
                    ("/api/esim/chip", Error::EsimReloading),
                    ("/api/esim/chip", Error::EsimBusy),
                    ("/api/esim/profiles", Error::EsimNotConfigured),
                    ("/api/esim/profiles", Error::Rejected(502)),
                    ("/api/device", Error::Rejected(502)),
                ] {
                    assert_eq!(
                        api.call("test-token", Method::GET, path, None).await,
                        Err(error)
                    );
                }
            });
        server.join().unwrap();
    }
}
