//! Map authenticated samples to the screen artwork and Slint properties.
use crate::{Palette,Screen,agent::Snapshot,backend::{Backend,Frame,paint,paint_rgb565}};
use core_protocol::telemetry::{RadioState, aggregate_carriers};
use screen_engine::{
    compositor::{FastCompositor, View, rgb8_to_565},
    gesture::{Animation, Deck, Motion, HOME, LOCK, SHADE},
    theme::wallpaper,
};
pub use screen_engine::compositor::FastResult;
use slint::{ComponentHandle,Image,Rgb8Pixel,SharedPixelBuffer};
use std::time::{Duration,Instant};

fn text<const N:usize>(dst:&mut [u8;N],value:&str) {
    dst.fill(0);
    let mut i=0;
    for c in value.chars().filter(|c|!c.is_control()) {
        if i+c.len_utf8()>=N {break;}
        i+=c.encode_utf8(&mut dst[i..]).len();
    }
}

fn image_from_rgb565(raw: &[u16]) -> Image {
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(320, 480);
    let dst = pixels.make_mut_bytes();
    for (i, &v) in raw.iter().enumerate() {
        dst[3 * i] = (((v >> 11) as u32 * 255 + 15) / 31) as u8;
        dst[3 * i + 1] = ((((v >> 5) & 63) as u32 * 255 + 31) / 63) as u8;
        dst[3 * i + 2] = (((v & 31) as u32 * 255 + 15) / 31) as u8;
    }
    Image::from_rgb8(pixels)
}

fn bake_wifi_qr_565(raw: &mut [u16], qr: &Image, dark: bool) {
    let Some(buf) = qr.to_rgb8() else { return };
    if buf.width() != 104 || buf.height() != 104 {
        return;
    }
    let src = buf.as_bytes();
    let bg = if dark { rgb8_to_565(0x18, 0x21, 0x2e) } else { 0xffffu16 };
    let r = 12i32;
    for qy in 0..104usize {
        let cy = if (qy as i32) < r {
            r - 1 - qy as i32
        } else if (qy as i32) >= 104 - r {
            qy as i32 - (104 - r)
        } else {
            0
        };
        let row_dst = (101 + qy) * 320 + 19;
        let row_src = qy * 104 * 3;
        for qx in 0..104usize {
            let cx = if (qx as i32) < r {
                r - 1 - qx as i32
            } else if (qx as i32) >= 104 - r {
                qx as i32 - (104 - r)
            } else {
                0
            };
            if cx > 0 && cy > 0 && cx * cx + cy * cy > r * r {
                continue;
            }
            let p = row_src + qx * 3;
            let v = rgb8_to_565(src[p], src[p + 1], src[p + 2]);
            raw[row_dst + qx] = if v == 0 && dark { bg } else { v };
        }
    }
}

const NIGHT_FILE:&str="/data/u60-screen-515/night-theme";
fn load_night()->i32 {
    std::fs::read_to_string(NIGHT_FILE)
        .ok()
        .and_then(|s|s.trim().parse::<i32>().ok())
        .filter(|n|(0..=2).contains(n))
        .unwrap_or(0)
}

fn flag_on(v:&serde_json::Value)->bool {
    match v {
        serde_json::Value::Bool(b)=>*b,
        serde_json::Value::Number(n)=>n.as_u64()==Some(1),
        serde_json::Value::String(s)=>matches!(s.as_str(),"1"|"true"|"enable"),
        _=>false,
    }
}

pub struct Panel {
    last: Option<Frame>,
    cached: [Option<Frame>; 5],
    stamps: [String; 5],
    compositor: Backend,
    bar_sig: String,
    wp_theme: i32,
    rx: [i32; 48],
    tx: [i32; 48],
    sampled: Option<Instant>,
    offline_since: Option<Instant>,
    anim_at: Option<Instant>,
    anim_start: Option<Instant>,
    anim_frames: u32,
    perf_copy_us: u64,
    perf_dirty_us: u64,
    perf_count: u32,
    failed: bool,
    pub night: i32,
    pub deck: Deck,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            last: None,
            cached: [None, None, None, None, None],
            stamps: Default::default(),
            compositor: Backend::default(),
            bar_sig: String::new(),
            wp_theme: -1,
            rx: [0; 48],
            tx: [0; 48],
            sampled: None,
            offline_since: None,
            anim_at: None,
            anim_start: None,
            anim_frames: 0,
            perf_copy_us: 0,
            perf_dirty_us: 0,
            perf_count: 0,
            failed: false,
            night: load_night(),
            deck: Deck::default(),
        }
    }
}

fn slot_frame(base: &Frame, slot: usize) -> Frame {
    let mut f = base.clone();
    f.page = slot as i32;
    if slot != 1 {
        let cur_rx = f.rx[47];
        let cur_tx = f.tx[47];
        let rate_known = f.rate_known;
        f.rx = [0; 48];
        f.tx = [0; 48];
        if slot == LOCK as usize {
            f.rx[47] = cur_rx;
            f.tx[47] = cur_tx;
            f.rate_known = rate_known;
        } else {
            f.rate_known = 0;
            if slot != 4 {
                f.rx[47] = (cur_rx >= 1) as i32;
                f.tx[47] = (cur_tx >= 1) as i32;
            }
        }
    }
    if slot == LOCK as usize {
        f.wifi_ready = 0;
    }
    f
}

impl Panel {
    pub fn step_anim(&mut self, ui: &Screen) {
        let now = Instant::now();
        if self.anim_start.is_none() {
            self.anim_start = Some(now);
            self.anim_frames = 0;
        }
        self.anim_frames = self.anim_frames.saturating_add(1);
        let dt = self
            .anim_at
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_secs_f32())
            .unwrap_or(1.0 / 60.0);
        let step = Animation::new(dt);
        let mut active = false;

        if !ui.get_vantage_dragging() {
            let (v, a) = step.carousel(ui.get_vantage_page_x());
            if (v - ui.get_vantage_page_x()).abs() > 0.01 {
                ui.set_vantage_page_x(v);
            }
            active |= a;
        }
        if !ui.get_vantage_shade_dragging() {
            let tgt = ui.get_vantage_shade_target();
            let (v, a) = step.sheet(ui.get_vantage_shade_y(), tgt);
            if (v - ui.get_vantage_shade_y()).abs() > 0.01 {
                ui.set_vantage_shade_y(v);
            }
            active |= a;
        }
        if !ui.get_vantage_lock_dragging() {
            let tgt = ui.get_vantage_lock_target();
            let (v, a) = step.sheet(ui.get_vantage_lock_y(), tgt);
            if (v - ui.get_vantage_lock_y()).abs() > 0.01 {
                ui.set_vantage_lock_y(v);
            }
            active |= a;
        }
        if !ui.get_vantage_sub_dragging() {
            let tgt = ui.get_vantage_sub_target();
            let (v, a) = step.subpage(ui.get_vantage_sub_x(), tgt);
            if (v - ui.get_vantage_sub_x()).abs() > 0.01 {
                ui.set_vantage_sub_x(v);
            }
            active |= a;
        }
        if !active {
            if let Some(started) = self.anim_start.take() {
                let ms = started.elapsed().as_millis();
                if self.anim_frames >= 3 && ms > 0 {
                    let fps = (self.anim_frames as f64) * 1000.0 / (ms as f64);
                    if self.perf_count > 0 {
                        let c_ms = (self.perf_copy_us as f64) / (self.perf_count as f64 * 1000.0);
                        let d_ms = (self.perf_dirty_us as f64) / (self.perf_count as f64 * 1000.0);
                        eprintln!(
                            "anim: {} frames in {}ms ({:.1} fps) [fast n={} copy={:.2}ms dirtyfb={:.2}ms]",
                            self.anim_frames, ms, fps, self.perf_count, c_ms, d_ms
                        );
                    } else {
                        eprintln!("anim: {} frames in {}ms ({:.1} fps)", self.anim_frames, ms, fps);
                    }
                }
            }
            self.perf_copy_us = 0;
            self.perf_dirty_us = 0;
            self.perf_count = 0;
            self.anim_frames = 0;
            self.anim_at = None;
            ui.set_vantage_animating(false);
        }
    }
    pub fn record_fast_perf(&mut self, copy_us: u64, dirty_us: u64) {
        if self.anim_start.is_some() {
            self.perf_copy_us = self.perf_copy_us.saturating_add(copy_us);
            self.perf_dirty_us = self.perf_dirty_us.saturating_add(dirty_us);
            self.perf_count = self.perf_count.saturating_add(1);
        }
    }
    pub fn compose_fast(&mut self, ui: &Screen, dst: &mut [u8], pitch: usize, rotate: bool) -> FastResult {
        let scene = View {
            layers: ui.layers(),
            ready: ui.get_vantage_ready(),
            classic: ui.get_vantage_classic(),
            subpage: ui.get_view() != 0,
            home: ui.get_vantage_home_page(),
            dx: ui.get_vantage_page_x(),
            shade: ui.get_vantage_page() == SHADE,
            shade_y: ui.get_vantage_shade_y(),
            lock_y: ui.get_vantage_lock_y(),
            pin_enabled: ui.get_pin_enabled(),
            password_visible: ui.get_home_wifi_revealed() && ui.get_home_wifi_ready(),
            dark: ui.global::<Palette>().get_dark(),
        }.scene();
        self.compositor.compose(scene, dst, pitch, rotate)
    }

    pub fn select(&mut self, ui: &Screen, page: i32, locked: bool) {
        let subpage = ui.get_view() != 0;
        let motion = self.deck.select(page, subpage, ui.get_vantage_page_x());
        match motion {
            Motion::OpenShade => ui.set_vantage_shade_target(0.0),
            Motion::CloseShade => ui.set_vantage_shade_target(-480.0),
            Motion::Glide(x) => ui.set_vantage_page_x(x),
            Motion::None => {}
        }
        if motion != Motion::None {
            ui.set_vantage_animating(true);
        }
        if subpage {
            ui.set_vantage_page(self.deck.page());
            self.sync_subpage(ui);
        } else {
            ui.set_vantage_home_page(self.deck.home());
            self.prepare_page(ui, locked);
        }
    }

    pub fn follow_link(&mut self, ui: &Screen) {
        if self.deck.follow_link(ui.get_view() != 0) {
            ui.set_vantage_shade_dragging(false);
            ui.set_vantage_shade_y(-480.0);
            ui.set_vantage_shade_target(-480.0);
            ui.set_vantage_page(self.deck.page());
        }
    }

    pub fn paint_shade_brightness(&mut self, ui: &Screen, brightness: i32) {
        if self.failed || ui.get_vantage_classic() {
            return;
        }
        let Some(mut base) = self.last.clone() else {
            return;
        };
        base.theme = wallpaper(ui.global::<Palette>().get_dark(),self.night);
        base.brightness = brightness.clamp(10, 100);
        let stamp = ui.get_lock_clock().to_string();
        let _ = self.paint_slot(ui, &base, SHADE as usize, &stamp, self.deck.page() == SHADE);
    }
    fn paint_slot(&mut self, ui: &Screen, base: &Frame, slot: usize, stamp: &str, primary: bool) -> bool {
        let f = slot_frame(base, slot);
        let qr_img = if slot == 2 && ui.get_home_wifi_ready() {
            let img = ui.get_home_wifi_qr();
            (img.size().width == 104 && img.size().height == 104).then_some(img)
        } else {
            None
        };
        let eff_stamp = if slot == 2 {
            format!("{}|qr={}|d={}", stamp, qr_img.is_some() as u8, ui.global::<Palette>().get_dark() as u8)
        } else {
            stamp.to_string()
        };
        if self.cached[slot].as_ref() == Some(&f) && self.stamps[slot] == eff_stamp && self.compositor.cached(slot) {
            return true;
        }
        let Some(mut raw565) = paint_rgb565(&f) else {
            return false;
        };
        let image = image_from_rgb565(&raw565);
        if let Some(ref qr) = qr_img {
            bake_wifi_qr_565(&mut raw565, qr, ui.global::<Palette>().get_dark());
        }
        if !self.compositor.install(slot, raw565) {
            return false;
        }
        match slot {
            0 => ui.set_vantage_img_0(image.clone()),
            1 => ui.set_vantage_img_1(image.clone()),
            2 => ui.set_vantage_img_2(image.clone()),
            3 => ui.set_vantage_img_lock(image.clone()),
            4 => ui.set_vantage_img_shade(image.clone()),
            _ => {}
        }
        if primary {
            ui.set_vantage_image(image);
        }
        self.cached[slot] = Some(f);
        self.stamps[slot] = eff_stamp;
        true
    }
    pub fn save_night(&self) {
        let dir=std::path::Path::new("/data/u60-screen-515");
        if !dir.is_dir() || std::fs::symlink_metadata(dir).is_ok_and(|m|m.file_type().is_symlink()) {
            return;
        }
        let tmp=dir.join("night-theme.new");
        if std::fs::write(&tmp,format!("{}\n",self.night.clamp(0,2))).is_ok() {
            let _=std::fs::rename(&tmp,NIGHT_FILE);
        }
    }
    pub fn sync_theme(&mut self,ui:&Screen) {
        let theme=wallpaper(ui.global::<Palette>().get_dark(), self.night);
        let mode=!ui.get_vantage_classic() && (ui.get_vantage_ready() || self.last.is_some());
        let pal=ui.global::<Palette>();
        if pal.get_vantage_mode()!=mode { pal.set_vantage_mode(mode); }
        if pal.get_vantage_theme()!=theme { pal.set_vantage_theme(theme); }
        if mode && !self.failed && self.wp_theme!=theme {
            let wf=Frame{page:5,theme,brightness:80,battery:80,..Default::default()};
            if let Some(img)=paint(&wf) {
                pal.set_vantage_wallpaper(img);
                pal.set_vantage_has_wallpaper(true);
                self.wp_theme=theme;
            }
        }
    }
    fn sync_bar(&mut self, ui: &Screen, frame: &Frame) {
        let active = (frame.rx[47] >= 1 || frame.tx[47] >= 1) as i32;
        let signature = format!("{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            ui.get_lock_clock(), frame.theme, frame.battery, frame.charging, frame.external,
            frame.bypass, frame.rev_chg, frame.bars, frame.airplane, active);
        if self.bar_sig == signature && ui.get_vantage_has_statusbar() {
            return;
        }
        let mut bar = frame.clone();
        bar.page = 6;
        if let Some(image) = paint(&bar) {
            ui.set_vantage_statusbar(image);
            ui.set_vantage_has_statusbar(true);
            self.bar_sig = signature;
        }
    }

    pub fn sync_subpage(&mut self, ui: &Screen) {
        self.sync_theme(ui);
        if self.failed || ui.get_vantage_classic() { return; }
        let page = self.deck.page();
        if ui.get_vantage_page() != page {
            ui.set_vantage_page(page);
        }
        if page != SHADE && !ui.get_vantage_shade_dragging() && ui.get_vantage_shade_target() > -1.0 {
            ui.set_vantage_shade_target(-480.0);
            if ui.get_vantage_shade_y() > -479.0 {
                ui.set_vantage_animating(true);
            }
        }
        let Some(mut bf)=self.last.clone() else { return };
        bf.theme = wallpaper(ui.global::<Palette>().get_dark(), self.night);
        self.sync_bar(ui, &bf);
        // Keep pull-down shade fresh for top-bar pull from any subpage.
        let stamp = ui.get_lock_clock().to_string();
        bf.brightness = ui.get_brightness().clamp(10, 100);
        let _ = self.paint_slot(ui, &bf, SHADE as usize, &stamp, page == SHADE);
    }
    pub fn clear(&mut self,ui:&Screen) {
        if self.last.take().is_some(){
            ui.set_vantage_ready(false);
            ui.set_vantage_image(Image::default());
            ui.set_vantage_img_0(Image::default());
            ui.set_vantage_img_1(Image::default());
            ui.set_vantage_img_2(Image::default());
            ui.set_vantage_img_shade(Image::default());
            ui.set_vantage_img_lock(Image::default());
        }
        self.cached = [None, None, None, None, None];
        self.stamps = Default::default();
        self.compositor = Backend::default();
        self.anim_at = None;
        self.anim_start = None;
        self.anim_frames = 0;
        self.perf_copy_us = 0;
        self.perf_dirty_us = 0;
        self.perf_count = 0;
        ui.set_vantage_dragging(false);
        ui.set_vantage_shade_dragging(false);
        ui.set_vantage_lock_dragging(false);
        ui.set_vantage_sub_dragging(false);
        ui.set_vantage_animating(false);
        ui.set_vantage_page_x(0.0);
        ui.set_vantage_shade_y(-480.0);
        ui.set_vantage_shade_target(-480.0);
        ui.set_vantage_lock_y(0.0);
        ui.set_vantage_lock_target(0.0);
        ui.set_vantage_sub_x(0.0);
        ui.set_vantage_sub_target(0.0);
        ui.global::<Palette>().set_vantage_mode(false);
        ui.set_vantage_has_statusbar(false);
        self.bar_sig.clear();
        self.sampled=None; self.offline_since=None; self.rx.fill(0);self.tx.fill(0);
        self.deck = Deck::default();
    }
    pub fn prepare_page(&mut self, ui: &Screen, locked: bool) {
        self.sync_theme(ui);
        if self.failed || ui.get_pin_visible() || ui.get_vantage_classic() {
            self.clear(ui);
            return;
        }
        if !locked && ui.get_view() != 0 {
            self.sync_subpage(ui);
            return;
        }
        if locked {
            self.deck = Deck::default();
            ui.set_vantage_dragging(false);
            ui.set_vantage_shade_dragging(false);
            ui.set_vantage_lock_dragging(false);
            ui.set_vantage_sub_dragging(false);
            ui.set_vantage_home_page(HOME);
            ui.set_vantage_page_x(0.0);
            ui.set_vantage_shade_y(-480.0);
            ui.set_vantage_shade_target(-480.0);
            ui.set_vantage_lock_y(0.0);
            ui.set_vantage_lock_target(0.0);
            ui.set_vantage_sub_x(0.0);
            ui.set_vantage_sub_target(0.0);
        } else {
            if !ui.get_vantage_lock_dragging() && ui.get_vantage_lock_target() > -1.0 {
                ui.set_vantage_lock_y(-480.0);
                ui.set_vantage_lock_target(-480.0);
            }
            if self.deck.page() == SHADE {
                if !ui.get_vantage_shade_dragging() && ui.get_vantage_shade_target() < -1.0 {
                    ui.set_vantage_shade_y(0.0);
                    ui.set_vantage_shade_target(0.0);
                }
            } else if (0..=2).contains(&self.deck.page()) {
                ui.set_vantage_home_page(self.deck.page());
                if !ui.get_vantage_shade_dragging() && ui.get_vantage_shade_target() > -1.0 {
                    ui.set_vantage_shade_target(-480.0);
                    if ui.get_vantage_shade_y() > -479.0 {
                        ui.set_vantage_animating(true);
                    }
                }
            }
        }
        let Some(mut frame) = self.last.clone() else { return };
        frame.page = if locked { LOCK } else { self.deck.page() };
        frame.theme = wallpaper(ui.global::<Palette>().get_dark(), self.night);
        frame.brightness = ui.get_brightness().clamp(10, 100);
        if locked {
            frame.wifi_ready = 0;
        }
        self.show(ui, frame);
    }
    fn show(&mut self,ui:&Screen,f:Frame) {
        if self.failed {return}
        let stamp=ui.get_lock_clock().to_string();
        let active_slot = (f.page.clamp(0, 4)) as usize;
        if !self.paint_slot(ui, &f, active_slot, &stamp, true) {
            self.clear(ui);self.failed=true;
            eprintln!("5.15: new artwork unavailable, retaining classic interface");
            return;
        }
        // Pre-warm sibling layers (normalized per-slot so static pages stay 100% cache-hit).
        if active_slot == LOCK as usize {
            let _ = self.paint_slot(ui, &f, HOME as usize, &stamp, false);
        } else {
            for slot in [0usize, 1, 2, 4] {
                if slot != active_slot {
                    let _ = self.paint_slot(ui, &f, slot, &stamp, false);
                }
            }
        }
        ui.set_vantage_page(f.page);
        if f.page != LOCK && !ui.get_vantage_lock_dragging() && ui.get_vantage_lock_target() > -1.0 {
            ui.set_vantage_lock_y(-480.0);
            ui.set_vantage_lock_target(-480.0);
        }
        if (0..=2).contains(&f.page) {
            ui.set_vantage_home_page(f.page);
        }
        self.last=Some(f);
        ui.set_vantage_ready(true);
        self.sync_theme(ui);
    }
    pub fn refresh(&mut self,ui:&Screen,s:&Snapshot,day:&str,month:&str,meta:(i32,i32,i32)) {
        self.sync_theme(ui);
        if !crate::backend::HAS_ARTWORK {
            return;
        }
        if self.failed || ui.get_pin_visible() ||
            ui.get_vantage_classic() || !s.authenticated {
            self.clear(ui);return;
        }
        if ui.get_asleep() {
            self.offline_since = None;
            if self.last.as_ref().is_some_and(|f| f.page != LOCK) {
                self.prepare_page(ui, true);
            }
            return;
        }
        let none=serde_json::Value::Null;
        let snapshot=s.telemetry();
        let signal=if snapshot.device.radio_state == RadioState::Available {
            s.get("signal").unwrap_or(&none)
        } else { &none };
        let operating=s.get("operating").unwrap_or(&none);
        let charger=s.get("charger").unwrap_or(&none);
        let airplane=snapshot.device.radio_state == RadioState::Airplane;
        let data_ready = ui.get_connection_live()
            && s.get("battery").is_some()
            && (0..=100).contains(&ui.get_battery_level())
            && (airplane || s.get("signal").is_some());
        if !data_ready {
            if self.last.is_some() {
                let since = *self.offline_since.get_or_insert_with(Instant::now);
                if since.elapsed() < Duration::from_secs(5) {
                    self.prepare_page(ui, ui.get_locked());
                    return;
                }
            }
            self.clear(ui);
            return;
        }
        self.offline_since = None;
        if ui.get_locked(){self.deck = Deck::default();}
        let on_subpage = !ui.get_locked() && ui.get_view() != 0;
        let page=if ui.get_locked(){LOCK}else{self.deck.page()};
        let cpu_val = snapshot.device.cpu_percent.map_or(-1, |v| v.round() as i32);
        let temp_val = snapshot.device.temperature_c.map_or(-99, |v| v.round() as i32);
        let mut p=Frame{
            page,theme:wallpaper(ui.global::<Palette>().get_dark(), self.night),
            brightness:ui.get_brightness().clamp(10,100),
            battery:ui.get_battery_level(), charging:ui.get_charging() as i32,
            bypass:ui.get_bypass_power() as i32,external:ui.get_external_power() as i32,
            bars:ui.get_signal_level().clamp(0,4),
            online:ui.get_network_online() as i32,airplane:airplane as i32,
            data_on:(!airplane && operating["mobile_data"]["enabled"]!=false) as i32,
            clients:ui.get_client_count().parse::<i32>().unwrap_or(-1),
            wifi_ready:(ui.get_home_wifi_ready() && !ui.get_locked()) as i32,
            wifi5:ui.get_home_wifi_band().contains('5') as i32,
            split:ui.get_home_wifi_switchable() as i32,
            cpu:cpu_val,
            temp:temp_val,
            hst:ui.get_rail_active() as i32,
            roaming:flag_on(&signal["roaming"]) as i32,
            rev_chg:flag_on(&charger["otg_powerbank_state"]) as i32,
            traf_pct:meta.0.clamp(0,100),
            traf_warn:(meta.1!=0) as i32,
            sim_slot:meta.2.clamp(0,2),
            ..Default::default()
        };
        let radio=snapshot.radio;
        p.rsrp=radio.rsrp_dbm.map_or(0,|v|v.round() as i32);
        p.registered=(!airplane && p.rsrp<0 && ui.get_signal_level()>0) as i32;
        p.sinr10=radio.sinr_db.map_or(-9999,|v|(v*10.0).round() as i32);
        p.bandwidth=radio.bandwidth_mhz.unwrap_or(0.0) as i32;
        let primary_band = crate::agent::model::text(&signal[radio.band_key()]);
        let (ca_cnt, ca_band, ca_bw) = aggregate_carriers(signal, &primary_band);
        if ca_cnt >= 2 {
            p.ca_cnt = ca_cnt;
            text(&mut p.band, &ca_band);
            if ca_bw > p.bandwidth {
                p.bandwidth = ca_bw;
            }
        } else {
            text(&mut p.band, &primary_band);
        }
        text(&mut p.carrier,&ui.get_carrier_label());
        text(&mut p.rat,&ui.get_network_mode());
        text(&mut p.radio,&ui.get_cell_info());
        text(&mut p.detail,&ui.get_network_mode());
        text(&mut p.power,&ui.get_power_label());
        text(&mut p.today,day);text(&mut p.month,month);
        {
            use slint::Model;
            let svcs = ui.get_home_services();
            let mut mihomo_tag = String::new();
            let mut ts_tag = String::new();
            let mut ts_sub = String::new();
            let mut wg_tag = String::new();
            for i in 0..svcs.row_count() {
                if let Some(row) = svcs.row_data(i) {
                    match row.id.as_str() {
                        "mihomo" => {
                            mihomo_tag = row.tag.to_string();
                        }
                        "tailscale-network" => {
                            ts_tag = row.tag.to_string();
                            ts_sub = row.subtitle.to_string();
                        }
                        "wireguard-service" => {
                            wg_tag = row.tag.to_string();
                        }
                        _ => {}
                    }
                }
            }
            let mihomo_txt = match mihomo_tag.as_str() {
                "on" => "运行中 · 点击切换策略组",
                "off" => "已停止 · 点击开启代理",
                "attention" => "状态异常 · 点击检查",
                _ => "",
            };
            let mesh_txt = match ts_tag.as_str() {
                "on" if wg_tag == "off" => "TS 备路运行中 · 查看三地路径",
                "on" => "主备正常 · WG 主路 / TS 备路",
                "attention" if ts_sub.contains("备用") => "备用接管 · TS 备路在线",
                "attention" => "需检查 · WG/TS 异常",
                "off" => match wg_tag.as_str() {
                    "on" => "WG 运行中 · 查看三地路径",
                    "attention" => "需检查 · WG 异常",
                    _ => "已停止 · WG 主路 / TS 备路",
                },
                "unknown" => "待核验 · WG 主路 / TS 备路",
                _ => match wg_tag.as_str() {
                    "on" => "WG 运行中 · 查看三地路径",
                    "attention" => "需检查 · WG 异常",
                    "off" => "已停止 · 查看三地路径",
                    _ => "",
                },
            };
            text(&mut p.mihomo, mihomo_txt);
            text(&mut p.mesh, mesh_txt);
        }
        if p.wifi_ready!=0 {
            text(&mut p.ssid,&ui.get_home_wifi_name());
            let wb = ui.get_home_wifi_band();
            let wb_str = if wb.contains('5') && !wb.contains("Wi-Fi") {
                format!("{wb} · Wi-Fi 7")
            } else {
                wb.to_string()
            };
            text(&mut p.wifiband,&wb_str);
        }
        if let Some((rx,tx))=snapshot.traffic.kbps(){
            if self.sampled.is_none_or(|t|t.elapsed()>=Duration::from_millis(980)) {
                self.rx.rotate_left(1);self.tx.rotate_left(1);
                self.sampled=Some(Instant::now());
            }
            self.rx[47]=rx;self.tx[47]=tx;p.rate_known=1;
            p.rx=self.rx;p.tx=self.tx;
        }else{
            self.sampled=None;self.rx.fill(0);self.tx.fill(0);
        }
        // Freeze background C repaints during active finger drag or sheet/carousel animation (7.3.9 parity).
        if self.last.is_some()
            && (ui.get_vantage_dragging()
                || ui.get_vantage_shade_dragging()
                || ui.get_vantage_lock_dragging()
                || ui.get_vantage_sub_dragging()
                || ui.get_vantage_animating())
        {
            return;
        }
        if on_subpage {
            self.sync_bar(ui, &p);
            self.last = Some(p);
            return;
        }
        self.show(ui,p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use screen_engine::gesture::{Action, action};
    use screen_engine::compositor::{compose_carousel_rot180, compose_sheet_rot180};

    fn rotate_180_565(pixels: &[u16]) -> Vec<u16> {
        pixels.iter().rev().copied().collect()
    }
    #[test]
    fn bounded_and_no_destructive_shortcuts(){
        use Action::*;
        assert_eq!(action(1,120,55,0,90),Page(4));
        assert_eq!(action(4,220,58,0,0),Theme);
        assert_eq!(action(4,250,113,200,1),Brightness(100));
        assert_eq!(action(4,244,113,-300,1),Brightness(10));
        assert_eq!(action(4,160,58,0,0),Open("usb"));
        assert_eq!(action(4,282,58,0,0),Open("screen-prefs"));
        assert_eq!(action(3,20,34,100,10),Ignore);
        assert_eq!(action(2,-1,45,0,0),Ignore);
        assert_eq!(action(2,5,44,0,25),Ignore);
        assert_eq!(action(1,55,160,-61,0),Page(2));
        assert_eq!(action(1,104,185,55,8),Page(0));
        assert_eq!(action(1,85,303,0,0),Open("usage"));
        assert_eq!(action(1,204,303,0,0),Open("clients"));
        assert_eq!(action(0,110,377,1,0),Open("tailscale-network"));
        assert_eq!(action(4,120,210,0,0),Open("proxy-groups"));
        assert_eq!(action(4,120,280,0,0),Open("tailscale-network"));
        assert_eq!(action(4,120,350,0,0),Wallpaper);
        assert_eq!(action(4,80,415,0,0),Open("manage"));
        assert_eq!(action(4,270,407,0,0),Classic);
        for page in [0,1,2,3,4] {
            for x in 0..320 {
                for y in 0..480 {
                    if let Open(id)=action(page,x,y,0,0) {
                        assert!(!matches!(id,"reboot"|"factory-reset"|"at-terminal"|"backup"|"poweroff"));
                    }
                }
            }
        }
    }
    #[test]
    fn fast_rot180_compositor_matches_logical_composition_bit_for_bit() {
        const W: usize = 320;
        const H: usize = 480;
        let mk = |tag: u16| -> Vec<u16> {
            let mut v = vec![0u16; W * H];
            for y in 0..H {
                for x in 0..W {
                    v[y * W + x] = (tag << 13) | (((y as u16) & 0x3f) << 7) | ((x as u16) & 0x7f);
                }
            }
            v
        };
        let p0 = mk(1);
        let p1 = mk(2);
        let p2 = mk(3);
        let r0 = rotate_180_565(&p0);
        let r1 = rotate_180_565(&p1);
        let r2 = rotate_180_565(&p2);
        let mut dst = vec![0u8; W * H * 2];
        for dx in [-180i32, -37, 0, 45, 211] {
            compose_carousel_rot180(&mut dst, &r1, &r0, &r2, dx);
            for ly in [0usize, 13, 240, 479] {
                for lx in [0usize, 1, 44, 45, 139, 140, 210, 211, 282, 283, 319] {
                    let expected = if dx >= 0 {
                        let d = dx as usize;
                        if lx < d { p0[ly * W + (W - d + lx)] } else { p1[ly * W + (lx - d)] }
                    } else {
                        let k = (-dx) as usize;
                        if lx < W - k { p1[ly * W + (lx + k)] } else { p2[ly * W + (lx - (W - k))] }
                    };
                    let px = W - 1 - lx;
                    let py = H - 1 - ly;
                    let off = (py * W + px) * 2;
                    let got = u16::from_le_bytes([dst[off], dst[off + 1]]);
                    assert_eq!(got, expected, "carousel mismatch dx={dx} lx={lx} ly={ly}");
                }
            }
        }
        // Vertical sheet (shade/cover): logical 0..split is top (p2), split..480 is base (p1).
        let (y1, y2, sp) = compose_sheet_rot180(&mut dst, Some(&r1), &r2, -320, None, 0x1234);
        assert_eq!((y1, y2, sp), (0, 480, 160));
        for ly in [0usize, 157, 160, 300, 479] {
            for lx in [0usize, 159, 319] {
                let expected = if ly < 160 { p2[(480 - 160 + ly) * W + lx] } else { p1[ly * W + lx] };
                let px = W - 1 - lx;
                let py = H - 1 - ly;
                let off = (py * W + px) * 2;
                let got = u16::from_le_bytes([dst[off], dst[off + 1]]);
                assert_eq!(got, expected, "sheet mismatch lx={lx} ly={ly}");
            }
        }
    }
    #[test]
    fn signal_text_and_units(){
        let mut label=[0;9];text(&mut label,"移动网络\0");
        assert_eq!(std::str::from_utf8(&label[..6]).unwrap(),"移动");
        assert_eq!(label[6..],[0;3]);
        let rate = |value: &serde_json::Value| {
            let raw = serde_json::json!({"real_rx_speed":value, "real_tx_speed":0});
            core_protocol::telemetry::Traffic::read(&raw, RadioState::Available)
                .kbps().map(|(rx, _)| rx)
        };
        assert_eq!(rate(&serde_json::json!("1250000")),Some(10000));
        assert_eq!(rate(&serde_json::json!(-1)),None);
        assert_eq!(rate(&serde_json::Value::Null),None);

        let mut base = Frame::default();
        base.rx[0] = 1200;
        base.rx[47] = 86400;
        base.tx[47] = 12300;
        base.rate_known = 1;
        let lock = slot_frame(&base, LOCK as usize);
        assert_eq!(lock.rx[0], 0);
        assert_eq!(lock.rx[47], 86400);
        assert_eq!(lock.tx[47], 12300);
        assert_eq!(lock.rate_known, 1);
        let radio = slot_frame(&base, 0);
        assert_eq!(radio.rx[47], 1);
        assert_eq!(radio.rate_known, 0);
        let ca = serde_json::json!({
            "nr5g_pci": 101,
            "nr5g_action_channel": 627264,
            "nr5g_action_band": "n78",
            "nr5g_bandwidth": "100",
            "nrca": "101,n78,0,627264,100;101,n78,1,633984,100"
        });
        let (cnt, band, bw) = aggregate_carriers(&ca, "n78");
        assert_eq!((cnt, band.as_str(), bw), (2, "n78+n78", 200));
    }

    #[cfg(u60_native)]
    #[test]
    fn arm64_panel_and_real_slint_gestures()->anyhow::Result<()> {
        use crate::{app::App,config::Preferences,platform};
        use slint::{LogicalPosition,platform::{WindowEvent,PointerEventButton}};
        use serde_json::json;
        let window=platform::install()?;
        let app=App::new(Preferences::default(),None)?;
        let ui=&app.ui;
        ui.show()?;
        ui.set_demo(true);
        ui.set_connection_live(true);
        ui.set_power_label("正在充电".into());
        ui.set_battery_level(79);ui.set_charging(true);ui.set_external_power(true);
        ui.set_network_mode("5G SA".into());ui.set_signal_level(3);
        ui.set_carrier_label("中国移动".into());
        ui.set_cell_info("n41  ·  100 MHz".into());
        ui.set_client_count("3".into());
        ui.set_home_services(std::rc::Rc::new(slint::VecModel::from(vec![
            crate::MenuEntry {
                id: "mihomo".into(),
                title: "Mihomo".into(),
                subtitle: "运行中".into(),
                tag: "on".into(),
            },
            crate::MenuEntry {
                id: "tailscale-network".into(),
                title: "三地互联".into(),
                subtitle: "主备正常".into(),
                tag: "on".into(),
            },
        ])).into());
        let sample=Snapshot::live_fixture(&[
            ("battery",json!({"capacity":79,"temperature_c":35})),
            ("signal",json!({"nr5g_rsrp":-88,"nr5g_snr":16.2,"nr5g_action_band":"n41","nr5g_bandwidth":100})),
            ("health",json!({"cpu_pct":19})),
            ("traffic",json!({"real_rx_speed":10800000,"real_tx_speed":975000})),
            ("operating",json!({"airplane":{"enabled":false},"mobile_data":{"enabled":true}})),
        ]);
        let refresh=|s:&Snapshot|{app.state.borrow_mut().vantage.refresh(ui,s,"1.84 GB","32.6 GB",(85,1,1));};
        let settle = || {
            for _ in 0..48 {
                if !ui.get_vantage_animating() {
                    break;
                }
                ui.invoke_vantage_anim_tick();
            }
            slint::platform::update_timers_and_animations();
        };
        let render=|name:&str|->anyhow::Result<()>{
            settle();
            refresh(&sample);
            slint::platform::update_timers_and_animations();
            let pixels=platform::capture(&window,false);
            assert_eq!(pixels.len(),320*480);
            assert!(ui.get_vantage_ready(),"no native frame {}",name);
            if let Some(dir)=std::env::var_os("U60_TEST_FRAMES") {
                let dir=std::path::PathBuf::from(dir);
                platform::save_png(&dir.join(format!("{name}.png")),&pixels)?;
            }
            Ok(())
        };
        let swipe=|x:f32,y:f32,dx:f32,dy:f32|{
            let p=LogicalPosition::new(x,y);
            let q=LogicalPosition::new(x+dx,y+dy);
            window.dispatch_event(WindowEvent::PointerPressed{position:p,button:PointerEventButton::Left});
            window.dispatch_event(WindowEvent::PointerMoved{position:q});
            window.dispatch_event(WindowEvent::PointerReleased{position:q,button:PointerEventButton::Left});
        };
        slint::platform::update_timers_and_animations();
        assert!(ui.get_locked());
        render("lock")?;
        assert_eq!(ui.get_vantage_page(),3);
        swipe(156.,385.,0.,-17.);assert!(ui.get_locked());
        assert!(ui.get_vantage_animating(),"short lock pull must animate spring-back");
        settle();
        assert!(!ui.get_vantage_animating() && ui.get_vantage_lock_y().abs() < 0.5);
        swipe(156.,399.,0.,-127.);assert!(!ui.get_locked());
        assert!(ui.get_vantage_animating() && ui.get_vantage_lock_y() < -10.0,"unlock must animate fly-off");
        settle();
        assert!(!ui.get_vantage_animating() && ui.get_vantage_lock_y() <= -479.0);
        ui.invoke_theme(false);
        {let mut st=app.state.borrow_mut();
         for i in 0..48 {
             st.vantage.rx[i]=28000+(i as i32*991%19000)+(i as i32%12)*4800;
             st.vantage.tx[i]=500+(i as i32*117%1700)+(i as i32%8)*970;
         }}
        render("home-light")?;
        assert_eq!(ui.get_vantage_page(),1);
        swipe(110.,8.,0.,152.);
        assert!(ui.get_vantage_animating() && ui.get_vantage_shade_y() > -479.0 && ui.get_vantage_shade_y() < 0.0,"pull shade must animate into place");
        render("shade-light")?;
        assert_eq!(ui.get_vantage_page(),4);
        assert!(ui.get_vantage_shade_y().abs() < 0.5);
        swipe(219.,55.,0.,0.);render("shade-dark")?;
        assert!(ui.global::<Palette>().get_dark());
        swipe(200.,290.,0.,-117.);
        assert!(ui.get_vantage_animating(),"pushing shade up must animate dismiss");
        render("home-dark")?;
        assert_eq!(ui.get_vantage_page(),1);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        swipe(80.,154.,120.,1.);
        assert!(ui.get_vantage_animating() && ui.get_vantage_page_x() < -10.0,"horizontal swipe must glide smoothly");
        render("radio")?;
        assert_eq!(ui.get_vantage_page(),0);
        assert!(ui.get_vantage_page_x().abs() < 0.5);
        swipe(80.,154.,120.,1.);
        ui.set_home_show_wifi(true);
        ui.set_home_wifi_ready(true);
        ui.set_home_wifi_name("U60 Pro".into());
        ui.set_home_wifi_band("5 GHz".into());
        ui.set_home_wifi_qr(
            crate::features::qr_thumbnail_themed("WIFI:T:WPA;S:U60 Pro;P:12345678;;", 104, 2, true)
                .expect("dark wifi qr"),
        );
        render("wifi")?;
        assert_eq!(ui.get_vantage_page(),2);
        let rgb565 = |px: slint::platform::software_renderer::Rgb565Pixel| -> (i32, i32, i32) {
            let v = px.0 as i32;
            (
                ((v >> 11) & 0x1f) * 255 / 31,
                ((v >> 5) & 0x3f) * 255 / 63,
                (v & 0x1f) * 255 / 31,
            )
        };
        {
            // Pixel-level regression check: dark-mode Wi-Fi QR must have zero bright white border ring.
            let wifi_px = platform::capture(&window, false);
            let mut bright_ring = 0usize;
            for x in 18..=123 {
                for y in [100usize, 101, 204, 205] {
                    let (r, g, b) = rgb565(wifi_px[y * 320 + x]);
                    if r > 210 && g > 210 && b > 210 {
                        bright_ring += 1;
                    }
                }
            }
            for y in 100..=205 {
                for x in [18usize, 19, 122, 123] {
                    let (r, g, b) = rgb565(wifi_px[y * 320 + x]);
                    if r > 210 && g > 210 && b > 210 {
                        bright_ring += 1;
                    }
                }
            }
            assert_eq!(bright_ring, 0, "dark QR still has a bright border ring");
        }
        {
            // Pixel-level regression check: Korean Hangul button in Appearance (view == 3) under zh-Hans must render visible glyphs.
            ui.set_language("zh-Hans".into());
            ui.set_view(3);
            slint::platform::update_timers_and_animations();
            let pref_px = platform::capture(&window, false);
            // Row 2, 3rd language button ("한국어") sits in the right third around x=212..304, y=150..194.
            let (bgr, bgg, bgb) = rgb565(pref_px[156 * 320 + 218]);
            let mut hangul_ink = 0usize;
            for y in 160..=186 {
                for x in 226..=292 {
                    let (r, g, b) = rgb565(pref_px[y * 320 + x]);
                    let diff = (r - bgr).abs() + (g - bgg).abs() + (b - bgb).abs();
                    if diff > 60 {
                        hangul_ink += 1;
                    }
                }
            }
            assert!(
                hangul_ink >= 40,
                "Korean Hangul label rendered blank under zh-Hans: ink_px={hangul_ink}"
            );
            ui.set_view(0);
            slint::platform::update_timers_and_animations();
        }
        ui.set_wifi_expanded(true);
        slint::platform::update_timers_and_animations();
        swipe(150.,12.,0.,134.);
        assert_eq!(ui.get_vantage_page(), 2);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        assert!(ui.get_vantage_shade_target() <= -479.0);
        assert!(!ui.get_vantage_shade_dragging());
        ui.set_wifi_expanded(false);
        slint::platform::update_timers_and_animations();
        swipe(150.,12.,0.,134.);render("shade-again")?;
        // 从 Wi-Fi 页/下拉页进入二级管理页：验证 7.3.9 壁纸+顶栏就绪、二三级页实时切深浅色、左上角带返回键、控制中心彻底收起、返回后保留页码零闪烁
        swipe(80.,420.,0.,0.);
        assert!(ui.get_vantage_animating() && ui.get_vantage_sub_x() > 10.0,"subpage push must animate slide-in");
        settle();
        assert_eq!(ui.get_view(), 1);
        assert_eq!(ui.get_vantage_page(), 2);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        assert!(!ui.get_vantage_shade_dragging());
        assert!(ui.get_vantage_sub_x().abs() < 0.5);
        assert!(ui.get_can_back());
        swipe(160.,430.,0.,-140.);
        assert_eq!(ui.get_vantage_page(), 2);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        assert!(!ui.get_vantage_shade_dragging());
        assert!(ui.global::<Palette>().get_vantage_has_wallpaper());
        refresh(&sample);
        assert!(ui.get_vantage_has_statusbar());
        let dark_bar_sig = app.state.borrow().vantage.bar_sig.clone();
        ui.invoke_theme(false);
        slint::platform::update_timers_and_animations();
        assert!(!ui.global::<Palette>().get_dark());
        assert_eq!(ui.global::<Palette>().get_vantage_theme(), 3);
        assert_ne!(app.state.borrow().vantage.bar_sig, dark_bar_sig);
        if let Some(dir)=std::env::var_os("U60_TEST_FRAMES") {
            let dir=std::path::PathBuf::from(dir);
            platform::save_png(&dir.join("subpage-light.png"),&platform::capture(&window,false))?;
        }
        ui.invoke_theme(true);
        slint::platform::update_timers_and_animations();
        assert!(ui.global::<Palette>().get_dark());
        assert_eq!(ui.global::<Palette>().get_vantage_theme(), 0);
        if let Some(dir)=std::env::var_os("U60_TEST_FRAMES") {
            let dir=std::path::PathBuf::from(dir);
            platform::save_png(&dir.join("subpage-dark.png"),&platform::capture(&window,false))?;
        }
        swipe(150.,12.,0.,120.);
        settle();
        assert_eq!(ui.get_vantage_page(), 4);
        assert!(ui.get_vantage_shade_y().abs() < 0.5);
        swipe(160.,300.,0.,-120.);
        settle();
        assert_eq!(ui.get_vantage_page(), 2);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        ui.invoke_back();
        slint::platform::update_timers_and_animations();
        assert_eq!(ui.get_view(), 0);
        assert!(ui.get_vantage_ready());
        assert_eq!(ui.get_vantage_page(), 2);
        assert!(ui.get_vantage_shade_y() <= -479.0);
        ui.set_vantage_shade_y(0.0);
        ui.set_vantage_shade_target(0.0);
        slint::platform::update_timers_and_animations();
        window.dispatch_event(WindowEvent::PointerPressed{position:LogicalPosition::new(160.,300.),button:PointerEventButton::Left});
        window.dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(160.,280.)});
        slint::platform::update_timers_and_animations();
        assert!(ui.get_vantage_shade_dragging());
        window.dispatch_event(WindowEvent::PointerMoved{position:LogicalPosition::new(160.,265.)});
        window.dispatch_event(WindowEvent::PointerReleased{position:LogicalPosition::new(160.,265.),button:PointerEventButton::Left});
        assert!(!ui.get_vantage_shade_dragging());
        settle();
        assert!(ui.get_vantage_shade_y() <= -479.0);
        swipe(150.,12.,0.,134.);
        settle();
        assert_eq!(ui.get_vantage_page(), 4);
        swipe(240.,422.,0.,0.);
        assert!(ui.get_vantage_classic());
        assert!(!ui.get_vantage_ready());
        let _=platform::capture(&window,false);
        ui.invoke_vantage_resume();render("home-back")?;
        assert_eq!(ui.get_vantage_page(),1);
        // 息屏保留新锁屏帧，避免开屏闪烁旧界面
        ui.set_asleep(true);
        ui.set_locked(true);
        refresh(&sample);
        assert!(ui.get_vantage_ready());
        assert_eq!(ui.get_vantage_page(), LOCK);
        // 亮屏重连 SSE 的瞬态断连/缺数据空窗 5 秒内保持新锁屏不闪烁
        ui.set_asleep(false);
        ui.set_connection_live(false);
        let mut bad=sample.clone();
        bad.values.get_mut("battery").unwrap().failed=true;
        refresh(&bad);
        assert!(ui.get_vantage_ready());
        assert_eq!(ui.get_vantage_page(), LOCK);
        // 超过 5 秒真断连安全退回经典界面
        app.state.borrow_mut().vantage.offline_since = Some(Instant::now() - Duration::from_secs(6));
        refresh(&bad);
        assert!(!ui.get_vantage_ready());
        // 恢复连接后立即回到新界面
        ui.set_connection_live(true);
        ui.set_locked(false);
        refresh(&sample);
        assert!(ui.get_vantage_ready());
        // 硬退回：未认证 / PIN 界面立即清屏
        bad=sample.clone();bad.authenticated=false;refresh(&bad);
        assert!(!ui.get_vantage_ready());
        refresh(&sample);assert!(ui.get_vantage_ready());
        ui.set_pin_visible(true);refresh(&sample);assert!(!ui.get_vantage_ready());
        ui.hide()?;
        Ok(())
    }
}
