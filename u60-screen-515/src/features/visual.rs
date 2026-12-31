//! Presentation for measured data. Settings and actions retain their contracts.
use super::{Data, Page, data, selected, shown, status::number};

#[derive(Default, PartialEq, Eq)]
pub struct Table {
    pub headings: [String; 3],
    pub rows: Vec<TableRow>,
    pub replaces_items: bool,
}
#[derive(PartialEq, Eq)]
pub struct TableRow {
    pub id: String,
    pub name: String,
    pub detail: String,
    pub first: String,
    pub second: String,
    pub target: String,
}
impl TableRow {
    fn detail(mut self, text: impl Into<String>) -> Self {
        self.detail = text.into();
        self
    }
}
#[derive(PartialEq, Eq)]
pub struct Meter {
    pub id: String,
    pub label: String,
    pub value: String,
    pub permille: i32,
}
fn is_virtual_loopback_iface(name: &str) -> bool {
    name == "lo"
        || name.starts_with("dummy")
        || name.starts_with("sit")
        || name.starts_with("ip6tnl")
        || name.starts_with("gre")
        || name.starts_with("erspan")
        || name.starts_with("ip6gre")
        || name.starts_with("teql")
        || name.starts_with("tunl")
        || name.starts_with("ifb")
}
fn iface_rank(name: &str) -> u8 {
    if name.starts_with("rmnet_data") || name.starts_with("wwan") || name.starts_with("ccmni") {
        0
    } else if name.starts_with("wlan") || name.starts_with("ap") {
        1
    } else if name == "br-lan"
        || name.starts_with("br-")
        || name.starts_with("eth")
        || name.starts_with("usb")
        || name.starts_with("rndis")
        || name.starts_with("ecm")
    {
        2
    } else if name.starts_with("wg") || name.starts_with("tailscale") || name.starts_with("tun") {
        3
    } else if is_virtual_loopback_iface(name) {
        5
    } else {
        4
    }
}
fn num(v: &serde_json::Value, divisor: f64) -> String {
    number(v)
        .map(|n| format!("{:.1}", n / divisor))
        .unwrap_or_else(|| "—".into())
}
pub(super) fn row(
    id: impl Into<String>,
    name: impl Into<String>,
    first: String,
    second: String,
    target: impl Into<String>,
) -> TableRow {
    TableRow {
        id: id.into(),
        name: name.into(),
        detail: String::new(),
        first,
        second,
        target: target.into(),
    }
}
pub fn apply(id: &str, d: &Data, p: &mut Page) {
    match id {
        "usage" => {
            let settings = data(d, "settings");
            let fmt_gb = |v: &serde_json::Value| -> String {
                number(v)
                    .map(|n| {
                        let g = n / 1e9;
                        if g <= 0.0 {
                            "0.0".into()
                        } else if g < 10.0 {
                            format!("{g:.2}")
                        } else {
                            format!("{g:.1}")
                        }
                    })
                    .unwrap_or_else(|| "—".into())
            };
            if settings["limit"]["enabled"] == true
                && let Some(limit_b) = number(&settings["limit"]["bytes"]).filter(|b| *b > 0.0)
            {
                let rx = number(&settings["month"]["rx_bytes"]).unwrap_or(0.0).max(0.0);
                let tx = number(&settings["month"]["tx_bytes"]).unwrap_or(0.0).max(0.0);
                let used_b = rx + tx;
                let pct = (used_b / limit_b * 100.0).clamp(0.0, 999.0);
                let permille = (used_b / limit_b * 1000.0).round().clamp(0.0, 1000.0) as i32;
                p.meters.push(Meter {
                    id: "quota".into(),
                    label: "本月套餐已用".into(),
                    value: format!("{:.1} / {:.0} GB ({:.0}%)", used_b / 1e9, limit_b / 1e9, pct),
                    permille,
                });
            }
            p.table.headings = [crate::i18n::tr("统计周期").into(), "下行 GB".into(), "上行 GB".into()];
            p.table.rows = [
                ("day", crate::i18n::tr("今日")),
                ("month", crate::i18n::tr("本月")),
                ("total", crate::i18n::tr("累计")),
            ]
            .into_iter()
            .map(|(key, label)| {
                row(
                    key,
                    label,
                    fmt_gb(&settings[key]["rx_bytes"]),
                    fmt_gb(&settings[key]["tx_bytes"]),
                    "",
                )
            })
            .collect();
            p.rows.clear();
        }
        "carriers" if selected(d).is_none() => {
            p.table.headings = ["载波 / 频段".into(), "PCI".into(), "带宽".into()];
            p.table.replaces_items = true;
            for (key, _, rows) in super::status::carriers(data(d, "signal")) {
                let parts: Vec<_> = key.split(':').collect();
                if parts.len() == 4 {
                    let role = rows
                        .iter()
                        .find(|(k, _)| k == crate::i18n::tr("角色"))
                        .map(|(_, v)| v.as_str())
                        .unwrap_or("");
                    let badge = role.split_whitespace().next().unwrap_or("");
                    let name = if badge.starts_with("PCC") || badge.starts_with("SCC") {
                        format!("{badge} · {} {}", parts[0], parts[1])
                    } else {
                        format!("{} {}", parts[0], parts[1])
                    };
                    let bw_raw = rows[1].1.trim();
                    let bw = if bw_raw.chars().all(|c| c.is_ascii_digit() || c == '.') && !bw_raw.is_empty() {
                        format!("{bw_raw} MHz")
                    } else {
                        bw_raw.to_string()
                    };
                    let mut detail_parts = vec![format!("ARFCN {}", parts[3])];
                    if let Some((_, rsrp)) = rows.iter().find(|(k, _)| k == "RSRP / dBm") {
                        detail_parts.push(format!("RSRP {rsrp}"));
                    }
                    if let Some((_, sinr)) = rows.iter().find(|(k, _)| k == "SINR / dB") {
                        detail_parts.push(format!("SINR {sinr}"));
                    }
                    p.table.rows.push(
                        row(
                            key.clone(),
                            name,
                            parts[2].into(),
                            bw,
                            key.clone(),
                        )
                        .detail(detail_parts.join(" · ")),
                    );
                }
            }
        }
        "sms-storage" => {
            let capacity = data(d, "capacity");
            for (id, label, used, total) in [
                (
                    "device",
                    crate::i18n::tr("设备"),
                    "sms_nvused_total",
                    "sms_nv_total",
                ),
                ("sim", "SIM", "sms_simused_total", "sms_sim_total"),
            ] {
                let ratio = number(&capacity[used])
                    .zip(number(&capacity[total]))
                    .filter(|(u, t)| *t > 0. && *u >= 0. && u <= t);
                p.meters.push(Meter {
                    id: id.into(),
                    label: label.into(),
                    value: ratio
                        .map(|(u, t)| format!("{:.0}%", u / t * 100.))
                        .unwrap_or_else(|| "—".into()),
                    permille: ratio.map_or(-1, |(u, t)| (u / t * 1000.).round() as i32),
                });
            }
        }
        "resources" => {
            if let Some(cores) = data(d, "cpu")["cores"].as_array() {
                p.meters = cores
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let value = number(v).filter(|n| (0.0..=100.0).contains(n));
                        Meter {
                            id: format!("cpu-{i}"),
                            label: crate::i18n::format("核心 {0}", &[(i + 1).to_string()]),
                            value: value
                                .map(|v| format!("{v:.0}%"))
                                .unwrap_or_else(|| "—".into()),
                            permille: value.map_or(-1, |v| (v * 10.).round() as i32),
                        }
                    })
                    .collect();
            }
        }
        "traffic" => {
            p.table.headings = [crate::i18n::tr("接口").into(), "↓ MB".into(), "↑ MB".into()];
            if let Some(list) = data(d, "interfaces").as_array() {
                let mut entries: Vec<_> = list
                    .iter()
                    .filter(|v| {
                        v["name"]
                            .as_str()
                            .is_none_or(|name| !is_virtual_loopback_iface(name))
                    })
                    .collect();
                if entries.is_empty() {
                    entries = list.iter().collect();
                }
                entries.sort_by(|a, b| {
                    let na = a["name"].as_str().unwrap_or("");
                    let nb = b["name"].as_str().unwrap_or("");
                    let ta = number(&a["rx_bytes"]).unwrap_or(0.)
                        + number(&a["tx_bytes"]).unwrap_or(0.);
                    let tb = number(&b["rx_bytes"]).unwrap_or(0.)
                        + number(&b["tx_bytes"]).unwrap_or(0.);
                    iface_rank(na)
                        .cmp(&iface_rank(nb))
                        .then_with(|| tb.total_cmp(&ta))
                        .then_with(|| na.cmp(nb))
                });
                p.table.rows = entries
                    .into_iter()
                    .map(|v| {
                        row(
                            shown(&v["name"]),
                            shown(&v["name"]),
                            num(&v["rx_bytes"], 1e6),
                            num(&v["tx_bytes"], 1e6),
                            "",
                        )
                    })
                    .collect();
            }
        }
        "processes" if selected(d).is_none() => {
            p.table.headings = [crate::i18n::tr("进程").into(), "CPU %".into(), "MiB".into()];
            p.table.replaces_items = true;
            if let Some(list) = data(d, "processes")["processes"].as_array() {
                p.table.rows = list
                    .iter()
                    .map(|v| {
                        row(
                            shown(&v["pid"]),
                            shown(&v["name"]),
                            num(&v["cpu_pct"], 1.),
                            num(&v["rss_kb"], 1024.),
                            shown(&v["pid"]),
                        )
                        .detail(format!("PID {}", shown(&v["pid"])))
                    })
                    .collect();
            }
        }
        "clients" if selected(d).is_none() => {
            p.table.headings = [
                crate::i18n::tr("设备名称").into(),
                "↓ Mbps".into(),
                "↑ Mbps".into(),
            ];
            p.table.replaces_items = true;
            if let Some(list) = data(d, "clients")["devices"].as_array() {
                p.table.rows = list
                    .iter()
                    .filter(|v| v["mac"].is_string())
                    .map(|v| {
                        let name = v["name"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| v["mac"].as_str().unwrap_or("—"));
                        row(
                            shown(&v["mac"]),
                            name,
                            num(&v["traffic"]["download_bps"], 1e6),
                            num(&v["traffic"]["upload_bps"], 1e6),
                            shown(&v["mac"]),
                        )
                        .detail(format!(
                            "{} · {}",
                            shown(&v["ipv4"]),
                            super::status::client_band(&v["band"])
                        ))
                    })
                    .collect();
            }
        }
        "neighbors" => {
            p.table.headings = [crate::i18n::tr("频段").into(), "PCI".into(), "dBm".into()];
            for (key, name) in [("nr", "NR"), ("lte", "LTE")] {
                if let Some(list) = data(d, key)["cell_list"].as_array() {
                    for (i, v) in list.iter().enumerate() {
                        p.table.rows.push(
                            row(
                                format!("{key}-{}-{}-{i}", shown(&v["pci"]), shown(&v["earfcn"])),
                                format!("{name} {}", shown(&v["band"])),
                                shown(&v["pci"]),
                                num(&v["rsrp"], 1.),
                                "",
                            )
                            .detail(format!("ARFCN {}", shown(&v["earfcn"]))),
                        );
                    }
                }
            }
            p.rows.clear();
            if p.table.rows.is_empty() {
                p.content = crate::i18n::tr("当前暂无邻区数据，点按下方按钮开始扫描。").into();
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn traffic_interfaces_filter_loopback_and_prioritize_real_links() {
        let readings = Data::from([(
            "interfaces".into(),
            Ok(json!([
                {"name": "lo", "rx_bytes": 99_000_000, "tx_bytes": 99_000_000},
                {"name": "dummy0", "rx_bytes": 1_000_000, "tx_bytes": 0},
                {"name": "br-lan", "rx_bytes": 20_000_000, "tx_bytes": 5_000_000},
                {"name": "wlan0", "rx_bytes": 50_000_000, "tx_bytes": 10_000_000},
                {"name": "rmnet_data0", "rx_bytes": 120_000_000, "tx_bytes": 15_000_000}
            ])),
        )]);
        let page = crate::features::page("traffic", &readings);
        let names: Vec<_> = page.table.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["rmnet_data0", "wlan0", "br-lan"]);
    }

    #[test]
    fn neighbors_shows_empty_state_guidance_when_no_cells_present() {
        let empty = Data::from([
            ("nr".into(), Ok(json!({"cell_list": []}))),
            ("lte".into(), Ok(json!({"cell_list": []}))),
        ]);
        let page = crate::features::page("neighbors", &empty);
        assert!(page.table.rows.is_empty());
        assert!(page.content.contains("暂无邻区数据"));

        let populated = Data::from([
            (
                "nr".into(),
                Ok(json!({"cell_list": [{"band": "n78", "pci": 101, "earfcn": 627264, "rsrp": -92}]})),
            ),
            ("lte".into(), Ok(json!({"cell_list": []}))),
        ]);
        let page = crate::features::page("neighbors", &populated);
        assert_eq!(page.table.rows.len(), 1);
        assert!(page.content.is_empty());
    }
}
