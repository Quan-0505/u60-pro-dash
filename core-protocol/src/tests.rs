use crate::{
    observer,
    policy::*,
    projection::{Facts, Mark, Path, Service, Site, apply_verified_mesh, project},
    review::{self, HOURS, Report, Row, Window},
    telemetry::{
        Power, Radio, RadioState, Snapshot, TopicEvent, Traffic, aggregate_carriers, max_age_ms,
    },
};
use serde_json::{Value, json};

const T: u64 = 1_800_000_000;
const U: u64 = 500;

fn snapshot(raw: Value) -> Snapshot {
    Snapshot::read(
        raw.get("operating"),
        &raw["signal"],
        &raw["traffic"],
        &raw["health"],
        &raw["battery"],
        &raw["charger"],
    )
}

#[test]
fn event_shape_age_and_absence() {
    let data = json!({"capacity":0});
    let event = TopicEvent {
        seq: 3,
        age_ms: 0,
        error: None,
        data: Some(&data),
    };
    let raw = serde_json::to_value(event).unwrap();
    assert_eq!(
        raw,
        json!({"seq":3,"age_ms":0,"error":null,"data":{"capacity":0}})
    );
    assert_eq!(TopicEvent::read(&raw).unwrap().data, Some(&data));
    assert!(TopicEvent::read(&json!({"seq":-1})).is_none());
    assert!(TopicEvent::read(&json!({"seq": MAX_SAFE_INTEGER + 1})).is_none());
    let bad = json!({"seq":1,"error":false,"data":null});
    let invalid = TopicEvent::read(&bad).unwrap();
    assert!(invalid.data.is_none() && invalid.error.is_some());
    assert!(invalid.age_ms > max_age_ms("traffic"));
    for (topic, ttl) in [
        ("traffic", 2000),
        ("signal", 4000),
        ("health", 4000),
        ("operating", 5000),
        ("charger", 10000),
        ("battery", 10000),
        ("clients", 20000),
        ("other", 60000),
    ] {
        assert_eq!(max_age_ms(topic), ttl);
    }
}

#[test]
fn normalized_snapshot_has_no_raw_fields() {
    let v = snapshot(json!({
        "operating":{"airplane":{"enabled":false}},
        "signal":{"network_type":"SA","nr5g_rsrp":" -85 ","nr5g_snr":12.5,"nr5g_rsrq":-11,
            "nr5g_bandwidth":"100","lte_rsrp":-72,"network_provider":"private-marker"},
        "traffic":{"real_rx_speed":"1250000","real_tx_speed":0,"real_rx_bytes":0,"real_tx_bytes":42},
        "health":{"cpu":{"overall":0},"thermal":{"sensors":[{"temperature_c":13},{"temperature_c":39}]}},
        "battery":{"capacity":"0"}, "charger":{"charger_connect":"1","direct_power_supply_mode":"enable"}
    }));
    assert_eq!(v.traffic.kbps(), Some((10000, 0)));
    assert_eq!(
        json!(v),
        json!({
            "version":1, "power":"bypass", "battery_percent":0.0,
            "device":{"radio_state":"available","cpu_percent":0.0,"temperature_c":39.0},
            "radio":{"generation":5,"rsrp_dbm":-85.0,"sinr_db":12.5,"rsrq_db":-11.0,"bandwidth_mhz":100.0,"bars":3},
            "traffic":{"rx_bytes":0.0,"tx_bytes":42.0,"rx_bytes_per_second":1250000.0,"tx_bytes_per_second":0.0}
        })
    );
}

#[test]
fn missing_operating_topic_differs_from_error_or_airplane() {
    let mut raw =
        json!({"signal":{"lte_rsrp":-100},"traffic":{"rx_speed":0,"tx_speed":1,"real_rx_bytes":9}});
    assert_eq!(snapshot(raw.clone()).radio.generation, Some(4));
    for (op, state) in [
        (Value::Null, RadioState::Unknown),
        (json!({"airplane":{"enabled":true}}), RadioState::Airplane),
    ] {
        raw["operating"] = op;
        let s = snapshot(raw.clone());
        assert_eq!(s.device.radio_state, state);
        assert_eq!(s.radio.bars, None);
        assert_eq!(s.traffic.kbps(), None);
        assert_eq!(s.traffic.rx_bytes, Some(9.));
    }
}

#[test]
fn reject_out_of_range_unknown_and_nonfinite() {
    let s = snapshot(
        json!({"health":{"cpu_pct":101},"battery":{"capacity":"NaN","temperature_c":-99},
        "signal":{"nr5g_rsrp":"-inf","lte_rsrp":-166},"traffic":{"real_rx_speed":-1,"rx_speed":9,
        "real_tx_speed":12500000001_u64,"real_rx_bytes":"  ","real_tx_bytes":9007199254740992_u64}}),
    );
    assert!(s.device.cpu_percent.is_none() && s.device.temperature_c.is_none());
    assert!(s.battery_percent.is_none() && s.radio.rsrp_dbm.is_none());
    assert_eq!(
        s.traffic,
        Traffic::read(&Value::Null, RadioState::Available)
    );
}

#[test]
fn radio_cutoffs_and_loss_of_service() {
    for (dbm, bars) in [
        (-160, 1),
        (-111, 1),
        (-110, 2),
        (-95, 3),
        (-80, 4),
        (-20, 4),
    ] {
        let r = Radio::read(&json!({"nr5g_rsrp":0,"lte_rsrp":dbm}));
        assert_eq!(
            (r.bars, r.generation, r.band_key()),
            (Some(bars), Some(4), "wan_active_band")
        );
    }
    for mode in [
        "OFFLINE",
        "SEARCH",
        "SEARCHING",
        "DISCONNECTED",
        "NO_SERVICE",
    ] {
        let r = Radio::read(&json!({"network_type":mode,"nr5g_rsrp":-70,"lte_snr":3}));
        assert_eq!(
            (r.bars, r.rsrp_dbm, r.generation, r.sinr_db),
            (Some(0), None, None, None)
        );
    }
}

#[test]
fn charging_is_observed_not_inferred_from_settings() {
    let batt = json!({"status":"Charging"});
    let mut c = json!({"charger_connect":true,"direct_power_supply_mode":"enable"});
    assert_eq!(Power::read(&batt, &c), Power::Bypass);
    c["otg_powerbank_state"] = json!("true");
    assert_eq!(Power::read(&batt, &c), Power::Battery);
    c["otg_powerbank_state"] = json!(0);
    c["charger_connect"] = json!(false);
    assert!(!Power::read(&batt, &c).external());
    assert_eq!(
        Power::read(&Value::Null, &json!({"direct_power_supply_mode":true})),
        Power::Unknown
    );
    assert_eq!(
        Power::read(&batt, &json!({"charger_connect":"1","charge_status":0})),
        Power::External
    );
    assert_eq!(
        Power::read(&json!({"status":"Full"}), &Value::Null),
        Power::Full
    );
}

#[test]
fn carrier_aggregation_deduplicates_only_the_same_cell() {
    let signal = json!({"nr5g_action_band":"n78","nr5g_bandwidth":100,"nr5g_pci":7,"nr5g_action_channel":9,
          "nrca":"7,n78,0,9,100;7,n78,0,9,100;8,n78,0,10,60","lteca":"2,B3,0,8,20;0,0,0,0,0"});
    assert_eq!(
        aggregate_carriers(&signal, "n78"),
        (3, "n78+n78+B3".into(), 180)
    );
    assert_eq!(aggregate_carriers(&Value::Null, "—"), (0, "—".into(), 0));
}

#[test]
fn m4_retains_its_historical_measurement_range() {
    let raw = json!({"nr5g_rsrp":-157,"lte_rsrp":"-90.5","lte_snr":-32,"lte_rsrq":1});
    let old = observer::Radio::read(&raw, T).unwrap();
    assert_eq!(
        (old.generation, old.dbm, old.sinr, old.rsrq),
        (4, -91, Some(-32.), None)
    );
    assert_eq!(Radio::read(&raw).generation, Some(5));
}

#[test]
fn observer_deltas_are_not_totals_or_guessed_power() {
    let mut sample = json!({
        "flow":{"cpu":0, "elapsed":4, "wan":{"down":33, "up":0}},
        "radio":{"generation":4, "dbm":-98, "sinr":-31,"rsrq":-11},
        "battery":{"capacity":70}, "credentials":"private-marker"
    });
    let snap = Snapshot::from_observer(&sample);
    assert_eq!(snap.traffic.rx_bytes_per_second, Some(8.25));
    assert_eq!(snap.traffic.tx_bytes_per_second, Some(0.));
    assert_eq!(snap.traffic.rx_bytes, None);
    assert_eq!(snap.radio.sinr_db, Some(-31.));
    assert_eq!(snap.device.cpu_percent, Some(0.));
    assert_eq!((snap.power, snap.battery_percent), (Power::Unknown, None));
    assert!(!json!(snap).to_string().contains("private-marker"));
    sample["flow"]["reset"] = json!(true);
    assert_eq!(Snapshot::from_observer(&sample).traffic, Traffic::default());
    assert_eq!(
        Snapshot::from_observer(&Value::Null).device.radio_state,
        RadioState::Unknown
    );
}

fn facts() -> Facts {
    Facts {
        version: VERSION,
        at: T,
        tick: U,
        core: Some(T),
        access: Some(T),
        routes: Some(T),
        wan: Mark::Ok,
        dns: Mark::Ok,
        link: Mark::Ok,
        protected: true,
        sites: [Site {
            path: Path::Wg,
            wg: Mark::Ok,
            ts: Mark::Ok,
            wg_at: Some(T),
            ts_at: Some(T),
        }; 3],
        ..Default::default()
    }
}

#[test]
fn m4_to_m5_requires_guard_and_verified_path() {
    let site = json!({"verified":"ok","path":"wg","wg":"ok","wg_s":1,"ts":"bad","ts_s":20});
    let mut m4 = json!({"schema":4,"sample":{"at":T,"tick":U,"core":{"guards":9,"layout":"ok","mesh_s":2,
        "sites":[site,site,site]}}});
    let view = |m: &Value| project(&Facts::from_observer(m, T, U), T, U, false).unwrap();
    assert_eq!(view(&m4)["sites"][0]["status"], "standby_failed");
    m4["sample"]["core"]["sites"][1]["verified"] = json!("bad");
    assert_eq!(view(&m4)["sites"][1]["status"], "unverified");
    m4["sample"]["core"]["guards"] = json!(8);
    assert_eq!(view(&m4)["sites"][2]["status"], "guard");
    m4["schema"] = json!(5);
    assert_eq!(view(&m4)["sites"][2]["status"], "stale");
}

#[test]
fn mesh_refresh_is_atomic_and_requires_independent_rules() {
    let mut f = facts();
    f.protected = false;
    let mesh = json!({"version":3,"sampled":T-1,"guards":9,"layout":false,"tick":U-1,
        "sites":[{"site":4,"path":"ts","ts":"up"},{"site":3,"path":"wg","wg":"down"},
        {"site":5,"path":"wg","wg":"up"}]});
    let original = json!(f);
    assert!(!apply_verified_mesh(&mut f, &mesh, false, T, U));
    for key in ["site", "tick", "sampled", "guards", "sites"] {
        let mut bad = mesh.clone();
        match key {
            "site" => bad["sites"][2]["site"] = json!(4),
            "tick" => bad["tick"] = json!(U + 1),
            "sampled" => bad["sampled"] = json!(T - 99),
            "guards" => bad["guards"] = json!(8),
            _ => bad["sites"]
                .as_array_mut()
                .unwrap()
                .pop()
                .map(|_| ())
                .unwrap(),
        }
        assert!(!apply_verified_mesh(&mut f, &bad, true, T, U));
        assert_eq!(json!(f), original);
    }
    assert!(apply_verified_mesh(&mut f, &mesh, true, T, U));
    assert_eq!(f.sites[1].path, Path::Ts);
    assert_eq!(f.sites[0].wg, Mark::Bad);
    assert!(!apply_verified_mesh(&mut f, &mesh, true, T, U));
}

#[test]
fn projection_rejects_invalid_frames_and_private_keys() {
    let mut f = facts();
    assert!(project(&f, T + 6, U + 6, false).is_some());
    for (at, tick) in [
        (T - 1, U),
        (T, U - 1),
        (T + 7, U + 7),
        (T + 5, U),
        (T, u64::MAX),
    ] {
        assert!(project(&f, at, tick, true).is_none());
    }
    f.version = 2;
    assert!(project(&f, T, U, false).is_none());
    let mut raw = json!(facts());
    raw["unpublished"] = json!("private-marker");
    assert!(serde_json::from_value::<Facts>(raw).is_err());
}

#[test]
fn path_expiry_and_service_visibility() {
    let mut f = facts();
    f.sites[0].wg_at = Some(T - 25);
    f.sites[0].ts_at = Some(T - 300);
    f.sites[1].path = Path::Ts;
    f.sites[1].ts_at = Some(T - 35);
    f.capture = "complete".into();
    f.proxy = Some(T - 95);
    f.heartbeat = Some(T - 18);
    f.services[0] = Service {
        flow: "new_rx".into(),
        target: "timeout".into(),
        at: Some(T - 10),
        progress_at: Some(T - 90),
    };
    f.services[1].target = "private-marker".into();
    let web = project(&f, T, U, true).unwrap();
    let screen = project(&f, T, U, false).unwrap();
    assert_eq!(screen["sites"], web["view"]["sites"]);
    assert_eq!(screen["sites"][0]["status"], "primary");
    assert_eq!(screen["sites"][1]["status"], "backup");
    assert_eq!(web["view"]["services"][0]["mixed"], true);
    assert!(!web.to_string().contains("private-marker"));
    assert!(screen.get("services").is_none() && screen.get("until").is_none());
    for key in [
        "changeRoute",
        "selectProxy",
        "changeKeepalive",
        "restart",
        "usage",
        "audit",
        "history",
        "local",
        "restrict",
    ] {
        assert_eq!(screen["permissions"][key], false);
        assert_eq!(web["view"]["permissions"][key], false);
    }
    assert_eq!(screen["permissions"]["probe"], "denied");
    let late = project(&f, T + 1, U + 1, false).unwrap();
    assert_eq!(late["sites"][0]["status"], "stale");
    assert_eq!(late["sites"][1]["status"], "stale");
    assert_eq!(late["capture"], "missing");
}

fn report() -> Report {
    Report {
        version: REVIEW_VERSION,
        at: T,
        tick: U,
        core: T,
        logged: T,
        peers: None,
        windows: HOURS.map(|hours| Window {
            hours,
            minutes: 1,
            first: T,
            last: T,
            rows: std::array::from_fn(|i| Row {
                site: 3 + i as u8,
                bins: "-".repeat(60),
                as_of: T,
                tail: 1,
                since: Some(T),
                ..Default::default()
            }),
            ..Default::default()
        }),
    }
}

#[test]
fn review_has_only_a_summary_on_screen() {
    let f = facts();
    let mut screen = project(&f, T, U, false).unwrap();
    let mut web = project(&f, T, U, true).unwrap();
    let r = report();
    assert!(r.current(T + 24, U + 24) && !r.current(T + 25, U + 25));
    review::attach(&mut screen, &r);
    review::attach(&mut web, &r);
    assert_eq!(
        screen["review"],
        json!({"as_of":T,"last":null,"site":0,"to":0,"since":T})
    );
    assert_eq!(web["review"]["windows"].as_array().unwrap().len(), 4);
    let mut different = web.clone();
    different["view"]["sampled"]["core"] = json!(T - 1);
    different.as_object_mut().unwrap().remove("review");
    review::attach(&mut different, &r);
    assert!(different.get("review").is_none());
}

#[test]
fn invalid_history_and_overflows_are_rejected() {
    let mut r = report();
    r.windows[0].drops.shared_tx = u64::MAX;
    r.windows[0].drops.e5 = u64::MAX;
    r.windows[0].drops.f50 = 1;
    assert!(!r.valid());
    r = report();
    r.windows[3].rows[2].site = 4;
    assert!(!r.valid());
    r = report();
    r.at = u64::MAX;
    assert!(!r.current(u64::MAX, U));
}
