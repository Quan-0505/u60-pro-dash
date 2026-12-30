use anyhow::{Result, ensure};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 480;

/// A physical panel rectangle. The right and bottom edges are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect(u16, u16, u16, u16);

impl Rect {
    pub fn new(left: usize, top: usize, right: usize, bottom: usize) -> Result<Self> {
        ensure!(
            left < right && right <= WIDTH && top < bottom && bottom <= HEIGHT,
            "invalid RGB565 damage bounds"
        );
        Ok(Self(left as u16, top as u16, right as u16, bottom as u16))
    }

    pub fn edges(self) -> (u16, u16, u16, u16) {
        (self.0, self.1, self.2, self.3)
    }
}

/// The driver owns one mapping for the whole session. Rotation is applied by
/// the renderer exactly once, before damage is submitted in panel coordinates.
pub trait Display {
    fn with_surface(
        &mut self,
        rotate: bool,
        run: impl FnOnce(&mut Surface<'_>) -> Result<()>,
    ) -> Result<()>;
}

pub struct Surface<'a> {
    mapping: &'a mut [u8],
    pitch: usize,
    rotate: bool,
    dirty: &'a mut dyn FnMut(&[Rect]) -> Result<()>,
}

impl<'a> Surface<'a> {
    pub fn new(
        mapping: &'a mut [u8],
        pitch: usize,
        rotate: bool,
        dirty: &'a mut dyn FnMut(&[Rect]) -> Result<()>,
    ) -> Result<Self> {
        ensure!(
            pitch >= WIDTH * 2 && pitch.is_multiple_of(2) && pitch <= mapping.len() / HEIGHT,
            "invalid RGB565 mapping or pitch"
        );
        Ok(Self {
            mapping: &mut mapping[..pitch * HEIGHT],
            pitch,
            rotate,
            dirty,
        })
    }

    pub fn pitch(&self) -> usize {
        self.pitch
    }
    pub fn rotate(&self) -> bool {
        self.rotate
    }
    pub fn mapping(&mut self) -> &mut [u8] {
        self.mapping
    }

    pub fn refresh(&mut self, damage: &[Rect]) -> Result<()> {
        if damage.is_empty() {
            return Ok(());
        }
        (self.dirty)(damage)
    }

    pub fn present(&mut self, pixels: &[u16], damage: &[Rect]) -> Result<()> {
        for &rect in damage {
            self.copy_rect(pixels, rect)?;
        }
        self.refresh(damage)
    }

    /// Copy damage from a tightly packed, pre-rotated full frame. Leave row
    /// padding and all pixels outside the submitted region untouched.
    pub fn copy_rect(&mut self, pixels: &[u16], rect: Rect) -> Result<()> {
        ensure!(pixels.len() == WIDTH * HEIGHT, "invalid RGB565 frame size");
        let (x1, y1, x2, y2) = (
            rect.0 as usize,
            rect.1 as usize,
            rect.2 as usize,
            rect.3 as usize,
        );
        let pitch = self.pitch;
        #[cfg(target_endian = "little")]
        {
            let src: &[u8] = bytemuck::cast_slice(pixels);
            if x1 == 0 && x2 == WIDTH && pitch == WIDTH * 2 {
                let area = y1 * pitch..y2 * pitch;
                self.mapping[area.clone()].copy_from_slice(&src[area]);
                return Ok(());
            }
            let bytes = (x2 - x1) * 2;
            for y in y1..y2 {
                let from = (y * WIDTH + x1) * 2;
                let to = y * pitch + x1 * 2;
                self.mapping[to..to + bytes].copy_from_slice(&src[from..from + bytes]);
            }
        }
        #[cfg(target_endian = "big")]
        for y in y1..y2 {
            for x in x1..x2 {
                let to = y * pitch + x * 2;
                self.mapping[to..to + 2].copy_from_slice(&pixels[y * WIDTH + x].to_le_bytes());
            }
        }
        Ok(())
    }
}
