//! 7.3.9 power & custom charge-limit policy adapter for `/api/u60/extensions/battery`.
use crate::{
    agent::model::number,
    features::{Action, Data, Field, Guard, Page, Plan, Read, data, flag, shown, text},
};
use anyhow::{Result, ensure};
use reqwest::Method;
use serde_json::{Value, json};

pub const EXT_PATH: &str = "/api/u60/extensions/battery";

fn quantity(value: &Value, divisor: f64, unit: &str) -> String {
    number(value)
        .map(|n| format!("{:.1} {unit}", n / divisor))
        .unwrap_or_else(|| crate::i18n::tr("未提供").into())
}

pub fn has_ext(readings: &Data) -> bool {
    let ext = data(readings, "ext_battery");
    ext["charge_limit"].is_boolean() && !ext["charge_val"].is_null()
}

fn charger_label(raw: &Value) -> String {
    match raw.as_str() {
        Some("Unknown" | "NONE" | "N/A" | "none" | "") => crate::i18n::tr("未接入").into(),
        Some("USB" | "USB_SDP") => "USB 标准口".into(),
        Some("USB_CDP") => "USB 充电口".into(),
        Some("USB_DCP" | "Mains" | "ACA") => crate::i18n::tr("电源适配器").into(),
        Some("USB_PD" | "PD" | "USB_HVDCP" | "USB_HVDCP_3") => "USB-C 快充".into(),
        _ => shown(raw),
    }
}

fn battery_state_label(raw: &Value) -> String {
    match text(raw).as_str() {
        "Charging" => crate::i18n::tr("充电中").into(),
        "Discharging" => crate::i18n::tr("放电中").into(),
        "Full" => crate::i18n::tr("已充满").into(),
        "Not charging" => crate::i18n::tr("未充电").into(),
        _ => shown(raw),
    }
}

pub fn mode_from_ext(ext: &Value) -> &'static str {
    if ext["bypass_power"] == true {
        "bypass"
    } else if ext["charge_limit"] == true {
        "limit"
    } else if ext["auto_bypass"] == true {
        "full"
    } else {
        "normal"
    }
}

pub fn populate_page(p: &mut Page, readings: &Data, full_hardware: bool) {
    let ext = data(readings, "ext_battery");
    let bat = data(readings, "battery");
    let charger = data(readings, "charger");
    let settings = data(readings, "settings");

    let cap_val = if !bat["capacity"].is_null() {
        &bat["capacity"]
    } else if !settings["capacity"].is_null() {
        &settings["capacity"]
    } else {
        &ext["capacity"]
    };
    if let Some(c) = number(cap_val) {
        p.rows
            .push((crate::i18n::tr("当前电量").into(), format!("{:.0}%", c)));
    }

    let mode = mode_from_ext(ext);
    let limit_pct = ext["charge_val"].as_i64().unwrap_or(80).clamp(10, 100);
    let input_online = ext["input_online"]
        .as_bool()
        .or_else(|| flag(&charger["charger_connect"]))
        .unwrap_or(false);
    let bypass_active = flag(&charger["direct_power_supply_mode"]).unwrap_or(false)
        || ext["bypass_power"] == true
        || (input_online
            && ext["charge_limit"] == true
            && number(cap_val).is_some_and(|c| c.round() as i64 >= limit_pct));

    let supply_summary = if !input_online && (!bat.is_null() || !ext["input_online"].is_null()) {
        "电池独立供电".to_string()
    } else if mode == "bypass" {
        "强制旁路直供（停止电池充电）".to_string()
    } else if bypass_active && mode == "limit" {
        format!("旁路直供 · {limit_pct}% 上限保护中")
    } else if bypass_active {
        "旁路直供".to_string()
    } else if mode == "limit" {
        format!("智能限充 · 充至 {limit_pct}% 转直供")
    } else if mode == "full" {
        "满电直供 · 充至 100% 转直供".to_string()
    } else {
        "常规充电".to_string()
    };
    p.rows.push((crate::i18n::tr("供电状态").into(), supply_summary));

    if full_hardware {
        if !bat["status"].is_null() {
            p.rows.push((
                crate::i18n::tr("电芯状态").into(),
                battery_state_label(&bat["status"]),
            ));
        }
        if !bat["voltage_uv"].is_null() {
            p.rows.push((
                crate::i18n::tr("电池电压").into(),
                quantity(&bat["voltage_uv"], 1_000_000., "V"),
            ));
        }
        if let Some(ua) = number(&ext["battery_current_ua"]).or_else(|| number(&bat["current_ua"])) {
            p.rows.push((
                crate::i18n::tr("电池电流").into(),
                format!("{:.0} mA", ua / 1000.0),
            ));
        }
        if let Some(tc) = number(&bat["temperature_c"]).or_else(|| {
            number(&ext["battery_temp"]).map(|t| if t.abs() > 120.0 { t / 10.0 } else { t })
        }) {
            p.rows.push((
                crate::i18n::tr("电池温度").into(),
                format!("{:.1} °C", tc),
            ));
        }
        if !charger["charger_type"].is_null() {
            p.rows.push((
                crate::i18n::tr("充电器类型").into(),
                charger_label(&charger["charger_type"]),
            ));
        }
    } else if !settings["battery_status"].is_null() {
        p.rows.push((
            crate::i18n::tr("电芯状态").into(),
            battery_state_label(&settings["battery_status"]),
        ));
    }

    let cur_str = ext["charge_cur"]
        .as_i64()
        .filter(|&v| v >= 500)
        .map(|v| v.to_string())
        .unwrap_or_else(|| "0".into());

    let charge_val = json!(limit_pct.clamp(20, 100));
    let recover_val = json!(ext["charge_recover"].as_i64().unwrap_or(5).clamp(1, 20));

    p.fields = vec![
        Field::choice(
            "power_mode",
            "供电保护策略",
            &json!(mode),
            &[
                ("limit", "上限直供"),
                ("full", "满电直供"),
                ("bypass", "强制直供"),
                ("normal", "常规充电"),
            ],
        ),
        Field::number("charge_val", "停止充电电量", &charge_val, 20, 100),
        Field::number("charge_recover", "恢复充电回差", &recover_val, 1, 20),
        Field::choice(
            "charge_cur",
            "充电电流上限",
            &json!(cur_str),
            &[
                ("0", "不限"),
                ("1000", "1A"),
                ("2000", "2A"),
                ("3000", "3A"),
            ],
        ),
    ];

    let mut save = Action::new(
        "save",
        "保存供电策略",
        "应用后由常驻电池守护即时接管充电上限与旁路直供电切换。",
    );
    save.enabled = true;
    p.actions.push(save);
    p.note = "上限直供：充至设定电量（如 80%）自动停充并转外部直供电，电量回落回差后再补电；强制直供：插电期间全程停止电池充电。".into();
}

pub fn visibility(page: &mut Page) {
    let Some(mode) = page
        .fields
        .iter()
        .find(|f| f.key == "power_mode")
        .map(|f| f.value.clone())
    else {
        return;
    };
    let show_limit = mode == "limit";
    for f in &mut page.fields {
        if matches!(f.key.as_str(), "charge_val" | "charge_recover") {
            f.visible = show_limit;
        }
    }
}

pub fn plan(action: &str, page: &Page, readings: &Data) -> Result<Plan> {
    ensure!(action == "save", "{}", crate::i18n::tr("未知操作。"));
    let ext = data(readings, "ext_battery");
    ensure!(
        has_ext(readings),
        "{}",
        crate::i18n::tr("请先读取设备设置。")
    );
    ensure!(
        page.dirty(),
        "{}",
        crate::i18n::tr("没有需要保存的更改。")
    );
    let mode = page.field("power_mode")?.value.as_str();
    let (charge_limit, auto_bypass, bypass_power) = match mode {
        "limit" => (true, true, false),
        "full" => (false, true, false),
        "bypass" => (false, false, true),
        "normal" => (false, false, false),
        _ => anyhow::bail!("无效的供电保护策略。"),
    };
    let charge_val = page
        .value("charge_val")?
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("停止充电电量必须为整数。"))?;
    let charge_recover = page
        .value("charge_recover")?
        .as_i64()
        .ok_or_else(|| anyhow::anyhow!("恢复充电回差必须为整数。"))?;
    let cur_raw = page.field("charge_cur")?.value.trim();
    let charge_cur = if cur_raw.is_empty() || cur_raw == "0" {
        Value::Null
    } else {
        let ma = cur_raw
            .parse::<i64>()
            .map_err(|_| anyhow::anyhow!("充电电流必须为整数。"))?;
        ensure!((500..=5000).contains(&ma), "充电电流需在 500–5000 mA 之间。");
        json!(ma)
    };
    let body = json!({
        "charge_limit": charge_limit,
        "charge_val": charge_val,
        "charge_recover": charge_recover,
        "bypass_power": bypass_power,
        "auto_bypass": auto_bypass,
        "charge_cur": charge_cur,
    });
    let mut plan = Plan::one(Method::PUT, EXT_PATH, body);
    plan.guards.push(Guard::new(
        Read::get("ext_battery", EXT_PATH),
        ext,
        &[
            "/charge_limit",
            "/charge_val",
            "/charge_recover",
            "/bypass_power",
            "/auto_bypass",
            "/charge_cur",
        ],
    ));
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ext() -> Data {
        Data::from([
            (
                "ext_battery".into(),
                Ok(json!({
                    "charge_limit": true,
                    "charge_val": 95,
                    "charge_recover": 2,
                    "bypass_power": false,
                    "auto_bypass": true,
                    "charge_cur": 2000,
                    "input_online": true,
                    "battery_current_ua": 0,
                    "monitor_running": true
                })),
            ),
            (
                "battery".into(),
                Ok(json!({"capacity": 82, "status": "Not charging", "voltage_uv": 4120000, "temperature_c": 34.5})),
            ),
            (
                "charger".into(),
                Ok(json!({"charger_connect": 1, "charger_type": "USB_PD", "direct_power_supply_mode": "enable"})),
            ),
        ])
    }

    #[test]
    fn custom_80_percent_limit_to_bypass_roundtrips_cleanly() {
        let readings = sample_ext();
        assert!(has_ext(&readings));
        let mut p = crate::features::page("battery-details", &readings);
        assert_eq!(p.field("power_mode").unwrap().value, "limit");
        assert_eq!(p.field("charge_val").unwrap().value, "95");
        assert!(p.field("charge_val").unwrap().visible);

        // Set stop-charge threshold to 80% -> auto bypass
        p.fields
            .iter_mut()
            .find(|f| f.key == "charge_val")
            .unwrap()
            .value = "80".into();
        let built = crate::features::plan("battery-details", "save", &p, &readings).unwrap();
        let req = &built.requests[0];
        assert_eq!(req.path, EXT_PATH);
        let body = req.body.as_ref().unwrap();
        assert_eq!(body["charge_limit"], json!(true));
        assert_eq!(body["charge_val"], json!(80));
        assert_eq!(body["auto_bypass"], json!(true));
        assert_eq!(body["bypass_power"], json!(false));
        assert_eq!(body["charge_cur"], json!(2000));

        // Switching to forced bypass never sets bypass_power && auto_bypass both true
        p.fields
            .iter_mut()
            .find(|f| f.key == "power_mode")
            .unwrap()
            .value = "bypass".into();
        crate::features::visibility("battery-details", &mut p);
        assert!(!p.field("charge_val").unwrap().visible);
        let built2 = crate::features::plan("battery-details", "save", &p, &readings).unwrap();
        let body2 = built2.requests[0].body.as_ref().unwrap();
        assert_eq!(body2["bypass_power"], json!(true));
        assert_eq!(body2["auto_bypass"], json!(false));
    }

    #[test]
    fn xr_mesh_guard_verifies_nine_guards_and_rejects_missing_rules() {
        use crate::view::{
            Facts, Mark, Path, apply_verified_mesh, check_policy_rules, parse_netlink_rules, project,
        };
        // Verify zero-fork binary Netlink RTM_NEWRULE parser
        let make_rule_msg = |prio: u32, dst: [u8; 4], dst_len: u8, action: u8, table: u8| -> Vec<u8> {
            let mut m = Vec::new();
            let total_len = 16u32 + 12 + 8 + 8 + 8; // nlmsghdr + fib_rule_hdr + FRA_DST + FRA_PRIORITY + FRA_TABLE
            m.extend_from_slice(&total_len.to_ne_bytes());
            m.extend_from_slice(&32u16.to_ne_bytes()); // RTM_NEWRULE
            m.extend_from_slice(&2u16.to_ne_bytes()); // NLM_F_MULTI
            m.extend_from_slice(&1u32.to_ne_bytes());
            m.extend_from_slice(&0u32.to_ne_bytes());
            // fib_rule_hdr
            m.extend_from_slice(&[2u8, dst_len, 0, 0, table, 0, 0, action]);
            m.extend_from_slice(&0u32.to_ne_bytes());
            // FRA_DST (1)
            m.extend_from_slice(&8u16.to_ne_bytes());
            m.extend_from_slice(&1u16.to_ne_bytes());
            m.extend_from_slice(&dst);
            // FRA_PRIORITY (6)
            m.extend_from_slice(&8u16.to_ne_bytes());
            m.extend_from_slice(&6u16.to_ne_bytes());
            m.extend_from_slice(&prio.to_ne_bytes());
            // FRA_TABLE (15)
            m.extend_from_slice(&8u16.to_ne_bytes());
            m.extend_from_slice(&15u16.to_ne_bytes());
            m.extend_from_slice(&(table as u32).to_ne_bytes());
            m
        };
        let mut stream = Vec::new();
        for (prio, sub, dlen, act, tbl) in [
            (5103, [192, 168, 3, 0], 24, 1, 254),
            (5104, [192, 168, 4, 0], 24, 1, 254),
            (5105, [192, 168, 5, 0], 24, 1, 254),
            (5113, [192, 168, 3, 0], 24, 7, 0),
            (5114, [192, 168, 4, 0], 24, 7, 0),
            (5115, [192, 168, 5, 0], 24, 7, 0),
            (5120, [192, 168, 0, 0], 16, 1, 254),
        ] {
            stream.extend_from_slice(&make_rule_msg(prio, sub, dlen, act, tbl));
        }
        // Append NLMSG_DONE (3)
        stream.extend_from_slice(&20u32.to_ne_bytes());
        stream.extend_from_slice(&3u16.to_ne_bytes());
        stream.extend_from_slice(&2u16.to_ne_bytes());
        stream.extend_from_slice(&1u32.to_ne_bytes());
        stream.extend_from_slice(&0u32.to_ne_bytes());
        stream.extend_from_slice(&0i32.to_ne_bytes());

        let mut nl_mask = 0u8;
        assert!(parse_netlink_rules(&stream, &mut nl_mask));
        assert_eq!(nl_mask, 0x7f);

        let rules = "\
0:\tfrom all lookup local
5103:\tfrom all to 192.168.3.0/24 lookup main suppress_prefixlength 0
5104:\tfrom all to 192.168.4.0/24 lookup main suppress_prefixlength 0
5105:\tfrom all to 192.168.5.0/24 lookup main suppress_prefixlength 0
5113:\tfrom all to 192.168.3.0/24 unreachable
5114:\tfrom all to 192.168.4.0/24 unreachable
5115:\tfrom all to 192.168.5.0/24 unreachable
5120:\tfrom all to 192.168.0.0/16 lookup main suppress_prefixlength 0
";
        assert!(check_policy_rules(rules));
        assert!(!check_policy_rules(&rules.replace("5114:", "9999:")));

        let at = 1_798_514_000_u64;
        let tick = 58_600_u64;
        let mut f = Facts {
            version: 1,
            at,
            tick,
            core: Some(at - 2),
            access: Some(at - 2),
            routes: None,
            heartbeat: Some(at - 1),
            proxy: Some(at - 3),
            capture: "complete".into(),
            link: Mark::Ok,
            wan: Mark::Ok,
            dns: Mark::Ok,
            protected: false,
            ..Default::default()
        };
        let mesh = json!({
            "version": 3,
            "guards": 9,
            "layout": false,
            "sampled": at - 3,
            "tick": tick - 3,
            "sites": [
                {"site": 3, "path": "wg", "wg": "up", "wg_age_s": 1, "ts": "up", "ts_age_s": 40},
                {"site": 4, "path": "wg", "wg": "up", "wg_age_s": 2, "ts": "up", "ts_age_s": 45},
                {"site": 5, "path": "wg", "wg": "up", "wg_age_s": 0, "ts": "up", "ts_age_s": 38}
            ]
        });
        assert!(!apply_verified_mesh(&mut f.clone(), &mesh, false, at, tick));
        let mut bad_mesh = mesh.clone();
        bad_mesh["guards"] = json!(8);
        assert!(!apply_verified_mesh(&mut f.clone(), &bad_mesh, true, at, tick));

        assert!(apply_verified_mesh(&mut f, &mesh, true, at, tick));
        assert!(f.protected);
        assert_eq!(f.sites[0].path, Path::Wg);
        let projected = project(&f, at, tick, false).expect("projected m5 view");
        assert_eq!(projected["protected"], json!(true));
        let panel = crate::m5::panel(Some(&projected));
        assert!(panel.ok);
        assert_eq!(panel.title, "三地主备正常");
        assert!(panel.sub.contains("9 条保护已核验"));
    }

    #[test]
    fn usage_quota_gb_roundtrips_to_limit_bytes_and_renders_meter() {
        let readings = Data::from([(
            "settings".into(),
            Ok(json!({
                "day": {"rx_bytes": 450_000_000_u64, "tx_bytes": 80_000_000_u64},
                "month": {"rx_bytes": 30_000_000_000_u64, "tx_bytes": 2_600_000_000_u64},
                "total": {"rx_bytes": 120_000_000_000_u64, "tx_bytes": 15_000_000_000_u64},
                "limit": {
                    "available": true,
                    "enabled": true,
                    "bytes": 200_000_000_000_u64,
                    "warning_percent": 80,
                    "auto_disconnect": false
                },
                "cycle": {
                    "available": true,
                    "enabled": true,
                    "reset_day": 1
                }
            })),
        )]);
        let mut p = crate::features::page("usage", &readings);
        assert_eq!(p.field("quota_gb").unwrap().value, "200");
        assert_eq!(p.meters.len(), 1);
        assert_eq!(p.meters[0].label, "本月套餐已用");
        assert_eq!(p.meters[0].value, "32.6 / 200 GB (16%)");
        assert_eq!(p.table.rows[0].first, "0.45");

        p.fields
            .iter_mut()
            .find(|f| f.key == "quota_gb")
            .unwrap()
            .value = "300".into();
        let built = crate::features::plan("usage", "save", &p, &readings).unwrap();
        let body = built.requests[0].body.as_ref().unwrap();
        assert_eq!(built.requests[0].path, "/api/data-usage/limit");
        assert_eq!(body["bytes"], json!(300_000_000_000_u64));
        assert_eq!(body["enabled"], json!(true));
        assert_eq!(body["warning_percent"], json!(80));
    }

    #[test]
    fn carriers_page_shows_ca_summary_primary_bandwidth_and_cell_details() {
        // Case 1: Single-carrier 5G SA with empty nrca (stock ubus behavior on U60 Pro)
        let single = Data::from([
            (
                "signal".into(),
                Ok(json!({
                    "network_type": "SA",
                    "network_provider": "UNICOM",
                    "nr5g_action_band": "n78",
                    "nr5g_bandwidth": "100",
                    "nr5g_pci": 101,
                    "nr5g_action_channel": 627264,
                    "nr5g_cell_id": 123456789_u64,
                    "lac_code": 100001,
                    "nr5g_rsrp": -93,
                    "nr5g_rsrq": -11,
                    "nr5g_snr": "14.2",
                    "nr5g_rssi": -82,
                    "nrca": ""
                })),
            ),
            (
                "wan".into(),
                Ok(json!({"l3_device": "rmnet_data0", "ipv4-address": [{"address": "10.0.0.100", "mask": 29}]})),
            ),
            ("sim".into(), Ok(json!({"sim_iccid": "89860000000000000001"}))),
            ("imei".into(), Ok(json!({"imei": "860000000000001"}))),
        ]);
        let p1 = crate::features::page("carriers", &single);
        assert_eq!(p1.table.rows.len(), 1);
        assert_eq!(p1.table.rows[0].name, "PCC · NR n78");
        assert_eq!(p1.table.rows[0].first, "101");
        assert_eq!(p1.table.rows[0].second, "100 MHz");
        assert!(p1.table.rows[0].detail.contains("ARFCN 627264"));
        assert!(p1.table.rows[0].detail.contains("RSRP -93"));
        assert!(p1.table.rows[0].detail.contains("SINR 14.2"));
        assert!(p1.rows.iter().any(|(k, v)| k == "聚合状态" && v.contains("1CC")));
        assert!(p1.rows.iter().any(|(k, v)| k == "聚合总带宽" && v == "100 MHz"));
        assert!(p1.rows.iter().any(|(k, v)| k == "TAC / CellID" && v == "100001 / 123456789"));
        assert!(p1.rows.iter().any(|(k, v)| k == "蜂窝 IPv4" && v == "10.0.0.100 (rmnet_data0)"));

        // Case 2: 2CC NR SA carrier aggregation (PCC + SCC1)
        let dual = Data::from([(
            "signal".into(),
            Ok(json!({
                "network_type": "SA",
                "network_provider": "UNICOM",
                "nr5g_action_band": "n78",
                "nr5g_bandwidth": "100",
                "nr5g_pci": 101,
                "nr5g_action_channel": 627264,
                "nr5g_rsrp": -90,
                "nr5g_snr": "16.5",
                "nrca": "101,n78,0,627264,100;101,n78,1,633984,100",
                "nrcasig": "-94,-10,13.5,-82"
            })),
        )]);
        let p2 = crate::features::page("carriers", &dual);
        assert_eq!(p2.table.rows.len(), 2);
        assert_eq!(p2.table.rows[0].name, "PCC · NR n78");
        assert_eq!(p2.table.rows[1].name, "SCC1 · NR n78");
        assert_eq!(p2.table.rows[1].second, "100 MHz");
        assert!(p2.table.rows[1].detail.contains("RSRP -94"));
        assert!(p2.rows.iter().any(|(k, v)| k == "聚合状态" && v.contains("2CC 载波聚合")));
        assert!(p2.rows.iter().any(|(k, v)| k == "聚合总带宽" && v == "200 MHz"));
    }

    #[test]
    fn bugfix_regressions_proxy_sim_and_515_fallbacks() {
        // proxy-groups detail hides duplicate list and shows group name in title
        let pg_data = Data::from([
            ("status".into(), Ok(json!({"running": true, "external": true}))),
            ("groups".into(), Ok(json!([
                {"name": "proxy", "selected": "JP-1", "selectable": true, "choices": ["JP-1", "HK-1"]},
                {"name": "ai", "selected": "JP-1", "selectable": true, "choices": ["JP-1", "SG-1"]},
            ]))),
            ("__selection".into(), Ok(json!("ai"))),
        ]);
        let pg = crate::features::page("proxy-groups", &pg_data);
        assert_eq!(pg.title.as_deref(), Some("策略组 · ai"));
        assert!(pg.items.is_empty());

        // sim-info maps current_sim_slot=1 + seecom_card_flag=0 to external slot, 2 to internal
        let sim_ext = Data::from([
            ("sim".into(), Ok(json!({"sim_states": "sim ready", "Operator": "CUCC", "current_sim_slot": "1", "seecom_card_flag": "0"}))),
        ]);
        let sp_ext = crate::features::page("sim-info", &sim_ext);
        assert!(sp_ext.rows.iter().any(|(k, v)| k == "卡槽" && v == "外置卡槽"));
        let sim_int = Data::from([
            ("sim".into(), Ok(json!({"sim_states": "sim ready", "Operator": "CMCC", "current_sim_slot": "2", "seecom_card_flag": "0"}))),
        ]);
        let sp_int = crate::features::page("sim-info", &sim_int);
        assert!(sp_int.rows.iter().any(|(k, v)| k == "卡槽" && v == "内置卡"));

        // 5.15 unsupported pages degrade gracefully without dead switches
        let upnp_d = Data::from([("settings".into(), Ok(json!({"supported": false})))]);
        let upnp_p = crate::features::page("upnp", &upnp_d);
        assert!(upnp_p.fields.is_empty() && upnp_p.actions.is_empty());

        let qos_d = Data::from([("settings".into(), Ok(json!({"supported": false})))]);
        let qos_p = crate::features::page("qos", &qos_d);
        assert!(qos_p.fields.is_empty() && qos_p.actions.is_empty());

        let vpn_d = Data::from([("settings".into(), Ok(json!({"alg_sip_enable": "1"})))]);
        let vpn_p = crate::features::page("vpn", &vpn_d);
        assert_eq!(vpn_p.fields.len(), 1);
        assert_eq!(vpn_p.fields[0].key, "alg_sip_enable");
        assert!(vpn_p.fields[0].available);

        let dom_d = Data::from([("rules".into(), Ok(json!({})))]);
        let dom_p = crate::features::page("domain", &dom_d);
        assert!(dom_p.fields.is_empty() && dom_p.actions.is_empty() && !dom_p.content.is_empty());

        let stc_d = Data::from([
            ("params".into(), Err(crate::agent::Error::Unsupported)),
            ("status".into(), Err(crate::agent::Error::Unsupported)),
        ]);
        let stc_p = crate::features::page("stc", &stc_d);
        assert!(stc_p.fields.is_empty() && stc_p.actions.is_empty() && !stc_p.content.is_empty());

        // speedtest phase & sim-pin state localized; sms store/date formatted
        let st_d = Data::from([("progress".into(), Ok(json!({"phase": "download"})))]);
        let st_p = crate::features::page("speedtest", &st_d);
        assert!(st_p.rows.iter().any(|(k, v)| k == "测速阶段" && v == "下行测速"));

        let pin_d = Data::from([
            ("sim".into(), Ok(json!({"sim_states": "sim ready", "pin_status": "0", "pinnumber": "3"}))),
            ("trials".into(), Ok(json!({"available_trials": 3}))),
        ]);
        let pin_p = crate::features::page("sim-pin", &pin_d);
        assert!(pin_p.rows.iter().any(|(k, v)| k == "SIM 状态" && v == "就绪"));

        let sms_d = Data::from([
            ("internal".into(), Ok(json!({"messages": [{"id": "7", "number": "10010", "date": "26;12;29;20;15;30;+8", "mem_store": "1", "tag": "0", "content": "ok"}]}))),
            ("card".into(), Ok(json!({"messages": []}))),
            ("__selection".into(), Ok(json!("7"))),
        ]);
        let sms_p = crate::features::page("sms-inbox", &sms_d);
        assert!(sms_p.rows.iter().any(|(k, v)| k == "存储" && v == "设备存储"));
        assert!(sms_p.rows.iter().any(|(k, v)| k == "时间" && v == "2026-12-29 20:15:30"));

        // signal-live maps SA/ENDC to readable labels
        let sig_d = Data::from([("signal".into(), Ok(json!({"network_type": "ENDC", "network_provider": "CUCC", "nr5g_rsrp": -90})))]);
        let sig_p = crate::features::page("signal-live", &sig_d);
        assert!(sig_p.rows.iter().any(|(k, v)| k == "网络制式" && v == "5G NSA"));

        // sms-forward new rule uses Chinese type label
        let fwd_d = Data::from([
            ("config".into(), Ok(json!({"revision": 1, "config": {"rules": []}}))),
            ("__selection".into(), Ok(json!("new:sms"))),
        ]);
        let fwd_p = crate::features::page("sms-forward", &fwd_d);
        assert_eq!(fwd_p.title.as_deref(), Some("新增 短信 规则"));
    }
}
