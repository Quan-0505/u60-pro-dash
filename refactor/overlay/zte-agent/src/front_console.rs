//! The response headers, redirects and embedded assets match the baseline.
use axum::{body::Body,extract::Request,response::Response};
use axum::http::{header::{HeaderValue,CACHE_CONTROL,CONTENT_TYPE},StatusCode};
include!(concat!(env!("OUT_DIR"), "/product_assets.rs"));
pub fn serve(req:Request)->Response {
    let path=req.uri().path();
    if path == "/console/manifest.webmanifest" || path == "/ui/manifest.webmanifest" {
        return manifest();
    }
    let icon: Option<&'static [u8]> = match path {
        "/console/a/icon-180.png" => Some(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/console-icon-180.png"
        ))),
        "/console/a/icon-192.png" => Some(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/console-icon-192.png"
        ))),
        "/console/a/icon-512.png" => Some(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/console-icon-512.png"
        ))),
        _ => None,
    };
    if let Some(icon) = icon {
        let mut reply = Response::new(Body::from(icon));
        reply
            .headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static("image/png"));
        reply
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return reply;
    }
    if path == "/" || path == "/ui" || path.starts_with("/ui/") {
        if path.starts_with("/ui/a/") || path.starts_with("/ui/live/") {
            let mut reply = Response::new(Body::from(
                "This interface has been retired. Open /console/.",
            ));
            *reply.status_mut() = StatusCode::GONE;
            reply
                .headers_mut()
                .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            return reply;
        }
        return redirect(legacy_destination(path));
    }
    if path == "/console/setup" {
        return redirect("/console/");
    }
    let product_path = if path == "/console/product" { "/console/index.html" } else { path };
    if path == "/console/product" || path.starts_with("/console/assets/") {
        if let Some(asset) = PRODUCT_ASSETS.iter().find(|a| a.path == product_path) {
            let mut reply = crate::static_assets::serve(asset, req.headers());
            if path == "/console/product" { reply.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-cache")); }
            reply.headers_mut().insert("content-security-policy", HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; font-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'; manifest-src 'self'"));
            return reply;
        }
    }
    let Some((mime, body)) = asset(req.uri().path()) else {
        let mut reply = Response::new(Body::from("Not found"));
        *reply.status_mut() = StatusCode::NOT_FOUND;
        return reply;
    };
    let mut reply = Response::new(Body::from(body));
    let headers = reply.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for (name,value) in [("x-content-type-options","nosniff"),("referrer-policy","no-referrer"),("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'; manifest-src 'self'")] {headers.insert(name,HeaderValue::from_static(value));}
    if matches!(path, "/console" | "/console/") {
        headers.insert("content-security-policy", HeaderValue::from_static("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; frame-src 'self'; form-action 'self'; manifest-src 'self'"));
    }
    reply
}

fn redirect(to: &'static str) -> Response {
    let mut reply = Response::new(Body::empty());
    *reply.status_mut() = StatusCode::SEE_OTHER;
    reply
        .headers_mut()
        .insert(axum::http::header::LOCATION, HeaderValue::from_static(to));
    reply
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    reply
}

fn legacy_destination(path: &str) -> &'static str {
    let route = path.strip_prefix("/ui/").unwrap_or("");
    if route == "battery" {
        "/console/#tools/battery"
    } else if route.starts_with("settings/https") || route == "settings/install" {
        "/console/#settings/https"
    } else if route.starts_with("settings/theme") {
        "/console/#settings/appearance"
    } else if route.starts_with("settings") || route == "logout" {
        "/console/#settings/connection"
    } else if route.starts_with("sms/forward") || route.starts_with("tools/sms-forward") {
        "/console/#sms/forwarding"
    } else if route.starts_with("sms/new") {
        "/console/#sms/compose"
    } else if route.starts_with("sms") {
        "/console/#sms/inbox"
    } else if route.starts_with("router/esim") {
        "/console/#network/esim"
    } else if route.starts_with("router/apn") {
        "/console/#network/apn"
    } else if route.starts_with("router/lan") {
        "/console/#network/lan"
    } else if route.starts_with("router/firewall") {
        "/console/#network/firewall"
    } else if route.starts_with("router/qos") {
        "/console/#network/qos"
    } else if route.starts_with("router/wifi") || route.starts_with("wifi") {
        "/console/#network/wifi"
    } else if route.starts_with("router/device") {
        "/console/#settings/device"
    } else if route.starts_with("router/cell") || route.starts_with("tools/band") {
        "/console/#network/bands"
    } else if route.starts_with("router") || route.starts_with("network-mode") {
        "/console/#network/mobile"
    } else if route.starts_with("tools/at") {
        "/console/#tools/terminal"
    } else if route.starts_with("tools/speedtest") {
        "/console/#tools/speedtest"
    } else if route.starts_with("tools/devices") {
        "/console/#network/clients"
    } else if route.starts_with("tools") {
        "/console/#tools/device"
    } else if route.starts_with("signal") {
        "/console/#network/signal"
    } else if route.starts_with("traffic") {
        "/console/#tools/traffic"
    } else if ["health", "cpu", "processes"]
        .iter()
        .any(|prefix| route.starts_with(prefix))
    {
        "/console/#tools/diagnostics"
    } else {
        "/console/"
    }
}

fn manifest() -> Response {
    let body = serde_json::json!({"name":"OpenU60","short_name":"OpenU60","id":"/ui/","start_url":"/console/","scope":"/","display":"standalone","background_color":"#f3f5f8","theme_color":"#f3f5f8","icons":[{"src":"/console/a/icon-192.png","sizes":"192x192","type":"image/png"},{"src":"/console/a/icon-512.png","sizes":"512x512","type":"image/png","purpose":"any maskable"}]}).to_string();
    let mut reply = Response::new(Body::from(body));
    reply.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/manifest+json"),
    );
    reply
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    reply
}

fn asset(path: &str) -> Option<(&'static str, &'static str)> {
    match path {
        "/console/a/i18n.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/i18n.js"),
        )),
        "/console/a/locales.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/locales.js"),
        )),
        "/console/setup" => Some(("text/html; charset=utf-8", include_str!("../ui/setup.html"))),
        "/console/a/https.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/https.js"),
        )),
        "/console/a/update.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/update.js"),
        )),
        "/console" | "/console/" => {
            Some(("text/html; charset=utf-8", include_str!("../ui/index.html")))
        }
        "/console/a/dashboard.css" => Some((
            "text/css; charset=utf-8",
            include_str!("../ui/dashboard.css"),
        )),
        "/console/a/u60-functions.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/u60-functions.js"),
        )),
        "/console/a/u60-extensions.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/u60-extensions.js"),
        )),
        "/console/a/openwrt-settings.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/openwrt-settings.js"),
        )),
        "/console/a/appdpi.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/appdpi.js"),
        )),
        "/console/a/u60-catalog.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/u60-catalog.js"),
        )),
        "/console/a/plugin-catalog.json" => Some((
            "application/json; charset=utf-8",
            include_str!("../ui/plugin-catalog.json"),
        )),
        "/console/a/numbers.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/numbers.js"),
        )),
        "/console/a/motion.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/motion.js"),
        )),
        "/console/a/addresses.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/addresses.js"),
        )),
        "/console/a/esim-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/esim-model.js"),
        )),
        "/console/a/esim.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/esim.js"),
        )),
        "/console/a/clients-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/clients-model.js"),
        )),
        "/console/a/data-usage-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/data-usage-model.js"),
        )),
        "/console/a/dns-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/dns-model.js"),
        )),
        "/console/a/dns.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/dns.js"),
        )),
        "/console/a/dns-cache.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/dns-cache.js"),
        )),
        "/console/a/wireguard-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/wireguard-model.js"),
        )),
        "/console/a/proxy.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/proxy.js"),
        )),
        "/console/a/remote-services.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/remote-services.js"),
        )),
        "/console/a/software.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/software.js"),
        )),
        "/console/a/wireguard.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/wireguard.js"),
        )),
        "/console/a/data-usage.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/data-usage.js"),
        )),
        "/console/a/clients.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/clients.js"),
        )),
        "/console/a/routing-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/routing-model.js"),
        )),
        "/console/a/routing.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/routing.js"),
        )),
        "/console/a/advanced.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/advanced.js"),
        )),
        "/console/a/operators.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/operators.js"),
        )),
        "/console/a/forwarding.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/forwarding.js"),
        )),
        "/console/a/battery-model.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/battery-model.js"),
        )),
        "/console/a/battery.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/battery.js"),
        )),
        "/console/a/diagnostics.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/diagnostics.js"),
        )),
        "/console/a/actions.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/actions.js"),
        )),
        "/console/a/controls.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/controls.js"),
        )),
        "/console/a/appearance.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/appearance.js"),
        )),
        "/console/a/navigation.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/navigation.js"),
        )),
        "/console/a/cellular.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/cellular.js"),
        )),
        "/console/a/dashboard.js" => Some((
            "text/javascript; charset=utf-8",
            include_str!("../ui/dashboard.js"),
        )),
        _ => None,
    }
}
