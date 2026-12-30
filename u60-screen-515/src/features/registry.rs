use super::*;
use Refresh::{Entry, Local, Poll, Stream, Task};
use Route::*;
use screen_engine::registry::{
    Interrupt, Page as ScreenPage, PageSpec, Refresh, Registry, Submission,
};

/// Each family owns all three operations. Route lookup never runs a speculative read.
pub(crate) struct Handler {
    pub(super) reads: fn(&str) -> Option<Vec<Read>>,
    pub(super) page: fn(&str, &Data) -> Page,
    pub(super) plan: Option<fn(&str, &str, &Page, &Data) -> Result<Plan>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Route {
    Preferences,
    Security,
    Mesh,
    Account,
    Feature(&'static Handler),
}

pub(crate) struct Registration {
    pub spec: PageSpec,
    pub route: Route,
}

impl ScreenPage for Registration {
    fn spec(&self) -> &PageSpec {
        &self.spec
    }
}

const fn page(
    id: &'static str,
    category: &'static str,
    route: Route,
    refresh: Refresh,
) -> Registration {
    Registration {
        spec: PageSpec {
            id,
            category,
            refresh,
            topics: &[],
            manual: false,
            submission: Submission::Explicit,
        },
        route,
    }
}

impl Registration {
    const fn topics(mut self, topics: &'static [&'static str]) -> Self {
        self.spec.topics = topics;
        self
    }

    const fn manual(mut self) -> Self {
        self.spec.manual = true;
        self
    }

    const fn on_edit(mut self, action: &'static str, interrupt: Interrupt) -> Self {
        self.spec.submission = Submission::OnEdit(action, interrupt);
        self
    }
}

// The home Wi-Fi tile has its own poller but is never a menu destination or command handler.
static HOME_WIFI: Registration = page("wifi-home", "overview", Feature(&WIFI_SHARE), Poll(30));

pub(super) fn source(id: &str) -> Option<&'static Registration> {
    if id == HOME_WIFI.spec.id {
        Some(&HOME_WIFI)
    } else {
        PAGES.get(id)
    }
}

pub(super) fn handler(id: &str) -> Option<&'static Handler> {
    match source(id)?.route {
        Feature(handler) => Some(handler),
        _ => None,
    }
}

static OPERATING: Handler = Handler {
    reads: operating::reads,
    page: operating::page,
    plan: Some(operating::plan),
};
static SETTINGS: Handler = Handler {
    reads: settings::reads,
    page: settings::page,
    plan: Some(settings::plan),
};
static STATUS: Handler = Handler {
    reads: status::reads,
    page: status::page,
    plan: Some(status::plan),
};
static NETWORK: Handler = Handler {
    reads: network::reads,
    page: network::page,
    plan: Some(network::plan),
};
static LISTS: Handler = Handler {
    reads: lists::reads,
    page: lists::page,
    plan: Some(lists::plan),
};
static MESSAGES: Handler = Handler {
    reads: messages::reads,
    page: messages::page,
    plan: Some(messages::plan),
};
static RADIO: Handler = Handler {
    reads: radio::reads,
    page: radio::page,
    plan: Some(radio::plan),
};
static SERVICES: Handler = Handler {
    reads: services::reads,
    page: services::page,
    plan: Some(services::plan),
};
static ESIM: Handler = Handler {
    reads: esim::reads,
    page: esim::page,
    plan: Some(esim::plan),
};
static FORWARDING: Handler = Handler {
    reads: forwarding::reads,
    page: forwarding::page,
    plan: Some(forwarding::plan),
};
static SCHEDULER: Handler = Handler {
    reads: scheduler::reads,
    page: scheduler::page,
    plan: Some(scheduler::plan),
};
static PROXY: Handler = Handler {
    reads: proxy::reads,
    page: proxy::page,
    plan: Some(proxy::plan),
};
static WIFI_SHARE: Handler = Handler {
    reads: wifi_share::reads,
    page: |_, data| wifi_share::page(data),
    plan: None,
};
static HISTORY: Handler = Handler {
    reads: |_| Some(Vec::new()),
    page: |_, data| history::page(data),
    plan: None,
};

pub(crate) static PAGES: Registry<Registration> = Registry(&[
    page("lan", "advanced-network", Feature(&NETWORK), Entry)
        .on_edit("save", Interrupt::LanAddress),
    page("live-activity", "automation", Feature(&SERVICES), Entry),
    page("scheduler", "automation", Feature(&SCHEDULER), Entry),
    page("clients", "connect", Feature(&STATUS), Poll(10)),
    page("dns-cache", "dns", Feature(&NETWORK), Entry).manual(),
    page("dns-config", "dns", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("doh", "dns", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("proxy-groups", "mihomo", Feature(&PROXY), Poll(5)).on_edit("select", Interrupt::Never),
    page("proxy-service", "mihomo", Feature(&PROXY), Poll(5)).on_edit("settings", Interrupt::Never),
    page("apn", "mobile", Feature(&LISTS), Entry),
    page("mobile-data", "mobile", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("mobile-modes", "mobile", Feature(&OPERATING), Stream)
        .topics(&["operating"])
        .on_edit("save", Interrupt::Airplane),
    page("network-mode", "mobile", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("oos", "mobile", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("operators", "mobile", Feature(&LISTS), Task),
    page("ttl", "mobile", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("watchdog", "mobile", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("auto-sleep", "power", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("battery-details", "power", Feature(&STATUS), Poll(10))
        .topics(&["charger", "battery_info"])
        .on_edit("save", Interrupt::Never),
    page("charge", "power", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("fast-boot", "power", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("power-save", "power", Feature(&OPERATING), Stream)
        .topics(&["operating"])
        .on_edit("save", Interrupt::Never),
    page("quick-controls", "power", Feature(&OPERATING), Stream)
        .topics(&["operating"])
        .on_edit("save", Interrupt::Airplane),
    page("usb", "power", Feature(&SERVICES), Stream)
        .topics(&["usb", "charger"])
        .on_edit("save", Interrupt::Never),
    page("carriers", "radio", Feature(&STATUS), Stream).topics(&["signal"]),
    page("lte-bands", "radio", Feature(&RADIO), Entry),
    page("lte-lock", "radio", Feature(&RADIO), Entry),
    page("neighbors", "radio", Feature(&RADIO), Entry),
    page("nr-bands", "radio", Feature(&RADIO), Entry),
    page("nr-lock", "radio", Feature(&RADIO), Entry),
    page("signal-live", "radio", Feature(&STATUS), Stream).topics(&["signal"]),
    page("signal-test", "radio", Feature(&RADIO), Task),
    page("stc", "radio", Feature(&RADIO), Entry),
    page("dmz", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("domain", "routing", Feature(&LISTS), Entry),
    page("firewall", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("nat", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("ports", "routing", Feature(&LISTS), Entry),
    page("qos", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("upnp", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("vpn", "routing", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("wan", "routing", Feature(&STATUS), Poll(30)).topics(&["wan"]),
    page("account", "screen-security", Account, Local),
    page("https", "screen-security", Feature(&SERVICES), Entry),
    page("screen-lock", "screen-security", Security, Local),
    page("screen-prefs", "screen-security", Preferences, Local),
    page("esim-download", "sim", Feature(&ESIM), Task).topics(&["esim_download"]),
    page("esim-profiles", "sim", Feature(&ESIM), Task)
        .topics(&["esim_switch"])
        .manual(),
    page("esim-receipts", "sim", Feature(&ESIM), Entry).manual(),
    page("sim-change-pin", "sim", Feature(&MESSAGES), Entry),
    page("sim-info", "sim", Feature(&STATUS), Poll(30)).topics(&["sim"]),
    page("sim-network-unlock", "sim", Feature(&MESSAGES), Entry),
    page("sim-pin", "sim", Feature(&MESSAGES), Entry),
    page("sim-verify", "sim", Feature(&MESSAGES), Entry),
    page("sms-compose", "sms", Feature(&MESSAGES), Entry),
    page("sms-forward", "sms", Feature(&FORWARDING), Entry),
    page("sms-forward-log", "sms", Feature(&FORWARDING), Poll(10)),
    page("sms-inbox", "sms", Feature(&MESSAGES), Poll(10)),
    page("sms-storage", "sms", Feature(&STATUS), Entry).manual(),
    page("agent-update", "system", Feature(&SERVICES), Task),
    page("backup", "system", Feature(&STATUS), Entry),
    page("device-info", "system", Feature(&STATUS), Entry),
    page("factory-reset", "system", Feature(&SERVICES), Entry),
    page("reboot", "system", Feature(&SERVICES), Entry),
    page("tailscale-config", "tailscale", Feature(&SETTINGS), Entry)
        .on_edit("save", Interrupt::Never),
    page("tailscale-network", "tailscale", Mesh, Local),
    page(
        "tailscale-service",
        "tailscale",
        Feature(&SERVICES),
        Poll(5),
    ),
    page("tailscale-version", "tailscale", Feature(&SERVICES), Task),
    page("at-terminal", "tools", Feature(&RADIO), Entry),
    page("lan-test", "tools", Feature(&STATUS), Entry),
    page("processes", "tools", Feature(&STATUS), Stream).topics(&["processes"]),
    page("resources", "tools", Feature(&STATUS), Poll(30)).topics(&["health"]),
    page("speedtest", "tools", Feature(&RADIO), Task).topics(&["speedtest"]),
    page("history", "traffic-data", Feature(&HISTORY), Local),
    page("traffic", "traffic-data", Feature(&STATUS), Poll(30)).topics(&["traffic"]),
    page("usage", "traffic-data", Feature(&NETWORK), Entry).on_edit("save", Interrupt::Never),
    page("phone", "voice", Feature(&SERVICES), Poll(5)),
    page("stk", "voice", Feature(&SERVICES), Task),
    page("ussd", "voice", Feature(&SERVICES), Entry),
    page("guest", "wifi", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("wifi-master", "wifi", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("wifi-share", "wifi", Feature(&WIFI_SHARE), Poll(30)),
    page("wifi2", "wifi", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("wifi5", "wifi", Feature(&SETTINGS), Entry).on_edit("save", Interrupt::Never),
    page("wireguard", "wireguard-service", Feature(&STATUS), Entry),
]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_wifi_remains_a_private_read_only_poller() {
        let id = "wifi-home";
        assert!(PAGES.get(id).is_none());
        let batch = reads(id).unwrap();
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].key, "wifi");
        assert_eq!(batch[0].request.method, Method::GET);
        assert_eq!(batch[0].request.path, "/api/wifi/status");
        assert_eq!(poll_seconds(id, &Data::new()), Some(30));
        assert!(handler(id).unwrap().plan.is_none());
        assert!(automatic::action(id).is_none());
        assert!(handler("wifi-anything").is_none());
        assert!(poll_seconds("wifi-anything", &Data::new()).is_none());
    }

    #[test]
    fn all_page_contracts_match_the_catalog_and_firmware() {
        use adapter_firmware::{Access, DeviceAdapter, Mock, Mwrt739, Stock515};
        use serde_json::json;
        let catalog = crate::app::Catalog::load().unwrap();
        let mut inventory = Vec::new();
        let mut read_count = 0;
        for f in catalog.features {
            let id = f.id.as_str();
            let entry = PAGES.get(id).expect("registered feature");
            let batch = reads(id);
            assert_eq!(
                batch.is_some(),
                matches!(entry.route, Route::Feature(_)),
                "{id}"
            );
            assert_eq!(
                entry.access(Mock::CAPABILITIES) == Access::Simulated,
                demo::timeline(id).is_some(),
                "{id}"
            );
            assert!(
                !matches!(
                    entry.access(Mwrt739::CAPABILITIES),
                    Access::Agent | Access::Probe
                ),
                "{id}"
            );
            if let Submission::OnEdit(action, _) = entry.spec.submission {
                assert!(
                    matches!(
                        entry.access(Stock515::CAPABILITIES),
                        Access::Agent | Access::Probe
                    ),
                    "{id}"
                );
                assert!(handler(id).unwrap().plan.is_some(), "{id}");
                assert_eq!(automatic::action(id), Some(action), "{id}");
            }
            let requests = batch.map(|list| {
                read_count += list.len();
                list.into_iter()
                    .map(|r| json!([r.key, r.request.method.as_str(), r.request.path]))
                    .collect::<Vec<_>>()
            });
            inventory.push(json!({
                "id": id, "category": entry.spec.category, "capability":entry.capability(),
                "reads": requests, "topics":topics(id), "refresh":format!("{:?}",entry.spec.refresh),
                "manual":manual_refresh(id,&Data::new()),"automatic":automatic::action(id),
            }));
        }
        assert_eq!(inventory.len(), 85);
        assert_eq!(read_count, 124);
        if let Some(path) = std::env::var_os("U60_PAGE_INVENTORY") {
            std::fs::write(path, serde_json::to_vec(&inventory).unwrap()).unwrap();
        }
    }

    #[test]
    fn only_registered_handlers_can_prepare_requests() {
        for id in [
            "",
            "unknown",
            "wifi-home",
            "history",
            "wifi-share",
            "account",
            "screen-prefs",
            "screen-lock",
            "tailscale-network",
        ] {
            assert!(
                feature_plan(id, "save", &Page::default(), &Data::new()).is_err(),
                "{id}"
            );
        }
        for id in [
            "quick-controls",
            "mobile-modes",
            "lan",
            "wifi-master",
            "proxy-groups",
            "proxy-service",
        ] {
            let Submission::OnEdit(_, policy) = PAGES.get(id).unwrap().spec.submission else {
                panic!("{id}")
            };
            assert_eq!(
                policy,
                match id {
                    "quick-controls" | "mobile-modes" => Interrupt::Airplane,
                    "lan" => Interrupt::LanAddress,
                    _ => Interrupt::Never,
                }
            );
        }
    }
}
