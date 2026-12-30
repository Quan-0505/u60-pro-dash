use crate::{
    DataRow, FeatureAction, FeatureInput, MenuEntry, Meter, Palette, Reading, Screen, Trend,
    TrendPlot,
    config::{Preferences, parse_color, readable_accent},
};
use anyhow::{Result, bail};
use serde::Deserialize;
use serde_json::Value;
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Deserialize)]
pub struct Catalog {
    pub groups: Vec<Group>,
    pub features: Vec<Feature>,
}
#[derive(Deserialize)]
pub struct Group {
    pub id: String,
    pub title: String,
    subtitle: String,
    root: String,
}
#[derive(Deserialize)]
pub struct Feature {
    pub id: String,
    pub title: String,
    group: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    rows: Vec<[String; 2]>,
    #[serde(default)]
    fields: Vec<Value>,
    #[serde(default)]
    items: Vec<Value>,
    #[serde(default)]
    actions: Vec<Value>,
    #[serde(default)]
    guide: Vec<String>,
}
impl Catalog {
    fn tab_for(&self, id: &str) -> i32 {
        let mut root = id;
        for _ in 0..=self.groups.len() {
            match root {
                "connect" => return 1,
                "manage" => return 2,
                _ => match self.groups.iter().find(|g| g.id == root) {
                    Some(group) => root = &group.root,
                    None => return 0,
                },
            }
        }
        0
    }
    pub fn load() -> Result<Self> {
        let mut catalog: Value = serde_json::from_str(include_str!("../assets/catalog.json"))?;
        // The catalog is authored preview copy, never live router data.
        fn localize(value: &mut Value) {
            match value {
                Value::String(text) => *text = crate::i18n::tr(text).into(),
                Value::Array(items) => items.iter_mut().for_each(localize),
                Value::Object(items) => {
                    for (key, value) in items {
                        if !matches!(
                            key.as_str(),
                            "id" | "root" | "group" | "type" | "tone" | "method" | "endpoint"
                        ) {
                            localize(value);
                        }
                    }
                }
                _ => {}
            }
        }
        localize(&mut catalog);
        let mut catalog: Self = serde_json::from_value(catalog)?;
        catalog
            .features
            .sort_by_key(|f| !matches!(f.id.as_str(), "mobile-modes" | "power-save"));
        Ok(catalog)
    }
}

pub struct App {
    pub ui: Screen,
    pub state: Rc<RefCell<State>>,
    timer: slint::Timer,
}
#[derive(Clone, Copy)]
enum Editor {
    AgentLogin,
    ProbeTarget,
    Accent,
    Feature(usize),
    Confirmation,
}

// Consecutive atomic renames can land on the same filesystem clock tick.
// Compare identity too, keeping the single stat per normal settings check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PrefStamp {
    modified: std::time::SystemTime,
    size: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}
impl PrefStamp {
    fn read(path: &std::path::Path) -> Option<Self> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(path).ok()?;
        if !meta.is_file() { return None; }
        Some(Self {
            modified: meta.modified().ok()?,
            size: meta.len(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        })
    }
}

pub struct State {
    agent: Option<crate::agent::Agent>,
    pub(crate) vantage: crate::vantage::Panel,
    live_revision: u64,
    network: crate::agent::network::Network,
    network_rows: Vec<(String, String)>,
    clients: crate::agent::clients::Clients,
    wifi: crate::wifi_home::WifiHome,
    chrome: crate::chrome::Chrome,
    editor: Option<Editor>,
    features: crate::features::controller::Controller,
    feature_revision: u64,
    feature_qr_text: Option<zeroize::Zeroizing<String>>,
    choice_field: Option<usize>,
    metric_choice: Option<usize>,
    pub security: crate::security::ScreenLock,
    pub prefs: Preferences,
    prefs_path: Option<PathBuf>,
    prefs_dirty: bool,
    prefs_changed: Instant,
    prefs_baseline: Value,
    prefs_checked: Instant,
    prefs_stamp: Option<PrefStamp>,
    home: crate::home::Summary,
    pub catalog: Catalog,
    history: Vec<String>,
    page: String,
    scenario: u8,
    pub last_input: Instant,
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items)).into()
}
fn entry(id: &str, title: &str, subtitle: &str, tag: &str) -> MenuEntry {
    MenuEntry {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        tag: tag.into(),
    }
}
fn reading(label: &str, value: &str) -> Reading {
    Reading {
        label: label.into(),
        value: value.into(),
    }
}
fn display(value: &Value) -> String {
    match value {
        Value::Null => "—".into(),
        Value::String(s) if s.is_empty() => crate::i18n::tr("未填写").into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b {
            crate::i18n::tr("开启")
        } else {
            crate::i18n::tr("关闭")
        }
        .into(),
        Value::Array(a) => a.iter().map(display).collect::<Vec<_>>().join("、"),
        v => v.to_string(),
    }
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

impl State {
    fn show(&mut self, ui: &Screen, id: &str, push: bool) -> Result<()> {
        if id != self.page {
            self.metric_choice = None;
            self.feature_qr_text = None;
            self.wifi.suspend(ui);
            self.features.cancel();
            ui.set_feature_has_qr(false);
            ui.set_feature_qr(Default::default());
            ui.set_feature_qr_caption("".into());
            ui.set_choice_visible(false);
            ui.set_confirm_visible(false);
        }
        let title;
        let mut view = 1;
        let mut entries = Vec::new();
        let mut readings = Vec::new();
        let mut actions: Vec<SharedString> = Vec::new();
        let mut description = String::new();
        let mut note = String::new();
        let mut tab = ui.get_tab();
        match id {
            "account" if self.agent.is_some() => {
                title = crate::i18n::tr("后台连接").into();
                view = 6;
                tab = 2;
            }
            "overview" => {
                title = crate::i18n::tr("随身网络").to_string();
                view = 0;
                tab = 0;
            }
            "connect" | "manage" => {
                let (t, label) = match id {
                    "connect" => (1, crate::i18n::tr("连接")),
                    _ => (2, crate::i18n::tr("管理")),
                };
                tab = t;
                title = label.into();
                if tab == 2 && self.agent.is_none() {
                    entries.push(entry(
                        "demo-scenario",
                        crate::i18n::tr("演示场景"),
                        crate::i18n::tr("正常、目标离线、无网络、低电量"),
                        "",
                    ));
                }
                for g in &self.catalog.groups {
                    if g.root == id {
                        let count = self
                            .catalog
                            .features
                            .iter()
                            .filter(|f| f.group == g.id)
                            .count()
                            + self
                                .catalog
                                .groups
                                .iter()
                                .filter(|child| child.root == g.id)
                                .count();
                        entries.push(entry(&g.id, &g.title, &g.subtitle, &count.to_string()));
                    }
                }
                for f in self.catalog.features.iter().filter(|f| f.group == id) {
                    entries.insert(
                        usize::from(!entries.is_empty()),
                        entry(&f.id, &f.title, &f.description, ""),
                    );
                }
            }
            "screen-lock" => {
                title = crate::i18n::tr("锁屏与密码").into();
                view = 5;
                tab = 2;
            }
            "screen-prefs" => {
                title = crate::i18n::tr("屏幕与外观").into();
                view = 3;
                tab = 2;
            }
            "tailscale-network" => {
                title = "三地互联".into();
                view = 4;
                tab = self.catalog.tab_for("tailscale");
                self.network.refresh();
                self.home.m5.refresh();
            }
            "demo-scenario" => {
                title = crate::i18n::tr("演示场景").into();
                for (index, (name, subtitle)) in [
                    (
                        crate::i18n::tr("正常连接"),
                        crate::i18n::tr("蜂窝与远端子网均可用"),
                    ),
                    (
                        crate::i18n::tr("子网路由节点离线"),
                        crate::i18n::tr("Tailscale 在线，远端网络不可达"),
                    ),
                    (
                        crate::i18n::tr("蜂窝断开"),
                        crate::i18n::tr("Tailscale 连接等待网络"),
                    ),
                    (
                        crate::i18n::tr("低电量"),
                        crate::i18n::tr("电量 14%，网络正常"),
                    ),
                ]
                .iter()
                .enumerate()
                {
                    entries.push(entry(
                        &format!("scenario:{index}"),
                        name,
                        subtitle,
                        if self.scenario as usize == index {
                            "✓"
                        } else {
                            ""
                        },
                    ));
                }
            }
            _ => {
                if let Some(g) = self.catalog.groups.iter().find(|g| g.id == id) {
                    title = g.title.clone();
                    tab = self.catalog.tab_for(&g.id);
                    for child in self.catalog.groups.iter().filter(|child| child.root == id) {
                        entries.push(entry(&child.id, &child.title, &child.subtitle, ""));
                    }
                    if id == "wireguard-service"
                        && let Some(ts) = self.catalog.groups.iter().find(|child| child.id == "tailscale")
                    {
                        entries.push(entry(&ts.id, &ts.title, &ts.subtitle, ""));
                    }
                    for f in &self.catalog.features {
                        if f.group == id && f.id != "quick-controls" {
                            entries.push(entry(
                                &f.id,
                                &f.title,
                                if f.description.is_empty() {
                                    crate::i18n::tr("查看功能")
                                } else {
                                    &f.description
                                },
                                "",
                            ));
                        }
                    }
                } else if let Some((feature, index)) =
                    id.strip_prefix("item:").and_then(|s| s.rsplit_once(':'))
                {
                    let f = self
                        .catalog
                        .features
                        .iter()
                        .find(|f| f.id == feature)
                        .ok_or_else(|| anyhow::anyhow!("unknown feature"))?;
                    let item = f
                        .items
                        .get(index.parse::<usize>()?)
                        .ok_or_else(|| anyhow::anyhow!("unknown item"))?;
                    title = text(item, "title").into();
                    view = 2;
                    description = text(item, "subtitle").into();
                    if let Some(rows) = item["rows"].as_array() {
                        for row in rows {
                            readings
                                .push(reading(row[0].as_str().unwrap_or(""), &display(&row[1])));
                        }
                    }
                    if let Some(body) = item["body"].as_str() {
                        note = body.into();
                    }
                } else if let Some(f) = self.catalog.features.iter().find(|f| f.id == id) {
                    title = f.title.clone();
                    view = 2;
                    if let Some(g) = self.catalog.groups.iter().find(|g| g.id == f.group) {
                        tab = self.catalog.tab_for(&g.id);
                    }
                    description = f.description.clone();
                    for [label, value] in &f.rows {
                        readings.push(reading(label, value));
                    }
                    for field in &f.fields {
                        let value = if text(field, "type") == "password" {
                            crate::i18n::tr("未显示").into()
                        } else {
                            display(&field["value"])
                        };
                        readings.push(reading(text(field, "label"), &value));
                    }
                    for (index, item) in f.items.iter().enumerate() {
                        entries.push(entry(
                            &format!("item:{}:{index}", f.id),
                            text(item, "title"),
                            text(item, "subtitle"),
                            "",
                        ));
                    }
                    for action in &f.actions {
                        actions.push(text(action, "label").into());
                    }
                    note = f.guide.join("\n\n");
                    if !f.actions.is_empty() || !f.fields.is_empty() {
                        if !note.is_empty() {
                            note.push_str("\n\n");
                        }
                        note.push_str(crate::i18n::tr("当前展示演示配置。设备读写尚未接入。完整表单交互可在浏览器原型中体验。"));
                    }
                    if self.agent.is_some() {
                        readings.clear();
                        entries.clear();
                        actions.clear();
                        if self.features.open(id) {
                            view = 7;
                            self.feature_revision = u64::MAX;
                            note.clear();
                        } else {
                            note = crate::i18n::tr("正在接入此功能，当前尚不能操作。").into();
                        }
                    } else if self.features.preview(id) {
                        view = 7;
                        self.feature_revision = u64::MAX;
                        readings.clear();
                        entries.clear();
                        actions.clear();
                        note.clear();
                    }
                } else {
                    bail!("unknown screen page: {id}");
                }
            }
        }
        if push && self.page != id {
            self.history.push(self.page.clone());
        }
        self.page = id.into();
        self.last_input = Instant::now();
        ui.set_message("".into());
        ui.set_tab(if id == "quick-controls" {
            ui.get_tab()
        } else {
            tab
        });
        ui.set_heading(title.into());
        ui.set_kicker(["状态", "连接", "管理"][tab as usize].into());
        ui.set_can_back(if ui.get_vantage_classic() || !ui.get_vantage_ready() { !matches!(id, "overview" | "connect" | "manage") } else { id != "overview" });
        ui.set_view(view);
        ui.set_entries(model(entries));
        ui.set_readings(model(readings));
        ui.set_actions(model(actions));
        ui.set_description(description.into());
        ui.set_note(note.into());
        ui.set_page_revision(ui.get_page_revision().wrapping_add(1));
        if view == 0 {
            ui.set_vantage_sub_x(0.0);
            ui.set_vantage_sub_target(0.0);
            self.vantage.prepare_page(ui, self.security.locked);
        } else {
            if !ui.get_vantage_classic() && ui.get_vantage_ready() {
                if push {
                    ui.set_vantage_sub_x(84.0);
                    ui.set_vantage_sub_target(0.0);
                    ui.set_vantage_animating(true);
                } else if ui.get_vantage_sub_x().abs() > 0.5 {
                    ui.set_vantage_sub_x(-44.0);
                    ui.set_vantage_sub_target(0.0);
                    ui.set_vantage_animating(true);
                }
            }
            self.vantage.sync_subpage(ui);
        }
        if self.agent.is_none() {
            self.wifi.demo(
                ui,
                !self.security.locked && !ui.get_asleep() && !ui.get_pin_visible() && view == 0,
            );
            self.render_features(ui);
        }
        Ok(())
    }

    fn apply_preferences(&mut self, ui: &Screen) {
        ui.set_language(self.prefs.language.code().into());
        ui.set_follow_system(self.prefs.follow_system);
        ui.set_home_show_radio(self.prefs.home.show_radio);
        ui.set_home_show_wifi(self.prefs.home.show_wifi);
        ui.set_home_show_services(self.prefs.home.show_services);
        ui.set_home_show_tailscale(self.prefs.home.show_tailscale);
        ui.set_home_show_wireguard(self.prefs.home.show_wireguard);
        ui.set_home_show_mihomo(self.prefs.home.show_mihomo);
        ui.set_home_metric_choices(model(
            [
                &self.prefs.home.metric_1,
                &self.prefs.home.metric_2,
                &self.prefs.home.metric_3,
            ]
            .into_iter()
            .map(|key| crate::home::metric_label(key).into())
            .collect(),
        ));
        self.home.render(ui, &self.prefs.home, None);
        let rgb = parse_color(&self.prefs.accent).expect("validated preferences");
        let ink = readable_accent(rgb, self.prefs.dark);
        let palette = ui.global::<Palette>();
        palette.set_dark(self.prefs.dark);
        self.wifi.refresh_theme(ui);
        palette.set_accent(Color::from_rgb_u8(rgb[0], rgb[1], rgb[2]));
        palette.set_accent_ink(Color::from_rgb_u8(ink[0], ink[1], ink[2]));
        let on = crate::config::button_ink(rgb);
        palette.set_accent_on(Color::from_rgb_u8(on[0], on[1], on[2]));
        ui.set_accent_hex(self.prefs.accent.clone().into());
        ui.set_probe_target(self.prefs.probe_target.clone().into());
        ui.set_brightness(self.prefs.brightness.into());
        ui.set_sleep_label(if self.prefs.sleep_seconds == 0 {
            crate::i18n::tr("从不").into()
        } else {
            crate::i18n::format("{0} 秒", &[format!("{}", self.prefs.sleep_seconds)]).into()
        });
        self.vantage.prepare_page(ui, self.security.locked);
        if ui.get_view() == 7 && ui.get_feature_has_qr() {
            self.feature_qr_text = None;
            self.feature_revision = u64::MAX;
            self.render_features(ui);
        }
    }

    pub fn sync_security(&mut self, ui: &Screen) {
        if self.security.locked
            || self.security.mode != crate::security::Mode::Hold
            || ui.get_asleep()
        {
            self.metric_choice = None;
            self.wifi.suspend(ui);
            self.feature_qr_text = None;
            self.close_editor(ui);
            ui.set_feature_has_qr(false);
            ui.set_feature_qr(Default::default());
            ui.set_feature_qr_caption("".into());
            ui.set_choice_visible(false);
            ui.set_confirm_visible(false);
            ui.set_confirm_word("".into());
        }
        use crate::security::Mode;
        let s = &self.security;
        if s.mode!=Mode::Hold {
            self.vantage.clear(ui);
        } else if ui.get_locked()!=s.locked || ui.get_asleep() {
            self.chrome.clock(ui, self.prefs.language);
            self.vantage.prepare_page(ui, s.locked);
        }
        ui.set_locked(s.locked);
        ui.set_pin_enabled(s.enabled());
        ui.set_pin_visible(s.mode != Mode::Hold);
        ui.set_pin_busy(s.busy());
        ui.set_pin_title(
            match s.mode {
                Mode::Unlock => crate::i18n::tr("解锁屏幕"),
                Mode::New | Mode::Confirm => crate::i18n::tr("设置解锁密码"),
                Mode::Change => crate::i18n::tr("修改解锁密码"),
                Mode::Disable => crate::i18n::tr("关闭密码解锁"),
                Mode::Hold => crate::i18n::tr("屏幕锁"),
            }
            .into(),
        );
        ui.set_pin_message(s.message.clone().into());
        ui.set_pin_masked("●".repeat(s.input.len()).into());
        ui.set_pin_remaining(s.remaining() as i32);
        ui.set_hold_progress(s.progress);
        if self.agent.is_none() {
            self.wifi.demo(
                ui,
                !ui.get_locked() && !ui.get_asleep() && !ui.get_pin_visible() && ui.get_view() == 0,
            );
        }
    }

    fn persist(&mut self, ui: &Screen) {
        self.last_input = Instant::now();
        self.home.refresh();
        self.apply_preferences(ui);
        self.prefs_dirty = self.prefs_path.is_some();
        self.prefs_changed = Instant::now();
    }

    fn flush_preferences(&mut self, ui: &Screen) {
        if !self.prefs_dirty {
            return;
        }
        self.prefs_dirty = false;
        let language = self.prefs.language;
        if let Some(path) = &self.prefs_path {
            let patch = crate::config::shared::diff(
                &self.prefs_baseline,
                &serde_json::to_value(&self.prefs).unwrap(),
            );
            match crate::config::shared::patch(path, &patch) {
                Ok(value) => {
                    self.prefs =
                        serde_json::from_value(value.clone()).expect("validated preferences");
                    self.prefs_baseline = value;
                    // The writer lock has already been released. A newer
                    // browser save may now own the path. Revalidate once.
                    self.prefs_stamp = None;
                    self.apply_preferences(ui);
                }
                Err(error) => {
                    eprintln!("preferences: {error}");
                    self.prefs = serde_json::from_value(self.prefs_baseline.clone())
                        .expect("previous preferences");
                    self.apply_preferences(ui);
                    ui.set_message(crate::i18n::tr("设置未能保存，已恢复原值。").into());
                }
            }
        }
        if language != self.prefs.language {
            crate::i18n::select(self.prefs.language);
            let _ = slint::select_bundled_translation(self.prefs.language.code());
            self.catalog = Catalog::load().expect("embedded catalog");
            self.live_revision = u64::MAX;
            self.feature_revision = u64::MAX;
            let page = self.page.clone();
            let _ = self.show(ui, &page, false);
        }
    }
    fn poll_preferences(&mut self, ui: &Screen) {
        if self.prefs_checked.elapsed() < Duration::from_secs(2)
            || self.prefs_dirty
            || ui.get_editor_visible()
            || ui.get_confirm_visible()
            || ui.get_choice_visible()
        {
            return;
        }
        self.prefs_checked = Instant::now();
        let Some(path) = &self.prefs_path else {
            return;
        };
        let stamp = PrefStamp::read(path);
        if stamp == self.prefs_stamp {
            return;
        }
        let Ok(prefs) = Preferences::load(path) else {
            return;
        };
        // Don't cache failed reads or a stamp for an update we haven't parsed.
        if stamp != PrefStamp::read(path) { return; }
        self.prefs_stamp = stamp;
        let baseline = serde_json::to_value(&prefs).unwrap();
        if baseline == self.prefs_baseline { return; }
        let changed_language = prefs.language != self.prefs.language;
        self.prefs_baseline = baseline;
        self.prefs = prefs;
        self.home.refresh();
        if changed_language {
            crate::i18n::select(self.prefs.language);
            let _ = slint::select_bundled_translation(self.prefs.language.code());
            self.catalog = Catalog::load().expect("embedded catalog");
            self.live_revision = u64::MAX;
            self.feature_revision = u64::MAX;
            let page = self.page.clone();
            let _ = self.show(ui, &page, false);
        }
        self.apply_preferences(ui);
    }
    fn apply_scenario(&self, ui: &Screen) {
        if self.agent.is_some() {
            return;
        }
        ui.set_airplane_state(0);
        ui.set_performance_profile("balanced".into());
        ui.set_performance_label(crate::i18n::tr("均衡").into());
        ui.set_lock_clock("14:08".into());
        ui.set_lock_date(crate::i18n::tr("11 月 6 日 · 星期五").into());
        ui.set_wifi_enabled(true);
        ui.set_client_count("6".into());
        ui.set_lock_download_path("M 0 42 L 16 35 L 32 37 L 48 27 L 64 32 L 80 20 L 96 28 L 112 22 L 128 24 L 144 14 L 160 20 L 176 10 L 192 17 L 208 12 L 224 3 L 240 10 L 256 6 L 271 9".into());
        ui.set_lock_upload_path("M 0 50 L 16 48 L 32 49 L 48 44 L 64 46 L 80 40 L 96 44 L 112 39 L 128 41 L 144 39 L 160 40 L 176 35 L 192 39 L 208 34 L 224 36 L 240 32 L 256 34 L 271 30".into());
        ui.set_lock_samples(18);
        ui.set_network_online(self.scenario != 2);
        ui.set_carrier_label(
            if self.scenario == 2 {
                crate::i18n::tr("无服务")
            } else {
                crate::i18n::tr("演示运营商")
            }
            .into(),
        );
        ui.set_tailnet_online(self.scenario != 2);
        ui.set_battery(if self.scenario == 3 { "14%" } else { "82%" }.into());
        ui.set_battery_level(if self.scenario == 3 { 14 } else { 82 });
        ui.set_charging(false);
        ui.set_external_power(false);
        ui.set_bypass_power(false);
        ui.set_power_label(crate::i18n::tr("电池供电").into());
        ui.set_signal_level(if self.scenario == 2 { 0 } else { 3 });
        ui.set_network_badge(if self.scenario == 2 { "" } else { "5G" }.into());
        ui.set_download(if self.scenario == 2 { "—" } else { "128.6" }.into());
        ui.set_upload(if self.scenario == 2 { "—" } else { "16.4" }.into());
        ui.set_signal_strength(if self.scenario == 2 { "—" } else { "−86" }.into());
        ui.set_network_mode(
            if self.scenario == 2 {
                crate::i18n::tr("离线")
            } else {
                "5G"
            }
            .into(),
        );
        ui.set_radio_label(
            if self.scenario == 2 {
                crate::i18n::tr("等待蜂窝网络")
            } else {
                "5G SA · n78"
            }
            .into(),
        );
        ui.set_tailnet_status(
            if self.scenario == 2 {
                crate::i18n::tr("等待网络")
            } else {
                crate::i18n::tr("已连接")
            }
            .into(),
        );
        ui.set_tailnet_readings(model(vec![
            reading(
                "Tailscale",
                if self.scenario == 2 {
                    crate::i18n::tr("等待网络")
                } else {
                    crate::i18n::tr("已连接")
                },
            ),
            reading(
                crate::i18n::tr("远端子网"),
                if self.scenario == 0 || self.scenario == 3 {
                    crate::i18n::tr("演示：已验证可达")
                } else {
                    crate::i18n::tr("演示：不可达")
                },
            ),
        ]));
    }

    fn update_agent(&mut self, ui: &Screen) {
        self.chrome.clock(ui, self.prefs.language);
        let wifi_active = !ui.get_asleep()
            && !self.security.locked
            && !ui.get_pin_visible()
            && self.page == "overview"
            && ui.get_view() == 0
            && (!ui.get_vantage_classic() || self.prefs.home.show_wifi);
        let Some(agent) = &mut self.agent else {
            self.wifi.demo(ui, wifi_active);
            self.home.render(ui, &self.prefs.home, None);
            return;
        };
        let mut topics = if ui.get_asleep() {
            vec![]
        } else {
            ["signal", "traffic", "battery", "charger", "operating"]
                .map(String::from)
                .to_vec()
        };
        if !ui.get_asleep() && !self.security.locked && ui.get_view() == 7 {
            topics.extend(
                crate::features::topics(&self.features.id)
                    .iter()
                    .map(|s| (*s).into()),
            );
        }
        if !ui.get_asleep()
            && ((!ui.get_vantage_classic() && (self.security.locked || ui.get_view() == 0))
                || (!self.security.locked
                    && ui.get_view() == 0
                    && [
                        &self.prefs.home.metric_1,
                        &self.prefs.home.metric_2,
                        &self.prefs.home.metric_3,
                    ]
                    .iter()
                    .any(|v| matches!(v.as_str(), "cpu" | "temperature"))))
        {
            topics.push("health".into());
        }
        agent.watch(topics);
        let snapshot = agent.snapshot();
        self.features.observe(&snapshot);
        if snapshot.revision != self.live_revision {
            self.live_revision = snapshot.revision;
            let dashboard = crate::agent::model::Dashboard::read(&snapshot);
            let modes = snapshot.get("operating").unwrap_or(&Value::Null);
            let airplane = modes["airplane"]["enabled"].as_bool();
            ui.set_airplane_state(airplane.map_or(-1, i32::from));
            let profile = modes["performance"]["effective"].as_str().unwrap_or("");
            ui.set_performance_profile(profile.into());
            ui.set_performance_label(crate::features::operating::profile_name(profile).into());
            ui.set_thermal_limited(modes["performance"]["thermal_limited"] == true);
            ui.set_rail_active(airplane == Some(false) && modes["rail"]["active"] == true);
            ui.set_connection_label(snapshot.status.label().into());
            ui.set_connection_live(snapshot.status == crate::agent::Status::Live);
            ui.set_carrier_label(dashboard.carrier.into());
            ui.set_cell_info(dashboard.cell_info.into());
            ui.set_network_mode(dashboard.network.into());
            ui.set_radio_label(dashboard.radio.into());
            ui.set_signal_strength(dashboard.rsrp.into());
            ui.set_network_online(dashboard.online);
            ui.set_battery(dashboard.battery.into());
            ui.set_battery_level(dashboard.battery_level);
            ui.set_charging(dashboard.power == crate::agent::model::Power::Charging);
            ui.set_external_power(dashboard.power.external());
            ui.set_bypass_power(dashboard.power == crate::agent::model::Power::Bypass);
            ui.set_power_label(crate::agent::model::power_label(dashboard.power).into());
            ui.set_signal_level(dashboard.signal_level);
            ui.set_network_badge(dashboard.network_badge.into());
            ui.set_download(dashboard.download.into());
            ui.set_upload(dashboard.upload.into());
            ui.set_traffic_total(dashboard.total.into());
        }
        let active = !ui.get_asleep() && !self.security.locked;
        if !active {
            self.network.suspend();
        }
        if !snapshot.authenticated || snapshot.status != crate::agent::Status::Live {
            self.network.disconnected();
        }
        let on_network = self.page == "tailscale-network";
        let wifi_active =
            wifi_active && snapshot.authenticated && snapshot.status == crate::agent::Status::Live;
        if !wifi_active {
            self.wifi.suspend(ui);
        }
        for reply in agent.replies() {
            if self.chrome.receive(reply.id, &reply.result) {
                continue;
            }
            if self.home.receive(reply.id, reply.result.clone()) {
                continue;
            }
            if self.wifi.receive(reply.id, reply.result.clone()) {
                continue;
            }
            if self.clients.receive(reply.id, reply.result.clone()) {
                continue;
            }
            if self.features.receive(reply.id, reply.result.clone()) {
                continue;
            }
            if reply.id == 1 {
                // Replies from a previous login or a sleeping screen do not
                // establish fresh service status for the active session.
                if !active
                    || !snapshot.authenticated
                    || snapshot.status != crate::agent::Status::Live
                {
                    continue;
                }
                self.network.accept_status(reply.result);

            } else {
                self.network
                    .accept_probe(reply.id, &self.prefs.probe_target, reply.result);
            }
        }
        if active
            && !self.home.m5.enabled
            && snapshot.authenticated
            && snapshot.status == crate::agent::Status::Live
            && on_network
            && self.network.last_refresh.elapsed() >= Duration::from_secs(15)
        {
            self.network.last_refresh = Instant::now();
            if let Err(error) = agent.call(1, crate::agent::Request::get("/api/u60/m2")) {
                self.network.accept_status(Err(error));
            }
        }
        self.wifi.tick(ui, agent, wifi_active);
        self.chrome.tick(ui, agent, &snapshot);
        self.clients.tick(
            agent,
            !ui.get_asleep()
                && !ui.get_pin_visible()
                && snapshot.authenticated
                && (self.security.locked || self.page == "overview"),
        );
        ui.set_client_count(self.clients.label().into());
        self.features.editing =
            ui.get_editor_visible() || ui.get_choice_visible() || ui.get_confirm_visible();
        self.features
            .tick(agent, active && ui.get_view() == 7, snapshot.authenticated);
        if active && ui.get_view() == 7 {
            self.features.stream(&snapshot);
        }
        let summaries_live =
            snapshot.authenticated && snapshot.status == crate::agent::Status::Live;
        let home_visible = active && ui.get_view() == 0;
        let lock_visible = !ui.get_asleep() && self.security.locked && !ui.get_pin_visible();
        self.home.set_vantage_active(!ui.get_vantage_classic());
        self.home.tick(
            agent,
            (summaries_live && (home_visible || (lock_visible && !ui.get_vantage_classic()))).then_some(&self.prefs.home),
            summaries_live && (lock_visible || (home_visible && !ui.get_vantage_classic())),
            &snapshot,
        );
        if lock_visible {
            ui.set_lock_day_usage(self.home.usage("day").into());
            ui.set_lock_month_usage(self.home.usage("month").into());
        }
        self.render_features(ui);
        let visible = !ui.get_asleep() && !ui.get_pin_visible() && summaries_live && (
            (active && (on_network || (home_visible && (!ui.get_vantage_classic() || (self.prefs.home.show_services && self.prefs.home.show_tailscale)))))
            || (lock_visible && !ui.get_vantage_classic())
        );
        self.home.m5.update(visible);
        if self.home.m5.enabled {
            self.home.render(ui, &self.prefs.home, Some(&snapshot));
            let (tp, tw) = self.home.quota_state();
            self.vantage.refresh(ui,&snapshot,&self.home.usage("day"),&self.home.usage("month"),(tp,tw,self.home.sim_slot()));
            if on_network {
                let p=crate::m5::panel(self.home.m5.value());
                self.render_m5(ui,p);
            }
            return;
        }
        ui.set_tailnet_status(self.network.label().into());
        ui.set_tailnet_online(self.network.online());
        self.home.render(ui, &self.prefs.home, Some(&snapshot));
        let (tp, tw) = self.home.quota_state();
        self.vantage.refresh(ui,&snapshot,&self.home.usage("day"),&self.home.usage("month"),(tp,tw,self.home.sim_slot()));
        let rows = self.network.rows(&self.prefs.probe_target);
        if rows != self.network_rows {
            self.network_rows = rows.clone();
            ui.set_tailnet_readings(crate::ui_model::reconcile(
                ui.get_tailnet_readings(),
                rows.into_iter().map(|(k, v)| reading(&k, &v)).collect(),
                |row| row.label.clone(),
            ));
        }
        ui.set_probe_note(crate::i18n::tr("WG 为主，TS 为备。每 15 秒读取网关探测记录，具体业务需单独验证。").into());
    }

    pub fn render_m5(&mut self, ui:&Screen, p:crate::m5::Panel) {
        ui.set_m5_active(true);
        ui.set_tailnet_status(p.title.into());
        ui.set_tailnet_online(p.ok);
        ui.set_m5_summary(p.sub.into());
        ui.set_m5_stamp(p.stamp.into());
        ui.set_probe_note(p.note.into());
        if self.network_rows!=p.rows {
            self.network_rows=p.rows.clone();
            ui.set_tailnet_readings(crate::ui_model::reconcile(
                ui.get_tailnet_readings(),
                p.rows.into_iter().map(|(k,v)|reading(&k,&v)).collect(),
                |row|row.label.clone(),
            ));
        }
    }

    fn render_features(&mut self, ui: &Screen) {
        if ui.get_view() != 7 {
            return;
        }
        ui.set_operating_page(
            if crate::features::operating::reads(&self.features.id).is_some() {
                self.features.id.as_str()
            } else {
                ""
            }
            .into(),
        );
        ui.set_feature_busy(self.features.blocking());
        ui.set_feature_can_stop(self.features.can_stop_waiting());
        ui.set_feature_refreshing(self.features.busy());
        ui.set_feature_can_refresh(self.features.can_refresh());
        ui.set_feature_notice(self.features.notice.clone().into());
        ui.set_feature_controls_first(self.features.id == "battery-details");
        if self.feature_revision == self.features.revision {
            return;
        }
        self.feature_revision = self.features.revision;
        let page = &self.features.page;
        if crate::features::operating::reads(&self.features.id).is_some() {
            let modes = crate::features::data(&self.features.data, "operating");
            let wifi = page
                .field("wifi_onoff")
                .ok()
                .filter(|f| f.available)
                .and_then(|f| match f.value.as_str() {
                    "1" => Some(1),
                    "0" => Some(0),
                    _ => None,
                });
            ui.set_control_wifi(wifi.unwrap_or(-1));
            let airplane = page
                .field("airplane")
                .ok()
                .filter(|f| f.available)
                .and_then(|f| f.value.parse::<bool>().ok());
            ui.set_control_airplane(airplane.map_or(-1, i32::from));
            let profile = page.field("profile").ok();
            ui.set_control_profile(profile.map(|f| f.value.as_str()).unwrap_or("").into());
            let available = |id: &str| {
                profile.is_some_and(|f| f.available && f.choices.iter().any(|c| c.value == id))
            };
            ui.set_control_balanced(available("balanced"));
            ui.set_control_performance(available("performance"));
            ui.set_control_saving(available("saving"));
            ui.set_control_applied(modes["performance"]["applied"] != false);
            ui.set_control_thermal(modes["performance"]["thermal_limited"] == true);
            ui.set_control_rail(
                if airplane == Some(true) {
                    crate::i18n::tr("飞行模式期间暂停")
                } else {
                    match modes["rail"]["active"].as_bool() {
                        Some(true) => crate::i18n::tr("正在优化"),
                        Some(false) => crate::i18n::tr("未触发，由设备自动管理"),
                        None => crate::i18n::tr("状态未知"),
                    }
                }
                .into(),
            );
            let bandwidth = page.field("bandwidth").ok();
            ui.set_control_bandwidth(
                bandwidth
                    .map(|f| crate::features::operating::bandwidth_name(&f.value))
                    .unwrap_or(crate::i18n::tr("状态未知"))
                    .into(),
            );
            ui.set_control_bandwidth_enabled(bandwidth.is_some_and(|f| f.available));
        }
        let old_entries = ui.get_entries();
        let offset = ui.get_content_offset();
        let list_top = ui.get_feature_list_top();
        let step = ui.get_feature_entry_step();
        // Keep the same visible record at the same offset when new messages
        // arrive above it. At the top, show arrivals normally.
        let anchor = (offset < -list_top && step > 0.)
            .then(|| {
                let first = ((-offset - list_top) / step) as usize;
                (first..old_entries.row_count()).find_map(|index| {
                    let old = old_entries.row_data(index)?;
                    let id = old.id.strip_prefix("feature-item:")?;
                    let next = page.items.iter().position(|item| item.id == id)?;
                    Some((index, next))
                })
            })
            .flatten();
        if self.feature_qr_text.as_ref().map(|v| v.as_str()) != page.qr.as_deref() {
            let qr = page.qr.as_deref().and_then(|v| crate::features::qr_image_version_themed(v, 256, 1, self.prefs.dark));
            ui.set_feature_has_qr(qr.is_some());
            ui.set_feature_qr(qr.unwrap_or_default());
            self.feature_qr_text = page.qr.clone().map(zeroize::Zeroizing::new);
        }
        ui.set_feature_qr_caption(page.qr_caption.clone().into());
        ui.set_feature_content(page.content.clone().into());
        if let Some(title) = &page.title {
            ui.set_heading(title.clone().into());
        } else if let Some(f) = self
            .catalog
            .features
            .iter()
            .find(|f| f.id == self.features.id)
        {
            ui.set_heading(f.title.clone().into());
        }
        let trends = ui.get_trends();
        ui.set_trends(crate::ui_model::reconcile(
            trends.clone(),
            page.charts
                .iter()
                .map(|c| {
                    let old = trends.iter().find(|t| t.id == c.id).unwrap_or_default();
                    Trend {
                        id: c.id.into(),
                        label: c.label.clone().into(),
                        unit: c.unit.into(),
                        reading: crate::ui_model::reconcile(
                            old.reading,
                            vec![c.value.clone().into()],
                            |_| 0,
                        ),
                        graph: crate::ui_model::reconcile(
                            old.graph,
                            vec![TrendPlot {
                                path: c.path.clone().into(),
                                upper: c.upper.clone().into(),
                                lower: c.lower.clone().into(),
                                samples: c.samples as i32,
                            }],
                            |_| 0,
                        ),
                    }
                })
                .collect(),
            |c| c.id.clone(),
        ));
        ui.set_meters(crate::ui_model::reconcile(
            ui.get_meters(),
            page.meters
                .iter()
                .map(|m| Meter {
                    id: m.id.clone().into(),
                    label: m.label.clone().into(),
                    value: m.value.clone().into(),
                    fraction: m.permille as f32 / 1000.,
                })
                .collect(),
            |m| m.id.clone(),
        ));
        ui.set_data_name(page.table.headings[0].clone().into());
        ui.set_data_first(page.table.headings[1].clone().into());
        ui.set_data_second(page.table.headings[2].clone().into());
        ui.set_data_replaces_items(page.table.replaces_items);
        ui.set_data_rows(crate::ui_model::reconcile(
            ui.get_data_rows(),
            page.table
                .rows
                .iter()
                .map(|r| DataRow {
                    id: r.id.clone().into(),
                    name: r.name.clone().into(),
                    detail: r.detail.clone().into(),
                    first: r.first.clone().into(),
                    second: r.second.clone().into(),
                    target: r.target.clone().into(),
                })
                .collect(),
            |r| r.id.clone(),
        ));
        ui.set_readings(crate::ui_model::reconcile(
            ui.get_readings(),
            page.rows.iter().map(|(k, v)| reading(k, v)).collect(),
            |row| row.label.clone(),
        ));
        ui.set_feature_fields(crate::ui_model::reconcile(
            ui.get_feature_fields(),
            page.fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.visible)
                .map(|(i, f)| {
                    let is_binary_toggle = f.choices.len() == 2
                        && matches!(
                            (f.choices[0].value.as_str(), f.choices[1].value.as_str()),
                            ("0", "1") | ("1", "0") | ("false", "true") | ("true", "false")
                        );
                    let is_segmented = !is_binary_toggle
                        && self.features.id != "proxy-groups"
                        && (2..=4).contains(&f.choices.len())
                        && f.choices.iter().all(|c| c.label.chars().count() <= 8);
                    let is_stepper = f.choices.is_empty() && !f.secret && f.range.is_some();
                    let kind = if is_binary_toggle {
                        1
                    } else if is_segmented {
                        2
                    } else if is_stepper {
                        3
                    } else {
                        0
                    };
                    let checked = if is_binary_toggle {
                        if f.key.contains("disabled") {
                            f.value == "0"
                        } else {
                            matches!(f.value.as_str(), "1" | "true")
                        }
                    } else {
                        false
                    };
                    let seg = |idx: usize| -> SharedString {
                        if is_segmented {
                            f.choices
                                .get(idx)
                                .map(|c| c.label.clone().into())
                                .unwrap_or_default()
                        } else {
                            SharedString::default()
                        }
                    };
                    let seg_active = if is_segmented {
                        f.choices
                            .iter()
                            .position(|c| c.value == f.value)
                            .map(|p| p as i32)
                            .unwrap_or(-1)
                    } else {
                        -1
                    };
                    let (can_dec, can_inc) = if let Some((min, max)) = f.range {
                        match f.value.parse::<i64>() {
                            Ok(cur) => (cur > min, cur < max),
                            Err(_) => (false, false),
                        }
                    } else {
                        (false, false)
                    };
                    let subtitle_txt = if is_stepper && f.available {
                        let base = f.display();
                        match f.key.as_str() {
                            "quota_gb" => format!("{base} GB"),
                            "warning_percent" | "charge_limit" | "charge_val" | "hysteresis" | "charge_recover" => format!("{base}%"),
                            "reset_day" => format!("{base} 日"),
                            "timeout" if self.features.id == "at-terminal" => format!("{base} 秒"),
                            "poll_interval_secs" => format!("{base} 秒"),
                            "timeout" | "grace_min" | "probe_every_min" | "probe_window_min" => format!("{base} 分"),
                            _ => base,
                        }
                    } else {
                        f.display()
                    };
                    FeatureInput {
                        index: i as i32,
                        kind,
                        title: f.label.clone().into(),
                        subtitle: subtitle_txt.into(),
                        tag: if f.dirty() {
                            crate::i18n::tr("已改")
                        } else {
                            ""
                        }
                        .into(),
                        checked,
                        available: f.available,
                        seg_count: if is_segmented {
                            f.choices.len() as i32
                        } else {
                            0
                        },
                        seg_0: seg(0),
                        seg_1: seg(1),
                        seg_2: seg(2),
                        seg_3: seg(3),
                        seg_active,
                        can_dec,
                        can_inc,
                    }
                })
                .collect(),
            |row| row.index,
        ));
        ui.set_feature_actions(crate::ui_model::reconcile(
            ui.get_feature_actions(),
            page.actions
                .iter()
                .enumerate()
                .filter(|(_, a)| {
                    Some(a.id.as_str()) != crate::features::automatic::action(&self.features.id)
                })
                .map(|(index, a)| FeatureAction {
                    id: a.id.clone().into(),
                    label: a.label.clone().into(),
                    enabled: a.enabled,
                    index: index as i32,
                })
                .collect(),
            |row| row.id.clone(),
        ));
        ui.set_entries(crate::ui_model::reconcile(
            ui.get_entries(),
            page.items
                .iter()
                .map(|item| {
                    entry(
                        &format!("feature-item:{}", item.id),
                        &item.title,
                        &item.subtitle,
                        "",
                    )
                })
                .collect(),
            |row| row.id.clone(),
        ));
        if let Some((old, next)) = anchor {
            ui.set_content_offset(offset - (next as f32 - old as f32) * step);
        }
        ui.set_note(page.note.clone().into());
    }
    fn edit_feature(&mut self, ui: &Screen, index: usize) {
        self.features.pause_background();
        if self.features.busy() {
            return;
        }
        let Some(field) = self.features.page.fields.get(index) else {
            return;
        };
        if !field.available {
            ui.set_message(crate::i18n::tr("此设置当前不可用，请先刷新。").into());
            return;
        }
        if !field.choices.is_empty() {
            self.choice_field = Some(index);
            ui.set_choice_title(field.label.clone().into());
            ui.set_choices(model(
                field
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        entry(
                            &i.to_string(),
                            &c.label,
                            "",
                            if c.value == field.value { "●" } else { "" },
                        )
                    })
                    .collect(),
            ));
            ui.set_choice_visible(true);
        } else {
            self.editor = Some(Editor::Feature(index));
            ui.set_editor_title(field.label.clone().into());
            ui.set_editor_hint(
                if field.secret {
                    crate::i18n::tr("输入新值；留空保持不变。")
                } else {
                    crate::i18n::tr("完成输入后自动应用；需要中断服务时会先提示。")
                }
                .into(),
            );
            ui.set_editor_value(field.value.clone().into());
            ui.set_editor_secret(field.secret);
            ui.set_editor_multiline(field.multiline);
            ui.set_editor_layout(if field.range.is_some() { 1 } else { 0 });
            ui.set_editor_error("".into());
            ui.set_editor_visible(true);
        }
    }
    fn close_editor(&self, ui: &Screen) {
        ui.set_editor_visible(false);
        ui.set_editor_value("".into());
        ui.set_editor_error("".into());
    }
    fn apply_feature_edit(&mut self, ui: &Screen) {
        if let Err(error) = self.features.auto_apply() {
            ui.set_message(error.to_string().into());
        }
        if let Some(plan) = &self.features.confirmation {
            ui.set_confirm_body(plan.summary.clone().into());
            ui.set_confirm_phrase(plan.phrase.clone().unwrap_or_default().into());
            ui.set_confirm_word("".into());
            ui.set_confirm_visible(true);
        }
        self.render_features(ui);
    }
    fn edit(&mut self, ui: &Screen, kind: &str) {
        if ui.get_confirm_visible() && kind != "confirmation" {
            return;
        }
        let (purpose, title, hint, value, secret, layout) = match kind {
            "confirmation" => (
                Editor::Confirmation,
                crate::i18n::tr("确认操作"),
                crate::i18n::tr("输入页面提示的确认文字。"),
                String::new(),
                false,
                0,
            ),
            "agent-login" => (
                Editor::AgentLogin,
                crate::i18n::tr("后台密码"),
                crate::i18n::tr("输入已有的后台密码。"),
                String::new(),
                true,
                0,
            ),
            "probe-target" => (
                Editor::ProbeTarget,
                crate::i18n::tr("检测目标"),
                crate::i18n::tr("IP:端口 或 [IPv6]:端口；留空关闭检测。"),
                self.prefs.probe_target.clone(),
                false,
                1,
            ),
            "accent" => (
                Editor::Accent,
                crate::i18n::tr("自定义颜色"),
                crate::i18n::tr("输入六位十六进制颜色，例如 #2563EB。"),
                self.prefs.accent.clone(),
                false,
                1,
            ),
            _ => return,
        };
        self.editor = Some(purpose);
        ui.set_editor_title(title.into());
        ui.set_editor_hint(hint.into());
        ui.set_editor_value(value.into());
        ui.set_editor_secret(secret);
        ui.set_editor_multiline(false);
        ui.set_editor_layout(layout);
        ui.set_editor_error("".into());
        ui.set_editor_visible(true);
    }
    fn submit_editor(&mut self, ui: &Screen) {
        if !ui.get_editor_visible() {
            return;
        }
        let value = zeroize::Zeroizing::new(ui.get_editor_value().to_string());
        let feature_edit = matches!(self.editor, Some(Editor::Feature(_)));
        match self.editor {
            Some(Editor::AgentLogin) => {
                if value.is_empty() || value.len() > 1024 {
                    ui.set_editor_error(
                        crate::i18n::tr("密码不能为空，长度不能超过 1024 字节。").into(),
                    );
                    return;
                }
                if let Some(agent) = &self.agent
                    && let Err(error) = agent.login(value)
                {
                    ui.set_editor_error(error.message().into());
                    return;
                }
            }
            Some(Editor::ProbeTarget) => {
                let target = value.trim();
                if !target.is_empty() && crate::agent::connectivity::target(target).is_err() {
                    ui.set_editor_error(
                        crate::i18n::tr("请输入有效目标，例如 10.20.0.10:443。").into(),
                    );
                    return;
                }
                self.prefs.probe_target = target.into();
                self.network.reset_target();
                self.persist(ui);
            }
            Some(Editor::Accent) => {
                if parse_color(value.trim()).is_err() {
                    ui.set_editor_error(
                        crate::i18n::tr("请输入六位十六进制颜色，例如 #2563EB。").into(),
                    );
                    return;
                }
                self.prefs.accent = value.trim().into();
                self.persist(ui);
            }
            Some(Editor::Feature(index)) => {
                if let Err(error) = self.features.edit(index, value.to_string()) {
                    ui.set_editor_error(error.to_string().into());
                    return;
                }
                self.render_features(ui);
            }
            Some(Editor::Confirmation) => {
                if value.as_str() != ui.get_confirm_phrase().as_str() {
                    ui.set_editor_error(crate::i18n::tr("确认文字不匹配。").into());
                    return;
                }
                ui.set_confirm_word(value.to_string().into());
            }
            None => return,
        }
        self.editor = None;
        self.close_editor(ui);
        if feature_edit {
            self.apply_feature_edit(ui);
        }
    }
}

impl App {
    pub fn new(prefs: Preferences, prefs_path: Option<PathBuf>) -> Result<Self> {
        crate::i18n::select(prefs.language);
        let ui = Screen::new()?;
        crate::material::install(&ui)?;
        slint::select_bundled_translation(prefs.language.code())?;
        let state = Rc::new(RefCell::new(State {
            agent: None,
            vantage: Default::default(),
            live_revision: u64::MAX,
            network: crate::agent::network::Network::default(),
            clients: Default::default(),
            wifi: Default::default(),
            chrome: Default::default(),
            network_rows: Vec::new(),
            editor: None,
            features: crate::features::controller::Controller::default(),
            feature_revision: u64::MAX,
            feature_qr_text: None,
            choice_field: None,
            metric_choice: None,
            security: crate::security::ScreenLock::load(prefs_path.as_ref().map(|p| {
                p.with_file_name(".screen-private")
                    .join("screen-lock.private.json")
            }))?,
            prefs_baseline: serde_json::to_value(&prefs).unwrap(),
            prefs_checked: Instant::now(),
            prefs_stamp: None,
            home: Default::default(),
            prefs,
            prefs_path,
            prefs_dirty: false,
            prefs_changed: Instant::now(),
            catalog: Catalog::load()?,
            history: vec![],
            page: "overview".into(),
            scenario: 0,
            last_input: Instant::now(),
        }));
        state.borrow_mut().apply_preferences(&ui);
        state.borrow().apply_scenario(&ui);
        state.borrow_mut().show(&ui, "overview", false)?;
        state.borrow_mut().sync_security(&ui);
        // Weak component handles avoid keeping the UI alive through its own callbacks.
        macro_rules! bind {
            ($method:ident, |$s:ident, $u:ident $(, $arg:ident)*| $body:block) => {{
                let weak = ui.as_weak(); let state = state.clone();
                ui.$method(move |$($arg),*| {
                    if let Some($u) = weak.upgrade() {
                        let mut $s = state.borrow_mut();
                        if ($s.security.locked || $s.security.mode != crate::security::Mode::Hold)
                            && !matches!(stringify!($method), "on_power" | "on_power_long" | "on_power_action" | "on_power_menu_cancel" | "on_activity" | "on_hold_start" | "on_hold_tick" | "on_hold_end" | "on_hold_cancel" | "on_swipe_unlock" | "on_pin_digit" | "on_pin_backspace" | "on_pin_submit" | "on_pin_cancel" | "on_pin_key") {
                            return;
                        }
                        if $u.get_power_menu_visible() && !matches!(stringify!($method), "on_power" | "on_power_long" | "on_power_action" | "on_power_menu_cancel" | "on_activity") { return; }
                        if $u.get_editor_visible() && !matches!(stringify!($method), "on_power" | "on_power_long" | "on_activity" | "on_editor_submit" | "on_editor_cancel") { return; }
                        if $u.get_choice_visible() && !matches!(stringify!($method), "on_power" | "on_power_long" | "on_activity" | "on_choose" | "on_choice_cancel") { return; }
                        if $u.get_confirm_visible() && !matches!(stringify!($method), "on_power" | "on_power_long" | "on_activity" | "on_confirm_accept" | "on_confirm_cancel" | "on_edit" | "on_editor_submit" | "on_editor_cancel") { return; }
                        $s.last_input = Instant::now();
                        $body
                        $s.sync_security(&$u);
                    }
                });
            }};
        }
        {
            let weak = ui.as_weak();
            let state = state.clone();
            ui.on_vantage_anim_tick(move || {
                if let Some(u) = weak.upgrade() {
                    state.borrow_mut().vantage.step_anim(&u);
                }
            });
        }
        bind!(on_vantage_brightness_live, |s, u, n| {
            if u.get_asleep() || u.get_locked() || u.get_pin_visible() || u.get_vantage_classic() {
                return;
            }
            let v = n.clamp(10, 100);
            if u.get_brightness() != v {
                s.prefs.brightness = v as u8;
                u.set_brightness(v);
                s.vantage.paint_shade_brightness(&u, v);
            }
        });
        bind!(on_vantage_resume, |s, u| {
            if !u.get_asleep() && u.get_view()==0 {
                u.set_vantage_classic(false);
                u.global::<Palette>().set_vantage_mode(true);
                s.vantage.page=1;
                u.set_vantage_home_page(1);
                u.set_vantage_page_x(0.0);
                u.set_vantage_shade_y(-480.0);
                u.set_vantage_shade_target(-480.0);
                let locked = s.security.locked;
                s.vantage.prepare_page(&u, locked);
            }
        });
        bind!(on_vantage_bar_gesture, |s, u, _x, _y, dx, dy| {
            if u.get_asleep() || u.get_locked() || u.get_pin_visible() || u.get_vantage_classic()
                || u.get_wifi_expanded() || u.get_choice_visible() || u.get_confirm_visible()
                || u.get_editor_visible() || u.get_power_menu_visible() || !u.get_message().is_empty() {
                return;
            }
            if (dy >= 34.0 && dy.abs() > dx.abs()) || (dx.abs() <= 16.0 && dy.abs() <= 16.0) {
                s.vantage.page = 4;
                u.set_vantage_page(4);
                u.set_vantage_shade_target(0.0);
                u.set_vantage_animating(true);
                if u.get_view() == 0 {
                    let locked = s.security.locked;
                    s.vantage.prepare_page(&u, locked);
                } else {
                    s.vantage.sync_subpage(&u);
                }
            }
        });
        bind!(on_vantage_motion, |s,u,x,y,dx,dy| {
            use crate::vantage::Action::*;
            if u.get_asleep() || (u.get_view()!=0 && s.vantage.page!=4) || !u.get_vantage_ready() || u.get_vantage_classic()
                || u.get_wifi_expanded() || u.get_pin_visible() || !u.get_message().is_empty()
                || u.get_vantage_page()!=s.vantage.page || !u.get_connection_live() {return;}
            let prev_page = s.vantage.page;
            let on_sub = u.get_view() != 0;
            let action=crate::vantage::action(prev_page,x as i32,y as i32,dx as i32,dy as i32);
            match action {
                Page(page)=>{
                    if prev_page == 4 && on_sub {
                        let home = u.get_vantage_home_page().clamp(0, 2);
                        s.vantage.page = home;
                        u.set_vantage_page(home);
                        u.set_vantage_shade_target(-480.0);
                        u.set_vantage_animating(true);
                        s.vantage.sync_subpage(&u);
                    } else {
                        s.vantage.page=page;
                        if page == 4 {
                            u.set_vantage_shade_target(0.0);
                            u.set_vantage_animating(true);
                        } else {
                            if prev_page == 4 {
                                u.set_vantage_shade_target(-480.0);
                                u.set_vantage_animating(true);
                            } else if (0..=2).contains(&page) && page != prev_page && u.get_vantage_page_x().abs() < 1.0 {
                                // Tap-driven page switch (dots or signal card): glide smoothly into place.
                                let dir = if (prev_page + 1) % 3 == page { 280.0 } else { -280.0 };
                                u.set_vantage_page_x(dir);
                                u.set_vantage_animating(true);
                            }
                            if (0..=2).contains(&page) {
                                u.set_vantage_home_page(page);
                            }
                        }
                        let locked = s.security.locked;
                        s.vantage.prepare_page(&u, locked);
                    }
                }
                Open(id)=>{
                    if prev_page == 4 {
                        u.set_vantage_shade_y(-480.0);
                        u.set_vantage_shade_target(-480.0);
                        if on_sub {
                            let home = u.get_vantage_home_page().clamp(0, 2);
                            s.vantage.page = home;
                            u.set_vantage_page(home);
                        }
                    }
                    if let Err(e)=s.show(&u,id,true){u.set_message(e.to_string().into());}
                }
                Theme=>{
                    s.prefs.dark=!s.prefs.dark;
                    s.prefs.follow_system=false;
                    s.persist(&u);
                    if prev_page == 4 && on_sub {
                        s.vantage.page = 4;
                        u.set_vantage_page(4);
                        s.vantage.sync_subpage(&u);
                    } else {
                        let locked = s.security.locked;
                        s.vantage.prepare_page(&u, locked);
                    }
                }
                Wallpaper=>{
                    if s.prefs.dark && s.vantage.night==2 {s.prefs.dark=false;}
                    else {s.vantage.night=if s.prefs.dark{s.vantage.night+1}else{0};s.prefs.dark=true;}
                    s.vantage.save_night();
                    s.prefs.follow_system=false;
                    s.persist(&u);
                    if prev_page == 4 && on_sub {
                        s.vantage.page = 4;
                        u.set_vantage_page(4);
                        s.vantage.sync_subpage(&u);
                    } else {
                        let locked = s.security.locked;
                        s.vantage.prepare_page(&u, locked);
                    }
                }
                Brightness(n)=>{
                    s.prefs.brightness=n as u8;
                    s.persist(&u);
                    if prev_page == 4 && on_sub {
                        s.vantage.page = 4;
                        u.set_vantage_page(4);
                        s.vantage.sync_subpage(&u);
                    } else {
                        let locked = s.security.locked;
                        s.vantage.prepare_page(&u, locked);
                    }
                }
                Classic=>{
                    u.set_vantage_classic(true);
                    u.global::<Palette>().set_vantage_mode(false);
                    u.set_can_back(false);
                    s.vantage.clear(&u);
                    if on_sub {
                        s.history.clear();
                        let _ = s.show(&u, "overview", false);
                    }
                }
                WifiCode if u.get_home_wifi_ready()=>u.set_wifi_expanded(true),
                WifiKey if u.get_home_wifi_ready()=>s.wifi.toggle_password(&u),
                WifiBand if u.get_home_wifi_switchable()=>s.wifi.switch_band(&u),
                WifiBand|WifiCode|WifiKey=>{let _=s.show(&u,"wifi-master",true);}
                Ignore=>{}
            }
        });
        bind!(on_navigate, |s, u, tab| {
            if !(0..3).contains(&tab) {
                return;
            }
            if u.get_asleep() {
                u.set_asleep(false);
                return;
            }
            s.history.clear();
            let _ = s.show(&u, ["overview", "connect", "manage"][tab as usize], false);
        });
        bind!(on_open, |s, u, id| {
            if let Some(id) = id.strip_prefix("feature-item:") {
                if let Err(error) = s.features.select(id) {
                    u.set_message(error.to_string().into());
                } else {
                    u.set_page_revision(u.get_page_revision().wrapping_add(1));
                }
                s.render_features(&u);
                return;
            }
            if let Some(n) = id
                .strip_prefix("scenario:")
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|n| *n < 4)
            {
                s.scenario = n;
                s.apply_scenario(&u);
                let _ = s.show(&u, "overview", false);
                s.history.clear();
            } else if let Err(error) = s.show(&u, &id, true) {
                u.set_message(error.to_string().into());
            }
        });
        bind!(on_back, |s, u| {
            if u.get_wifi_expanded() {
                u.set_wifi_expanded(false);
                return;
            }
            if !u.get_message().is_empty() {
                u.set_message("".into());
                return;
            }
            if u.get_view() == 7 && s.features.back() {
                if let Some(feature) = s.catalog.features.iter().find(|f| f.id == s.features.id) {
                    u.set_heading(feature.title.clone().into());
                }
                s.render_features(&u);
                u.set_page_revision(u.get_page_revision().wrapping_add(1));
                return;
            }
            if let Some(id) = s.history.pop() {
                let _ = s.show(&u, &id, false);
            } else {
                let _ = s.show(&u, "overview", false);
            }
        });
        bind!(on_action, |_s, u, _index| {
            u.set_message(
                crate::i18n::tr(
                    "这项业务操作尚未接入设备。当前仅预览页面，不会更改网络或发送指令。",
                )
                .into(),
            );
        });
        bind!(on_refresh, |s, _u| {
            if s.page=="tailscale-network" && s.home.m5.enabled {
                s.home.m5.refresh();
                return;
            }
            if let Some(agent) = &s.agent {
                let _ = agent.retry();
            }
            s.network.refresh();
        });
        bind!(on_wifi_toggle_password, |s, u| {
            s.wifi.toggle_password(&u);
        });
        bind!(on_wifi_switch_band, |s, u| {
            s.wifi.switch_band(&u);
        });
        bind!(on_wifi_expand, |_s, u| {
            if u.get_home_wifi_ready() {
                u.set_wifi_expanded(true);
            }
        });
        bind!(on_wifi_close, |_s, u| {
            u.set_wifi_expanded(false);
        });
        bind!(on_operating_change, |s, u, key, value| {
            if u.get_asleep() || u.get_view() != 7 || (!u.get_connection_live() && !u.get_demo()) {
                return;
            }
            if crate::features::operating::reads(&s.features.id).is_none() {
                return;
            }
            let Some(index) = s
                .features
                .page
                .fields
                .iter()
                .position(|f| f.key == key.as_str())
            else {
                return;
            };
            if let Err(error) = s.features.edit(index, value.to_string()) {
                u.set_message(error.to_string().into());
                return;
            }
            s.apply_feature_edit(&u);
        });
        bind!(on_operating_bandwidth, |s, u| {
            if u.get_asleep() || s.features.id != "mobile-modes" {
                return;
            }
            if let Some(index) = s
                .features
                .page
                .fields
                .iter()
                .position(|f| f.key == "bandwidth")
            {
                s.edit_feature(&u, index);
            }
        });
        bind!(on_feature_edit, |s, u, index| {
            if let Ok(index) = usize::try_from(index) {
                s.edit_feature(&u, index);
            }
        });
        bind!(on_feature_toggle, |s, u, index| {
            if let Ok(index) = usize::try_from(index) {
                s.features.pause_background();
                if s.features.busy() {
                    return;
                }
                let next = s.features.page.fields.get(index).and_then(|f| {
                    if f.available && f.choices.len() == 2 {
                        Some(if f.value == f.choices[0].value {
                            f.choices[1].value.clone()
                        } else {
                            f.choices[0].value.clone()
                        })
                    } else {
                        None
                    }
                });
                if let Some(value) = next {
                    if let Err(error) = s.features.edit(index, value) {
                        u.set_message(error.to_string().into());
                    } else {
                        s.apply_feature_edit(&u);
                    }
                }
            }
        });
        bind!(on_feature_segment, |s, u, index, choice_index| {
            if let (Ok(index), Ok(choice_index)) =
                (usize::try_from(index), usize::try_from(choice_index))
            {
                s.features.pause_background();
                if s.features.busy() {
                    return;
                }
                let next = s.features.page.fields.get(index).and_then(|f| {
                    if f.available {
                        f.choices.get(choice_index).map(|c| c.value.clone())
                    } else {
                        None
                    }
                });
                if let Some(value) = next {
                    if s.features
                        .page
                        .fields
                        .get(index)
                        .is_some_and(|f| f.value == value)
                    {
                        return;
                    }
                    if let Err(error) = s.features.edit(index, value) {
                        u.set_message(error.to_string().into());
                    } else {
                        s.apply_feature_edit(&u);
                    }
                }
            }
        });
        bind!(on_feature_step, |s, u, index, delta| {
            if let Ok(index) = usize::try_from(index) {
                s.features.pause_background();
                if s.features.busy() {
                    return;
                }
                let next = s.features.page.fields.get(index).and_then(|f| {
                    let (min, max) = f.range?;
                    if !f.available {
                        return None;
                    }
                    let cur = f.value.parse::<i64>().ok()?;
                    let target = if f.key == "quota_gb" {
                        if delta > 0 && cur < 10 {
                            10
                        } else {
                            (cur + i64::from(delta) * 10).clamp(min, max)
                        }
                    } else {
                        let step = if matches!(f.key.as_str(), "charge_val" | "charge_limit" | "warning_percent")
                            || (max - min >= 50 && f.key.contains("limit"))
                            || max - min >= 200
                        {
                            5
                        } else {
                            1
                        };
                        (cur + i64::from(delta) * step).clamp(min, max)
                    };
                    (target != cur).then(|| target.to_string())
                });
                if let Some(value) = next {
                    if let Err(error) = s.features.edit(index, value) {
                        u.set_message(error.to_string().into());
                    } else {
                        s.apply_feature_edit(&u);
                    }
                }
            }
        });
        bind!(on_feature_stop_waiting, |s, u| {
            let State {
                agent, features, ..
            } = &mut *s;
            features.stop_waiting(agent.as_ref());
            s.render_features(&u);
        });
        bind!(on_choose, |s, u, index| {
            if let Some(slot) = s.metric_choice.take() {
                let options = [
                    "none",
                    "clients",
                    "month",
                    "temperature",
                    "cpu",
                    "memory",
                    "uptime",
                    "battery",
                ];
                let Some(selected) = usize::try_from(index).ok().and_then(|i| options.get(i))
                else {
                    return;
                };
                let mut keys = [
                    s.prefs.home.metric_1.clone(),
                    s.prefs.home.metric_2.clone(),
                    s.prefs.home.metric_3.clone(),
                ];
                if *selected != "none" {
                    if let Some(other) = keys
                        .iter()
                        .enumerate()
                        .position(|(i, v)| i != slot && v == selected)
                    {
                        keys[other] = keys[slot].clone();
                    }
                }
                keys[slot] = (*selected).into();
                [
                    s.prefs.home.metric_1,
                    s.prefs.home.metric_2,
                    s.prefs.home.metric_3,
                ] = keys;
                u.set_choice_visible(false);
                s.persist(&u);
                return;
            }
            if let Some(field) = s.choice_field
                && let Ok(index) = usize::try_from(index)
                && let Some(choice) = s
                    .features
                    .page
                    .fields
                    .get(field)
                    .and_then(|f| f.choices.get(index))
            {
                let value = choice.value.clone();
                if let Err(error) = s.features.edit(field, value) {
                    u.set_message(error.to_string().into());
                }
            }
            s.choice_field = None;
            u.set_choice_visible(false);
            s.apply_feature_edit(&u);
        });
        bind!(on_choice_cancel, |s, u| {
            s.metric_choice = None;
            s.choice_field = None;
            u.set_choice_visible(false);
        });
        bind!(on_feature_action, |s, u, index| {
            if let Ok(index) = usize::try_from(index) {
                let immediate = s
                    .features
                    .page
                    .actions
                    .get(index)
                    .is_some_and(|a| !a.confirm && a.phrase.is_none());
                match s.features.prepare(index) {
                    Ok(()) => {
                        if immediate && s.features.confirmation.as_ref().is_some_and(|p| p.phrase.is_none()) {
                            if let Err(error) = s.features.confirm("") {
                                u.set_message(error.to_string().into());
                            }
                            s.render_features(&u);
                        } else if let Some(plan) = &s.features.confirmation {
                            u.set_confirm_body(plan.summary.clone().into());
                            u.set_confirm_phrase(plan.phrase.clone().unwrap_or_default().into());
                            u.set_confirm_word("".into());
                            u.set_confirm_visible(true);
                        }
                    }
                    Err(error) => u.set_message(error.to_string().into()),
                }
            }
        });
        bind!(on_feature_refresh, |s, u| {
            s.features.refresh_preserving_draft();
            s.render_features(&u);
        });
        bind!(on_confirm_accept, |s, u| {
            if let Err(error) = s.features.confirm(&u.get_confirm_word()) {
                u.set_message(error.to_string().into());
            }
            u.set_confirm_visible(false);
            u.set_confirm_word("".into());
        });
        bind!(on_confirm_cancel, |s, u| {
            s.features.cancel_confirmation();
            u.set_confirm_visible(false);
            u.set_confirm_word("".into());
            s.render_features(&u);
        });
        bind!(on_edit, |s, u, kind| {
            s.edit(&u, &kind);
        });
        bind!(on_editor_submit, |s, u| {
            s.submit_editor(&u);
        });
        bind!(on_editor_cancel, |s, u| {
            s.editor = None;
            s.close_editor(&u);
        });
        {
            let weak = ui.as_weak();
            let state = state.clone();
            ui.on_editor_key(move |key| {
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                {
                    let mut s = state.borrow_mut();
                    if s.security.locked || ui.get_asleep() || !ui.get_editor_visible() {
                        return;
                    }
                    s.last_input = Instant::now();
                }
                // Dispatch outside the State borrow: TextInput can call activity.
                ui.window()
                    .dispatch_event(slint::platform::WindowEvent::KeyPressed { text: key.clone() });
                ui.window()
                    .dispatch_event(slint::platform::WindowEvent::KeyReleased { text: key });
            });
        }
        bind!(on_agent_forget, |s, u| {
            if let Some(agent) = &s.agent
                && let Err(error) = agent.forget()
            {
                u.set_message(error.message().into());
            }
        });
        bind!(on_theme, |s, u, dark| {
            s.prefs.dark = dark;
            s.prefs.follow_system = false;
            s.persist(&u);
        });
        bind!(on_system_theme, |s, u| {
            s.prefs.follow_system = true;
            s.persist(&u);
        });
        bind!(on_home_toggle, |s, u, key| {
            let field = match key.as_str() {
                "radio" => &mut s.prefs.home.show_radio,
                "wifi" => &mut s.prefs.home.show_wifi,
                "services" => &mut s.prefs.home.show_services,
                "tailscale" => &mut s.prefs.home.show_tailscale,
                "wireguard" => &mut s.prefs.home.show_wireguard,
                "mihomo" => &mut s.prefs.home.show_mihomo,
                _ => return,
            };
            *field = !*field;
            s.persist(&u);
        });
        bind!(on_home_metric, |s, u, index| {
            s.choice_field = None;
            let key = match index {
                0 => &s.prefs.home.metric_1,
                1 => &s.prefs.home.metric_2,
                2 => &s.prefs.home.metric_3,
                _ => return,
            };
            let options = [
                "none",
                "clients",
                "month",
                "temperature",
                "cpu",
                "memory",
                "uptime",
                "battery",
            ];
            u.set_choices(model(
                options
                    .iter()
                    .map(|item| {
                        entry(
                            item,
                            crate::home::metric_label(item),
                            "",
                            if *item == key { "✓" } else { "" },
                        )
                    })
                    .collect(),
            ));
            s.metric_choice = Some(index as usize);
            u.set_choice_title(crate::i18n::tr("快捷指标").into());
            u.set_choice_visible(true);
        });
        bind!(on_set_language, |s, u, code| {
            let Some(locale) = crate::i18n::Locale::parse(&code) else {
                return;
            };
            if locale == s.prefs.language {
                return;
            }
            if let Err(error) = slint::select_bundled_translation(locale.code()) {
                u.set_message(error.to_string().into());
                return;
            }
            crate::i18n::select(locale);
            s.prefs.language = locale;
            s.catalog = Catalog::load().expect("validated embedded catalog");
            s.persist(&u);
            s.live_revision = u64::MAX;
            s.feature_revision = u64::MAX;
            s.network.refresh();
            if s.agent.is_none() {
                s.apply_scenario(&u);
            }
            let page = s.page.clone();
            let _ = s.show(&u, &page, false);
            // Language selection is a discrete preference change. Save now so
            // an immediate restart keeps it, and report a failed save after
            // refreshing the page (show clears the previous message).
            s.flush_preferences(&u);
        });
        bind!(on_accent, |s, u, color| {
            match parse_color(&color) {
                Ok(_) => {
                    s.prefs.accent = color.to_string();
                    s.persist(&u);
                }
                Err(_) => {
                    u.set_message(crate::i18n::tr("请输入六位十六进制颜色，例如 #2563EB。").into())
                }
            }
        });
        bind!(on_set_brightness, |s, u, value| {
            s.prefs.brightness = value.clamp(10, 100) as u8;
            s.persist(&u);
        });
        bind!(on_cycle_sleep, |s, u| {
            let options = [0, 15, 30, 60, 120];
            s.prefs.sleep_seconds = options[(options
                .iter()
                .position(|v| *v == s.prefs.sleep_seconds)
                .unwrap_or(0)
                + 1)
                % options.len()];
            s.persist(&u);
        });
        bind!(on_power, |s, u| {
            if u.get_power_menu_visible() {
                if u.get_power_menu_status().is_empty() {
                    u.set_power_menu_visible(false);
                }
                return;
            }
            if !u.get_asleep() {
                s.security.lock();
                s.features.suspend();
            }
            u.set_asleep(!u.get_asleep());
            if !u.get_asleep() {
                let lang = s.prefs.language;
                let locked = s.security.locked;
                s.chrome.clock(&u, lang);
                s.vantage.prepare_page(&u, locked);
            }
        });
        bind!(on_power_long, |s, u| {
            if u.get_asleep() {
                u.set_asleep(false);
                let lang = s.prefs.language;
                let locked = s.security.locked;
                s.chrome.clock(&u, lang);
                s.vantage.prepare_page(&u, locked);
            }
            if u.get_power_menu_status().is_empty() {
                u.set_power_menu_visible(true);
            }
        });
        bind!(on_power_menu_cancel, |_s, u| {
            if u.get_power_menu_status().is_empty() {
                u.set_power_menu_visible(false);
            }
        });
        bind!(on_power_action, |_s, u, action| {
            if !u.get_power_menu_visible() || !u.get_power_menu_status().is_empty() {
                return;
            }
            let is_reboot = match action.as_str() {
                "poweroff" => false,
                "reboot" => true,
                _ => return,
            };
            u.set_power_menu_status(
                crate::i18n::tr(if is_reboot { "正在重启…" } else { "正在关机…" }).into(),
            );
            if u.get_demo() {
                return;
            }
            std::thread::spawn(move || {
                let (ubus_method, fallback_cmd) = if is_reboot {
                    ("device_reboot", "/sbin/reboot")
                } else {
                    ("device_poweroff", "/sbin/poweroff")
                };
                let ok = std::process::Command::new("ubus")
                    .args([
                        "call",
                        "zwrt_mc.device.manager",
                        ubus_method,
                        r#"{"moduleName":"devui"}"#,
                    ])
                    .status()
                    .is_ok_and(|st| st.success());
                if !ok {
                    let _ = std::process::Command::new(fallback_cmd).status();
                }
            });
        });
        bind!(on_hold_start, |s, _u| {
            s.security.hold_start();
        });
        bind!(on_hold_tick, |s, _u| {
            s.security.hold_tick();
        });
        bind!(on_hold_end, |s, _u, inside| {
            s.security.hold_release(inside);
        });
        bind!(on_hold_cancel, |s, _u| {
            s.security.hold_cancel();
        });
        bind!(on_swipe_unlock, |s, _u, done| {
            s.security.swipe_release(done);
        });
        bind!(on_pin_setup, |s, _u, disable| {
            s.security.setup(disable);
        });
        bind!(on_pin_digit, |s, _u, n| {
            s.security.digit(n);
        });
        bind!(on_pin_key, |s, _u, key| {
            if key.len() == 1
                && let Ok(n) = key.parse::<i32>()
            {
                s.security.digit(n);
            }
        });
        bind!(on_pin_backspace, |s, _u| {
            s.security.backspace();
        });
        bind!(on_pin_submit, |s, _u| {
            s.security.submit();
        });
        bind!(on_pin_cancel, |s, _u| {
            s.security.cancel();
        });
        bind!(on_lock_now, |s, _u| {
            s.security.lock();
            s.features.suspend();
        });
        bind!(on_activity, |_s, _u| {});
        bind!(on_scenario, |s, u| {
            s.scenario = (s.scenario + 1) % 4;
            s.apply_scenario(&u);
        });
        ui.on_exit(|| {
            let _ = slint::quit_event_loop();
        });
        let timer = slint::Timer::default();
        let weak = ui.as_weak();
        let timer_state = state.clone();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(200),
            move || {
                if let Some(ui) = weak.upgrade() {
                    let mut s = timer_state.borrow_mut();
                    s.security.poll();
                    if s.prefs_dirty && s.prefs_changed.elapsed() >= Duration::from_millis(500) {
                        s.flush_preferences(&ui);
                    }
                    s.poll_preferences(&ui);
                    if s.prefs.sleep_seconds != 0
                        && s.last_input.elapsed().as_secs() >= s.prefs.sleep_seconds as u64
                    {
                        if !ui.get_asleep() {
                            s.security.lock();
                        }
                        ui.set_asleep(true);
                    }
                    s.sync_security(&ui);
                    s.update_agent(&ui);
                }
            },
        );
        Ok(Self { ui, state, timer })
    }
    pub fn open(&self, page: &str) -> Result<()> {
        let page = match page {
            "tailscale-home" => "tailscale-network",
            "network-menu" => "connect",
            "apps" | "device-settings" => "manage",
            _ => page,
        };
        self.state.borrow_mut().show(&self.ui, page, true)
    }
    pub fn connect(&self, config: crate::agent::Config) -> Result<()> {
        let mut state = self.state.borrow_mut();
        state.home.m5.enabled=config.local_credentials;
        state.agent = Some(crate::agent::Agent::start(config)?);
        self.ui.set_demo(false);
        self.ui.set_wifi_enabled(false);
        self.ui.set_lock_clock("—:—".into());
        self.ui.set_lock_date("".into());
        self.ui.set_lock_download_path("".into());
        self.ui.set_lock_upload_path("".into());
        self.ui.set_lock_samples(0);
        self.ui.set_tailnet_online(false);
        self.ui
            .set_tailnet_status(crate::i18n::tr("等待查询连接状态").into());
        self.ui.set_tailnet_readings(model(vec![]));
        state.update_agent(&self.ui);
        Ok(())
    }
    #[cfg(test)]
    pub fn wifi_fixture(&self, data: crate::features::Data) {
        self.ui.set_demo(true);
        self.state.borrow_mut().wifi.fixture(&self.ui, data);
    }
    #[cfg(test)]
    pub fn wifi_expire_reveal(&self) {
        self.state.borrow_mut().wifi.expire_reveal(&self.ui);
    }
    #[cfg(test)]
    pub fn wifi_poll_fixture(&self, wifi: Value) {
        self.state.borrow_mut().wifi.poll_fixture(&self.ui, wifi);
    }
    #[cfg(test)]
    pub fn feature_fixture(&self, id: &str, value: Value) {
        let mut state = self.state.borrow_mut();
        state.features.seed(id, value);
        state.feature_revision = u64::MAX;
        self.ui.set_view(7);
        state.render_features(&self.ui);
    }
    #[cfg(test)]
    pub fn feature_data_fixture(&self, id: &str, data: crate::features::Data) {
        let mut state = self.state.borrow_mut();
        state.features.seed_data(id, data);
        state.feature_revision = u64::MAX;
        self.ui.set_view(7);
        self.ui.set_demo(false);
        self.ui
            .set_page_revision(self.ui.get_page_revision().wrapping_add(1));
        state.render_features(&self.ui);
    }
    #[cfg(test)]
    pub fn feature_poll_start(&self) {
        let mut state = self.state.borrow_mut();
        state.features.poll_fixture();
        state.render_features(&self.ui);
    }
    #[cfg(test)]
    pub fn feature_reply(&self, value: Value) {
        let mut state = self.state.borrow_mut();
        state.features.reply_fixture(Ok(value));
        state.render_features(&self.ui);
    }
    #[cfg(test)]
    pub fn feature_stream_fixture(&self, snapshot: &crate::agent::Snapshot) {
        let mut state = self.state.borrow_mut();
        state.features.stream(snapshot);
        state.render_features(&self.ui);
    }
    #[cfg(feature = "device")]
    pub fn activity(&self) {
        self.state.borrow_mut().last_input = Instant::now();
    }
    pub fn fast_present(&self, map: &mut [u8], pitch: usize, rotate: bool) -> crate::vantage::FastResult {
        self.state.borrow_mut().vantage.compose_fast(&self.ui, map, pitch, rotate)
    }
    pub fn record_fast_perf(&self, copy_us: u64, dirty_us: u64) {
        self.state.borrow_mut().vantage.record_fast_perf(copy_us, dirty_us);
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.timer.stop();
        self.state.borrow_mut().flush_preferences(&self.ui);
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;
    #[test]
    fn all_existing_capabilities_match_the_approved_product_roots() {
        let c = Catalog::load().unwrap();
        let agreed: Vec<Value> =
            serde_json::from_str(include_str!("../../design/product-ui/src/features.json"))
                .unwrap();
        assert_eq!(agreed.len(), 82);
        assert_eq!(c.features.len(), agreed.len() + 3);
        for expected in agreed {
            let id = expected["id"].as_str().unwrap();
            let feature = c
                .features
                .iter()
                .find(|f| f.id == id)
                .expect("preserved feature ID");
            let tab = match expected["screen"].as_str().unwrap() {
                "状态" => 0,
                "连接" => 1,
                "管理" => 2,
                _ => panic!("unknown root"),
            };
            assert_eq!(c.tab_for(&feature.group), tab, "{id}");
        }
    }
    #[test]
    fn network_services_and_nested_engines_stay_on_network_tab() {
        let c = Catalog::load().unwrap();
        for id in ["wireguard-service", "tailscale", "proxy", "mihomo"] {
            assert_eq!(c.tab_for(id), 1);
        }
        for id in [
            "tailscale-network",
            "wireguard",
            "proxy-service",
            "proxy-groups",
        ] {
            let f = c.features.iter().find(|f| f.id == id).unwrap();
            assert_eq!(c.tab_for(&f.group), 1);
        }
    }
}

#[cfg(all(unix, test))]
#[test]
fn preference_stamp_detects_same_size_same_timestamp_rename() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("appearance.json");
    let b = root.path().join("new");
    std::fs::write(&a, b"aaaa").unwrap();
    let before = PrefStamp::read(&a).unwrap();
    assert_eq!(Some(before), PrefStamp::read(&a));
    std::fs::write(&b, b"bbbb").unwrap();
    std::fs::File::open(&b).unwrap().set_modified(before.modified).unwrap();
    std::fs::rename(&b, &a).unwrap();
    let after = PrefStamp::read(&a).unwrap();
    assert_eq!(before.size, after.size);
    assert_eq!(before.modified, after.modified);
    assert_ne!(before.identity.1, after.identity.1);
    assert_ne!(before, after);
}
