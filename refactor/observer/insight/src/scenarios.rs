//! Synthetic cases never alter a live network or replay user traffic.
use crate::{assess::*, collect::*, model::*};
use serde_json::{json, Value as V};

fn inputs() -> (V, V) {
    let s = json!({"schema":2,"sampled":998,"sample_age_s":4,"wan":"addressed","dns":"bound",
    "proxy":{"state":"observed","sample_age_s":8,"groups":[
    {"role":"ai","active":9,"flows_with_rx":7},{"role":"general","active":4,"flows_with_rx":4},{"role":"tg","active":0,"flows_with_rx":0}]}});
    let sites:Vec<_>=(3..=5).map(|n|json!({"site":n,"path":"wg","device":if n<5{"wg_u60"}else{"wg-u60"},
        "reason":"primary","wg_age_s":4,"ts_age_s":235,"wg":"up","ts":"up","verified":true,"bad":0,"changed":false})).collect();
    (
        s,
        json!({"version":3,"sampled":996,"tick":396,"guards":9,"layout":true,"sites":sites}),
    )
}
fn good() -> Sample {
    let (a, b) = inputs();
    Sample {
        at: 1000,
        tick: 400,
        core: core(1000, 400, &a, &b),
        flow: Flow {
            link: Mark::Ok,
            listeners: Mark::Ok,
            ..Flow::default()
        },
        radio: radio(
            &json!({"nr5g_rsrp":"-90","nr5g_snr":"12.5","nr5g_rsrq":"-11","subscriber":"NEVER_ME"}),
            980,
        ),
        owner: Owner {
            sampler: FileState::Managed,
            installer: FileState::Managed,
            checked: 21,
            raw_s: Some(3),
            single: Mark::Ok,
            ..Owner::default()
        },
        ..Sample::default()
    }
}
fn has(s: &Sample, k: Kind) -> bool {
    diagnose(s).iter().any(|e| e.k == k)
}
fn row(result: Verdict, http: Option<u16>) -> ResultRow {
    ResultRow {
        result,
        http,
        ms: Some(300),
        ..ResultRow::default()
    }
}
fn tests(rows: [ResultRow; 3]) -> Tests {
    Tests {
        at: 996,
        tick: 396,
        age: Some(20),
        rows,
    }
}
#[test]
fn idle_is_not_failure_or_service_proof() {
    let s = good();
    assert!(diagnose(&s).is_empty());
    assert!(s.business.is_none());
    assert_eq!(s.core.active[2], Some(0));
    assert_eq!(s.core.with_rx[0], Some(7));
    assert_eq!(s.core.mesh_s, Some(4));
    assert!(!serde_json::to_string(&s).unwrap().contains("NEVER_ME"));
}
#[test]
fn stale_future_and_duplicates_are_unknown() {
    let (mut a, mut b) = inputs();
    a["sampled"] = json!(1001);
    b["tick"] = json!(390);
    let q = core(1000, 400, &a, &b);
    assert!(q.age.is_none() && q.mesh_s.is_none() && q.proxy_s.is_none());
    let (mut a, mut b) = inputs();
    a["sample_age_s"] = json!(24);
    a["proxy"]["sample_age_s"] = json!(94);
    b["sites"][0]["site"] = json!(4);
    let q = core(1000, 400, &a, &b);
    assert!(q.age.is_none() && q.proxy_s.is_none());
    assert_eq!(q.sites[0].path, Path::Unknown);
    assert_eq!(q.sites[1].path, Path::Unknown);
    assert_eq!(q.sites[2].path, Path::Wg);
    assert_eq!(core(1030, 430, &a, &b), Core::default());
    assert_eq!(core(0, 0, &V::Null, &V::Null), Core::default());
}
#[test]
fn bad_layout_and_mismatched_route() {
    let (a, mut b) = inputs();
    let mut s = good();
    b["guards"] = json!(8);
    s.core = core(1000, 400, &a, &b);
    assert!(has(&s, Kind::RouteSafety));
    assert!(s.core.sites.iter().all(|x| x.path == Path::Unknown));
    b["guards"] = json!(9);
    b["sites"][0]["device"] = json!("wg-u60");
    s.core = core(1000, 400, &a, &b);
    assert!(has(&s, Kind::SiteUnverified));
    b["sites"][0]["reason"] = json!("drill");
    b["sites"][0]["wg"] = json!("down");
    s.core = core(1000, 400, &a, &b);
    assert!(!has(&s, Kind::WgLoss));
    assert!(!has(&s, Kind::WgSuspect));
}
#[test]
fn wg_threshold_with_recovery_and_stale_backup() {
    let (a, mut b) = inputs();
    let mut s = good();
    b["sites"][0]["wg"] = json!("down");
    b["sites"][0]["bad"] = json!(1);
    s.core = core(1000, 400, &a, &b);
    assert!(has(&s, Kind::WgSuspect));
    assert!(!has(&s, Kind::WgLoss));
    b["sites"][0]["bad"] = json!(3);
    b["sites"][0]["path"] = json!("ts");
    b["sites"][0]["device"] = json!("tailscale0");
    s.core = core(1000, 400, &a, &b);
    assert!(has(&s, Kind::BackupActive));
    assert!(has(&s, Kind::StandbyStale));
    assert!(has(&s, Kind::WgLoss));
    s.core.sites[0].handshake_s = Some(305);
    assert!(has(&s, Kind::PeerQuiet));
    b["sites"][0]["ts_age_s"] = json!(9);
    b["sites"][0]["ts"] = json!("down");
    s.core = core(1000, 400, &a, &b);
    assert!(has(&s, Kind::DualLoss));
    assert!(!has(&s, Kind::UpstreamPossible));
}
#[test]
fn aggregate_drops_and_stale_handshake_do_not_mean_site_loss() {
    let mut s = good();
    s.core.sites[2].handshake_s = Some(380);
    s.flow.wg5 = Some(Delta {
        drops: 6,
        ..Delta::default()
    });
    assert!(diagnose(&s).is_empty());
}
#[test]
fn invalid_and_weak_radio() {
    assert_eq!(
        radio(&json!({"nr5g_rsrp":"0","lte_rsrp":0,"lte_snr":"NULL"}), 970),
        None
    );
    let mut s = good();
    s.radio = radio(
        &json!({"nr5g_rsrp":"9999","lte_rsrp":-117.0,"lte_snr":"-2"}),
        970,
    );
    assert_eq!(s.radio.unwrap().generation, 4);
    assert!(has(&s, Kind::WeakSignal));
    assert!(!has(&s, Kind::MobileLink));
    s.flow.link = Mark::Bad;
    assert!(has(&s, Kind::MobileLink));
    assert!(!has(&s, Kind::UpstreamPossible));
}
#[test]
fn careful_response_codes() {
    use Verdict::*;
    let mut s = good();
    s.business = Some(tests([
        row(AuthRequired, Some(401)),
        row(Expected, Some(204)),
        row(WebResponse, Some(200)),
    ]));
    assert_eq!(
        diagnose(&s),
        [Issue {
            k: Kind::ServiceAuth,
            l: 1,
            s: 1
        }]
    );
    s.business = Some(tests([
        row(RateLimit, Some(429)),
        row(RemoteError, Some(503)),
        row(Access, Some(403)),
    ]));
    assert!(
        has(&s, Kind::ServiceLimit) && has(&s, Kind::ServiceRemote) && has(&s, Kind::ServiceBlock)
    );
    assert!(!has(&s, Kind::ProxyPossible));
    assert!(!has(&s, Kind::MultiPath));
    s.at += 298;
    s.tick += 298;
    assert!(diagnose(&s).is_empty());
}
#[test]
fn multiple_domains_fail_without_forcing_a_conclusion() {
    let mut s = good();
    s.business = Some(tests([row(Verdict::Timeout, None); 3]));
    assert!(has(&s, Kind::MultiPath));
    assert!(!has(&s, Kind::UpstreamPossible));
    s.flow.listeners = Mark::Bad;
    assert!(has(&s, Kind::ProxyPossible));
    s.flow.listeners = Mark::Ok;
    for z in &mut s.core.sites {
        z.wg = Mark::Bad;
        z.ts = Mark::Bad;
    }
    assert!(has(&s, Kind::UpstreamPossible));
    s.business.as_mut().unwrap().rows[0].progress_s = Some(2);
    assert!(has(&s, Kind::ServiceMixed));
}
#[test]
fn mismatched_test_rejected() {
    let mut a = tests([row(Verdict::Timeout, None); 3]);
    assert!(valid_test(&a, 1000, 400));
    assert!(!valid_test(&a, 1000, 410));
    assert!(!valid_test(&a, 1300, 700));
    a.rows[0].http = Some(200);
    assert!(!valid_test(&a, 1000, 400));
    let mut v = json!(a);
    v["rows"][1]["secret"] = json!("no");
    assert!(serde_json::from_value::<Tests>(v).is_err());
}
#[test]
fn installer_and_file_have_separate_owners() {
    let mut s = good();
    s.owner.installer = FileState::Legacy;
    assert!(has(&s, Kind::InstallerReverted));
    assert!(!has(&s, Kind::SamplerLegacy));
    s.owner.sampler = FileState::Legacy;
    assert!(has(&s, Kind::SamplerLegacy));
    s.owner.sampler = sampler_hash(b"unknown");
    assert!(has(&s, Kind::SamplerChanged));
    s.owner.drift = 1024;
    assert!(has(&s, Kind::ConfigDrift));
    s.owner.raw_s = Some(25);
    assert!(has(&s, Kind::LedgerStale));
    assert!(!has(&s, Kind::SamplerLock));
}
