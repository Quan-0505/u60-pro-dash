use crate::{CapabilitySet, DeviceAdapter, Profile};
use core_protocol::telemetry::Snapshot;
use serde_json::{Value, json};

/// A deterministic point in the two-minute offline preview, sampled every 2 s.
pub struct Mock {
    wave: f64,
}

impl Mock {
    pub fn at(index: u8) -> Self {
        Self {
            wave: (f64::from(index) / 6.).sin(),
        }
    }

    pub fn frame_count(id: &str) -> Option<u8> {
        match id {
            "quick-controls" | "mobile-modes" | "power-save" => Some(1),
            "resources" | "traffic" | "signal-live" | "battery-details" => Some(61),
            _ => None,
        }
    }

    fn operating(&self) -> Value {
        json!({
            "airplane":{"enabled":false}, "bandwidth":{"supported":true,"mode":"normal"}, "rail":{"active":false},
            "performance":{"supported":true,"available":["balanced","performance","saving"],"requested":null,
                           "effective":"balanced","applied":true,"thermal_limited":false}
        })
    }

    fn cpu(&self) -> Value {
        json!({"overall":28.+self.wave*12.,"cores":[18.,32.,49.,16.]})
    }

    fn thermal(&self) -> Value {
        json!({"sensors":[{"name":"CPU","temperature_c":41.+self.wave*2.},{"name":"Modem","temperature_c":38.}]})
    }

    fn traffic(&self) -> Value {
        json!({"real_rx_speed":(45.+self.wave*25.)*125000.,"real_tx_speed":(8.+self.wave*3.)*125000.,
               "real_rx_bytes":2_300_000_000u64,"real_tx_bytes":180_000_000})
    }

    fn signal(&self) -> Value {
        json!({"network_type":"SA","network_provider":"China Mobile","nr5g_rsrp":-86.+self.wave*5.,
               "lte_rsrp":-96.+self.wave*3.,"nr5g_rsrq":-9,"nr5g_snr":21,"nr5g_rssi":-62,
               "lte_rsrq":-12,"lte_snr":13,"lte_rssi":-70,"nr5g_action_band":"n78",
               "wan_active_band":"B3","nr5g_pci":123,"lte_pci":321,"nr5g_action_channel":627264,
               "wan_active_channel":1650})
    }

    fn battery(&self) -> Value {
        json!({"capacity":80.,"status":"Charging","temperature":310.+self.wave*5.,
               "current_ua":400_000.+self.wave*100_000.,"voltage_uv":4_100_000})
    }

    fn charger(&self) -> Value {
        json!({"charger_connect":1,"charge_status":1,"direct_power_supply_mode":"disable"})
    }

    pub fn readings(&self, id: &str) -> Vec<(&'static str, Value)> {
        match id {
            "quick-controls" | "mobile-modes" | "power-save" => {
                vec![("operating", self.operating())]
            }
            "resources" => vec![
                ("cpu", self.cpu()),
                (
                    "memory",
                    json!({"total_kb":1048576,"used_kb":450000.+self.wave*8000.,"available_kb":598576.-self.wave*8000.}),
                ),
                ("thermal", self.thermal()),
                ("system", json!({"uptime":7200})),
            ],
            "traffic" => vec![
                ("traffic", self.traffic()),
                (
                    "interfaces",
                    json!([{"name":"rmnet0","rx_bytes":2_300_000_000u64,"tx_bytes":180_000_000},
                                      {"name":"bridge0","rx_bytes":170_000_000,"tx_bytes":2_200_000_000u64}]),
                ),
            ],
            "signal-live" => vec![("signal", self.signal())],
            "battery-details" => vec![("battery", self.battery()), ("charger", self.charger())],
            _ => vec![],
        }
    }
}

impl DeviceAdapter for Mock {
    const CAPABILITIES: CapabilitySet = CapabilitySet::new(Profile::Mock);

    fn snapshot(&self) -> Snapshot {
        Snapshot::read(
            Some(&self.operating()),
            &self.signal(),
            &self.traffic(),
            &json!({"cpu":self.cpu(), "thermal":self.thermal()}),
            &self.battery(),
            &self.charger(),
        )
    }
}
