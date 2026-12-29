// Display adapter for the native 5.15 Slint application.
// Only existing authenticated samples and non-sensitive presentation fields enter the C renderer.
use crate::{Palette,Screen,agent::{Snapshot,model::number}};
use slint::{ComponentHandle,Image,Rgb8Pixel,SharedPixelBuffer};
use std::time::{Duration,Instant};
include!("frame.rs");

const HOME:i32=1;
const LOCK:i32=3;
const SHADE:i32=4;
#[derive(Debug,PartialEq)]
pub enum Action {
    Ignore, Page(i32), Open(&'static str), Classic, Theme, Wallpaper,
    Brightness(i32), WifiCode, WifiKey, WifiBand,
}
/// Decode a *completed* gesture, never execute commands on press or cancel.
pub fn action(page:i32,x:i32,y:i32,dx:i32,dy:i32)->Action {
    use Action::*;
    if !matches!(page,0..=2|4) || !(0..320).contains(&x) || !(0..480).contains(&y) { return Ignore; }
    let (ax,ay)=(dx.unsigned_abs(),dy.unsigned_abs());
    if page==SHADE {
        if dy<=-45 && ay>ax {return Page(HOME);}
        if (96..=146).contains(&y) && ay<28 {
            return Brightness((10 + (x.saturating_add(dx).clamp(46,256)-46)*90/210).clamp(10,100));
        }
        if ax>17 || ay>17 {return Ignore;}
        return match y {
            32..=90=>match x {
                10..=66=>Open("mobile-data"),71..=127=>Open("quick-controls"),
                132..=188=>Open("usb"),193..=249=>Theme,254..=310=>Open("screen-prefs"),_=>Ignore
            },
            185..=248=>Open("proxy-groups"),
            253..=316=>Open("tailscale-network"),
            321..=384=>Wallpaper,
            389..=452 if x<160=>Open("manage"),
            389..=452=>Classic,
            453.. =>Page(HOME),_=>Ignore
        }
    }
    if y<76 && dy>=45 && ay>ax {return Page(SHADE);}
    if ax>=45 && ax>ay {return Page((page+if dx<0{1}else{2})%3);}
    if dy<=-65 && ay>ax {return Open("manage");}
    if ax>17 || ay>17 {return Ignore;}
    if y<28 {return Page(SHADE);}
    if y>=456 {return Page(if x<145 {0} else if x>175 {2} else {1});}
    match page {
        HOME=>match y {
            34..=124=>Page(0),132..=250=>Open("traffic"),
            258..=338 if x<160=>Open("usage"),258..=338=>Open("clients"),
            346..=454=>Open("battery-details"),_=>Ignore
        },
        0=>match y {
            34..=141=>Open("signal-live"),150..=208 if x<110=>Open("neighbors"),
            150..=208 if x<210=>Open("nr-bands"),150..=208=>Open("quick-controls"),
            216..=279=>Open("carriers"),288..=351=>Open("mobile"),
            360..=423=>Open("tailscale-network"),_=>Ignore
        },
        2=>match y {
            66..=213 if x<128=>WifiCode,130..=159=>WifiKey,
            160..=208=>WifiBand,66..=213=>Open("wifi-master"),
            222..=286=>Open("clients"),294..=358=>Open("wifi"),366..=430=>Open("guest"),_=>Ignore
        },
        _=>Ignore
    }
}

fn text<const N:usize>(dst:&mut [u8;N],value:&str) {
    dst.fill(0);
    let mut i=0;
    for c in value.chars().filter(|c|!c.is_control()) {
        if i+c.len_utf8()>=N {break;}
        i+=c.encode_utf8(&mut dst[i..]).len();
    }
}

#[cfg(all(target_arch="aarch64",feature="device"))]
unsafe extern "C" {
    fn u60_render(input:*const Frame,size:usize,pixels:*mut u8,bytes:usize)->i32;
    fn u60_render_rgb565(input:*const Frame,size:usize,pixels:*mut u16,count:usize)->i32;
}
#[cfg(all(target_arch="aarch64",feature="device"))]
fn paint(p:&Frame)->Option<Image>{
    let mut pixels=SharedPixelBuffer::<Rgb8Pixel>::new(320,480);
    let buf=pixels.make_mut_bytes();
    // SAFETY: schema.py emits both ABI definitions with size assertions. Only the UI
    // event loop calls this function. C bounds-checks and retains neither pointer.
    let result=unsafe {u60_render(p,std::mem::size_of::<Frame>(),buf.as_mut_ptr(),buf.len())};
    (result==0).then(||Image::from_rgb8(pixels))
}
#[cfg(all(target_arch="aarch64",feature="device"))]
fn paint_rgb565(p:&Frame)->Option<Vec<u16>>{
    let mut raw=vec![0u16;320*480];
    let result=unsafe {u60_render_rgb565(p,std::mem::size_of::<Frame>(),raw.as_mut_ptr(),raw.len())};
    (result==0).then_some(raw)
}
#[cfg(not(all(target_arch="aarch64",feature="device")))]
fn paint(_: &Frame)->Option<Image>{None}
#[cfg(not(all(target_arch="aarch64",feature="device")))]
fn paint_rgb565(_: &Frame)->Option<Vec<u16>>{None}

#[inline]
fn rgb8_to_565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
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

fn rotate_180_565(src: &[u16]) -> Vec<u16> {
    let n = 320 * 480;
    let mut rot = vec![0u16; n];
    for i in 0..n {
        rot[n - 1 - i] = src[i];
    }
    rot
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastResult {
    Skipped,
    Unchanged,
    Updated(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FastSig {
    mode: u8, // 0=carousel, 1=shade, 2=lock
    hp: i32,
    param: i32,
    epochs: [u64; 5],
}

#[inline]
fn write_u16_slice(dst: &mut [u8], dst_px: usize, src: &[u16]) {
    #[cfg(target_endian = "little")]
    {
        let bytes = src.len() * 2;
        // SAFETY: u16 slice has valid alignment and contiguous LE representation on ARM64.
        let s = unsafe { std::slice::from_raw_parts(src.as_ptr().cast::<u8>(), bytes) };
        let off = dst_px * 2;
        dst[off..off + bytes].copy_from_slice(s);
    }
    #[cfg(not(target_endian = "little"))]
    {
        for (i, &px) in src.iter().enumerate() {
            let off = (dst_px + i) * 2;
            dst[off..off + 2].copy_from_slice(&px.to_le_bytes());
        }
    }
}

/// Pure RGB565 180°-rotated direct compositor (zero Slint overdraw, zero RGB888 conversion).
/// Returns inclusive-start / exclusive-end physical row range `(y1, y2)` written into `dst`.
pub fn compose_carousel_rot180(
    dst: &mut [u8],
    cur_rot: &[u16],
    left_rot: &[u16],
    right_rot: &[u16],
    dx: i32,
) -> (usize, usize) {
    const W: usize = 320;
    const H: usize = 480;
    let dx = dx.clamp(-(W as i32 - 1), W as i32 - 1);
    if dx == 0 {
        write_u16_slice(dst, 0, cur_rot);
        return (0, H);
    }
    if dx > 0 {
        let d = dx as usize;
        let keep = W - d;
        for py in 0..H {
            let row = py * W;
            write_u16_slice(dst, row, &cur_rot[row + d..row + W]);
            write_u16_slice(dst, row + keep, &left_rot[row..row + d]);
        }
    } else {
        let k = (-dx) as usize;
        let keep = W - k;
        for py in 0..H {
            let row = py * W;
            write_u16_slice(dst, row, &right_rot[row + keep..row + W]);
            write_u16_slice(dst, row + k, &cur_rot[row..row + keep]);
        }
    }
    (0, H)
}

/// Vertical sheet (pull-down shade or swipe-up cover) in 180°-rotated physical buffer.
/// `top_rot` occupies logical `0..split`; `base_rot` occupies logical `split..480`.
pub fn compose_sheet_rot180(
    dst: &mut [u8],
    base_rot: Option<&[u16]>,
    top_rot: &[u16],
    offset_y: i32,
    prev_split: Option<usize>,
    divider: u16,
) -> (usize, usize, usize) {
    const W: usize = 320;
    const H: usize = 480;
    if offset_y > 0 {
        // Subtle downward overscroll bounce on lock screen (1..16px).
        let d = (offset_y as usize).min(16);
        let remain = H - d;
        write_u16_slice(dst, 0, &top_rot[d * W..H * W]);
        let top_row = &top_rot[(H - 1) * W..H * W];
        for py in remain..H {
            write_u16_slice(dst, py * W, top_row);
        }
        return (0, H, H);
    }
    let split = (H as i32 + offset_y).clamp(0, H as i32) as usize;
    let phys_cut = H - split; // physical [0..phys_cut] is base, [phys_cut..H] is top
    let dirty_y1 = match prev_split {
        Some(ps) => H - split.max(ps),
        None => 0,
    };
    if phys_cut > dirty_y1 {
        let start = dirty_y1 * W;
        let end = phys_cut * W;
        if let Some(base) = base_rot {
            write_u16_slice(dst, start, &base[start..end]);
        } else {
            dst[start * 2..end * 2].fill(0);
        }
    }
    if split > 0 {
        write_u16_slice(dst, phys_cut * W, &top_rot[0..split * W]);
        if split < H && split > 2 {
            // Crisp 2px edge divider on the leading edge of the moving sheet.
            let line = [divider; W];
            write_u16_slice(dst, phys_cut * W, &line);
            write_u16_slice(dst, (phys_cut + 1) * W, &line);
        }
    }
    let y1 = dirty_y1.min(H.saturating_sub(1));
    (y1, H, split)
}

#[cfg(all(target_arch="aarch64",feature="device"))]
fn paint_bar(p:&Frame)->Option<Image>{
    let mut raw=vec![0u8;320*480*3];
    let result=unsafe {u60_render(p,std::mem::size_of::<Frame>(),raw.as_mut_ptr(),raw.len())};
    if result!=0 { return None; }
    let mut bar=SharedPixelBuffer::<Rgb8Pixel>::new(320,28);
    bar.make_mut_bytes().copy_from_slice(&raw[..320*28*3]);
    Some(Image::from_rgb8(bar))
}
#[cfg(not(all(target_arch="aarch64",feature="device")))]
fn paint_bar(_: &Frame)->Option<Image>{None}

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

fn rate(v:&serde_json::Value)->Option<i32>{
    number(v).filter(|n|n.is_finite() && (0.0..=12500000000.0).contains(n))
        .map(|n|(n*8.0/1000.0).round() as i32)
}

fn aggregate_carriers(signal: &serde_json::Value, primary_band: &str) -> (i32, String, i32) {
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
        ("NR", "nrca", "nr5g_pci", "nr5g_action_channel", "nr5g_action_band", "nr5g_bandwidth"),
        ("LTE", "lteca", "lte_pci", "wan_active_channel", "wan_active_band", "lte_bandwidth"),
    ] {
        let mut entries: Vec<Vec<String>> = txt(&signal[list_key])
            .split(';')
            .filter_map(|row| {
                let cols: Vec<String> = row.split(',').map(|c| c.trim().to_string()).collect();
                (cols.len() >= 5 && cols[1] != "0" && !cols[1].is_empty() && !(cols[0] == "0" && cols[3] == "0"))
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
        if !p_pci.is_empty() && p_pci != "0" && !p_ch.is_empty() && p_ch != "0" && !p_band.is_empty()
            && !entries.iter().any(|c| c[0] == p_pci && c[3] == p_ch)
        {
            entries.insert(0, vec![p_pci, p_band, "0".into(), p_ch, p_bw]);
        }
        for cols in entries {
            let key = (rat.to_string(), cols[1].clone(), cols[0].clone(), cols[3].clone());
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

pub struct Panel {
    last: Option<Frame>,
    cached: [Option<Frame>; 5],
    stamps: [String; 5],
    fb_rot: [Option<Vec<u16>>; 5],
    fb_epoch: [u64; 5],
    next_epoch: u64,
    fast_sig: Option<FastSig>,
    fast_prev_split: Option<usize>,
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
    pub page: i32,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            last: None,
            cached: [None, None, None, None, None],
            stamps: Default::default(),
            fb_rot: [None, None, None, None, None],
            fb_epoch: [0; 5],
            next_epoch: 1,
            fast_sig: None,
            fast_prev_split: None,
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
            page: HOME,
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

fn damp_snappy(cur: f32, target: f32, alpha: f32, min_step: f32) -> (f32, bool) {
    let diff = target - cur;
    if diff.abs() <= 1.2 {
        (target, false)
    } else {
        let step = diff * alpha;
        let step = if step.abs() < min_step {
            min_step.min(diff.abs()).copysign(diff)
        } else {
            step
        };
        let next = cur + step;
        if (target - next).abs() <= 1.2 || (target - next).signum() != diff.signum() {
            (target, false)
        } else {
            (next, true)
        }
    }
}

fn step_sheet_739(cur: f32, target: f32, fscale: f32) -> (f32, bool) {
    // Matches 7.3.9 ui_main.c brisk ~110ms slide-in / slide-out and crisp spring-back.
    if (target - cur).abs() <= 1.5 {
        return (target, false);
    }
    if target < -10.0 {
        let prog = (-cur / 480.0).clamp(0.0, 1.0);
        let next = cur - (68.0 + prog * 34.0) * fscale;
        if next <= target + 8.0 {
            (target, false)
        } else {
            (next, true)
        }
    } else {
        let dist = target - cur;
        let next = if dist.abs() > 160.0 {
            let prog = ((cur + 480.0) / 480.0).clamp(0.0, 1.0);
            cur + (68.0 + prog * 34.0) * fscale
        } else {
            let step = (dist * 0.44).abs().max(22.0).min(dist.abs()) * fscale;
            cur + step.min(dist.abs()).copysign(dist)
        };
        if (target - next).abs() <= 1.5 || (target - next).signum() != dist.signum() {
            (target, false)
        } else {
            (next, true)
        }
    }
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
            .unwrap_or(1.0 / 60.0)
            .clamp(0.004, 0.034);
        let fscale = dt / 0.016;
        let alpha_page = 1.0 - (-dt * 26.0).exp();
        let alpha_sub = 1.0 - (-dt * 28.0).exp();
        let mut active = false;

        if !ui.get_vantage_dragging() {
            let (v, a) = damp_snappy(ui.get_vantage_page_x(), 0.0, alpha_page, 10.0 * fscale);
            if (v - ui.get_vantage_page_x()).abs() > 0.01 {
                ui.set_vantage_page_x(v);
            }
            active |= a;
        }
        if !ui.get_vantage_shade_dragging() {
            let tgt = ui.get_vantage_shade_target();
            let (v, a) = step_sheet_739(ui.get_vantage_shade_y(), tgt, fscale);
            if (v - ui.get_vantage_shade_y()).abs() > 0.01 {
                ui.set_vantage_shade_y(v);
            }
            active |= a;
        }
        if !ui.get_vantage_lock_dragging() {
            let tgt = ui.get_vantage_lock_target();
            let (v, a) = step_sheet_739(ui.get_vantage_lock_y(), tgt, fscale);
            if (v - ui.get_vantage_lock_y()).abs() > 0.01 {
                ui.set_vantage_lock_y(v);
            }
            active |= a;
        }
        if !ui.get_vantage_sub_dragging() {
            let tgt = ui.get_vantage_sub_target();
            let (v, a) = damp_snappy(ui.get_vantage_sub_x(), tgt, alpha_sub, 8.0 * fscale);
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
        if !rotate
            || pitch != 320 * 2
            || dst.len() < 320 * 480 * 2
            || !ui.get_vantage_ready()
            || ui.get_vantage_classic()
            || ui.get_asleep()
            || ui.get_pin_visible()
            || ui.get_wifi_expanded()
            || ui.get_choice_visible()
            || ui.get_confirm_visible()
            || ui.get_editor_visible()
            || ui.get_power_menu_visible()
            || !ui.get_message().is_empty()
        {
            self.fast_sig = None;
            self.fast_prev_split = None;
            return FastResult::Skipped;
        }
        let locked_layer = ui.get_locked() || ui.get_vantage_lock_y() > -479.0;
        if !locked_layer && ui.get_view() != 0 {
            self.fast_sig = None;
            self.fast_prev_split = None;
            return FastResult::Skipped;
        }
        let hp = ui.get_vantage_home_page().clamp(0, 2);
        let dx = ui.get_vantage_page_x().round() as i32;
        let shade_y = ui.get_vantage_shade_y().round() as i32;
        let lock_y = ui.get_vantage_lock_y().round() as i32;
        // Fall back to Slint when plain-text Wi-Fi password overlay is visibly on screen.
        if !locked_layer
            && ui.get_home_wifi_revealed()
            && ui.get_home_wifi_ready()
            && shade_y < 0
            && (hp == 2 || dx != 0)
        {
            self.fast_sig = None;
            self.fast_prev_split = None;
            return FastResult::Skipped;
        }
        let (mode, param) = if locked_layer {
            (2u8, lock_y)
        } else if ui.get_vantage_page() == SHADE || shade_y > -479 {
            (1u8, shade_y)
        } else {
            (0u8, dx)
        };
        let sig = FastSig {
            mode,
            hp,
            param,
            epochs: self.fb_epoch,
        };
        if self.fast_sig == Some(sig) {
            return FastResult::Unchanged;
        }
        let divider = if ui.global::<Palette>().get_dark() {
            rgb8_to_565(0x3a, 0x4b, 0x66)
        } else {
            rgb8_to_565(0xb8, 0xc7, 0xdc)
        };
        let prev_same_sheet = self.fast_sig.is_some_and(|p| {
            p.mode == mode && p.hp == hp && p.epochs == self.fb_epoch
        });
        let (y1, y2) = match mode {
            2 => {
                let Some(lock_rot) = self.fb_rot[LOCK as usize].as_deref() else {
                    self.fast_sig = None;
                    return FastResult::Skipped;
                };
                let base = if ui.get_pin_enabled() && ui.get_locked() {
                    None
                } else {
                    self.fb_rot[HOME as usize].as_deref()
                };
                let prev = if prev_same_sheet { self.fast_prev_split } else { None };
                let (y1, y2, sp) = compose_sheet_rot180(dst, base, lock_rot, lock_y, prev, divider);
                self.fast_prev_split = Some(sp);
                (y1, y2)
            }
            1 => {
                let Some(shade_rot) = self.fb_rot[SHADE as usize].as_deref() else {
                    self.fast_sig = None;
                    return FastResult::Skipped;
                };
                let base = self.fb_rot[hp as usize].as_deref();
                let prev = if prev_same_sheet { self.fast_prev_split } else { None };
                let (y1, y2, sp) = compose_sheet_rot180(dst, base, shade_rot, shade_y, prev, divider);
                self.fast_prev_split = Some(sp);
                (y1, y2)
            }
            _ => {
                let left = ((hp + 2) % 3) as usize;
                let right = ((hp + 1) % 3) as usize;
                let (Some(cur), Some(l), Some(r)) = (
                    self.fb_rot[hp as usize].as_deref(),
                    self.fb_rot[left].as_deref(),
                    self.fb_rot[right].as_deref(),
                ) else {
                    self.fast_sig = None;
                    return FastResult::Skipped;
                };
                self.fast_prev_split = None;
                compose_carousel_rot180(dst, cur, l, r, dx)
            }
        };
        self.fast_sig = Some(sig);
        FastResult::Updated(y1, y2)
    }
    pub fn paint_shade_brightness(&mut self, ui: &Screen, brightness: i32) {
        if self.failed || ui.get_vantage_classic() {
            return;
        }
        let Some(mut base) = self.last.clone() else {
            return;
        };
        base.theme = if ui.global::<Palette>().get_dark() {
            self.night.clamp(0, 2)
        } else {
            3
        };
        base.brightness = brightness.clamp(10, 100);
        let stamp = ui.get_lock_clock().to_string();
        let _ = self.paint_slot(ui, &base, SHADE as usize, &stamp, self.page == SHADE);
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
        if self.cached[slot].as_ref() == Some(&f) && self.stamps[slot] == eff_stamp && self.fb_rot[slot].is_some() {
            return true;
        }
        let Some(mut raw565) = paint_rgb565(&f) else {
            return false;
        };
        let image = image_from_rgb565(&raw565);
        if let Some(ref qr) = qr_img {
            bake_wifi_qr_565(&mut raw565, qr, ui.global::<Palette>().get_dark());
        }
        self.fb_rot[slot] = Some(rotate_180_565(&raw565));
        self.fb_epoch[slot] = self.next_epoch;
        self.next_epoch = self.next_epoch.wrapping_add(1).max(1);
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
        let theme=if ui.global::<Palette>().get_dark(){self.night.clamp(0,2)}else{3};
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
    pub fn sync_subpage(&mut self,ui:&Screen) {
        self.sync_theme(ui);
        if self.failed || ui.get_vantage_classic() { return; }
        let Some(mut bf)=self.last.clone() else { return };
        bf.page=6;
        bf.theme=if ui.global::<Palette>().get_dark(){self.night.clamp(0,2)}else{3};
        let active_io = (bf.rx[47] >= 1 || bf.tx[47] >= 1) as i32;
        let sig=format!("{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            ui.get_lock_clock(),bf.theme,bf.battery,bf.charging,
            bf.external,bf.bypass,bf.rev_chg,bf.bars,bf.airplane,active_io);
        if self.bar_sig!=sig || !ui.get_vantage_has_statusbar() {
            if let Some(bar)=paint_bar(&bf) {
                ui.set_vantage_statusbar(bar);
                ui.set_vantage_has_statusbar(true);
                self.bar_sig=sig;
            }
        }
        // Keep pull-down shade fresh for top-bar pull from any subpage.
        let stamp = ui.get_lock_clock().to_string();
        bf.brightness = ui.get_brightness().clamp(10, 100);
        let _ = self.paint_slot(ui, &bf, SHADE as usize, &stamp, self.page == SHADE);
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
        self.fb_rot = [None, None, None, None, None];
        self.fb_epoch = [0; 5];
        self.fast_sig = None;
        self.fast_prev_split = None;
        self.anim_at = None;
        self.anim_start = None;
        self.anim_frames = 0;
        self.perf_copy_us = 0;
        self.perf_dirty_us = 0;
        self.perf_count = 0;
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
        self.page=HOME;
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
            self.page = HOME;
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
            if self.page == SHADE {
                if !ui.get_vantage_shade_dragging() && ui.get_vantage_shade_target() < -1.0 {
                    ui.set_vantage_shade_y(0.0);
                    ui.set_vantage_shade_target(0.0);
                }
            } else if (0..=2).contains(&self.page) {
                ui.set_vantage_home_page(self.page);
            }
        }
        let Some(mut frame) = self.last.clone() else { return };
        frame.page = if locked { LOCK } else { self.page };
        frame.theme = if ui.global::<Palette>().get_dark() { self.night.clamp(0,2) } else { 3 };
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
        let signal=s.get("signal").unwrap_or(&none);
        let operating=s.get("operating").unwrap_or(&none);
        let traffic=s.get("traffic").unwrap_or(&none);
        let charger=s.get("charger").unwrap_or(&none);
        let airplane=operating["airplane"]["enabled"]==true;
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
        if ui.get_locked(){self.page=HOME;}
        let on_subpage = !ui.get_locked() && ui.get_view() != 0;
        let page=if ui.get_locked(){LOCK}else{self.page};
        let cpu_val = s.get("health")
            .and_then(|v| number(&v["cpu"]["overall"]).or_else(|| number(&v["cpu_pct"])))
            .filter(|x| (0.0..=100.0).contains(x))
            .map_or(-1, |v| v.round() as i32);
        let temp_val = s.get("battery")
            .and_then(|v| number(&v["temperature_c"]))
            .or_else(|| {
                s.get("health")?["thermal"]["sensors"]
                    .as_array()?
                    .iter()
                    .filter_map(|x| number(&x["temperature_c"]))
                    .filter(|n| (-40.0..=150.0).contains(n))
                    .reduce(f64::max)
            })
            .filter(|x| (-50.0..=110.0).contains(x))
            .map_or(-99, |v| v.round() as i32);
        let mut p=Frame{
            page,theme:if ui.global::<Palette>().get_dark(){self.night.clamp(0,2)}else{3},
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
        let rsrp=|k:&str|number(&signal[k]).filter(|v|(-160.0..=-20.0).contains(v));
        let nr=rsrp("nr5g_rsrp");
        p.rsrp=nr.or_else(||rsrp("lte_rsrp")).map_or(0,|v|v.round() as i32);
        p.registered=(!airplane && p.rsrp<0 && ui.get_signal_level()>0) as i32;
        let (snr,bw,band)=if nr.is_some(){("nr5g_snr","nr5g_bandwidth","nr5g_action_band")}
            else{("lte_snr","lte_bandwidth","wan_active_band")};
        p.sinr10=number(&signal[snr]).filter(|n|(-30.0..=60.0).contains(n)).map_or(-9999,|v|(v*10.0).round() as i32);
        p.bandwidth=number(&signal[bw]).filter(|n|(1.0..=400.0).contains(n)).unwrap_or(0.0) as i32;
        let primary_band = crate::agent::model::text(&signal[band]);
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
        let pair=rate(&traffic["real_rx_speed"]).zip(rate(&traffic["real_tx_speed"]));
        if let Some((rx,tx))=pair.filter(|_|!airplane){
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
            let mut bf = p.clone();
            bf.page = 6;
            let active_io = (p.rx[47] >= 1 || p.tx[47] >= 1) as i32;
            let sig = format!("{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                ui.get_lock_clock(), bf.theme, bf.battery, bf.charging,
                bf.external, bf.bypass, bf.rev_chg, bf.bars, bf.airplane, active_io);
            if self.bar_sig != sig || !ui.get_vantage_has_statusbar() {
                if let Some(bar) = paint_bar(&bf) {
                    ui.set_vantage_statusbar(bar);
                    ui.set_vantage_has_statusbar(true);
                    self.bar_sig = sig;
                }
            }
            self.last = Some(p);
            return;
        }
        self.show(ui,p)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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

    #[cfg(all(target_arch="aarch64",feature="device"))]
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
        swipe(150.,12.,0.,134.);render("shade-again")?;
        // 从 Wi-Fi 页/下拉页进入二级管理页：验证 7.3.9 壁纸+顶栏就绪、二三级页实时切深浅色、左上角带返回键、返回后保留页码零闪烁
        swipe(80.,420.,0.,0.);
        assert!(ui.get_vantage_animating() && ui.get_vantage_sub_x() > 10.0,"subpage push must animate slide-in");
        settle();
        assert_eq!(ui.get_view(), 1);
        assert!(ui.get_vantage_sub_x().abs() < 0.5);
        assert!(ui.get_can_back());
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
        ui.invoke_back();
        slint::platform::update_timers_and_animations();
        assert_eq!(ui.get_view(), 0);
        assert!(ui.get_vantage_ready());
        assert_eq!(ui.get_vantage_page(), 4);
        // 点右 Bento 卡切入经典界面，再点顶部胶囊回新小屏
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
