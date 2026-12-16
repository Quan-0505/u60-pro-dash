use super::*;
use crate::source::{parse, sample_with, Item, K};
use serde_json::{json, Value};
use std::time::Duration;
fn row(id: &str, n: u64) -> Value {
    json!({"id":id,"download":n,"chains":["alpha","alpha"],"metadata":{"host":"private.example"}})
}
fn data(rows: Value) -> [Item; 5] {
    let group = ["alpha", "beta", "gamma"];
    let mut p = json!({});
    let mut cfg = vec![];
    let mut rules = vec![];
    for (name, tag) in group.iter().zip(["category-ai-!cn", "google", "telegram"]) {
        p[*name] = json!({"type":"Selector","all":["private-node"],"now":"private-node"});
        cfg.push(json!({"name":name}));
        rules.push(json!({"type":"GeoSite","proxy":name,"payload":tag}));
    }
    let x = [
        json!({"proxy-groups":cfg,"mode":"rule","secret":"private-credential"}),
        json!({"proxies":p}),
        json!({"providers":{"private-link":{"vehicleType":"HTTP","proxies":[{"name":"private-node"}]}}}),
        json!({"rules":rules}),
        json!({"connections":rows}),
    ];
    std::array::from_fn(|i| {
        let z = if i == 0 {
            x[i].to_string()
        } else {
            format!("{}\n200", x[i])
        };
        let mut v = parse(i, z.as_bytes(), 0);
        v.first = v.kind;
        v.first_http = v.http;
        v
    })
}
fn sample(m: &mut Memory, mut f: [Item; 5], tick: u64) -> Value {
    reduce(m, &mut f, 1800000000 + tick, tick, b"from-test").detail
}
fn rows(n: u64) -> [Item; 5] {
    data(json!([row("not-for-logging", n)]))
}
#[test]
fn bounded_retry() {
    let mut calls = [0; 5];
    let z = sample_with(
        |i| {
            calls[i] += 1;
            if i > 0 && calls[i] == 1 {
                Item::fault("timeout")
            } else {
                Item::fault("ok")
            }
        },
        Duration::ZERO,
    );
    assert_eq!(calls, [1, 2, 1, 1, 1]);
    assert!(z[1].tried);
    assert_eq!(z[1].first, "timeout");
    assert_eq!(z[2].kind, "timeout");
}
#[test]
fn shape_codes() {
    for (b, rc, expect) in [
        ("{}\n200", 0, "missing"),
        ("{\"connections\":false}\n200", 0, "shape"),
        ("{\"connections\":null}\n200", 0, "null"),
        ("{\"connections\":[]}\n200", 0, "ok"),
        ("{\"connections\":[{}]}\n200", 0, "shape"),
        ("notvalid\n200", 0, "json"),
        ("{\n200", 0, "truncated"),
        ("\n200", 0, "empty"),
        ("\n403", 0, "auth"),
        ("\n401", 0, "auth"),
        ("\n502", 0, "server"),
        ("\n404", 0, "http"),
        ("\n000", 7, "connect"),
        ("\n000", 28, "timeout"),
        ("\n200", 18, "truncated"),
        ("\n200", 63, "oversize"),
    ] {
        assert_eq!(parse(4, b.as_bytes(), rc).kind, expect)
    }
    assert_eq!(parse(4, &vec![b'x'; 2 * 1048576 + 9], 0).kind, "oversize");
}
#[test]
fn no_auth_retry() {
    let mut calls = 0;
    let _ = sample_with(
        |_| {
            calls += 1;
            Item::fault("auth")
        },
        Duration::ZERO,
    );
    assert_eq!(calls, 5)
}
#[test]
fn distinguish_idle_and_missing() {
    let mut m = Memory::default();
    let a = sample(&mut m, data(json!([])), 110);
    assert_eq!(a["state"], "ok");
    assert_eq!(a["roles"]["ai"]["mode"], "idle");
    let mut b = rows(0);
    b[4] = Item::fault("null");
    let v = sample(&mut m, b, 170);
    assert_eq!(v["controller"], "available");
    assert_eq!(v["state"], "partial");
    assert_eq!(v["reason"], "connections");
    assert_eq!(v["roles"]["ai"]["mode"], "unknown");
    assert_eq!(v["good_at"], a["at"]);
    assert_eq!(v["sources"]["connections"]["last_good"], a["at"]);
    assert_eq!(v["sources"]["connections"]["consecutive"], 1);
    let c = sample(&mut m, rows(19), 190);
    assert_eq!(c["state"], "ok");
    assert_eq!(c["roles"]["ai"]["mode"], "baseline");
    assert_eq!(c["sources"]["connections"]["consecutive"], 0)
}
#[test]
fn retain_first_failure() {
    let mut hits = 0;
    let mut d = sample_with(
        |i| {
            if i == 2 && hits == 0 {
                hits += 1;
                return Item {
                    http: 502,
                    ..Item::fault("server")
                };
            }
            let mut data = rows(1);
            std::mem::take(&mut data[i])
        },
        Duration::ZERO,
    );
    let mut mem = Memory::default();
    let s = reduce(&mut mem, &mut d, 1800000000, 200, b"abc");
    assert_eq!(s.detail["sources"]["providers"]["first_http"], 502);
    assert_eq!(s.detail["state"], "ok");
    assert_eq!(s.detail["recovered"], 1);
    assert_eq!(mem.issues.len(), 1);
    assert_eq!(s.detail["retry_count"], 1);
}
#[test]
fn passive_increment() {
    let mut m = Memory::default();
    let x = sample(&mut m, rows(4), 100);
    assert_eq!(x["roles"]["ai"]["active"], 1);
    assert_eq!(x["roles"]["ai"]["mode"], "baseline");
    let y = sample(&mut m, rows(4), 160);
    assert_eq!(y["roles"]["ai"]["mode"], "quiet");
    assert_eq!(y["roles"]["ai"]["rx"], 1);
    let z = sample(&mut m, rows(5), 220);
    assert_eq!(z["roles"]["ai"]["mode"], "progress");
    let w = sample(&mut m, rows(2), 280);
    assert_eq!(w["roles"]["ai"]["mode"], "reset");
    let a = sample(&mut m, data(json!([row("brand-new", 3)])), 340);
    assert_eq!(a["roles"]["ai"]["mode"], "new_rx");
    let b = sample(&mut m, data(json!([row("brand-new", 4)])), 440);
    assert_eq!(b["roles"]["ai"]["mode"], "baseline")
}
#[test]
fn repeated_id_unusable() {
    let mut m = Memory::default();
    sample(&mut m, rows(3), 20);
    let v = sample(&mut m, data(json!([row("x", 2), row("x", 9)])), 80);
    assert_eq!(v["comparison"], "unknown");
    assert_eq!(v["roles"]["ai"]["progress"], Value::Null)
}
#[test]
fn no_secrets() {
    let mut m = Memory::default();
    let s = reduce(&mut m, &mut rows(129), 1764051234, 120, b"from-test");
    let z = s.detail.to_string() + &s.compat;
    for val in [
        "private-credential",
        "private-node",
        "private-link",
        "not-for-logging",
        "private.example",
        "alpha",
        "from-test",
    ] {
        assert!(!z.contains(val))
    }
    assert!(s.compat.contains("role=ai now=S1 leaf=S1"));
    assert!(s.compat.starts_with("proxy=ok groups=3"))
}
#[test]
fn missing_source() {
    for (i, k) in K.iter().enumerate() {
        let mut d = rows(10);
        d[i] = Item::fault("auth");
        let mut m = Memory::default();
        let u = sample(&mut m, d, 90);
        assert_eq!(u["state"], if i < 2 { "error" } else { "partial" });
        assert_eq!(u["sources"][*k]["result"], "auth");
        assert_eq!(m.issues.len(), 1)
    }
}
#[test]
fn no_old_flow_when_roles_lost() {
    let mut f = rows(2);
    let mut m = Memory::default();
    f[3].value.as_mut().unwrap()[1]["payload"] = json!("other");
    let v = sample(&mut m, f, 30);
    assert_eq!(v["state"], "partial");
    assert_eq!(v["reason"], "roles");
    assert_eq!(v["roles"], json!({}));
}
#[test]
fn cyclic_choice() {
    let mut f = rows(2);
    let mut m = Memory::default();
    f[1].value.as_mut().unwrap()["alpha"] =
        json!({"type":"Selector","all":["alpha"],"now":"alpha"});
    let v = sample(&mut m, f, 30);
    assert_eq!(v["reason"], "mapping");
    assert_eq!(v["state"], "partial")
}
#[test]
fn movement() {
    let mut m = Memory::default();
    sample(&mut m, rows(1), 90);
    let mut f = rows(1);
    f[1].value.as_mut().unwrap()["alpha"] =
        json!({"type":"Selector","all":["other"],"now":"other"});
    let v = sample(&mut m, f, 150);
    assert_eq!(v["changes"], json!([1, 1]));
    let mut x = rows(1);
    x[1] = Item::fault("connect");
    let v = sample(&mut m, x, 210);
    assert_eq!(v["changes"], json!([1, 1]));
}
#[test]
fn ring_cap() {
    let mut m = Memory::default();
    for i in 0..40 {
        let mut f = rows(1);
        f[4] = Item::fault("timeout");
        sample(&mut m, f, 90 + 20 * i);
    }
    assert_eq!(m.issues.len(), 32)
}
