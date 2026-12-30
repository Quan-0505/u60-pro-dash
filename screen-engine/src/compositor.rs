//! The Slint presenter always owns the fallback buffer. A fast backend may write
//! physical rows directly, or yield the whole frame back without touching the mapping.
use crate::gesture::{HOME, LOCK, SHADE};
use crate::overlay::Layers;

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 480;
const PIXELS: usize = WIDTH * HEIGHT;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FastResult {
    Skipped,
    Unchanged,
    Updated(usize, usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scene {
    Slint,
    Carousel { home: usize, dx: i32 },
    Shade { home: usize, y: i32, dark: bool },
    Lock { y: i32, dark: bool, conceal: bool },
}

pub struct View {
    pub layers: Layers,
    pub ready: bool,
    pub classic: bool,
    pub subpage: bool,
    pub home: i32,
    pub dx: f32,
    pub shade: bool,
    pub shade_y: f32,
    pub lock_y: f32,
    pub pin_enabled: bool,
    pub password_visible: bool,
    pub dark: bool,
}

impl View {
    pub fn scene(self) -> Scene {
        if !self.ready || self.classic || self.layers.blocks_compositor() {
            return Scene::Slint;
        }
        let dark = self.dark;
        if self.layers.locked || self.lock_y > -479.0 {
            return Scene::Lock {
                y: self.lock_y.round() as i32,
                dark,
                conceal: self.pin_enabled && self.layers.locked,
            };
        }
        let home = self.home.clamp(0, 2) as usize;
        let dx = self.dx.round() as i32;
        let y = self.shade_y.round() as i32;
        if self.subpage || (self.password_visible && y < 0 && (home == 2 || dx != 0)) {
            Scene::Slint
        } else if self.shade || y > -479 {
            Scene::Shade { home, y, dark }
        } else {
            Scene::Carousel { home, dx }
        }
    }
}

pub trait FastCompositor {
    fn cached(&self, _slot: usize) -> bool {
        false
    }
    fn install(&mut self, _slot: usize, _pixels: Vec<u16>) -> bool {
        false
    }

    /// The caller reuses one physical surface until reset. Skipping invalidates incremental damage.
    fn compose(&mut self, scene: Scene, dst: &mut [u8], pitch: usize, rotate: bool) -> FastResult;
}

/// The portable backend sends all layers through the software renderer, including overlays.
#[derive(Default)]
pub struct Slint;

impl FastCompositor for Slint {
    fn compose(&mut self, _: Scene, _: &mut [u8], _: usize, _: bool) -> FastResult {
        FastResult::Skipped
    }
}

#[derive(Default)]
pub struct Rgb565 {
    slots: [Option<Vec<u16>>; 5],
    last: Option<Scene>,
    split: Option<usize>,
}

impl Rgb565 {
    pub fn invalidate(&mut self) {
        self.last = None;
        self.split = None;
    }

    fn draw(&mut self, scene: Scene, dst: &mut [u8]) -> Option<(usize, usize)> {
        let (base, top, y, dark, same) = match scene {
            Scene::Slint => return None,
            Scene::Carousel { home, dx } => {
                if home > 2 {
                    return None;
                }
                self.split = None;
                return Some(compose_carousel_rot180(
                    dst,
                    self.slots[home].as_deref()?,
                    self.slots[(home + 2) % 3].as_deref()?,
                    self.slots[(home + 1) % 3].as_deref()?,
                    dx,
                ));
            }
            Scene::Lock { y, dark, conceal } => {
                let base = if conceal {
                    None
                } else {
                    self.slots[HOME as usize].as_deref()
                };
                let same = matches!(self.last,Some(Scene::Lock {conceal:old,dark:d,..}) if old==conceal && d==dark);
                (base, LOCK, y, dark, same)
            }
            Scene::Shade { home, y, dark } => {
                if home > 2 {
                    return None;
                }
                let same = matches!(self.last,Some(Scene::Shade {home:old,dark:d,..}) if old==home && d==dark);
                (self.slots[home].as_deref(), SHADE, y, dark, same)
            }
        };
        let divider = if dark {
            rgb8_to_565(0x3a, 0x4b, 0x66)
        } else {
            rgb8_to_565(0xb8, 0xc7, 0xdc)
        };
        let prev = if same { self.split } else { None };
        let (start, end, split) = compose_sheet_rot180(
            dst,
            base,
            self.slots[top as usize].as_deref()?,
            y,
            prev,
            divider,
        );
        self.split = Some(split);
        Some((start, end))
    }
}

impl FastCompositor for Rgb565 {
    fn cached(&self, slot: usize) -> bool {
        self.slots.get(slot).is_some_and(Option::is_some)
    }

    /// Take ownership of the completed frame. QR pixels have already been baked in.
    fn install(&mut self, slot: usize, mut pixels: Vec<u16>) -> bool {
        if slot >= self.slots.len() || pixels.len() != PIXELS {
            return false;
        }
        pixels.reverse();
        self.slots[slot] = Some(pixels);
        self.invalidate();
        true
    }

    fn compose(&mut self, scene: Scene, dst: &mut [u8], pitch: usize, rotate: bool) -> FastResult {
        if rotate && pitch == WIDTH * 2 && dst.len() >= PIXELS * 2 {
            if self.last == Some(scene) {
                return FastResult::Unchanged;
            }
            if let Some((start, end)) = self.draw(scene, dst) {
                self.last = Some(scene);
                return FastResult::Updated(start, end);
            }
        }
        self.invalidate();
        FastResult::Skipped
    }
}

#[inline]
pub fn rgb8_to_565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
}

#[inline]
fn write_u16_slice(dst: &mut [u8], dst_px: usize, src: &[u16]) {
    #[cfg(target_endian = "little")]
    {
        let s: &[u8] = bytemuck::cast_slice(src);
        let bytes = s.len();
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
    const W: usize = WIDTH;
    const H: usize = HEIGHT;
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
    const W: usize = WIDTH;
    const H: usize = HEIGHT;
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

#[cfg(test)]
mod tests {
    use super::*;
    use FastResult::*;

    fn scene() -> Scene {
        Scene::Carousel { home: 1, dx: 0 }
    }

    fn filled() -> Rgb565 {
        let mut backend = Rgb565::default();
        for slot in 0..5 {
            assert!(backend.install(slot, vec![0x101 * (slot + 1) as u16; PIXELS]));
        }
        backend
    }

    #[test]
    fn fallback_does_not_touch_the_surface_even_for_a_short_or_padded_buffer() {
        let mut dst = vec![0xa5; PIXELS * 2];
        let mut fast = filled();
        let mut software = Slint;
        for backend in [&mut fast as &mut dyn FastCompositor, &mut software] {
            assert_eq!(
                backend.compose(scene(), &mut dst, WIDTH * 2 + 2, true),
                Skipped
            );
            assert_eq!(
                backend.compose(scene(), &mut dst, WIDTH * 2, false),
                Skipped
            );
            assert_eq!(
                backend.compose(scene(), &mut dst[..PIXELS * 2 - 1], WIDTH * 2, true),
                Skipped
            );
            assert_eq!(
                backend.compose(Scene::Slint, &mut dst, WIDTH * 2, true),
                Skipped
            );
            assert_eq!(
                backend.compose(
                    Scene::Carousel {
                        home: usize::MAX,
                        dx: 50
                    },
                    &mut dst,
                    WIDTH * 2,
                    true
                ),
                Skipped
            );
        }
        assert_eq!(
            software.compose(scene(), &mut dst, WIDTH * 2, true),
            Skipped
        );
        assert!(dst.iter().all(|v| *v == 0xa5));
    }

    #[test]
    fn invalid_slots_cannot_replace_a_frame_and_a_repaint_invalidates_damage() {
        let mut backend = Rgb565::default();
        let mut dst = vec![0; PIXELS * 2 + 2];
        assert!(!backend.install(5, vec![9; PIXELS]));
        assert!(!backend.cached(5));
        for i in 0..3 {
            assert_eq!(backend.compose(scene(), &mut dst, 640, true), Skipped);
            assert!(backend.install(i, vec![0x2233; PIXELS]));
        }
        assert_eq!(
            backend.compose(scene(), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert_eq!(&dst[0..2], &[0x33, 0x22]);
        assert!(!backend.install(1, vec![0x5678; PIXELS - 1]));
        assert_eq!(backend.compose(scene(), &mut dst, 640, true), Unchanged);
        let mut replacement = vec![0; PIXELS];
        replacement[0] = 0x1234;
        replacement[PIXELS - 1] = 0xabcd;
        assert!(backend.install(1, replacement));
        assert_eq!(
            backend.compose(scene(), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert_eq!(&dst[0..2], &[0xcd, 0xab]);
        assert_eq!(&dst[PIXELS * 2 - 2..], &[0x34, 0x12, 0, 0]);
        assert_eq!(backend.compose(Scene::Slint, &mut dst, 640, true), Skipped);
        assert_eq!(
            backend.compose(scene(), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
    }

    #[test]
    fn lock_concealment_and_palette_changes_invalidate_previous_rows() {
        let mut backend = filled();
        let mut dst = vec![0; PIXELS * 2];
        let lock = |conceal, dark| Scene::Lock {
            y: -160,
            conceal,
            dark,
        };
        assert_eq!(
            backend.compose(lock(false, true), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert_eq!(dst[0], 2);
        assert_eq!(
            backend.compose(lock(true, true), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert!(dst[..160 * 640].iter().all(|v| *v == 0));
        let dark = dst[160 * 640..160 * 640 + 2].to_vec();
        assert_eq!(
            backend.compose(lock(true, false), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert_ne!(&dst[160 * 640..160 * 640 + 2], &dark);
        assert_eq!(
            backend.compose(lock(true, false), &mut dst, 640, true),
            Unchanged
        );
        assert_eq!(
            backend.compose(lock(false, false), &mut dst, 640, true),
            Updated(0, HEIGHT)
        );
        assert_eq!(dst[0], 2);
    }

    #[test]
    fn incremental_sheet_matches_a_full_redraw_across_reversals() {
        let mut backend = filled();
        let mut dst = vec![0x55; PIXELS * 2];
        let mut reference = vec![0xa5; PIXELS * 2];
        let mut full = filled();
        let mut previous = None;
        for y in [
            -480, -479, -478, -476, -432, -257, -183, -280, -210, -6, 0, 9, 16, 5, 0, -1, -365,
            -480,
        ] {
            let frame = Scene::Shade {
                home: 1,
                y,
                dark: true,
            };
            let split = (HEIGHT as i32 + y).clamp(0, HEIGHT as i32) as usize;
            let start = if y > 0 {
                0
            } else {
                previous.map_or(0, |p| HEIGHT - split.max(p))
            };
            assert_eq!(
                backend.compose(frame, &mut dst, 640, true),
                Updated(start, HEIGHT)
            );
            full.invalidate();
            assert_eq!(
                full.compose(frame, &mut reference, 640, true),
                Updated(0, HEIGHT)
            );
            assert_eq!(dst, reference, "offset {y}");
            previous = Some(split);
        }
    }

    #[test]
    fn only_unobstructed_active_layers_can_bypass_slint() {
        let view = || View {
            layers: Layers::default(),
            ready: true,
            classic: false,
            subpage: false,
            home: 1,
            dx: 0.,
            shade: false,
            shade_y: -480.,
            lock_y: -480.,
            pin_enabled: false,
            password_visible: false,
            dark: true,
        };
        assert_eq!(view().scene(), scene());
        assert_eq!(
            View {
                subpage: true,
                ..view()
            }
            .scene(),
            Scene::Slint
        );
        assert_eq!(
            View {
                home: 2,
                password_visible: true,
                ..view()
            }
            .scene(),
            Scene::Slint
        );
        assert_eq!(
            View {
                dx: 2.,
                password_visible: true,
                ..view()
            }
            .scene(),
            Scene::Slint
        );
        assert_eq!(
            View {
                subpage: true,
                lock_y: -100.,
                ..view()
            }
            .scene(),
            Scene::Lock {
                y: -100,
                dark: true,
                conceal: false
            }
        );
        assert_eq!(
            View {
                layers: Layers {
                    locked: true,
                    ..Default::default()
                },
                pin_enabled: true,
                lock_y: 0.,
                ..view()
            }
            .scene(),
            Scene::Lock {
                y: 0,
                dark: true,
                conceal: true
            }
        );
        assert_eq!(
            View {
                home: 2,
                password_visible: true,
                shade: true,
                shade_y: 0.,
                ..view()
            }
            .scene(),
            Scene::Shade {
                home: 2,
                y: 0,
                dark: true
            }
        );
    }
}
