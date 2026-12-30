use super::*;
use core_protocol::telemetry::{Power, RadioState};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const STOCK: CapabilitySet = Stock515::CAPABILITIES;

fn sample() -> Value {
    json!({
        "ok":true, "ts":100, "modem":{"registered":true}, "airplane_mode":false,
        "rat":"5G NSA", "rsrp":-87, "rsrq":-5, "sinr":21, "bandwidth_mhz":100,
        "rx_bps":8_000_000, "tx_bps":800_004, "rx_bytes":128, "tx_bytes":32,
        "battery_pct":80,"power_mode":"direct","temp_bat_c":37,"cpu_pct":27
    })
}

#[test]
fn manifest_covers_distinct_ids_and_unknowns_fail_closed() {
    let mut ids = BTreeSet::new();
    for &(cap, pages) in PAGES {
        for &id in pages {
            assert!(ids.insert(id), "{id}");
            assert_eq!(Capability::for_page(id), Some(cap));
        }
    }
    assert_eq!(ids.len(), 85);
    for set in [STOCK, Mwrt739::CAPABILITIES, Mock::CAPABILITIES] {
        assert_eq!(
            set.resolve("future-page", |_| unreachable!()).access,
            Access::Unavailable
        );
    }
}

#[test]
fn non_agent_profiles_cannot_probe_or_dispatch_stock_controls() {
    for &(_, pages) in PAGES {
        for &id in pages {
            for set in [Mwrt739::CAPABILITIES, Mock::CAPABILITIES] {
                let choice = set.resolve(id, |_| panic!("unexpected 6060 request"));
                assert!(!choice.allows_agent());
                assert_ne!(choice.access, Access::Probe);
            }
        }
    }
    assert_eq!(
        Mwrt739::CAPABILITIES.access(Capability::Radio),
        Access::ReadOnly
    );
    assert_eq!(
        Mwrt739::CAPABILITIES.access(Capability::Qos),
        Access::Unavailable
    );
    assert_eq!(Mock::CAPABILITIES.access(Capability::Qos), Access::Catalog);
}

#[test]
fn stock_borrows_already_checked_topics_without_changing_units() {
    let traffic = json!({"real_rx_speed":1_000_000,"real_tx_speed":100_000.5,"real_rx_bytes":128,"real_tx_bytes":32});
    let signal = json!({"nr5g_rsrp":-87,"nr5g_rsrq":-5,"nr5g_snr":21,"nr5g_bandwidth":100});
    let health = json!({"cpu":{"overall":27}});
    let battery = json!({"capacity":80,"temperature_c":37});
    let charger = json!({"charger_connect":true,"direct_power_supply_mode":true});
    let stock = Stock515 {
        operating: None,
        traffic: &traffic,
        signal: &signal,
        health: &health,
        battery: &battery,
        charger: &charger,
    };
    let expected = stock.snapshot();
    assert_eq!(expected.traffic, Stock515::traffic(None, &traffic));
    assert_eq!(expected, Mwrt739::read(&sample(), 100).unwrap().snapshot());
    assert_eq!(
        Stock515 {
            operating: Some(&Value::Null),
            ..stock
        }
        .snapshot()
        .device
        .radio_state,
        RadioState::Unknown
    );
}

#[test]
fn mwrt_units_and_input_allowlist() {
    let mut raw = sample();
    for key in [
        "imei",
        "sms",
        "wifi_key",
        "token",
        "operator_short",
        "location",
    ] {
        raw[key] = json!("NOT_EXPORTED");
    }
    let state = Mwrt739::read(&raw, 102).unwrap().snapshot();
    assert_eq!(state.traffic.rx_bytes_per_second, Some(1_000_000.));
    assert_eq!(state.traffic.tx_bytes_per_second, Some(100_000.5));
    assert_eq!(state.traffic.rx_bytes, Some(128.));
    assert_eq!(state.radio.generation, Some(5));
    assert_eq!(state.power, Power::Bypass);
    assert!(
        !serde_json::to_string(&state)
            .unwrap()
            .contains("NOT_EXPORTED")
    );
}

#[test]
fn mwrt_uses_shared_age_limits_and_rejects_invalid_clocks() {
    let mut raw = sample();
    assert!(matches!(
        Mwrt739::read(&raw, 99),
        Err(SampleError::Timestamp)
    ));
    let state = Mwrt739::read(&raw, 103).unwrap().snapshot();
    assert_eq!(state.traffic.rx_bytes_per_second, None);
    assert_eq!(state.traffic.rx_bytes, None);
    assert_eq!(state.traffic.tx_bytes, None);
    assert_eq!(state.radio.rsrp_dbm, Some(-87.));
    let state = Mwrt739::read(&raw, 105).unwrap().snapshot();
    assert_eq!(state.radio.rsrp_dbm, None);
    assert_eq!(state.battery_percent, Some(80.));
    assert!(matches!(
        Mwrt739::read(&raw, 111),
        Err(SampleError::Expired)
    ));
    raw["ts"] = json!(0);
    assert!(matches!(
        Mwrt739::read(&raw, 100),
        Err(SampleError::Timestamp)
    ));
    raw["ok"] = json!(false);
    assert!(matches!(Mwrt739::read(&raw, 100), Err(SampleError::Failed)));
}

#[test]
fn mwrt_airplane_or_missing_registration_never_reports_cached_radio() {
    let mut raw = sample();
    for value in [Value::Null, json!(false)] {
        raw["modem"]["registered"] = value;
        let state = Mwrt739::read(&raw, 100).unwrap().snapshot();
        assert_eq!(state.radio.generation, None);
        assert_eq!(state.traffic.rx_bytes_per_second, None);
        assert_eq!(state.traffic.rx_bytes, Some(128.));
    }
    raw["modem"]["registered"] = json!(true);
    raw["airplane_mode"] = json!(true);
    let state = Mwrt739::read(&raw, 100).unwrap().snapshot();
    assert_eq!(state.device.radio_state, RadioState::Airplane);
    assert_eq!(state.radio.rsrp_dbm, None);
    assert_eq!(state.traffic.rx_bytes_per_second, None);
    raw["airplane_mode"] = Value::Null;
    assert_eq!(
        Mwrt739::read(&raw, 100)
            .unwrap()
            .snapshot()
            .device
            .radio_state,
        RadioState::Unknown
    );
}

#[test]
fn mwrt_lte_and_power_modes_never_infer_bypass_from_policy() {
    let mut raw = sample();
    raw["rat"] = json!("4G+");
    raw["chg_policy"] = json!(2);
    for (mode, power) in [
        ("direct", Power::Bypass),
        ("charging", Power::Charging),
        ("battery", Power::Battery),
        ("otg", Power::Battery),
        ("unrecognized", Power::Unknown),
    ] {
        raw["power_mode"] = json!(mode);
        let state = Mwrt739::read(&raw, 100).unwrap().snapshot();
        assert_eq!(state.radio.generation, Some(4));
        assert_eq!(state.power, power);
    }
    raw["power_mode"] = json!("direct");
    raw["otg_out"] = json!(true);
    raw["rx_bps"] = json!(-1);
    raw["tx_bytes"] = json!(9_007_199_254_740_992u64);
    let state = Mwrt739::read(&raw, 100).unwrap().snapshot();
    assert_eq!(state.power, Power::Battery);
    assert_eq!(state.traffic.rx_bytes_per_second, None);
    assert_eq!(state.traffic.tx_bytes, None);
}

#[test]
fn failed_missing_and_unsupported_are_distinct() {
    for id in ["stc", "upnp", "qos", "domain", "vpn"] {
        assert_eq!(
            STOCK.resolve(id, |_| Reading::Missing).reason,
            Some(Reason::Missing)
        );
        assert_eq!(
            STOCK.resolve(id, |_| Reading::Unsupported).reason,
            Some(Reason::Unsupported)
        );
        let reply = json!({"supported":false,"enable":"1","qos_switch":1,"alg_sip_enable":true});
        assert_eq!(
            STOCK.resolve(id, |_| Reading::Value(&reply)).reason,
            Some(Reason::Unsupported)
        );
        assert_eq!(
            STOCK.resolve(id, |_| Reading::Value(&Value::Null)).reason,
            Some(Reason::Invalid)
        );
    }
}

#[test]
fn stock_stc_requires_both_endpoints_and_accepts_legacy_keys() {
    let params = json!({"stc_lte_collect_timer":"30","nrsa_collect_timer":40,
                      "lte_whitelist_max":5,"stc_nrsa_white_list_num_max":"6"});
    let status = json!({"stc_enable":"1"});
    let decide = |status| {
        STOCK.resolve("stc", |key| {
            if key == "params" {
                Reading::Value(&params)
            } else {
                status
            }
        })
    };
    assert!(decide(Reading::Value(&status)).allows_agent());
    assert_eq!(
        decide(Reading::Unsupported).reason,
        Some(Reason::Unsupported)
    );
    assert!(!decide(Reading::Missing).allows_agent());
    assert_eq!(
        STOCK
            .resolve("stc", |k| if k == "params" {
                Reading::Missing
            } else {
                Reading::Unsupported
            })
            .reason,
        Some(Reason::Unsupported)
    );
}

#[test]
fn optional_switches_require_recognized_fields() {
    for key in ["upnp_switch", "enable_upnp", "enable"] {
        let d = json!({key:"0"});
        assert!(STOCK.resolve("upnp", |_| Reading::Value(&d)).allows_agent());
    }
    let qos = json!({"qos_switch":true});
    assert!(
        STOCK
            .resolve("qos", |_| Reading::Value(&qos))
            .allows_agent()
    );
    let unrelated = json!({"supported":true,"other":1});
    for id in ["upnp", "qos", "domain", "vpn"] {
        assert!(
            !STOCK
                .resolve(id, |_| Reading::Value(&unrelated))
                .allows_agent()
        );
    }
}

#[test]
fn vpn_never_invents_missing_tunnel_switches() {
    let sip = json!({"alg_sip_enable":"1"});
    let decision = STOCK.resolve("vpn", |_| Reading::Value(&sip));
    assert!(decision.sip_only());
    assert!(!decision.vpn_field("l2tp_passthrough"));
    let partial = json!({"alg_sip_enable":1,"pptp_passthrough":"0","l2tp_passthrough":"invalid"});
    let decision = STOCK.resolve("vpn", |_| Reading::Value(&partial));
    assert!(!decision.sip_only());
    assert!(decision.vpn_field("pptp_passthrough"));
    assert!(!decision.vpn_field("l2tp_passthrough"));
    assert!(!decision.vpn_field("extra"));
}

#[test]
fn empty_domain_object_is_not_an_empty_rule_list() {
    let unsupported = json!({});
    let supported = json!({"enable":0,"rule_list":[]});
    assert_eq!(
        STOCK
            .resolve("domain", |_| Reading::Value(&unsupported))
            .reason,
        Some(Reason::Unsupported)
    );
    assert!(
        STOCK
            .resolve("domain", |_| Reading::Value(&supported))
            .allows_agent()
    );
}

#[test]
fn conditional_battery_and_operating_extensions_do_not_cross_profiles() {
    let ext = json!({"charge_limit":true,"charge_val":80});
    assert_eq!(charge_mode(&ext), "limit");
    assert_eq!(
        charge_mode(&json!({"charge_limit":true,"bypass_power":true})),
        "bypass"
    );
    assert!(STOCK.charge_extension(&ext));
    assert!(!STOCK.charge_extension(&json!({"charge_limit":true})));
    let modes = json!({"performance":{"supported":true},"bandwidth":{"supported":false}});
    assert!(STOCK.operating_field(&modes, "profile"));
    assert!(!STOCK.operating_field(&modes, "bandwidth"));
    for set in [Mwrt739::CAPABILITIES, Mock::CAPABILITIES] {
        assert!(!set.charge_extension(&ext));
        assert!(!set.operating_field(&modes, "profile"));
    }
}

#[test]
fn deterministic_preview_and_projection_use_the_same_inputs() {
    for i in 0..Mock::frame_count("traffic").unwrap() {
        let mock = Mock::at(i);
        let state = mock.snapshot();
        let readings = mock.readings("traffic");
        assert_eq!(
            state.traffic.rx_bytes_per_second,
            readings[0].1["real_rx_speed"].as_f64()
        );
        assert_eq!(
            state.radio.rsrp_dbm,
            mock.readings("signal-live")[0].1["nr5g_rsrp"].as_f64()
        );
        assert_eq!(state.power, Power::Charging);
        assert_eq!(state, Mock::at(i).snapshot());
    }
    assert_ne!(Mock::at(0).snapshot(), Mock::at(60).snapshot());
    assert!(Mock::frame_count("unsupported").is_none());
    assert!(Mock::at(0).readings("unsupported").is_empty());
}

#[test]
fn mock_and_read_only_claim_only_available_samples() {
    let mut simulated = BTreeSet::new();
    let mut projected = BTreeSet::new();
    for &(cap, pages) in PAGES {
        for &id in pages {
            let ready = Mock::CAPABILITIES.access(cap) == Access::Simulated;
            assert_eq!(Mock::frame_count(id).is_some(), ready, "{id}");
            assert_eq!(!Mock::at(0).readings(id).is_empty(), ready, "{id}");
            if ready {
                simulated.insert(id);
            }
            if Mwrt739::CAPABILITIES.access(cap) == Access::ReadOnly {
                projected.insert(id);
            }
        }
    }
    assert_eq!(
        projected,
        BTreeSet::from(["signal-live", "traffic", "resources", "battery-details"])
    );
    projected.extend(["quick-controls", "power-save", "mobile-modes"]);
    assert_eq!(simulated, projected);
}

#[test]
fn declared_disabled_and_malformed_responses_do_not_enable_controls() {
    for flag in [json!(false), json!(0), json!("off"), Value::Null, json!({})] {
        let raw = json!({"supported": flag, "charge_limit":true, "charge_val":80,
                         "qos_switch":"1","enable_upnp":1,"alg_sip_enable":1,"rule_list":[]});
        for id in ["qos", "upnp", "vpn", "domain"] {
            assert!(
                !STOCK.resolve(id, |_| Reading::Value(&raw)).allows_agent(),
                "{id}"
            );
        }
        assert!(!STOCK.charge_extension(&raw));
    }
    for n in [json!(false), json!(101), json!(-1), json!({}), json!(25.5)] {
        assert!(!STOCK.charge_extension(&json!({"charge_limit":true,"charge_val":n})));
    }
}
