use crate::{CapabilitySet, DeviceAdapter, Profile};
use core_protocol::telemetry::{Snapshot, max_age_ms, number};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SampleError {
    Failed,
    Timestamp,
    Expired,
}

/// Read-only projection of u60-modemd state. The source also includes identity,
/// WLAN and SMS data. Never retain or serialize the raw object.
pub struct Mwrt739(Snapshot);

impl Mwrt739 {
    pub fn read(raw: &Value, now_s: u64) -> Result<Self, SampleError> {
        if raw["ok"] != true {
            return Err(SampleError::Failed);
        }
        let ts = raw["ts"]
            .as_u64()
            .filter(|&ts| ts > 0)
            .ok_or(SampleError::Timestamp)?;
        let age_ms = now_s
            .checked_sub(ts)
            .ok_or(SampleError::Timestamp)?
            .saturating_mul(1000);
        let fresh = |topic| age_ms <= max_age_ms(topic);
        if !fresh("battery") {
            return Err(SampleError::Expired);
        }

        let airplane = raw["airplane_mode"].as_bool();
        let operating = json!({"airplane":{"enabled":airplane.filter(|_| fresh("operating"))}});
        let registered = raw["modem"]["registered"].as_bool();
        let signal = if !fresh("signal") {
            Value::Null
        } else if registered == Some(false) || raw["rat"] == "无服务" {
            json!({"network_type":"NO_SERVICE"})
        } else if registered == Some(true) {
            let rsrp = number(&raw["rsrp"]);
            let rsrq = number(&raw["rsrq"]);
            let sinr = number(&raw["sinr"]);
            let bw = number(&raw["bandwidth_mhz"]);
            match raw["rat"].as_str() {
                Some("5G" | "5G+" | "5GA" | "5G NSA") => json!({
                    "nr5g_rsrp":rsrp,"nr5g_rsrq":rsrq,"nr5g_snr":sinr,"nr5g_bandwidth":bw
                }),
                Some("4G" | "4G+") => json!({
                    "lte_rsrp":rsrp,"lte_rsrq":rsrq,"lte_snr":sinr,"lte_bandwidth":bw
                }),
                _ => Value::Null,
            }
        } else {
            Value::Null
        };

        let speed = |key: &str| {
            if registered != Some(true) || raw["rat"] == "无服务" {
                return None;
            }
            number(&raw[key]).map(|bits| bits / 8.)
        };
        let traffic = if fresh("traffic") {
            json!({
                "real_rx_speed":speed("rx_bps"), "real_tx_speed":speed("tx_bps"),
                "real_rx_bytes":number(&raw["rx_bytes"]), "real_tx_bytes":number(&raw["tx_bytes"])
            })
        } else {
            Value::Null
        };
        let health = if fresh("health") {
            json!({"cpu_pct":number(&raw["cpu_pct"]),
                   "thermal":{"sensors":[{"temperature_c":number(&raw["temp_cpu_c"])}]}})
        } else {
            Value::Null
        };
        let battery = json!({"capacity":number(&raw["battery_pct"]),
                             "temperature_c":number(&raw["temp_bat_c"])});
        let charger = if raw["otg_out"] == true {
            json!({"otg_powerbank_state":true})
        } else {
            match raw["power_mode"].as_str() {
                Some("direct") => json!({"charger_connect":true,"direct_power_supply_mode":true}),
                Some("charging") => json!({"charger_connect":true,"charge_status":1}),
                Some("battery" | "otg") => json!({"charger_connect":false}),
                _ => Value::Null,
            }
        };
        Ok(Self(Snapshot::read(
            Some(&operating),
            &signal,
            &traffic,
            &health,
            &battery,
            &charger,
        )))
    }
}

impl DeviceAdapter for Mwrt739 {
    const CAPABILITIES: CapabilitySet = CapabilitySet::new(Profile::Mwrt739);
    fn snapshot(&self) -> Snapshot {
        self.0
    }
}
