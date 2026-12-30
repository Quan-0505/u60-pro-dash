//! V1 topic envelope and allowlisted status. Rates in bytes/s, temperatures in °C.
use crate::policy::*;
use serde::Serialize;
use serde_json::Value;

#[derive(Serialize)]
pub struct TopicEvent<'a> {
    pub seq: u64,
    pub age_ms: u64,
    pub error: Option<&'a str>,
    pub data: Option<&'a Value>,
}

impl<'a> TopicEvent<'a> {
    pub fn read(value: &'a Value) -> Option<Self> {
        Some(Self {
            seq: value["seq"]
                .as_u64()
                .filter(|seq| *seq <= MAX_SAFE_INTEGER)?,
            age_ms: value["age_ms"].as_u64().unwrap_or(u64::MAX),
            error: match &value["error"] {
                Value::Null => None,
                other => Some(other.as_str().unwrap_or("invalid")),
            },
            data: value.get("data").filter(|v| !v.is_null()),
        })
    }
}

/// Age at delivery. Unchanged values stay valid while the stream remains healthy.
pub fn max_age_ms(topic: &str) -> u64 {
    match topic {
        "traffic" => TRAFFIC_MS,
        "signal" | "health" => SIGNAL_MS,
        "operating" => OPERATING_MS,
        "battery" | "charger" => POWER_MS,
        "clients" => CLIENTS_MS,
        _ => OTHER_MS,
    }
}

pub fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|v| v.is_finite())
}

fn bounded(raw: &Value, min: f64, max: f64) -> Option<f64> {
    number(raw).filter(|n| (min..=max).contains(n))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    Unknown,
    Battery,
    Charging,
    External,
    Bypass,
    Full,
}
impl Power {
    pub fn read(battery: &Value, charger: &Value) -> Self {
        let flag = |value: &Value| match value {
            Value::Bool(v) => Some(*v),
            Value::Number(v) if v.as_u64() == Some(1) => Some(true),
            Value::Number(v) if v.as_u64() == Some(0) => Some(false),
            Value::String(v) => match v.as_str() {
                "1" | "true" | "enable" => Some(true),
                "0" | "false" | "disable" => Some(false),
                _ => None,
            },
            _ => None,
        };
        let connected = flag(&charger["charger_connect"]);
        let bypass = flag(&charger["direct_power_supply_mode"]) == Some(true);
        let status = battery["status"].as_str().unwrap_or("");
        if connected == Some(false) || flag(&charger["otg_powerbank_state"]) == Some(true) {
            return Self::Battery;
        }
        if connected == Some(true) {
            // In bypass mode sysfs can still report Discharging or Charging.
            if bypass {
                return Self::Bypass;
            }
            if status == "Full" {
                return Self::Full;
            }
            return match number(&charger["charge_status"]) {
                Some(1.) => Self::Charging,
                Some(_) => Self::External,
                None if status == "Charging" => Self::Charging,
                None => Self::External,
            };
        }
        // A missing charger sample cannot turn a configured bypass mode into
        // proof of external power. Fall back only to explicit battery states.
        match status {
            "Charging" | "Full" if bypass => Self::Bypass,
            "Charging" => Self::Charging,
            "Full" => Self::Full,
            "Discharging" => Self::Battery,
            _ => Self::Unknown,
        }
    }
    pub fn external(self) -> bool {
        matches!(
            self,
            Self::Charging | Self::External | Self::Bypass | Self::Full
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RadioState {
    Available,
    Airplane,
    Unknown,
}

impl RadioState {
    /// Older agents omit the operating topic. A failed subscribed topic is different.
    pub fn read(operating: Option<&Value>) -> Self {
        match operating.map(|value| value["airplane"]["enabled"].as_bool()) {
            None | Some(Some(false)) => Self::Available,
            Some(Some(true)) => Self::Airplane,
            Some(None) => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
pub struct Radio {
    pub generation: Option<u8>,
    pub rsrp_dbm: Option<f64>,
    pub sinr_db: Option<f64>,
    pub rsrq_db: Option<f64>,
    pub bandwidth_mhz: Option<f64>,
    pub bars: Option<u8>,
}

pub fn no_service(mode: &str) -> bool {
    matches!(
        mode,
        "NO_SERVICE" | "OFFLINE" | "DISCONNECTED" | "SEARCH" | "SEARCHING"
    )
}

fn bars(dbm: f64) -> u8 {
    if dbm >= STRONG_DBM {
        4
    } else if dbm >= GOOD_DBM {
        3
    } else if dbm >= FAIR_DBM {
        2
    } else {
        1
    }
}

impl Radio {
    pub fn read(signal: &Value) -> Self {
        let mode = signal["network_type"].as_str().unwrap_or("");
        if no_service(mode) {
            return Self {
                generation: None,
                rsrp_dbm: None,
                sinr_db: None,
                rsrq_db: None,
                bandwidth_mhz: None,
                bars: Some(0),
            };
        }
        let nr = bounded(&signal["nr5g_rsrp"], MIN_RSRP, MAX_RSRP);
        let lte = bounded(&signal["lte_rsrp"], MIN_RSRP, MAX_RSRP);
        let generation = if nr.is_some() {
            Some(5)
        } else {
            lte.map(|_| 4)
        };
        let (snr, rsrq, bw) = if nr.is_some() {
            ("nr5g_snr", "nr5g_rsrq", "nr5g_bandwidth")
        } else {
            ("lte_snr", "lte_rsrq", "lte_bandwidth")
        };
        let rsrp_dbm = nr.or(lte);
        let bars = rsrp_dbm.map(bars);
        Self {
            generation,
            rsrp_dbm,
            bars,
            sinr_db: bounded(&signal[snr], -30., 60.),
            rsrq_db: bounded(&signal[rsrq], -50., 0.),
            bandwidth_mhz: bounded(&signal[bw], 1., 400.),
        }
    }

    pub fn band_key(self) -> &'static str {
        if self.generation == Some(5) {
            "nr5g_action_band"
        } else {
            "wan_active_band"
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
pub struct Traffic {
    pub rx_bytes_per_second: Option<f64>,
    pub tx_bytes_per_second: Option<f64>,
    pub rx_bytes: Option<f64>,
    pub tx_bytes: Option<f64>,
}

fn speed(current: &Value, legacy: &Value) -> Option<f64> {
    bounded(
        if current.is_null() { legacy } else { current },
        0.,
        MAX_RATE,
    )
}

impl Traffic {
    pub fn read(raw: &Value, state: RadioState) -> Self {
        let data = if state == RadioState::Available {
            raw
        } else {
            &Value::Null
        };
        Self {
            rx_bytes_per_second: speed(&data["real_rx_speed"], &data["rx_speed"]),
            tx_bytes_per_second: speed(&data["real_tx_speed"], &data["tx_speed"]),
            rx_bytes: bounded(&raw["real_rx_bytes"], 0., MAX_SAFE_INTEGER as f64),
            tx_bytes: bounded(&raw["real_tx_bytes"], 0., MAX_SAFE_INTEGER as f64),
        }
    }

    pub fn mbps(self) -> [Option<f64>; 2] {
        [self.rx_bytes_per_second, self.tx_bytes_per_second]
            .map(|rate| rate.map(|value| value / 125_000.0))
    }

    pub fn kbps(self) -> Option<(i32, i32)> {
        let round = |v: f64| (v * 8.0 / 1000.0).round() as i32;
        Some((
            round(self.rx_bytes_per_second?),
            round(self.tx_bytes_per_second?),
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Device {
    pub radio_state: RadioState,
    pub cpu_percent: Option<f64>,
    pub temperature_c: Option<f64>,
}

impl Device {
    pub fn read(state: RadioState, health: &Value, battery: &Value) -> Self {
        let cpu_percent = number(&health["cpu"]["overall"])
            .or_else(|| number(&health["cpu_pct"]))
            .filter(|n| (0.0..=100.0).contains(n));
        let temperature_c = number(&battery["temperature_c"])
            .or_else(|| {
                health["thermal"]["sensors"]
                    .as_array()?
                    .iter()
                    .filter_map(|v| bounded(&v["temperature_c"], -40., 150.))
                    .reduce(f64::max)
            })
            .filter(|n| (-50.0..=110.0).contains(n));
        Self {
            radio_state: state,
            cpu_percent,
            temperature_c,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Snapshot {
    pub version: u8,
    pub device: Device,
    pub radio: Radio,
    pub traffic: Traffic,
    pub power: Power,
    pub battery_percent: Option<f64>,
}

impl Snapshot {
    /// A validated M4 sample contains interval deltas, not total counters or power data.
    pub fn from_observer(sample: &Value) -> Self {
        let flow = &sample["flow"];
        let radio = &sample["radio"];
        let elapsed = flow["elapsed"]
            .as_u64()
            .filter(|dt| (1..=FLOW_SECONDS).contains(dt));
        let rate = |key: &str| {
            if !matches!(&flow["reset"], Value::Bool(false) | Value::Null) {
                return None;
            }
            let bytes = flow["wan"][key]
                .as_u64()
                .filter(|v| *v <= MAX_SAFE_INTEGER)?;
            let speed = bytes as f64 / elapsed? as f64;
            (speed <= MAX_RATE).then_some(speed)
        };
        let mut result = Self {
            version: VERSION,
            device: Device {
                radio_state: RadioState::Unknown,
                cpu_percent: bounded(&flow["cpu"], 0., 100.),
                temperature_c: None,
            },
            radio: Radio::default(),
            traffic: Traffic {
                rx_bytes_per_second: rate("down"),
                tx_bytes_per_second: rate("up"),
                ..Traffic::default()
            },
            power: Power::Unknown,
            battery_percent: None,
        };
        if let (Some(generation @ (4 | 5)), Some(dbm)) = (
            radio["generation"].as_u64(),
            bounded(&radio["dbm"], M4_MIN_RSRP, M4_MAX_RSRP),
        ) {
            result.device.radio_state = RadioState::Available;
            result.radio = Radio {
                generation: Some(generation as u8),
                rsrp_dbm: Some(dbm),
                sinr_db: bounded(&radio["sinr"], M4_MIN_SINR, M4_MAX_SINR),
                rsrq_db: bounded(&radio["rsrq"], M4_MIN_RSRQ, 0.),
                bandwidth_mhz: None,
                bars: Some(bars(dbm)),
            };
        }
        result
    }

    pub fn read(
        operating: Option<&Value>,
        signal: &Value,
        traffic: &Value,
        health: &Value,
        battery: &Value,
        charger: &Value,
    ) -> Self {
        let state = RadioState::read(operating);
        Self {
            version: VERSION,
            device: Device::read(state, health, battery),
            radio: Radio::read(if state == RadioState::Available {
                signal
            } else {
                &Value::Null
            }),
            traffic: Traffic::read(traffic, state),
            power: Power::read(battery, charger),
            battery_percent: bounded(&battery["capacity"], 0., 100.),
        }
    }
}

// PCI and channel numbers are used only to deduplicate carriers.
pub fn aggregate_carriers(signal: &serde_json::Value, primary_band: &str) -> (i32, String, i32) {
    let txt = |v: &serde_json::Value| -> String {
        match v {
            serde_json::Value::String(s) => s.trim().to_string(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => String::new(),
        }
    };
    let mut seen: Vec<(String, String, String, String)> = Vec::new();
    let mut bands: Vec<String> = Vec::new();
    let mut bw_sum: i32 = 0;
    for (rat, list_key, pci_key, ch_key, band_key, bw_key) in [
        (
            "NR",
            "nrca",
            "nr5g_pci",
            "nr5g_action_channel",
            "nr5g_action_band",
            "nr5g_bandwidth",
        ),
        (
            "LTE",
            "lteca",
            "lte_pci",
            "wan_active_channel",
            "wan_active_band",
            "lte_bandwidth",
        ),
    ] {
        let mut entries: Vec<Vec<String>> = txt(&signal[list_key])
            .split(';')
            .filter_map(|row| {
                let cols: Vec<String> = row.split(',').map(|c| c.trim().to_string()).collect();
                (cols.len() >= 5
                    && cols[1] != "0"
                    && !cols[1].is_empty()
                    && !(cols[0] == "0" && cols[3] == "0"))
                    .then_some(cols)
            })
            .collect();
        let p_pci = txt(&signal[pci_key]);
        let p_ch = txt(&signal[ch_key]);
        let p_band = txt(&signal[band_key]);
        let p_bw = number(&signal[bw_key])
            .filter(|v| (1.0..=400.0).contains(v))
            .map(|v| format!("{:.0}", v))
            .unwrap_or_default();
        if !p_pci.is_empty()
            && p_pci != "0"
            && !p_ch.is_empty()
            && p_ch != "0"
            && !p_band.is_empty()
            && !entries.iter().any(|c| c[0] == p_pci && c[3] == p_ch)
        {
            entries.insert(0, vec![p_pci, p_band, "0".into(), p_ch, p_bw]);
        }
        for cols in entries {
            let key = (
                rat.to_string(),
                cols[1].clone(),
                cols[0].clone(),
                cols[3].clone(),
            );
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            bands.push(cols[1].clone());
            if let Ok(bw) = cols[4].parse::<f64>()
                && (1.0..=400.0).contains(&bw)
            {
                bw_sum = bw_sum.saturating_add(bw.round() as i32);
            }
        }
    }
    if bands.len() >= 2 {
        (bands.len() as i32, bands.join("+"), bw_sum)
    } else {
        (bands.len() as i32, primary_band.to_string(), bw_sum)
    }
}
