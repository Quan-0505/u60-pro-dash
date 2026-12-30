use crate::{Access, Capability, CapabilitySet, Decision, DeviceAdapter, Profile, Reading, Reason};
use core_protocol::telemetry::{RadioState, Snapshot, Traffic};
use serde_json::Value;

/// Borrow the six already freshness-checked 6060 topics without copying the SSE cache.
pub struct Stock515<'a> {
    pub operating: Option<&'a Value>,
    pub signal: &'a Value,
    pub traffic: &'a Value,
    pub health: &'a Value,
    pub battery: &'a Value,
    pub charger: &'a Value,
}

impl DeviceAdapter for Stock515<'_> {
    const CAPABILITIES: CapabilitySet = CapabilitySet::new(Profile::Stock515);

    fn snapshot(&self) -> Snapshot {
        Snapshot::read(
            self.operating,
            self.signal,
            self.traffic,
            self.health,
            self.battery,
            self.charger,
        )
    }
}

impl Stock515<'_> {
    pub fn traffic(operating: Option<&Value>, traffic: &Value) -> Traffic {
        Traffic::read(traffic, RadioState::read(operating))
    }
}

pub const STC_KEYS: [(&str, &str); 4] = [
    ("stc_lte_collect_timer", "lte_collect_timer"),
    ("stc_nrsa_collect_timer", "nrsa_collect_timer"),
    ("stc_lte_white_list_num_max", "lte_whitelist_max"),
    ("stc_nrsa_white_list_num_max", "nrsa_whitelist_max"),
];
pub const UPNP_KEYS: [&str; 3] = ["upnp_switch", "enable_upnp", "enable"];
pub const VPN_KEYS: [&str; 4] = [
    "l2tp_passthrough",
    "pptp_passthrough",
    "ipsec_passthrough",
    "alg_sip_enable",
];

pub(crate) fn charge_extension(ext: &Value) -> bool {
    supported(ext)
        && ext["charge_limit"].is_boolean()
        && ext["charge_val"]
            .as_i64()
            .is_some_and(|v| (10..=100).contains(&v))
}

pub fn charge_mode(ext: &Value) -> &'static str {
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

/// Accept only wire values whose on/off meaning is known to the form encoder.
pub fn switch(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(flag) => Some(*flag),
        Value::Number(n) => match n.as_u64() {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        },
        Value::String(s) => match s.as_str() {
            "true" | "1" | "on" | "enable" | "enabled" => Some(true),
            "false" | "0" | "off" | "disable" | "disabled" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn toggle(value: &Value) -> bool {
    switch(value).is_some()
}

fn supported(raw: &Value) -> bool {
    raw.get("supported").is_none_or(|v| switch(v) == Some(true))
}

fn object(reading: Reading<'_>) -> Result<&Value, Reason> {
    match reading {
        Reading::Unsupported => Err(Reason::Unsupported),
        Reading::Missing => Err(Reason::Missing),
        Reading::Value(v) if switch(&v["supported"]) == Some(false) => Err(Reason::Unsupported),
        Reading::Value(v) if v.is_object() && supported(v) => Ok(v),
        _ => Err(Reason::Invalid),
    }
}

pub(crate) fn probe<'a>(cap: Capability, read: impl Fn(&str) -> Reading<'a>) -> Decision {
    let mut decision = Decision::allow(Access::Agent);
    let result = match cap {
        Capability::Stc => {
            let params = object(read("params"));
            let status = object(read("status"));
            match (params, status) {
                (Err(Reason::Unsupported), _) | (_, Err(Reason::Unsupported)) => {
                    Err(Reason::Unsupported)
                }
                (Err(r), _) | (_, Err(r)) => Err(r),
                (Ok(p), Ok(s)) => Ok(STC_KEYS.iter().all(|&(key, alias)| {
                    let value = if p[key].is_null() { &p[alias] } else { &p[key] };
                    value
                        .as_u64()
                        .or_else(|| value.as_str()?.parse().ok())
                        .is_some_and(|v| v <= i32::MAX as u64)
                }) && (toggle(&s["stc_enable"])
                    || toggle(&s["status"])
                    || toggle(&p["stc_enable"]))),
            }
        }
        Capability::Domain => object(read("rules")).and_then(|d| {
            if d.as_object().is_some_and(|o| o.is_empty()) {
                Err(Reason::Unsupported)
            } else {
                Ok(d["rule_list"].is_array() || toggle(&d["enable"]))
            }
        }),
        Capability::Upnp => object(read("settings")).map(|d| {
            UPNP_KEYS
                .iter()
                .map(|&key| &d[key])
                .find(|v| !v.is_null())
                .is_some_and(toggle)
        }),
        Capability::Qos => object(read("settings")).map(|d| toggle(&d["qos_switch"])),
        Capability::Vpn => object(read("settings")).map(|d| {
            for (i, &key) in VPN_KEYS.iter().enumerate() {
                if toggle(&d[key]) {
                    decision.vpn |= 1 << i;
                }
            }
            decision.vpn != 0
        }),
        _ => Err(Reason::Unsupported),
    };
    match result {
        Ok(true) => decision,
        Ok(false) => Decision::deny(Reason::Invalid),
        Err(reason) => Decision::deny(reason),
    }
}
