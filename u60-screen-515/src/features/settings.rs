use super::*;
use serde_json::json;
const ON: &[(&str, &str)] = &[("0", "关闭"), ("1", "开启")];
const DISABLED: &[(&str, &str)] = &[("0", "开启"), ("1", "关闭")];
const ENC: &[(&str, &str)] = &[
    ("sae-mixed", "WPA2 / WPA3"),
    ("psk2+ccmp", "WPA2 / AES"),
    ("sae", "WPA3"),
    ("psk-mixed+tkip+ccmp", "WPA / WPA2"),
    ("none", "开放网络"),
];
fn endpoint(id: &str) -> Option<&'static str> {
    Some(match id {
        "wifi-master" | "wifi2" | "wifi5" => "/api/wifi/status",
        "guest" => "/api/wifi/guest",
        "charge" => "/api/device/charge-control",
        "fast-boot" => "/api/device/fast-boot",
        "auto-sleep" => "/api/device/auto-sleep",
        "ttl" => "/api/router/ttl",
        "oos" => "/api/modem/oos-policy",
        "watchdog" => "/api/modem/conn-watchdog",
        "tailscale-config" => "/api/tailscale/status",
        _ => return None,
    })
}
pub fn reads(id: &str) -> Option<Vec<Read>> {
    let path = endpoint(id)?;
    let mut list = vec![Read::get("settings", path)];
    if id == "charge" {
        list.push(Read::get("ext_battery", crate::power_ext::EXT_PATH));
    }
    Some(list)
}
pub fn page(id: &str, readings: &Data) -> Page {
    let mut p = Page::default();
    let d = data(readings, "settings");
    match id {
        "wifi-master" => {
            p.fields.push(Field::choice(
                "wifi_onoff",
                crate::i18n::tr("Wi-Fi 总开关"),
                &d["wifi_onoff"],
                ON,
            ));
            p.fields.push(Field::choice(
                "wifi6_switch",
                "Wi-Fi 7",
                &d["wifi6_switch"],
                ON,
            ));
            let band_state = |radio_key: &str, ssid_key: &str| -> Value {
                if d["wifi_onoff"] == "0" || d[radio_key] == "1" {
                    json!(crate::i18n::tr("已关闭"))
                } else {
                    let ssid = text(&d[ssid_key]);
                    if ssid.is_empty() {
                        json!(crate::i18n::tr("已开启"))
                    } else {
                        json!(ssid)
                    }
                }
            };
            p.row(
                crate::i18n::tr("2.4 GHz 热点"),
                &band_state("radio2_disabled", "ssid_2g"),
            );
            p.row(
                crate::i18n::tr("5 GHz 热点"),
                &band_state("radio5_disabled", "ssid_5g"),
            );
            p.row(crate::i18n::tr("连接数量"), &d["clients_total"]);
            p.note = crate::i18n::tr(
                "总开关与 Wi-Fi 7 同时作用于 2.4 GHz 和 5 GHz 热点。各频段名称、密码和信道请在对应热点页设置。",
            )
            .into();
        }
        "wifi2" | "wifi5" => {
            let band = if id == "wifi2" { "2g" } else { "5g" };
            let radio = if id == "wifi2" {
                "radio2_disabled"
            } else {
                "radio5_disabled"
            };
            p.fields.push(Field::choice(
                radio,
                if id == "wifi2" {
                    crate::i18n::tr("2.4 GHz 开关")
                } else {
                    crate::i18n::tr("5 GHz 开关")
                },
                &d[radio],
                DISABLED,
            ));
            for (key, label) in [
                ("ssid", crate::i18n::tr("网络名称")),
                ("encryption", crate::i18n::tr("安全方式")),
                ("key", crate::i18n::tr("新密码")),
                ("channel", crate::i18n::tr("信道")),
                ("htmode", crate::i18n::tr("带宽")),
                ("txpower", crate::i18n::tr("发射功率 %")),
                ("hidden", crate::i18n::tr("隐藏网络名称")),
            ] {
                let setting = key;
                let key = format!("{key}_{band}");
                let field = match setting {
                    "encryption" => Field::choice(&key, label, &d[&key], ENC),
                    "key" => Field::password(&key, label, d.is_object()),
                    "hidden" => Field::choice(&key, label, &d[&key], ON),
                    "txpower" => Field::choice(
                        &key,
                        label,
                        &d[&key],
                        &[("40", "40%"), ("80", "80%"), ("100", "100%")],
                    ),
                    "htmode" => {
                        let current = text(&d[&key]);
                        let prefix = ["EHT", "HE", "VHT", "HT"]
                            .into_iter()
                            .find(|prefix| current.starts_with(prefix))
                            .unwrap_or(if d["wifi6_switch"] == "0" {
                                if band == "2g" { "HT" } else { "VHT" }
                            } else {
                                "EHT"
                            });
                        let widths = if band == "2g" {
                            &[20, 40][..]
                        } else {
                            &[20, 40, 80, 160][..]
                        };
                        let normalized = if current.eq_ignore_ascii_case("auto") {
                            json!("Auto")
                        } else {
                            d[&key].clone()
                        };
                        let mut choices =
                            vec![("Auto".to_string(), crate::i18n::tr("自动").to_string())];
                        choices.extend(
                            widths
                                .iter()
                                .map(|width| (format!("{prefix}{width}"), format!("{width} MHz"))),
                        );
                        let choices: Vec<_> = choices
                            .iter()
                            .map(|(key, label)| (key.as_str(), label.as_str()))
                            .collect();
                        Field::choice(&key, label, &normalized, &choices)
                    }
                    "channel" => {
                        let channels = if band == "2g" {
                            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
                        } else {
                            vec![
                                36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124,
                                128, 132, 136, 140, 149, 153, 157, 161, 165,
                            ]
                        };
                        let current = if text(&d[&key]).eq_ignore_ascii_case("auto") {
                            json!("0")
                        } else {
                            d[&key].clone()
                        };
                        let mut field = Field::choice(
                            &key,
                            label,
                            &current,
                            &[("0", crate::i18n::tr("自动"))],
                        );
                        for channel in channels {
                            let value = channel.to_string();
                            if !field.choices.iter().any(|c| c.value == value) {
                                field.choices.push(Choice {
                                    label: value.clone(),
                                    value,
                                });
                            }
                        }
                        field
                    }
                    _ => {
                        let mut field = Field::text(&key, label, &d[&key]);
                        field.required = true;
                        field.max = 32;
                        field
                    }
                };
                p.fields.push(field);
            }
            p.row(
                crate::i18n::tr("实际信道"),
                &d[format!("actual_channel_{band}")],
            );
            p.row(crate::i18n::tr("连接数量"), &d[format!("clients_{band}")]);
            p.note = crate::i18n::tr("只保存修改过的字段。密码留空保留现有密码。").into();
        }
        "guest" => {
            let guest_disabled = if !d["disabled"].is_null() {
                d["disabled"].clone()
            } else if !d["disabled_2g"].is_null() || !d["disabled_5g"].is_null() {
                json!(if d["disabled_2g"] == "0" || d["disabled_5g"] == "0" {
                    "0"
                } else {
                    "1"
                })
            } else {
                Value::Null
            };
            p.fields.push(Field::choice(
                "guest_disabled",
                crate::i18n::tr("访客网络"),
                &guest_disabled,
                DISABLED,
            ));
            for (key, label) in [
                ("ssid", crate::i18n::tr("网络名称")),
                ("encryption", crate::i18n::tr("安全方式")),
                ("key", crate::i18n::tr("新密码")),
                ("hidden", crate::i18n::tr("隐藏名称")),
                ("isolate", crate::i18n::tr("隔离访客")),
            ] {
                let wire = format!("guest_{key}");
                p.fields.push(match key {
                    "ssid" => {
                        let mut f = Field::text(&wire, label, &d[key]);
                        f.required = true;
                        f.max = 32;
                        f
                    }
                    "key" => Field::password(&wire, label, d.is_object()),
                    "encryption" => Field::choice(&wire, label, &d[key], ENC),
                    _ => Field::choice(&wire, label, &d[key], ON),
                });
            }
            p.fields.push(Field::choice(
                "guest_active_time",
                crate::i18n::tr("访客访问时限"),
                &d["guest_active_time"],
                &[
                    ("0", crate::i18n::tr("不限时")),
                    ("30", crate::i18n::tr("30 分钟")),
                    ("60", crate::i18n::tr("1 小时")),
                    ("120", crate::i18n::tr("2 小时")),
                    ("240", crate::i18n::tr("4 小时")),
                    ("480", crate::i18n::tr("8 小时")),
                    ("720", crate::i18n::tr("12 小时")),
                    ("1440", crate::i18n::tr("24 小时")),
                ],
            ));
            p.row(
                crate::i18n::tr("剩余访问时间 / 秒"),
                &d["remaining_seconds"],
            );
            p.note = crate::i18n::tr("同时开启或关闭 2.4 GHz 与 5 GHz 访客网络。").into();
        }
        "charge" => {
            if crate::power_ext::has_ext(readings) {
                crate::power_ext::populate_page(&mut p, readings, false);
                return p;
            }
            p.fields = vec![
                Field::boolean(
                    "charge_limit_enabled",
                    crate::i18n::tr("限制充电上限"),
                    &d["charge_limit_enabled"],
                ),
                Field::number(
                    "charge_limit",
                    crate::i18n::tr("停止充电电量 %"),
                    &d["charge_limit"],
                    50,
                    100,
                ),
                Field::number(
                    "hysteresis",
                    crate::i18n::tr("恢复充电回差 %"),
                    &d["hysteresis"],
                    1,
                    20,
                ),
                Field::boolean(
                    "charging_stopped",
                    crate::i18n::tr("直供电模式"),
                    &d["charging_stopped"],
                ),
            ];
            p.row(crate::i18n::tr("当前电量 %"), &d["capacity"]);
            let bat_st = match d["battery_status"].as_str() {
                Some("Charging") => serde_json::json!(crate::i18n::tr("充电中")),
                Some("Discharging") => serde_json::json!(crate::i18n::tr("放电中")),
                Some("Full") => serde_json::json!(crate::i18n::tr("已充满")),
                Some("Not charging") => serde_json::json!(crate::i18n::tr("未充电")),
                _ => d["battery_status"].clone(),
            };
            p.row(crate::i18n::tr("电池状态"), &bat_st);
            p.note =
                crate::i18n::tr("直供电会停止电池充电，并覆盖自动充电策略；关闭后恢复充电上限管理。充电回差用于避免频繁启停。").into();
        }
        "fast-boot" => p.fields.push(Field::choice(
            "fast_boot",
            crate::i18n::tr("快速启动"),
            &d["fast_boot"],
            ON,
        )),
        "auto-sleep" => {
            p.fields.push(Field::boolean(
                "enabled",
                crate::i18n::tr("整机自动休眠"),
                &d["enabled"],
            ));
            let mut f = Field::number(
                "timeout",
                crate::i18n::tr("无客户端等待时间 / 分钟"),
                &d["timeout"],
                1,
                1440,
            );
            f.wire = Wire::String;
            p.fields.push(f);
            let slp_st = match d["status"].as_str() {
                Some("active" | "running") => serde_json::json!(crate::i18n::tr("运行中")),
                Some("idle" | "monitoring") => serde_json::json!(crate::i18n::tr("监测待命")),
                Some("sleeping") => serde_json::json!(crate::i18n::tr("休眠中")),
                Some("disabled" | "stopped" | "off") => serde_json::json!(crate::i18n::tr("已停用")),
                _ => d["status"].clone(),
            };
            p.row(crate::i18n::tr("休眠状态"), &slp_st);
        }
        "ttl" => {
            p.fields = vec![
                Field::boolean("enabled", crate::i18n::tr("自定义跳数"), &d["enabled"]),
                Field::number("ipv4_ttl", "IPv4 TTL", &d["ipv4_ttl"], 1, 255),
                Field::number(
                    "ipv6_hop_limit",
                    "IPv6 跳数限制",
                    &d["ipv6_hop_limit"],
                    1,
                    255,
                ),
            ];
            p.row(crate::i18n::tr("规则是否生效"), &d["active"]);
            p.note = crate::i18n::tr("仅作用于蜂窝软件转发路径，硬件加速流量可能绕过。").into();
        }
        "oos" => {
            p.fields = vec![
                Field::boolean("enabled", crate::i18n::tr("无服务省电"), &d["enabled"]),
                Field::number(
                    "grace_min",
                    crate::i18n::tr("等待时间 / 分钟"),
                    &d["grace_min"],
                    1,
                    240,
                ),
                Field::number(
                    "probe_every_min",
                    crate::i18n::tr("搜索间隔 / 分钟"),
                    &d["probe_every_min"],
                    1,
                    240,
                ),
                Field::number(
                    "probe_window_min",
                    crate::i18n::tr("搜索窗口 / 分钟"),
                    &d["probe_window_min"],
                    1,
                    30,
                ),
            ];
            let oos_st = match d["status"]["state"].as_str() {
                Some("idle") => serde_json::json!(crate::i18n::tr("空闲待命")),
                Some("active" | "monitoring" | "watching") => serde_json::json!(crate::i18n::tr("监测中")),
                Some("probing" | "searching") => serde_json::json!(crate::i18n::tr("搜索探测中")),
                Some("sleeping" | "quiet" | "paused") => serde_json::json!(crate::i18n::tr("省电静默中")),
                Some("recovering") => serde_json::json!(crate::i18n::tr("正在恢复")),
                Some("disabled" | "off") => serde_json::json!(crate::i18n::tr("已停用")),
                _ => d["status"]["state"].clone(),
            };
            p.row(crate::i18n::tr("策略状态"), &oos_st);
        }
        "watchdog" => {
            p.fields = vec![
                Field::boolean("enabled", crate::i18n::tr("断网自动恢复"), &d["enabled"]),
                Field::boolean(
                    "allow_reboot",
                    crate::i18n::tr("允许最终重启恢复"),
                    &d["allow_reboot"],
                ),
            ];
            let ps_zh = match d["status"]["probe_source"].as_str() {
                Some("none") => serde_json::json!(crate::i18n::tr("未启用")),
                Some("gateway") => serde_json::json!(crate::i18n::tr("默认网关")),
                Some("dns") => serde_json::json!(crate::i18n::tr("DNS 探测")),
                Some("custom") => serde_json::json!(crate::i18n::tr("自定义目标")),
                _ => d["status"]["probe_source"].clone(),
            };
            let wd_st = match d["status"]["state"].as_str() {
                Some("idle") => serde_json::json!(crate::i18n::tr("空闲待命")),
                Some("active" | "monitoring" | "watching") => serde_json::json!(crate::i18n::tr("监测中")),
                Some("probing" | "searching") => serde_json::json!(crate::i18n::tr("探测中")),
                Some("recovering") => serde_json::json!(crate::i18n::tr("正在恢复")),
                Some("disabled" | "off") => serde_json::json!(crate::i18n::tr("已停用")),
                _ => d["status"]["state"].clone(),
            };
            p.row(crate::i18n::tr("探测来源"), &ps_zh);
            p.row(crate::i18n::tr("恢复状态"), &wd_st);
        }
        "tailscale-config" => {
            let mut idle = Field::choice(
                "idle_timeout_mins",
                crate::i18n::tr("无设备自动暂停"),
                &d["idle_timeout_mins"],
                &[
                    ("0", crate::i18n::tr("关闭（常驻）")),
                    ("5", crate::i18n::tr("5 分钟")),
                    ("10", crate::i18n::tr("10 分钟")),
                    ("15", crate::i18n::tr("15 分钟")),
                    ("30", crate::i18n::tr("30 分钟")),
                    ("60", crate::i18n::tr("60 分钟")),
                ],
            );
            idle.wire = Wire::Integer;
            p.fields = vec![
                Field::text("hostname", crate::i18n::tr("节点名称"), &d["hostname"]),
                idle,
                Field::boolean(
                    "hold_wakelock",
                    crate::i18n::tr("保持设备唤醒"),
                    &d["hold_wakelock"],
                ),
                Field::boolean("tailscale_ssh", "Tailscale SSH", &d["tailscale_ssh"]),
                Field::boolean(
                    "accept_routes",
                    crate::i18n::tr("接收远端子网路由"),
                    &d["accept_routes"],
                ),
            ];
            if d["gateway_mode"] == true {
                p.fields.push(Field::boolean(
                    "accept_dns",
                    crate::i18n::tr("接收 Tailscale DNS"),
                    &d["accept_dns"],
                ));
                let mut exit = Field::text(
                    "exit_node",
                    crate::i18n::tr("退出节点 IP（留空关闭）"),
                    &d["exit_node"],
                );
                exit.max = 45;
                p.fields.push(exit);
            }
            let mut routes = Field::text(
                "advertise_routes",
                crate::i18n::tr("此设备发布的子网"),
                &d["advertise_routes"]
                    .as_array()
                    .map(|v| json!(v.iter().map(text).collect::<Vec<_>>().join(",")))
                    .unwrap_or(Value::Null),
            );
            routes.wire = Wire::Strings;
            routes.multiline = true;
            p.fields.push(routes);
            p.note = crate::i18n::tr(
                "发布的路由需在 Tailscale 管理端批准。DNS 与退出节点作用于路由器，热点转发范围保持原配置。",
            )
            .into();
        }
        _ => return p,
    }
    let warning = match id {
        "wifi-master" | "wifi2" | "wifi5" | "guest" => {
            crate::i18n::tr("应用后热点可能重启，已连接设备需要重新连接。开放网络不要求密码。")
        }
        "auto-sleep" => crate::i18n::tr("没有热点客户端时可能进入整机休眠，需要机身电源键唤醒。"),
        "watchdog" => crate::i18n::tr("更改会影响断网恢复；允许重启时设备可能自动重启。"),
        "tailscale-config" => crate::i18n::tr("会调整此节点的远程连接设置，可能影响现有连接。"),
        _ => crate::i18n::tr("将保存这些设置到设备。"),
    };
    let mut action = Action::new("save", crate::i18n::tr("保存设置"), warning);
    action.enabled = d.is_object();
    p.actions.push(action);
    p
}
pub fn plan(id: &str, action: &str, p: &Page, readings: &Data) -> Result<Plan> {
    if id == "charge" && crate::power_ext::has_ext(readings) {
        return crate::power_ext::plan(action, p, readings);
    }
    ensure!(action == "save", "{}", crate::i18n::tr("未知操作。"));
    let d = data(readings, "settings");
    ensure!(d.is_object(), "{}", crate::i18n::tr("请先读取设备设置。"));
    let keys = p.fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>();
    let body = p.changed(&keys)?;
    ensure!(
        body.as_object().is_some_and(|o| !o.is_empty()),
        "{}",
        crate::i18n::tr("没有需要保存的更改。")
    );
    let path = match id {
        "wifi-master" => "/api/wifi/settings/async",
        "wifi2" | "wifi5" | "guest" => {
            let (ssid, key, enc) = if id == "guest" {
                (
                    "guest_ssid".into(),
                    "guest_key".into(),
                    "guest_encryption".into(),
                )
            } else {
                let suffix = if id == "wifi2" { "2g" } else { "5g" };
                (
                    format!("ssid_{suffix}"),
                    format!("key_{suffix}"),
                    format!("encryption_{suffix}"),
                )
            };
            for k in [&ssid, &key] {
                if let Some(v) = body.get(k).and_then(Value::as_str) {
                    ensure!(
                        !v.chars().any(char::is_control),
                        "{}",
                        crate::i18n::tr("设备无法保存输入中的特殊字符，请修改网络名称或密码。")
                    );
                }
            }
            let encryption = p.field(&enc)?.value.as_str();
            let password = p.field(&key)?.value.as_str();
            if !password.is_empty() {
                ensure!(
                    ((8..=63).contains(&password.len())
                        && password.bytes().all(|c| (32..=126).contains(&c)))
                        || (!encryption.contains("sae")
                            && password.len() == 64
                            && password.bytes().all(|c| c.is_ascii_hexdigit())),
                    "{}",
                    crate::i18n::tr(
                        "密码需要 8–63 个可打印字符；非 WPA3 也可使用 64 位十六进制密钥。"
                    )
                );
            }
            let stored = if id == "guest" { &d["key"] } else { &d[&key] };
            ensure!(
                encryption == "none"
                    || !password.is_empty()
                    || stored.as_str().is_some_and(|s| !s.is_empty()),
                "{}",
                crate::i18n::tr("加密网络需要密码。")
            );
            if id == "wifi5" && (p.field("channel_5g")?.dirty() || p.field("htmode_5g")?.dirty()) {
                let ch = p.field("channel_5g")?.value.parse::<u32>().unwrap_or(0);
                let width = p
                    .field("htmode_5g")?
                    .value
                    .trim_start_matches(|c: char| c.is_ascii_alphabetic());
                ensure!(
                    !(ch == 165 && !["", "20"].contains(&width)
                        || ch >= 149 && width == "160"
                        || (132..149).contains(&ch) && ["80", "160"].contains(&width)),
                    "{}",
                    crate::i18n::tr("所选信道不支持该带宽。")
                );
            }
            if id == "guest" {
                "/api/wifi/guest/async"
            } else {
                "/api/wifi/settings/async"
            }
        }
        "tailscale-config" => {
            if let Some(routes) = body["advertise_routes"].as_array() {
                for route in routes {
                    ensure!(
                        route
                            .as_str()
                            .is_some_and(|s| s.parse::<ipnet::IpNet>().is_ok()),
                        "{}",
                        crate::i18n::tr("子网需使用 CIDR，例如 10.20.0.0/24。")
                    );
                }
            }
            "/api/tailscale/config"
        }
        _ => endpoint(id)
            .ok_or_else(|| anyhow::anyhow!("{}", crate::i18n::tr("此设置尚不可用。")))?,
    };
    Ok(Plan::one(Method::PUT, path, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_fields_keep_wire_types_and_do_not_overwrite_unknown_settings() {
        let readings = Data::from([(
            "settings".into(),
            Ok(
                json!({"charge_limit_enabled":true,"charge_limit":80,"hysteresis":5,"charging_stopped":false}),
            ),
        )]);
        let mut p = page("charge", &readings);
        assert!(plan("charge", "save", &p, &readings).is_err());
        p.fields
            .iter_mut()
            .find(|f| f.key == "charge_limit")
            .unwrap()
            .value = "85".into();
        let request = plan("charge", "save", &p, &readings)
            .unwrap()
            .requests
            .remove(0);
        assert_eq!(request.body, Some(json!({"charge_limit":85})));
        let missing = Data::new();
        let p = page("charge", &missing);
        assert!(!p.actions[0].enabled);
        assert!(plan("charge", "save", &p, &missing).is_err());
    }
    #[test]
    fn wifi_password_is_blank_and_unsafe_changes_are_refused() {
        let readings = Data::from([(
            "settings".into(),
            Ok(
                json!({"ssid_2g":"Example","key_2g":"existing-test-password","encryption_2g":"psk2+ccmp"}),
            ),
        )]);
        let mut p = page("wifi2", &readings);
        assert!(p.field("key_2g").unwrap().value.is_empty());
        p.fields
            .iter_mut()
            .find(|f| f.key == "ssid_2g")
            .unwrap()
            .value = "New Example".into();
        assert_eq!(
            plan("wifi2", "save", &p, &readings).unwrap().requests[0].body,
            Some(json!({"ssid_2g":"New Example"}))
        );
        p.fields
            .iter_mut()
            .find(|f| f.key == "ssid_2g")
            .unwrap()
            .value = "Guest's $ Wi-Fi".into();
        assert_eq!(
            plan("wifi2", "save", &p, &readings).unwrap().requests[0].body,
            Some(json!({"ssid_2g":"Guest's $ Wi-Fi"}))
        );
        p.fields
            .iter_mut()
            .find(|f| f.key == "key_2g")
            .unwrap()
            .value = "Test'$\\&-only".into();
        assert!(plan("wifi2", "save", &p, &readings).is_ok());
        p.fields
            .iter_mut()
            .find(|f| f.key == "ssid_2g")
            .unwrap()
            .value = "line\nbreak".into();
        assert!(plan("wifi2", "save", &p, &readings).is_err());
    }
}
