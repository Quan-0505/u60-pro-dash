use super::*;
use serde_json::json;

pub fn reads(id: &str) -> Option<Vec<Read>> {
    let list: &[(&str, &str)] = match id {
        "signal-live" => &[("signal", "/api/network/signal")],
        "carriers" => &[
            ("signal", "/api/network/signal"),
            ("wan", "/api/network/wan"),
            ("sim", "/api/sim/info"),
            ("imei", "/api/sim/imei"),
        ],
        "clients" => &[("clients", "/api/network/client-details")],
        "wan" => &[
            ("wan", "/api/network/wan"),
            ("wan6", "/api/network/wan6"),
            ("lan", "/api/network/lan-status"),
            ("rmnet", "/api/network/rmnet"),
        ],
        "resources" => &[
            ("cpu", "/api/cpu"),
            ("memory", "/api/memory"),
            ("thermal", "/api/device/thermal"),
            ("system", "/api/device/system"),
        ],
        "battery-details" => &[
            ("battery", "/api/battery"),
            ("battery_info", "/api/device/battery-info"),
            ("charger", "/api/device/charger"),
            ("charge_control", "/api/device/charge-control"),
            ("ext_battery", crate::power_ext::EXT_PATH),
        ],
        "traffic" => &[
            ("traffic", "/api/network/speeds"),
            ("interfaces", "/api/network/traffic"),
        ],
        "sim-info" => &[
            ("sim", "/api/sim/info"),
            ("imei", "/api/sim/imei"),
            ("trials", "/api/sim/lock-trials"),
        ],
        "sms-storage" => &[("capacity", "/api/sms/capacity")],
        "device-info" | "backup" => &[("device", "/api/device")],
        "processes" => &[("processes", "/api/system/top")],
        "lan-test" => &[("lan", "/api/network/lan-status")],
        "wireguard" => &[("wireguard", "/api/vpn/wireguard")],
        _ => return None,
    };
    Some(list.iter().map(|(k, p)| Read::get(k, p)).collect())
}
pub fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|v| v.is_finite())
}
pub(super) fn signal_offline(signal: &Value) -> bool {
    core_protocol::telemetry::no_service(signal["network_type"].as_str().unwrap_or(""))
}
pub(super) fn signal_metric(signal: &Value, key: &str, min: f64, max: f64) -> Option<f64> {
    number(&signal[key]).filter(|n| !signal_offline(signal) && (min..=max).contains(n))
}
pub(super) fn client_band(value: &Value) -> String {
    match value.as_str().map(str::trim) {
        Some(s) if s.eq_ignore_ascii_case("ethernet") || s.eq_ignore_ascii_case("wired") => {
            crate::i18n::tr("有线").into()
        }
        _ => shown(value),
    }
}
pub fn quantity(value: &Value, divisor: f64, unit: &str) -> String {
    number(value)
        .map(|n| format!("{:.1} {unit}", n / divisor))
        .unwrap_or_else(|| crate::i18n::tr("未提供").into())
}
fn values(p: &mut Page, data: &Value, keys: &[(&str, &str)]) {
    for (k, l) in keys {
        p.row(l, &data[*k]);
    }
}
fn state(value: &Value) -> String {
    match text(value).as_str() {
        "Charging" => crate::i18n::tr("充电中").into(),
        "Discharging" => crate::i18n::tr("放电中").into(),
        "Full" => crate::i18n::tr("已充满").into(),
        "Not charging" => crate::i18n::tr("未充电").into(),
        _ => shown(value),
    }
}
pub fn page(id: &str, readings: &Data) -> Page {
    let mut p = Page::default();
    match id {
        "signal-live" => {
            let s = data(readings, "signal");
            values(
                &mut p,
                s,
                &[
                    ("network_type", crate::i18n::tr("网络制式")),
                    ("network_provider", crate::i18n::tr("运营商")),
                ],
            );
            if let Some(nt) = s["network_type"].as_str() {
                p.rows[0].1 = match nt {
                    "SA" | "NR5G-SA" | "5G_SA" => "5G SA".into(),
                    "ENDC" | "LTE-NSA" | "NSA" => "5G NSA".into(),
                    "LTE" | "LTE_CA" => "4G LTE".into(),
                    "NO_SERVICE" => crate::i18n::tr("无服务").into(),
                    "SEARCH" | "SEARCHING" => crate::i18n::tr("搜索中").into(),
                    "OFFLINE" | "DISCONNECTED" => crate::i18n::tr("未连接").into(),
                    _ => p.rows[0].1.clone(),
                };
            }
            if let Some(name) = s["network_provider"].as_str() {
                p.rows[1].1 = crate::carrier::label(name).into();
            }
            p.table.headings = [
                crate::i18n::tr("指标").into(),
                "5G NR".into(),
                "4G LTE".into(),
            ];
            let has_rsrp = |prefix: &str| {
                signal_metric(s, &format!("{prefix}_rsrp"), -160., -20.).is_some()
            };
            let (has_nr, has_lte) = (has_rsrp("nr5g"), has_rsrp("lte"));
            for (suffix, label, min, max) in [
                ("rsrp", "RSRP / dBm", -160., -20.),
                ("rsrq", "RSRQ / dB", -50., 0.),
                ("snr", "SINR / dB", -30., 60.),
                ("rssi", "RSSI / dBm", -140., 0.),
            ] {
                let value = |prefix, active: bool| {
                    if suffix != "rsrp" && !active {
                        return "—".into();
                    }
                    signal_metric(s, &format!("{prefix}_{suffix}"), min, max)
                        .map(|v| format!("{v:.1}"))
                        .unwrap_or_else(|| "—".into())
                };
                p.table.rows.push(super::visual::row(
                    suffix,
                    label,
                    value("nr5g", has_nr),
                    value("lte", has_lte),
                    "",
                ));
            }
            for (id, label, nr, lte) in [
                (
                    "band",
                    crate::i18n::tr("频段"),
                    "nr5g_action_band",
                    "wan_active_band",
                ),
                ("pci", "PCI", "nr5g_pci", "lte_pci"),
                (
                    "channel",
                    crate::i18n::tr("信道"),
                    "nr5g_action_channel",
                    "wan_active_channel",
                ),
            ] {
                let value = |key: &str| {
                    if signal_offline(s) || s[key].is_null() {
                        "—".into()
                    } else {
                        shown(&s[key])
                    }
                };
                p.table
                    .rows
                    .push(super::visual::row(id, label, value(nr), value(lte), ""));
            }
            p.row(
                crate::i18n::tr("网络授予下行 / Mbps"),
                &s["bearer"]["ambr_dl_mbps"],
            );
            p.row(
                crate::i18n::tr("网络授予上行 / Mbps"),
                &s["bearer"]["ambr_ul_mbps"],
            );
            p.note =
                crate::i18n::tr("信号通过实时订阅更新。网络授予速率不等于实际测速结果。").into();
        }
        "carriers" => {
            let sig = data(readings, "signal");
            let list = carriers(sig);
            if let Some(id) = selected(readings) {
                if let Some((_, title, rows)) = list.iter().find(|(key, _, _)| key == id) {
                    p.title = Some(title.clone());
                    p.rows = rows.clone();
                }
            } else {
                let total_cc = list.len();
                let scc_cc = list
                    .iter()
                    .filter(|(_, _, rows)| {
                        rows.iter()
                            .any(|(k, v)| k == crate::i18n::tr("角色") && v.contains("SCC"))
                    })
                    .count();
                let pcc_cc = total_cc.saturating_sub(scc_cc);
                let total_bw: f64 = list
                    .iter()
                    .filter_map(|(_, _, rows)| rows.get(1)?.1.trim().parse::<f64>().ok())
                    .filter(|bw| *bw > 0.0 && *bw <= 400.0)
                    .sum();
                let ca_summary = if total_cc == 0 {
                    "暂无有效载波".to_string()
                } else if scc_cc > 0 {
                    format!("{total_cc}CC 载波聚合（{pcc_cc} 主 + {scc_cc} 辅）")
                } else if total_cc > 1 {
                    format!("{total_cc}CC 双连接（NR + LTE）")
                } else {
                    "单载波（1CC · 当前无辅载波）".to_string()
                };
                p.rows.push(("聚合状态".into(), ca_summary));
                if total_bw > 0.0 {
                    let bw_txt = if (total_bw - total_bw.round()).abs() < 0.05 {
                        format!("{:.0} MHz", total_bw)
                    } else {
                        format!("{:.1} MHz", total_bw)
                    };
                    p.rows.push(("聚合总带宽".into(), bw_txt));
                }
                let nt = match sig["network_type"].as_str() {
                    Some("SA") => "5G SA",
                    Some("ENDC" | "NSA") => "5G NSA",
                    Some("LTE" | "LTE_CA") => "4G LTE",
                    Some("NO_SERVICE") => "无服务",
                    Some(other) if !other.is_empty() => other,
                    _ => "",
                };
                let op = sig["network_provider"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(crate::carrier::label)
                    .unwrap_or_default();
                let roam = matches!(sig["simcard_roam"].as_str(), Some("Roam" | "roam" | "1"))
                    || sig["roaming"] == true;
                let net_op = match (nt.is_empty(), op.is_empty()) {
                    (false, false) => format!("{nt} · {op}{}", if roam { " (漫游)" } else { "" }),
                    (false, true) => nt.to_string(),
                    (true, false) => op.to_string(),
                    (true, true) => String::new(),
                };
                if !net_op.is_empty() {
                    p.rows.push(("网络制式".into(), net_op));
                }
                let mut rf_line1 = Vec::new();
                let radio = core_protocol::telemetry::Radio::read(sig);
                if let Some(v) = radio.rsrp_dbm {
                    rf_line1.push(format!("RSRP {:.0}", v));
                }
                if let Some(v) = radio.rsrq_db {
                    rf_line1.push(format!("RSRQ {:.0}", v));
                }
                let rf_sinr = radio.sinr_db.map(|v| format!("SINR {:.1}", v));
                let rf_text = match (rf_line1.is_empty(), rf_sinr) {
                    (false, Some(sinr)) if rf_line1.len() == 2 => {
                        format!("{}\n{sinr}", rf_line1.join(" · "))
                    }
                    (false, Some(sinr)) => {
                        let joined = format!("{} · {sinr}", rf_line1[0]);
                        if joined.len() <= 20 {
                            joined
                        } else {
                            format!("{}\n{sinr}", rf_line1[0])
                        }
                    }
                    (false, None) => rf_line1.join(" · "),
                    (true, Some(sinr)) => sinr,
                    (true, None) => String::new(),
                };
                if !rf_text.is_empty() {
                    p.rows.push(("主载波信号".into(), rf_text));
                }
                let tac = text(&sig["lac_code"]);
                let cid = if !text(&sig["nr5g_cell_id"]).is_empty() && text(&sig["nr5g_cell_id"]) != "0" {
                    text(&sig["nr5g_cell_id"])
                } else {
                    text(&sig["cell_id"])
                };
                match (tac.is_empty() || tac == "0", cid.is_empty() || cid == "0") {
                    (false, false) => p.rows.push(("TAC / CellID".into(), format!("{tac} / {cid}"))),
                    (true, false) => p.rows.push(("CellID".into(), cid)),
                    (false, true) => p.rows.push(("TAC / LAC".into(), tac)),
                    _ => {}
                }
                let wan = data(readings, "wan");
                if let Some(addr) = wan["ipv4-address"]
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v["address"].as_str())
                    .filter(|s| !s.is_empty())
                {
                    let dev = wan["l3_device"].as_str().unwrap_or("");
                    let v = if dev.is_empty() {
                        addr.to_string()
                    } else {
                        format!("{addr}\n{dev}")
                    };
                    p.rows.push(("蜂窝 IPv4".into(), v));
                }
                let imei = text(&data(readings, "imei")["imei"]);
                if !imei.is_empty() {
                    p.rows.push(("设备 IMEI".into(), imei));
                }
                let iccid = text(&data(readings, "sim")["sim_iccid"]);
                if !iccid.is_empty() {
                    p.rows.push(("SIM ICCID".into(), iccid));
                }
                p.items = list
                    .into_iter()
                    .map(|(id, title, rows)| Item {
                        id,
                        title,
                        subtitle: rows
                            .iter()
                            .take(2)
                            .map(|(_, v)| v.clone())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    })
                    .collect();
                if p.items.is_empty() {
                    p.note = crate::i18n::tr("设备尚未报告有效的载波记录。").into();
                } else if scc_cc == 0 {
                    p.note = "点按上方载波可查看详细射频参数；基站空载时可能休眠辅载波（SCC），产生高速流量或处于多频覆盖区时会自动激活载波聚合。".into();
                } else {
                    p.note = "点按上方任意 PCC / SCC 载波条目可查看完整频点、带宽与独立射频指标。".into();
                }
            }
        }
        "clients" => {
            let d = data(readings, "clients");
            if let Some(devices) = d["devices"].as_array() {
                if let Some(id) = selected(readings) {
                    if let Some(device) = devices.iter().find(|v| v["mac"] == id) {
                        p.title = Some(if text(&device["name"]).is_empty() {
                            text(&device["mac"])
                        } else {
                            text(&device["name"])
                        });
                        values(
                            &mut p,
                            device,
                            &[
                                ("name", crate::i18n::tr("设备名称")),
                                ("mac", crate::i18n::tr("MAC 地址")),
                                ("ipv4", "IPv4"),
                                ("ipv6", "IPv6"),
                                ("connected", crate::i18n::tr("当前连接")),
                                ("band", crate::i18n::tr("频段")),
                                ("interface", crate::i18n::tr("网络接口")),
                                ("connected_seconds", crate::i18n::tr("在线时长")),
                            ],
                        );
                        if let Some(row) = p.rows.iter_mut().find(|(k, _)| k == crate::i18n::tr("频段")) {
                            row.1 = client_band(&device["band"]);
                        }
                        if let Some(secs) = number(&device["connected_seconds"]).filter(|v| *v >= 0.0).map(|v| v as u64) {
                            let h = secs / 3600; let m = (secs % 3600) / 60;
                            if let Some(row) = p.rows.iter_mut().find(|(k, _)| k == crate::i18n::tr("在线时长")) {
                                row.1 = if h > 0 { format!("{h} 小时 {m} 分") } else if m > 0 { format!("{m} 分 {} 秒", secs % 60) } else { format!("{secs} 秒") };
                            }
                        }
                        values(
                            &mut p,
                            &device["link"],
                            &[
                                ("signal_dbm", crate::i18n::tr("信号 / dBm")),
                                ("upload_mbps", crate::i18n::tr("上行链路 / Mbps")),
                                ("download_mbps", crate::i18n::tr("下行链路 / Mbps")),
                            ],
                        );
                        for (key, label) in [
                            ("upload_bps", crate::i18n::tr("上行速率")),
                            ("download_bps", crate::i18n::tr("下行速率")),
                        ] {
                            p.rows.push((
                                label.into(),
                                quantity(&device["traffic"][key], 1_000_000., "Mbps"),
                            ));
                        }
                        for (key, label) in [
                            ("upload_bytes", crate::i18n::tr("已上传")),
                            ("download_bytes", crate::i18n::tr("已下载")),
                        ] {
                            p.rows.push((
                                label.into(),
                                quantity(&device["traffic"][key], 1_000_000., "MB"),
                            ));
                        }
                        p.note = crate::i18n::tr(
                            "设备流量反映 Wi-Fi 链路；固件没有报告的限速或链路信息显示为未提供。",
                        )
                        .into();
                    }
                } else {
                    p.row(crate::i18n::tr("列表记录"), &json!(devices.len()));
                    p.row(
                        crate::i18n::tr("当前已连接"),
                        &json!(devices.iter().filter(|v| v["connected"] == true).count()),
                    );
                    let list_state = match flag(&d["inventory_complete"]) {
                        Some(true) => crate::i18n::tr("完整").into(),
                        Some(false) => crate::i18n::tr("部分来源缺失").into(),
                        None => shown(&d["inventory_complete"]),
                    };
                    p.rows.push((crate::i18n::tr("列表状态").into(), list_state));
                    p.items = devices
                        .iter()
                        .filter_map(|v| {
                            let id = v["mac"].as_str()?;
                            Some(Item {
                                id: id.into(),
                                title: if text(&v["name"]).is_empty() {
                                    id.into()
                                } else {
                                    text(&v["name"])
                                },
                                subtitle: format!(
                                    "{} · {}",
                                    shown(&v["ipv4"]),
                                    client_band(&v["band"])
                                ),
                            })
                        })
                        .collect();
                }
            }
        }
        "wan" => {
            for (key, label) in [
                ("wan", crate::i18n::tr("蜂窝 IPv4")),
                ("wan6", crate::i18n::tr("蜂窝 IPv6")),
                ("lan", crate::i18n::tr("局域网")),
            ] {
                let d = data(readings, key);
                p.row(
                    &crate::i18n::format("{0} 已连接", &[label.to_string()]),
                    &d["up"],
                );
                p.row(
                    &crate::i18n::format("{0} 接口", &[label.to_string()]),
                    &d["l3_device"],
                );
                for family in ["ipv4-address", "ipv6-address"] {
                    if let Some(addrs) = d[family].as_array() {
                        for address in addrs {
                            p.rows.push((
                                crate::i18n::format("{0} 地址", &[label.to_string()]),
                                format!(
                                    "{}/{}",
                                    shown(&address["address"]),
                                    shown(&address["mask"])
                                ),
                            ));
                        }
                    }
                }
                p.row(&format!("{label} DNS"), &d["dns-server"]);
            }
            p.row(crate::i18n::tr("蜂窝 MTU"), &data(readings, "rmnet")["mtu"]);
        }
        "resources" => {
            let mem = data(readings, "memory");
            for (key, label) in [
                ("total_kb", crate::i18n::tr("内存总量")),
                ("available_kb", crate::i18n::tr("可用内存")),
                ("used_kb", crate::i18n::tr("已用内存")),
            ] {
                p.rows
                    .push((label.into(), quantity(&mem[key], 1024., "MiB")));
            }
            if let Some(sensors) = data(readings, "thermal")["sensors"].as_array() {
                for sensor in sensors {
                    p.rows.push((
                        shown(&sensor["name"]),
                        quantity(&sensor["temperature_c"], 1., "°C"),
                    ));
                }
            }
            let up_s = number(&data(readings, "system")["uptime"]).filter(|v| *v >= 0.0).map(|v| v as u64);
            let up_txt = up_s.map(|secs| {
                let d = secs / 86400; let h = (secs % 86400) / 3600; let m = (secs % 3600) / 60;
                if d > 0 { format!("{d} 天 {h} 小时 {m} 分") } else if h > 0 { format!("{h} 小时 {m} 分") } else if m > 0 { format!("{m} 分 {} 秒", secs % 60) } else { format!("{secs} 秒") }
            });
            p.rows.push((crate::i18n::tr("运行时间").into(), up_txt.unwrap_or_else(|| crate::i18n::tr("未提供").into())));
        }
        "battery-details" => {
            if crate::power_ext::has_ext(readings) {
                crate::power_ext::populate_page(&mut p, readings, true);
                return p;
            }
            let b = data(readings, "battery");
            p.rows
                .push((crate::i18n::tr("充电状态").into(), state(&b["status"])));
            p.rows.push((
                crate::i18n::tr("电池电压").into(),
                quantity(&b["voltage_uv"], 1_000_000., "V"),
            ));
            let charger = data(readings, "charger");
            if !charger["charger_type"].is_null() {
                let ct_zh = match charger["charger_type"].as_str() {
                    Some("Unknown" | "NONE" | "N/A" | "none") => json!(crate::i18n::tr("未接入")),
                    Some("USB" | "USB_SDP") => json!("USB 标准口"),
                    Some("USB_CDP") => json!("USB 充电口"),
                    Some("USB_DCP" | "Mains" | "ACA") => json!(crate::i18n::tr("电源适配器")),
                    Some("USB_PD" | "PD" | "USB_HVDCP" | "USB_HVDCP_3") => json!("USB-C 快充"),
                    _ => charger["charger_type"].clone(),
                };
                p.row(crate::i18n::tr("充电器类型"), &ct_zh);
            }
            p.rows.push((
                crate::i18n::tr("供电状态").into(),
                crate::agent::model::power_label(crate::agent::model::Power::read(b, charger))
                    .into(),
            ));
            let bypass = flag(&charger["direct_power_supply_mode"]);
            p.row(
                crate::i18n::tr("直供电模式"),
                &bypass.map(Value::Bool).unwrap_or(Value::Null),
            );
            let control = data(readings, "charge_control");
            let enabled = bypass == Some(true);
            let mut action = Action::new(
                if enabled { "bypass-off" } else { "bypass-on" },
                if enabled {
                    crate::i18n::tr("关闭直供电")
                } else {
                    crate::i18n::tr("启用直供电")
                },
                crate::i18n::tr(
                    "启用后接入电源时使用直供电并停止电池充电；关闭后由充电上限策略决定是否恢复充电。",
                ),
            );
            action.enabled = bypass.is_some() && flag(&control["charging_stopped"]) == bypass;
            p.actions.push(action);
            p.note = crate::i18n::tr("直供电与停止充电由同一开关控制。拔掉外接电源后使用电池；充电上限仍在「充电策略」设置。").into();
        }
        "traffic" => {
            let t = data(readings, "traffic");
            for (key, label) in [
                ("real_rx_bytes", crate::i18n::tr("本次下载")),
                ("real_tx_bytes", crate::i18n::tr("本次上传")),
            ] {
                p.rows
                    .push((label.into(), quantity(&t[key], 1_000_000., "MB")));
            }
            p.note = crate::i18n::tr("接口计数自接口启动累计，不能与运营商账单直接等同。").into();
        }
        "sim-info" => {
            let s = data(readings, "sim");
            values(
                &mut p,
                s,
                &[
                    ("sim_states", crate::i18n::tr("SIM 状态")),
                    ("Operator", crate::i18n::tr("运营商")),
                    ("sim_iccid", "ICCID"),
                    ("sim_imsi", "IMSI"),
                    ("msisdn", crate::i18n::tr("号码")),
                    ("current_sim_slot", crate::i18n::tr("卡槽")),
                    ("pinnumber", crate::i18n::tr("剩余 PIN 次数")),
                    ("puknumber", crate::i18n::tr("剩余 PUK 次数")),
                ],
            );
            if let Some(st) = s["sim_states"].as_str() {
                p.rows[0].1 = match st.to_lowercase().as_str() {
                    "modem_init_complete" | "sim ready" | "ready" => crate::i18n::tr("就绪").into(),
                    "sim_absent" | "absent" | "no sim" | "modem_sim_undetected" => crate::i18n::tr("未检测到 SIM 卡").into(),
                    "wait pin" | "pin_required" => crate::i18n::tr("需要 PIN 解锁").into(),
                    "wait puk" | "puk_required" => crate::i18n::tr("需要 PUK 解锁").into(),
                    _ => p.rows[0].1.clone(),
                };
            }
            if let Some(name) = s["Operator"].as_str() {
                p.rows[1].1 = crate::carrier::label(name).into();
            }
            if let Some(slot) = s["current_sim_slot"].as_str() {
                let seecom = s["seecom_card_flag"].as_str().unwrap_or("");
                p.rows[5].1 = if matches!(seecom, "1" | "2") {
                    crate::i18n::tr("内置卡").into()
                } else {
                    match slot.to_lowercase().as_str() {
                        "2" | "internal" | "slot2" => crate::i18n::tr("内置卡").into(),
                        "1" | "0" | "external" | "slot1" => crate::i18n::tr("外置卡槽").into(),
                        _ => p.rows[5].1.clone(),
                    }
                };
            }
            p.row("IMEI", &data(readings, "imei")["imei"]);
        }
        "sms-storage" => {
            let d = data(readings, "capacity");
            values(
                &mut p,
                d,
                &[
                    ("sms_nvused_total", crate::i18n::tr("设备已用条数")),
                    ("sms_nv_total", crate::i18n::tr("设备总容量")),
                    ("sms_simused_total", crate::i18n::tr("SIM 已用条数")),
                    ("sms_sim_total", crate::i18n::tr("SIM 总容量")),
                ],
            );
        }
        "device-info" => {
            values(
                &mut p,
                data(readings, "device"),
                &[
                    ("hostname", crate::i18n::tr("设备名称")),
                    ("uptime_secs", crate::i18n::tr("运行时间")),
                    ("kernel", crate::i18n::tr("内核版本")),
                    ("load_avg", crate::i18n::tr("系统负载")),
                ],
            );
            if let Some(secs) = number(&data(readings, "device")["uptime_secs"]).filter(|v| *v >= 0.0).map(|v| v as u64) {
                let d = secs / 86400; let h = (secs % 86400) / 3600; let m = (secs % 3600) / 60;
                p.rows[1].1 = if d > 0 { format!("{d} 天 {h} 小时 {m} 分") } else if h > 0 { format!("{h} 小时 {m} 分") } else if m > 0 { format!("{m} 分 {} 秒", secs % 60) } else { format!("{secs} 秒") };
            }
        }
        "processes" => {
            let d = data(readings, "processes");
            p.row(crate::i18n::tr("进程总数"), &d["total_count"]);
            p.row(crate::i18n::tr("可清理进程"), &d["bloat_count"]);
            if let Some(processes) = d["processes"].as_array() {
                if let Some(id) = selected(readings) {
                    if let Some(proc) = processes.iter().find(|v| text(&v["pid"]) == id) {
                        p.title = Some(shown(&proc["name"]));
                        values(
                            &mut p,
                            proc,
                            &[
                                ("pid", "PID"),
                                ("name", crate::i18n::tr("进程")),
                                ("cpu_pct", crate::i18n::tr("CPU 使用率 %")),
                                ("state", crate::i18n::tr("运行状态")),
                                ("is_bloat", crate::i18n::tr("允许清理")),
                            ],
                        );
                        if let Some(pst) = proc["state"].as_str() {
                            p.rows[3].1 = match pst {
                                "R" | "Running" => crate::i18n::tr("运行中").into(),
                                "S" | "Sleeping" => crate::i18n::tr("休眠等待").into(),
                                "D" => crate::i18n::tr("磁盘等待").into(),
                                "I" | "Idle" => crate::i18n::tr("内核空闲").into(),
                                "Z" | "Zombie" => crate::i18n::tr("僵尸进程").into(),
                                "T" | "Stopped" => crate::i18n::tr("已暂停").into(),
                                _ => p.rows[3].1.clone(),
                            };
                        }
                        p.rows.push((
                            crate::i18n::tr("常驻内存").into(),
                            quantity(&proc["rss_kb"], 1024., "MiB"),
                        ));
                    }
                } else {
                    p.items = processes
                        .iter()
                        .map(|v| Item {
                            id: text(&v["pid"]),
                            title: format!("{} · {}", shown(&v["pid"]), shown(&v["name"])),
                            subtitle: format!(
                                "{} · {}",
                                quantity(&v["cpu_pct"], 1., "%"),
                                quantity(&v["rss_kb"], 1024., "MiB")
                            ),
                        })
                        .collect();
                }
            }
            // Cleanup applies to the whole allowlist, never the selected PID.
            // Keep that operation on the list page, outside process details.
            if selected(readings).is_none() {
                let mut action = Action::new(
                    "clean",
                    crate::i18n::tr("清理非必要进程"),
                    crate::i18n::tr("仅清理后台允许列表中的非必要进程，可能暂时影响对应服务。"),
                );
                action.enabled = d["bloat_count"].as_u64().is_some_and(|n| n > 0);
                p.actions.push(action);
            }
        }
        "wireguard" => {
            let d = data(readings, "wireguard");
            values(
                &mut p,
                d,
                &[
                    ("configured", crate::i18n::tr("已导入配置")),
                    ("enabled", crate::i18n::tr("期望启用")),
                    ("active", crate::i18n::tr("隧道运行")),
                    ("addresses", crate::i18n::tr("隧道地址")),
                    ("interface", crate::i18n::tr("接口")),
                    ("mtu", "MTU"),
                ],
            );
            if let Some(peers) = d["peers"].as_array() {
                for peer in peers {
                    p.rows.push((
                        shown(&peer["name"]),
                        format!(
                            "{} · {}",
                            shown(&peer["endpoint"]),
                            shown(&peer["allowed_ips"])
                        ),
                    ));
                }
            }
            for (id, label) in [
                ("enable", crate::i18n::tr("启用隧道")),
                ("disable", crate::i18n::tr("停止隧道")),
            ] {
                let mut action = Action::new(
                    id,
                    label,
                    crate::i18n::tr("隧道变化会影响经由 WireGuard 的连接。"),
                );
                action.enabled = d["configured"] == true && d["supported"] == true;
                p.actions.push(action);
            }
            let mut config = Field::password(
                "config",
                crate::i18n::tr("导入完整 WireGuard 配置"),
                d["supported"] == true,
            );
            config.multiline = true;
            config.max = 65536;
            p.fields.push(config);
            p.fields.push(Field::boolean(
                "import_enabled",
                crate::i18n::tr("导入后启用"),
                &json!(false),
            ));
            let mut import = Action::new(
                "import",
                crate::i18n::tr("替换 WireGuard 配置"),
                crate::i18n::tr("替换已有配置与私钥；如启用，会重新建立隧道并改变对应子网的路由。"),
            );
            import.enabled = d["supported"] == true;
            p.actions.push(import);
            p.note = crate::i18n::tr("输入标准 [Interface] / [Peer] 配置。后台拒绝执行脚本钩子；此独立隧道按 AllowedIPs 转发子网，配置中的 DNS 不会自动更改系统 DNS。").into();
        }
        "lan-test" => {
            p.note=crate::i18n::tr("局域网吞吐测试需要另一台设备。请让电脑或手机连接此热点，在管理后台打开局域网测速。\n\n机身到本机的测试不会反映 Wi-Fi 链路速度。").into();
            if let Some(addresses) = data(readings, "lan")["ipv4-address"].as_array() {
                for address in addresses {
                    p.row(crate::i18n::tr("热点网关"), &address["address"]);
                }
            }
        }
        "backup" => {
            p.note=crate::i18n::tr("当前后台没有备份/恢复接口。请通过已授权的电脑保存配置与启动文件；备份应包含版本记录，并保存在私有位置。\n\n恢复前先核对固件与安装布局，不要把另一台设备的身份、密钥或 Tailscale 登录状态覆盖到本机。").into();
        }
        _ => {}
    }
    p
}
pub fn plan(id: &str, action: &str, page: &Page, readings: &Data) -> Result<Plan> {
    if id == "battery-details" && action == "save" && crate::power_ext::has_ext(readings) {
        return crate::power_ext::plan(action, page, readings);
    }
    match (id, action) {
        ("battery-details", "bypass-on" | "bypass-off") => {
            let mode = flag(&data(readings, "charger")["direct_power_supply_mode"]);
            let control = data(readings, "charge_control");
            ensure!(
                mode.is_some() && flag(&control["charging_stopped"]) == mode,
                "{}",
                crate::i18n::tr("请先读取设备设置。")
            );
            let stopped = action == "bypass-on";
            ensure!(
                mode != Some(stopped),
                "{}",
                crate::i18n::tr("没有需要保存的更改。")
            );
            let mut plan = Plan::one(
                Method::PUT,
                "/api/device/charge-control",
                json!({"charging_stopped":stopped}),
            );
            plan.guards.push(Guard::new(
                Read::get("charge_control", "/api/device/charge-control"),
                control,
                &["/charging_stopped", "/manual_override"],
            ));
            Ok(plan)
        }
        ("processes", "clean") => {
            ensure!(
                data(readings, "processes")["bloat_count"]
                    .as_u64()
                    .is_some_and(|n| n > 0),
                "{}",
                crate::i18n::tr("没有可清理进程。")
            );
            Ok(Plan::one(
                Method::POST,
                "/api/system/kill-bloat",
                json!({"all":true}),
            ))
        }
        ("wireguard", "import") => {
            let config = page.value("config")?;
            let config_text = text(&config);
            ensure!(
                config_text.contains("[Interface]") && config_text.contains("[Peer]"),
                "{}",
                crate::i18n::tr("请填写完整的 WireGuard 配置。")
            );
            let mut plan = Plan::one(
                Method::PUT,
                "/api/vpn/wireguard",
                json!({"config":config,"enabled":page.value("import_enabled")?}),
            );
            plan.guards.push(Guard::new(
                Read::get("wireguard", "/api/vpn/wireguard"),
                data(readings, "wireguard"),
                &["/public_key", "/configured", "/addresses", "/peers"],
            ));
            Ok(plan)
        }
        ("wireguard", "enable" | "disable") => Ok(Plan::one(
            Method::POST,
            &format!("/api/vpn/wireguard/{action}"),
            json!({}),
        )),
        _ => anyhow::bail!("{}", crate::i18n::tr("此页没有该操作。")),
    }
}
type Carrier = (String, String, Vec<(String, String)>);
pub(super) fn carriers(signal: &Value) -> Vec<Carrier> {
    let mut out = vec![];
    for (name, list, signals, pci, ch, band, bw_key, metric_pfx) in [
        (
            "NR",
            "nrca",
            "nrcasig",
            "nr5g_pci",
            "nr5g_action_channel",
            "nr5g_action_band",
            "nr5g_bandwidth",
            "nr5g",
        ),
        (
            "LTE",
            "lteca",
            "ltecasig",
            "lte_pci",
            "wan_active_channel",
            "wan_active_band",
            "lte_bandwidth",
            "lte",
        ),
    ] {
        let mut entries = text(&signal[list])
            .split(';')
            .filter_map(|row| {
                let cols = row.split(',').map(str::trim).collect::<Vec<_>>();
                (cols.len() >= 5 && cols[1] != "0" && !(cols[0] == "0" && cols[3] == "0"))
                    .then(|| cols.into_iter().map(String::from).collect::<Vec<_>>())
            })
            .collect::<Vec<_>>();
        let primary_pci = text(&signal[pci]);
        let primary_ch = text(&signal[ch]);
        let primary_bw = number(&signal[bw_key])
            .filter(|v| (1.0..=400.0).contains(v))
            .map(|v| {
                if (v - v.round()).abs() < 0.05 {
                    format!("{:.0}", v)
                } else {
                    format!("{:.1}", v)
                }
            })
            .unwrap_or_default();
        if !primary_pci.is_empty()
            && primary_pci != "0"
            && !primary_ch.is_empty()
            && primary_ch != "0"
            && !text(&signal[band]).is_empty()
            && !entries
                .iter()
                .any(|c| c[0] == primary_pci && c[3] == primary_ch)
        {
            entries.insert(
                0,
                vec![
                    primary_pci.clone(),
                    text(&signal[band]),
                    "0".into(),
                    primary_ch.clone(),
                    primary_bw.clone(),
                ],
            );
        }
        let signal_text = text(&signal[signals]);
        let signals = signal_text.split(';').collect::<Vec<_>>();
        let mut secondary = 0;
        for mut columns in entries {
            let key = format!("{name}:{}:{}:{}", columns[1], columns[0], columns[3]);
            if out.iter().any(|(id, _, _)| *id == key) {
                continue;
            }
            let primary = columns[0] == primary_pci && columns[3] == primary_ch;
            if primary && (columns[4].is_empty() || columns[4] == "0") && !primary_bw.is_empty() {
                columns[4] = primary_bw.clone();
            }
            let role_label = if primary {
                "PCC 主载波".to_string()
            } else {
                format!("SCC{} 辅载波", secondary + 1)
            };
            let title = format!(
                "{} · {name} {} · PCI {}",
                if primary { "PCC" } else { "SCC" },
                columns[1],
                columns[0]
            );
            let mut rows = vec![
                (crate::i18n::tr("信道").into(), columns[3].clone()),
                (
                    crate::i18n::tr("带宽 / MHz").into(),
                    if columns[4].is_empty() {
                        crate::i18n::tr("未提供").into()
                    } else {
                        columns[4].clone()
                    },
                ),
                (crate::i18n::tr("角色").into(), role_label),
            ];
            if primary {
                for (suffix, label, min, max, dec) in [
                    ("rsrp", "RSRP / dBm", -160., -20., 0usize),
                    ("rsrq", "RSRQ / dB", -50., 0., 0usize),
                    ("snr", "SINR / dB", -30., 60., 1usize),
                    ("rssi", "RSSI / dBm", -140., 0., 0usize),
                ] {
                    if let Some(v) = signal_metric(signal, &format!("{metric_pfx}_{suffix}"), min, max) {
                        rows.push((label.into(), format!("{v:.dec$}")));
                    }
                }
            } else {
                if let Some(metrics) = signals.get(secondary) {
                    for (i, v) in metrics.split(',').take(4).enumerate() {
                        let vt = v.trim();
                        if !vt.is_empty() && vt != "9999" && vt != "-9999" {
                            rows.push((
                                ["RSRP / dBm", "RSRQ / dB", "SINR / dB", "RSSI / dBm"][i].into(),
                                vt.into(),
                            ));
                        }
                    }
                }
                secondary += 1;
            }
            out.push((key, title, rows));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reading_units_and_carrier_identity_are_stable() {
        assert_eq!(quantity(&json!(250000), 125000., "Mbps"), "2.0 Mbps");
        assert_eq!(quantity(&Value::Null, 1., "%"), "未提供");
        let s = json!({"lte_pci":"178","wan_active_channel":"301","wan_active_band":"1","lteca":"178,1,0,301,10;12,3,1,1300,20;12,3,1,1300,20;0,0,0,0,0","ltecasig":"-90,-10,8,-60"});
        let c = carriers(&s);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].0, "LTE:3:12:1300");
        assert!(c[1].2.iter().any(|(k, v)| k == "RSRP / dBm" && v == "-90"));
        let readings = Data::from([(
            "signal".into(),
            Ok(json!({"nr5g_rsrp":"9999","lte_rsrp":"-88"})),
        )]);
        let p = page("signal-live", &readings);
        assert_eq!(p.table.rows[0].first, "—");
        assert_eq!(p.table.rows[0].second, "-88.0");
        let offline = Data::from([(
            "signal".into(),
            Ok(json!({"network_type":"NO_SERVICE", "nr5g_rsrp":-86,"lte_rsrp":-88,"nr5g_pci":123})),
        )]);
        assert!(
            page("signal-live", &offline)
                .table
                .rows
                .iter()
                .all(|r| r.first == "—" && r.second == "—")
        );
        assert!(
            super::super::telemetry::charts("signal-live", &offline)
                .iter()
                .all(|c| c.raw.is_none())
        );
    }
    #[test]
    fn signal_live_hides_zero_rsrq_when_rat_has_no_valid_rsrp() {
        let sa_only = Data::from([(
            "signal".into(),
            Ok(json!({
                "network_type": "SA",
                "nr5g_rsrp": -88,
                "nr5g_rsrq": -11,
                "nr5g_snr": 16.5,
                "lte_rsrp": 0,
                "lte_rsrq": 0,
                "lte_snr": 0,
                "lte_rssi": 0
            })),
        )]);
        let p = page("signal-live", &sa_only);
        assert_eq!(p.table.rows[0].first, "-88.0");
        assert_eq!(p.table.rows[0].second, "—");
        assert_eq!(p.table.rows[1].first, "-11.0");
        assert_eq!(p.table.rows[1].second, "—");
        assert_eq!(p.table.rows[2].second, "—");
        assert_eq!(p.table.rows[3].second, "—");
    }
    #[test]
    fn clients_localize_ethernet_and_inventory_status_and_carriers_wrap_cleanly() {
        let clients_data = Data::from([(
            "clients".into(),
            Ok(json!({
                "inventory_complete": true,
                "devices": [{
                    "mac": "aa:bb:cc:dd:ee:01",
                    "name": "PC",
                    "ipv4": "198.51.100.2",
                    "connected": true,
                    "band": "Ethernet"
                }]
            })),
        )]);
        let list = crate::features::page("clients", &clients_data);
        assert!(list.rows.iter().any(|(k, v)| k == "列表状态" && v == "完整"));
        assert_eq!(list.table.rows[0].detail, "198.51.100.2 · 有线");
        let mut detail_data = clients_data;
        detail_data.insert("__selection".into(), Ok(json!("aa:bb:cc:dd:ee:01")));
        let detail = crate::features::page("clients", &detail_data);
        assert!(detail.rows.iter().any(|(k, v)| k == "频段" && v == "有线"));

        let ca_data = Data::from([
            (
                "signal".into(),
                Ok(json!({
                    "network_type": "SA",
                    "nr5g_rsrp": -93,
                    "nr5g_rsrq": -12,
                    "nr5g_snr": 14.2
                })),
            ),
            (
                "wan".into(),
                Ok(json!({
                    "l3_device": "rmnet_data0",
                    "ipv4-address": [{"address": "203.0.113.100"}]
                })),
            ),
        ]);
        let ca = page("carriers", &ca_data);
        let rf = ca.rows.iter().find(|(k, _)| k == "主载波信号").unwrap().1.as_str();
        assert_eq!(rf, "RSRP -93 · RSRQ -12\nSINR 14.2");
        assert!(!rf.lines().any(|line| line.trim_start().starts_with('·')));
        let ip = ca.rows.iter().find(|(k, _)| k == "蜂窝 IPv4").unwrap().1.as_str();
        assert_eq!(ip, "203.0.113.100\nrmnet_data0");
    }
}
