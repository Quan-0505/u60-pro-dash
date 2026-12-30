use crate::navigation::{Group, ROOTS, tab_for};
use adapter_firmware::{Access, Capability, CapabilitySet};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refresh {
    Entry,
    Stream,
    Poll(u64),
    Task,
    Local,
}

/// Applies only to the named edit. Explicit commands retain their own confirmation and phrase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Submission {
    Explicit,
    OnEdit(&'static str, Interrupt),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Interrupt {
    Never,
    Airplane,
    LanAddress,
}

impl Interrupt {
    pub fn requires_confirmation(self, key: &str, value: &str) -> bool {
        match self {
            Self::Never => false,
            Self::Airplane => key == "airplane" && value == "true",
            Self::LanAddress => matches!(key, "lan_ipaddr" | "lan_netmask"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PageSpec {
    pub id: &'static str,
    pub category: &'static str,
    pub refresh: Refresh,
    pub topics: &'static [&'static str],
    pub manual: bool,
    pub submission: Submission,
}

pub trait Page {
    fn spec(&self) -> &PageSpec;

    fn capability(&self) -> Option<Capability> {
        Capability::for_page(self.spec().id)
    }

    /// The manifest supplies initial access only. Probe and write checks still use current data.
    fn access(&self, source: CapabilitySet) -> Access {
        self.capability()
            .map_or(Access::Unavailable, |cap| source.access(cap))
    }
}

/// Entries can carry application-specific render and action handlers. No runtime registration or
/// heap allocation on the read path. The catalog is checked once at load, including after translation.
pub struct Registry<P: 'static>(pub &'static [P]);

impl<P: Page> Registry<P> {
    pub fn get(&self, id: &str) -> Option<&'static P> {
        self.0.iter().find(|page| page.spec().id == id)
    }

    pub fn validate<'a>(
        &self,
        groups: &[Group],
        catalog: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<(), String> {
        let mut names = BTreeSet::from(ROOTS);
        names.insert("demo-scenario");
        for group in groups {
            if !valid_id(&group.id)
                || !names.insert(&group.id)
                || tab_for(groups, &group.id).is_none()
            {
                return Err(format!("invalid, duplicate or cyclic group: {}", group.id));
            }
        }
        for page in self.0 {
            let s = page.spec();
            if !valid_id(s.id)
                || !names.insert(s.id)
                || page.capability().is_none()
                || tab_for(groups, s.category).is_none()
                || matches!(s.refresh, Refresh::Poll(0))
                || matches!(s.submission, Submission::OnEdit("", _))
            {
                return Err(format!("invalid registration: {}", s.id));
            }
        }
        let mut seen = BTreeSet::new();
        for (id, category) in catalog {
            if !seen.insert(id) || self.get(id).is_none_or(|p| p.spec().category != category) {
                return Err(format!("catalog mismatch: {id}"));
            }
        }
        if let Some(missing) = self.0.iter().find(|p| !seen.contains(p.spec().id)) {
            return Err(format!("missing catalog entry: {}", missing.spec().id));
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use adapter_firmware::{DeviceAdapter, Mock, Mwrt739, Stock515};

    struct Plugin(PageSpec);
    impl Page for Plugin {
        fn spec(&self) -> &PageSpec {
            &self.0
        }
    }

    const fn plugin(id: &'static str, refresh: Refresh) -> Plugin {
        Plugin(PageSpec {
            id,
            category: "connect",
            refresh,
            topics: &[],
            manual: false,
            submission: Submission::Explicit,
        })
    }
    static PAGES: Registry<Plugin> = Registry(&[
        plugin("signal-live", Refresh::Stream),
        plugin("vpn", Refresh::Entry),
    ]);
    const CATALOG: [(&str, &str); 2] = [("vpn", "connect"), ("signal-live", "connect")];

    #[test]
    fn plugin_access_is_resolved_per_source_without_fallback() {
        PAGES.validate(&[], CATALOG).unwrap();
        let radio = PAGES.get("signal-live").unwrap();
        assert_eq!(radio.access(Stock515::CAPABILITIES), Access::Agent);
        assert_eq!(radio.access(Mwrt739::CAPABILITIES), Access::ReadOnly);
        assert_eq!(radio.access(Mock::CAPABILITIES), Access::Simulated);
        let vpn = PAGES.get("vpn").unwrap();
        assert_eq!(vpn.access(Stock515::CAPABILITIES), Access::Probe);
        assert_eq!(vpn.access(Mwrt739::CAPABILITIES), Access::Unavailable);
        assert_eq!(vpn.access(Mock::CAPABILITIES), Access::Catalog);
        assert!(PAGES.get("VPN").is_none());
        assert_eq!(
            plugin("unknown", Refresh::Local).access(Stock515::CAPABILITIES),
            Access::Unavailable
        );
    }

    #[test]
    fn bad_catalog_cannot_silently_disable_or_replace_a_plugin() {
        assert!(PAGES.validate(&[], [CATALOG[0]]).is_err());
        assert!(PAGES.validate(&[], [CATALOG[0], CATALOG[0]]).is_err());
        assert!(
            PAGES
                .validate(&[], [CATALOG[0], ("signal-live", "manage")])
                .is_err()
        );
        assert!(
            PAGES
                .validate(&[], [CATALOG[0], ("fake", "connect")])
                .is_err()
        );
        static BAD: Registry<Plugin> = Registry(&[plugin("vpn", Refresh::Poll(0))]);
        static DUP: Registry<Plugin> =
            Registry(&[plugin("vpn", Refresh::Entry), plugin("vpn", Refresh::Local)]);
        static MISSING: Registry<Plugin> = Registry(&[plugin("unknown", Refresh::Entry)]);
        for registry in [&BAD, &DUP, &MISSING] {
            assert!(registry.validate(&[], [CATALOG[0]]).is_err());
        }
    }

    #[test]
    fn group_collisions_missing_parents_and_cycles_fail_at_load() {
        let group = |id: &str, root: &str| Group {
            id: id.into(),
            root: root.into(),
            title: String::new(),
            subtitle: String::new(),
        };
        for groups in [
            vec![group("connect", "manage")],
            vec![group("vpn", "connect")],
            vec![group("a", "connect"), group("a", "manage")],
            vec![group("a", "b")],
            vec![group("a", "b"), group("b", "a")],
            vec![group("item:a", "connect")],
        ] {
            assert!(PAGES.validate(&groups, CATALOG).is_err());
        }
    }

    #[test]
    fn interruption_only_matches_the_disruptive_dirty_fields() {
        assert!(!Interrupt::Never.requires_confirmation("airplane", "true"));
        assert!(!Interrupt::Airplane.requires_confirmation("airplane", "false"));
        assert!(Interrupt::Airplane.requires_confirmation("airplane", "true"));
        for key in ["lan_ipaddr", "lan_netmask"] {
            assert!(Interrupt::LanAddress.requires_confirmation(key, ""));
        }
        assert!(!Interrupt::LanAddress.requires_confirmation("dhcp", "true"));
    }
}
