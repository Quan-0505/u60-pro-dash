use serde::Deserialize;

pub const ROOTS: [&str; 3] = ["overview", "connect", "manage"];

#[derive(Deserialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub root: String,
}

pub fn tab_for<'a>(groups: &'a [Group], mut id: &'a str) -> Option<i32> {
    for _ in 0..=groups.len() {
        if let Some(tab) = ROOTS.iter().position(|root| *root == id) {
            return Some(tab as i32);
        }
        id = &groups.iter().find(|group| group.id == id)?.root;
    }
    None
}

pub fn canonical(id: &str) -> &str {
    match id {
        "tailscale-home" => "tailscale-network",
        "network-menu" => "connect",
        "apps" | "device-settings" => "manage",
        _ => id,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    CollapseWifi,
    DismissMessage,
    FeatureDetail,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub tab: i32,
    pub can_back: bool,
    pub slide_from: Option<f32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Navigation {
    current: String,
    history: Vec<String>,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            current: ROOTS[0].into(),
            history: Vec::new(),
        }
    }
}

impl Navigation {
    pub fn current(&self) -> &str {
        &self.current
    }

    pub fn tab(&mut self, tab: i32) -> Option<&'static str> {
        let root = *ROOTS.get(tab as usize)?;
        self.history.clear();
        Some(root)
    }

    pub fn reset(&mut self) {
        self.history.clear();
    }

    pub fn back_target(&mut self) -> String {
        self.history.pop().unwrap_or_else(|| ROOTS[0].into())
    }

    /// Commit only after the destination has resolved. A locale or preference reload stays in place.
    pub fn enter(
        &mut self,
        id: &str,
        push: bool,
        tab: i32,
        previous_tab: i32,
        vantage: bool,
        sub_x: f32,
    ) -> Transition {
        if self.current != id {
            let old = std::mem::replace(&mut self.current, id.to_owned());
            if push {
                self.history.push(old);
            }
        }
        Transition {
            tab: if id == "quick-controls" {
                previous_tab
            } else {
                tab
            },
            can_back: if vantage {
                id != ROOTS[0]
            } else {
                !ROOTS.contains(&id)
            },
            slide_from: match () {
                _ if id == ROOTS[0] => Some(0.0),
                _ if !vantage => None,
                _ if push => Some(84.0),
                _ if sub_x.abs() > 0.5 => Some(-44.0),
                _ => None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_and_duplicate_open_do_not_consume_a_back_step() {
        let mut nav = Navigation::default();
        for id in ["connect", "proxy", "mihomo", "proxy-groups"] {
            nav.enter(id, true, 1, 1, true, 0.0);
            nav.enter(id, true, 1, 1, true, 0.0);
            nav.enter(id, false, 1, 1, true, 0.0);
        }
        assert!(nav.tab(-1).is_none());
        assert!(nav.tab(3).is_none());
        for id in ["mihomo", "proxy", "connect", "overview", "overview"] {
            assert_eq!(nav.back_target(), id);
            nav.enter(id, false, 1, 1, true, 0.0);
        }
    }

    #[test]
    fn classic_and_vantage_keep_their_own_root_back_and_slide_rules() {
        let mut nav = Navigation::default();
        for (index, root) in ROOTS.iter().enumerate() {
            assert_eq!(nav.tab(index as i32), Some(*root));
            assert!(!nav.enter(root, false, 0, 0, false, 12.0).can_back);
            assert_eq!(nav.enter(root, false, 0, 0, true, 0.0).can_back, index != 0);
        }
        let open = nav.enter("quick-controls", true, 2, 1, true, 0.0);
        assert_eq!(
            open,
            Transition {
                tab: 1,
                can_back: true,
                slide_from: Some(84.0)
            }
        );
        assert_eq!(nav.enter("wifi", false, 1, 2, true, 0.5).slide_from, None);
        assert_eq!(
            nav.enter("wifi", false, 1, 2, true, 0.6).slide_from,
            Some(-44.0)
        );
        assert_eq!(nav.enter("wifi", true, 1, 2, false, 12.0).slide_from, None);
        nav.tab(2).unwrap();
        assert_eq!(nav.back_target(), "overview");
    }

    #[test]
    fn legacy_links_keep_the_same_targets() {
        for (route, dest) in [
            ("tailscale-home", "tailscale-network"),
            ("network-menu", "connect"),
            ("apps", "manage"),
            ("device-settings", "manage"),
            ("item:sms:1", "item:sms:1"),
        ] {
            assert_eq!(canonical(route), dest);
        }
    }
}
