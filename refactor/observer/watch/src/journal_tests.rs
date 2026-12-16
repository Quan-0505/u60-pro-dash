use super::*;
use crate::ledger::{Event, CAP};
use serde_json::Value;
const T: u64 = 1800000000;
fn begin() -> Track {
    Track::with(Book::default(), T)
}
#[test]
fn decay_and_limit() {
    let mut a = begin();
    for i in 0..CAP as u64 + 3 {
        a.book
            .push(T + i, "m41", "drop", "e5", "none", "recorded", 1)
    }
    assert_eq!(a.book.events.len(), CAP);
    assert_eq!(a.book.evicted, 3);
    a.book.expire(T + KEEP + 6);
    assert_eq!(a.book.events[0].t, T + 6);
    a.book.expire(T + KEEP + CAP as u64 + 3);
    assert!(a.book.events.is_empty());
}
#[test]
fn late_drops_and_dedup() {
    let mut a = begin();
    let x = json!({"schema":41,"events":[{"kind":"e5","at":T-20,"shared_tx":1,"burst":20},
 {"kind":"f50","at":T-8,"shared_tx":1,"burst":5},{"kind":"unknown","at":T-22,"primary_tx":3},{"kind":"gap","at":T-40}]});
    feeds::drops(&mut a, &x, T);
    feeds::drops(&mut a, &x, T);
    assert_eq!(a.book.events.len(), 4);
    assert_eq!(a.book.events[0].kind, "gap");
    assert_eq!(a.book.events[1].n, 3);
    assert_eq!(a.book.events[2].role, "e5");
    assert_eq!(a.book.events[3].role, "all");
}
#[test]
fn corruption_and_scope() {
    let mut a = begin();
    a.book
        .push(T, "m1", "address", "links", "none", "changed", 0);
    let b = encode(&a.book, T).unwrap();
    let v = decode(&b).unwrap();
    assert_eq!(v.0.events, a.book.events);
    let mut m: Value = serde_json::from_slice(&b).unwrap();
    m["record"]["book"]["events"][0]["n"] = json!(4);
    assert!(decode(&serde_json::to_vec(&m).unwrap()).is_err());
    assert!(decode(&b[..b.len() - 3]).is_err());
    let mut e: Event = a.book.events[0].clone();
    e.role = "private.example".into();
    assert!(!e.valid());
    a.book
        .push(T, "m1", "address", "links", "none", "private", 2);
    assert_eq!(a.book.events.len(), 1)
}
#[test]
fn writes_bound() {
    assert!(needs_save(10, 0, 1, 0));
    assert!(!needs_save(40, 610, 2, 1));
    assert!(needs_save(610, 610, 2, 1));
    assert!(!needs_save(680, 610, 2, 2));
}
#[test]
fn no_guess_through_clock_jump() {
    let mut a = begin();
    a.clock(T, 100);
    a.note(T, "m41", "state", "e5", "active", 0, false);
    a.clock(T + 30, 130);
    a.note(T + 30, "m41", "state", "e5", "quiet", 0, false);
    assert_eq!(a.book.events.len(), 1);
    a.clock(T - 1, 134);
    assert_eq!(a.book.events.len(), 1);
    assert_eq!(a.book.events[0].to, "clock")
}
#[test]
fn stale_control() {
    let mut a = begin();
    a.feed(T, "proxy", false);
    a.feed(T + 4, "proxy", false);
    a.feed(T + 8, "proxy", true);
    assert_eq!(a.book.events.len(), 2);
    assert!(a.faults.is_empty());
    assert_eq!(a.book.events[1].from, "stale");
}
#[test]
fn guard_and_handoff() {
    let mut a = begin();
    let mut v = json!({"version":3,"tick":300,"sampled":T,"guards":9,"layout":true,
 "sites":([3,4,5].map(|z|json!({"site":z,"wg":"up","ts":"up","path":"wg","wg_age_s":3,"ts_age_s":30,"verified":true})))});
    feeds::mesh(&mut a, &v, T, 300);
    assert!(a.book.events.is_empty());
    v["sampled"] = json!(T + 5);
    v["guards"] = json!(8);
    v["sites"][2]["path"] = json!("ts");
    v["sites"][2]["wg"] = json!("down");
    feeds::mesh(&mut a, &v, T + 5, 305);
    feeds::mesh(&mut a, &v, T + 5, 305);
    assert_eq!(a.book.events.len(), 3);
    assert!(a
        .book
        .events
        .iter()
        .any(|e| e.kind == "path" && e.role == "5" && e.from == "wg" && e.to == "ts"));
    feeds::mesh(&mut a, &v, T + 100, 400);
    assert!(a.faults.contains("mesh"))
}
#[test]
fn partial_followed_by_recovery() {
    let mut a = begin();
    let lines = format!(
        "{} proxy ok\n{} proxy partial\n{} proxy ok\n{} proxy partial\n",
        T - 50,
        T - 45,
        T - 25,
        T
    );
    for _ in 0..2 {
        import::events(&mut a, T, T, &lines)
    }
    assert_eq!(a.book.events.len(), 2);
    assert_eq!(a.book.events[1].t - a.book.events[0].t, 20);
    let x = json!({"minutes":[{"edges":[{"t":T-41,"paths":["wg","wg","wg"],"issues":[{"k":"proxy_control","s":0,"l":2}]},
 {"t":T-30,"paths":["wg","wg","wg"],"issues":[{"k":"proxy_control","s":0,"l":2}]},
 {"t":T-21,"paths":["wg","wg","wg"],"issues":[]}]}]});
    import::history(&mut a, T, &x);
    assert_eq!(a.book.events.len(), 4);
    assert_eq!(a.book.events[1].to, "proxy_control");
    assert_eq!(a.book.events[3].to, "restored");
    assert!(!a
        .book
        .events
        .iter()
        .any(|q| q.kind == "business" || q.kind == "path" || q.kind == "read"));
}
#[test]
fn fresh_explicit_only() {
    let mut a = begin();
    let mut v = json!({"at":T,"tick":900,"age":2,"rows":[{"result":"auth_required","http":401},{"result":"expected","http":204},{"result":"expected","http":200}]});
    feeds::business(&mut a, &v, T, 900);
    v["age"] = json!(22);
    v["at"] = json!(T + 20);
    v["tick"] = json!(920);
    feeds::business(&mut a, &v, T + 20, 920);
    assert_eq!(a.book.events.len(), 3);
    feeds::business(&mut a, &v, T + 301, 1201);
    assert_eq!(a.book.events.len(), 4);
    assert_eq!(a.book.events[3].to, "stale");
    let mut x = begin();
    v["age"] = Value::Null;
    feeds::business(&mut x, &v, T + 20, 920);
    assert!(x.book.events.is_empty());
}
#[test]
fn independent_mobile_roles() {
    let mut a = begin();
    let mut c = json!({"at":T,"tick":100,"ok":true,"writes":[3,1]});
    let mut w = json!({"schema":41,"s":{"at":T,"tick":100,"peers":[{"ka":600},{"ka":600},{},{},{}]},"view":[{"state":"quiet"},{"state":"quiet"},{},{},{}]});
    feeds::peers(&mut a, &w, &c, T, 100);
    assert!(a.book.events.is_empty());
    c["at"] = json!(T + 4);
    c["tick"] = json!(104);
    c["writes"][1] = json!(3);
    w["s"]["at"] = json!(T + 4);
    w["s"]["tick"] = json!(104);
    w["view"][1]["state"] = json!("active");
    w["s"]["peers"][1]["ka"] = json!(25);
    feeds::peers(&mut a, &w, &c, T + 4, 104);
    assert_eq!(a.book.events.len(), 3);
    assert!(a.book.events.iter().all(|q| q.role == "f50"));
    assert!(a.book.events.iter().any(|q| q.n == 2 && q.kind == "write"));
}
#[test]
fn role_safe_view() {
    let mut d = json!({"schema":11,"at":T,"tick":500,"seq":4,"raw":"private","roles":{"ai":{"mode":"private","url":"private"}},"state":"ok","sources":{}});
    for k in feeds::FIELDS {
        d["sources"][k] = json!({"result":"ok","first":"ok","retry":false,"raw":"private"})
    }
    let a = feeds::clean_proxy(&d, T, 500).unwrap();
    assert!(!a.to_string().contains("private"));
    assert!(feeds::clean_proxy(&d, T + 96, 596).is_none());
    assert!(feeds::clean_proxy(&d, T, 700).is_none());
    d["sources"]["rules"]["first"] = json!("private");
    assert!(feeds::clean_proxy(&d, T, 500).is_none());
}
