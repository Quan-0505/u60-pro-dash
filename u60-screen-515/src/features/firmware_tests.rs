use super::*;
use crate::agent::CAPABILITIES;
use adapter_firmware::{Access, Capability, PAGES};
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn capability_ids_match_every_catalog_entry() {
    let catalog = crate::app::Catalog::load().unwrap();
    let actual: BTreeSet<_> = catalog.features.iter().map(|f| f.id.as_str()).collect();
    let listed: Vec<_> = PAGES
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert_eq!(listed.len(), actual.len());
    assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), actual);
    for id in actual {
        let capability = Capability::for_page(id).unwrap();
        assert!(!matches!(
            CAPABILITIES.access(capability),
            Access::Unavailable | Access::Simulated
        ));
    }
}

#[test]
fn unavailable_features_cannot_be_written_from_stale_or_nested_forms() {
    for id in ["stc", "domain", "upnp", "qos", "vpn"] {
        let mut readings = Data::new();
        for read in reads(id).unwrap() {
            readings.insert(read.key, Err(Error::Unsupported));
        }
        readings.insert("__selection".into(), Ok(json!("new")));
        let p = page(id, &readings);
        assert!(
            p.actions.is_empty() && p.fields.is_empty() && p.items.is_empty(),
            "{id}"
        );
        assert!(!p.content.is_empty() || !p.note.is_empty(), "{id}");
        for action in ["enable", "reset", "save", "switch", "add"] {
            assert!(plan(id, action, &p, &readings).is_err(), "{id}/{action}");
        }
    }
    let empty = Data::from([
        ("rules".into(), Ok(json!({}))),
        ("__selection".into(), Ok(json!("new"))),
    ]);
    let p = page("domain", &empty);
    assert!(p.actions.is_empty() && p.fields.is_empty() && !p.content.is_empty());
    let list = Data::from([("rules".into(), Ok(json!({"enable":"1","rule_list":[]})))]);
    let enabled = page("domain", &list);
    assert!(enabled.field("enabled").unwrap().available);
    assert!(plan("domain", "switch", &enabled, &empty).is_err());
}

#[test]
fn supported_switches_keep_payloads_and_recheck_before_commit() {
    for (id, data, expected) in [
        ("qos", json!({"qos_switch":"0"}), json!({"qos_switch":"1"})),
        (
            "upnp",
            json!({"enable_upnp":0}),
            json!({"upnp_switch":"1","enable_upnp":1}),
        ),
        (
            "vpn",
            json!({"alg_sip_enable":"0"}),
            json!({"alg_sip_enable":"1"}),
        ),
    ] {
        let readings = Data::from([("settings".into(), Ok(data.clone()))]);
        let mut form = page(id, &readings);
        assert_eq!(form.fields.len(), 1);
        form.fields[0].value = "1".into();
        let approved = plan(id, "save", &form, &readings).unwrap();
        assert_eq!(approved.requests.len(), 1);
        assert_eq!(approved.requests[0].body.as_ref(), Some(&expected));
        assert!(
            approved
                .guards
                .iter()
                .any(|guard| guard.matches(&data) && !guard.matches(&json!({"supported":false})))
        );
        let lost = Data::from([("settings".into(), Ok(json!({"supported":false})))]);
        assert!(plan(id, "save", &form, &lost).is_err());
    }
}

#[test]
fn partial_vpn_and_dual_stc_endpoint_transitions() {
    let full = Data::from([(
        "settings".into(),
        Ok(json!({"alg_sip_enable":"1","pptp_passthrough":"0"})),
    )]);
    let only_sip = Data::from([("settings".into(), Ok(json!({"alg_sip_enable":true})))]);
    let mut stale = page("vpn", &full);
    assert_eq!(stale.fields.len(), 2);
    assert!(stale.note.is_empty());
    stale.fields[0].value = "1".into();
    assert!(plan("vpn", "save", &stale, &only_sip).is_err());
    assert!(!page("vpn", &only_sip).note.is_empty());

    let mut stc = Data::from([
        (
            "params".into(),
            Ok(json!({"lte_collect_timer":30,"nrsa_collect_timer":"30",
                                  "lte_whitelist_max":5,"nrsa_whitelist_max":5})),
        ),
        ("status".into(), Ok(json!({"stc_enable":"0"}))),
    ]);
    let form = page("stc", &stc);
    assert_eq!(form.fields.len(), 4);
    let change = plan("stc", "save", &form, &stc).unwrap();
    assert_eq!(change.guards.len(), 2);
    assert_eq!(
        change.requests[0].body.as_ref().unwrap()["stc_lte_collect_timer"],
        "30"
    );
    stc.insert("status".into(), Err(Error::Unavailable));
    assert!(plan("stc", "enable", &form, &stc).is_err());
    assert!(!page("stc", &stc).content.contains("5.15"));
    stc.insert("status".into(), Err(Error::Unsupported));
    assert_eq!(
        page("stc", &stc).content,
        "当前 5.15 固件未开放 STC 智能选网，\n该功能仅支持 7.3.9 固件。"
    );
    let domain_unsupported = Data::from([("rules".into(), Err(Error::Unsupported))]);
    assert_eq!(
        page("domain", &domain_unsupported).content,
        "当前 5.15 固件未开放域名过滤。"
    );
}

#[test]
fn extension_and_legacy_forms_cannot_write_each_others_payloads() {
    let legacy = Data::from([(
        "settings".into(),
        Ok(json!({
            "charge_limit_enabled":true, "charge_limit":85, "hysteresis":5
        })),
    )]);
    let ext = json!({"charge_limit":true, "charge_val":85, "charge_recover":5, "auto_bypass":true});
    let mut extended = legacy.clone();
    extended.insert("ext_battery".into(), Ok(ext.clone()));
    let mut form = page("charge", &extended);
    form.fields
        .iter_mut()
        .find(|f| f.key == "charge_val")
        .unwrap()
        .value = "80".into();
    assert!(plan("charge", "save", &form, &legacy).is_err());
    assert!(plan("charge", "save", &page("charge", &legacy), &extended).is_err());
    let approved = plan("charge", "save", &form, &extended).unwrap();
    assert_eq!(approved.requests[0].path, crate::power_ext::EXT_PATH);
    let mut lost = ext;
    lost["supported"] = json!(false);
    assert!(!approved.guards[0].matches(&lost));
    let modes = json!({"performance":{"available":["balanced","saving"],"effective":"balanced","supported":true}});
    let operating = Data::from([("operating".into(), Ok(modes.clone()))]);
    let mut form = page("power-save", &operating);
    form.fields[0].value = "saving".into();
    let plan = plan("power-save", "save", &form, &operating).unwrap();
    let mut lost = modes;
    lost["performance"]["supported"] = json!(false);
    assert!(!plan.guards[0].matches(&lost));
}

#[test]
fn domain_delete_rechecks_the_reviewed_rules_and_switch_in_one_request() {
    let rules = json!({"enable":1,"rule_list":[{"id":"1","domain":"example.invalid"}]});
    let mut readings = Data::from([("rules".into(), Ok(rules.clone()))]);
    let index = page("domain", &readings);
    readings.insert(
        "__selection".into(),
        Ok(json!(
            index.items.iter().find(|e| e.id != "new").unwrap().id
        )),
    );
    let form = page("domain", &readings);
    let change = plan("domain", "delete", &form, &readings).unwrap();
    assert_eq!(change.guards.len(), 1);
    assert!(change.guards[0].matches(&rules));
    let mut stale = rules.clone();
    stale["enable"] = json!(0);
    assert!(!change.guards[0].matches(&stale));
    assert!(!change.guards[0].matches(&json!({"enable":1,"rule_list":[]})));
}
