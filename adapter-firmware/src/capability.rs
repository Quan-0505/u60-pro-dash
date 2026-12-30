use crate::stock;
use serde::Serialize;
use serde_json::Value;

pub const MANIFEST_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum Profile {
    #[serde(rename = "5.15")]
    Stock515,
    #[serde(rename = "7.3.9")]
    Mwrt739,
    #[serde(rename = "mock")]
    Mock,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Local,
    /// Existing 6060 handler, still subject to authentication and action guards.
    Agent,
    /// Needs an affirmative reply from this batch before enabling controls.
    Probe,
    /// Normalized telemetry only. No 6060 route is implied.
    ReadOnly,
    /// Live sample timeline available offline.
    Simulated,
    /// The offline UI has a static catalog entry only.
    Catalog,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    Local,
    Wifi,
    Mobile,
    Radio,
    Carriers,
    CellControl,
    Stc,
    Sim,
    Esim,
    Mesh,
    Proxy,
    Sms,
    Power,
    Charge,
    PowerControl,
    Modes,
    Health,
    System,
    Voice,
    Router,
    Upnp,
    Qos,
    Vpn,
    Domain,
    Dns,
    Traffic,
    Usage,
}

use Capability::*;

pub const PAGES: &[(Capability, &[&str])] = &[
    (Local, &["screen-prefs", "screen-lock", "history"]),
    (
        Wifi,
        &["wifi-master", "wifi2", "wifi5", "guest", "wifi-share"],
    ),
    (
        Mobile,
        &[
            "mobile-data",
            "network-mode",
            "operators",
            "apn",
            "oos",
            "watchdog",
            "ttl",
        ],
    ),
    (Radio, &["signal-live"]),
    (Carriers, &["carriers"]),
    (
        CellControl,
        &[
            "nr-bands",
            "lte-bands",
            "nr-lock",
            "lte-lock",
            "neighbors",
            "signal-test",
        ],
    ),
    (Stc, &["stc"]),
    (
        Sim,
        &[
            "sim-info",
            "sim-verify",
            "sim-pin",
            "sim-change-pin",
            "sim-network-unlock",
        ],
    ),
    (Esim, &["esim-profiles", "esim-download", "esim-receipts"]),
    (
        Mesh,
        &[
            "tailscale-service",
            "tailscale-config",
            "tailscale-network",
            "tailscale-version",
            "wireguard",
        ],
    ),
    (Proxy, &["proxy-service", "proxy-groups"]),
    (
        Sms,
        &[
            "sms-inbox",
            "sms-compose",
            "sms-storage",
            "sms-forward",
            "sms-forward-log",
        ],
    ),
    (Power, &["battery-details"]),
    (Charge, &["charge"]),
    (PowerControl, &["fast-boot", "auto-sleep", "usb"]),
    (Modes, &["power-save", "quick-controls", "mobile-modes"]),
    (Health, &["resources"]),
    (
        System,
        &[
            "https",
            "account",
            "processes",
            "speedtest",
            "lan-test",
            "at-terminal",
            "device-info",
            "reboot",
            "factory-reset",
            "backup",
            "agent-update",
            "scheduler",
            "live-activity",
        ],
    ),
    (Voice, &["phone", "ussd", "stk"]),
    (
        Router,
        &["clients", "lan", "wan", "firewall", "nat", "dmz", "ports"],
    ),
    (Upnp, &["upnp"]),
    (Qos, &["qos"]),
    (Vpn, &["vpn"]),
    (Domain, &["domain"]),
    (Dns, &["dns-config", "doh", "dns-cache"]),
    (Traffic, &["traffic"]),
    (Usage, &["usage"]),
];

impl Capability {
    pub fn for_page(id: &str) -> Option<Self> {
        PAGES
            .iter()
            .find(|(_, pages)| pages.contains(&id))
            .map(|(cap, _)| *cap)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    Unsupported,
    Missing,
    Invalid,
}

/// A failed read is not evidence that a particular firmware lacks a feature.
#[derive(Clone, Copy)]
pub enum Reading<'a> {
    Value(&'a Value),
    Unsupported,
    Missing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decision {
    pub access: Access,
    pub reason: Option<Reason>,
    pub(crate) vpn: u8,
}

impl Decision {
    pub(crate) fn allow(access: Access) -> Self {
        Self {
            access,
            reason: None,
            vpn: 0,
        }
    }
    pub(crate) fn deny(reason: Reason) -> Self {
        Self {
            access: Access::Unavailable,
            reason: Some(reason),
            vpn: 0,
        }
    }

    pub fn allows_agent(&self) -> bool {
        self.access == Access::Agent
    }

    pub fn vpn_field(&self, key: &str) -> bool {
        stock::VPN_KEYS
            .iter()
            .position(|&k| k == key)
            .is_some_and(|i| self.vpn & (1 << i) != 0)
    }

    pub fn sip_only(&self) -> bool {
        self.vpn.count_ones() == 1 && self.vpn_field("alg_sip_enable")
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CapabilitySet {
    pub profile: Profile,
}

impl CapabilitySet {
    pub const fn new(profile: Profile) -> Self {
        Self { profile }
    }

    pub fn uses_agent(self) -> bool {
        self.profile == Profile::Stock515
    }

    pub fn access(self, capability: Capability) -> Access {
        match (self.profile, capability) {
            (_, Local) => Access::Local,
            (Profile::Mock, Radio | Traffic | Health | Power | Modes) => Access::Simulated,
            (Profile::Mock, _) => Access::Catalog,
            (Profile::Mwrt739, Radio | Traffic | Health | Power) => Access::ReadOnly,
            (Profile::Mwrt739, _) => Access::Unavailable,
            (Profile::Stock515, Stc | Upnp | Qos | Vpn | Domain) => Access::Probe,
            (
                Profile::Stock515,
                Wifi | Mobile | Radio | Carriers | CellControl | Sim | Esim | Mesh | Proxy | Sms
                | Power | Charge | PowerControl | Modes | Health | System | Voice | Router | Dns
                | Traffic | Usage,
            ) => Access::Agent,
        }
    }

    pub fn resolve<'a>(self, id: &str, read: impl Fn(&str) -> Reading<'a>) -> Decision {
        let Some(capability) = Capability::for_page(id) else {
            return Decision::deny(Reason::Unsupported);
        };
        match self.access(capability) {
            Access::Probe => stock::probe(capability, read),
            Access::Unavailable => Decision::deny(Reason::Unsupported),
            access => Decision::allow(access),
        }
    }

    pub fn charge_extension(self, ext: &Value) -> bool {
        self.access(Charge) == Access::Agent && stock::charge_extension(ext)
    }

    pub fn operating_field(self, operating: &Value, key: &str) -> bool {
        self.access(Modes) == Access::Agent
            && match key {
                "profile" => operating["performance"]["supported"] == true,
                "bandwidth" => operating["bandwidth"]["supported"] == true,
                "airplane" => operating["airplane"]["enabled"].is_boolean(),
                _ => false,
            }
    }
}
