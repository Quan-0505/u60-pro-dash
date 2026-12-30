use crate::{Display, HEIGHT, Rect, Surface, WIDTH};
use anyhow::{Context, Result, bail, ensure};
use drm::{
    Device as _,
    buffer::{Buffer, DrmFourcc},
    control::{self, Device as _, connector, crtc, dumbbuffer::DumbBuffer, framebuffer},
};
use std::{
    fs::{File, OpenOptions},
    os::fd::{AsFd, BorrowedFd},
    path::Path,
};

struct Card(File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl control::Device for Card {}

pub struct DrmDisplay {
    card: Card,
    buffer: Option<DumbBuffer>,
    framebuffer: Option<framebuffer::Handle>,
    saved: crtc::Info,
    saved_connectors: Vec<connector::Handle>,
    connector: connector::Handle,
    mode: control::Mode,
    active: bool,
}

impl DrmDisplay {
    pub fn open(path: &Path) -> Result<Self> {
        let card = Card(
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .with_context(|| format!("open {}", path.display()))?,
        );
        let resources = card.resource_handles().context("DRM resources")?;
        let mut selected = None;
        for &handle in resources.connectors() {
            let info = card.get_connector(handle, true)?;
            if info.state() != connector::State::Connected {
                continue;
            }
            // This binary intentionally targets the U60 panel, not the host monitor.
            let Some(mode) = info
                .modes()
                .iter()
                .find(|mode| mode.size() == (WIDTH as u16, HEIGHT as u16))
                .copied()
            else {
                continue;
            };
            let mut crtc = info
                .current_encoder()
                .and_then(|e| card.get_encoder(e).ok())
                .and_then(|e| e.crtc());
            if crtc.is_none() {
                for &encoder in info.encoders() {
                    let enc = card.get_encoder(encoder)?;
                    crtc = resources
                        .filter_crtcs(enc.possible_crtcs())
                        .first()
                        .copied();
                    if crtc.is_some() {
                        break;
                    }
                }
            }
            if let Some(crtc) = crtc {
                selected = Some((handle, mode, crtc));
                break;
            }
        }
        let Some((connector, mode, crtc)) = selected else {
            bail!("no connected 320x480 DRM panel with a compatible CRTC");
        };
        let saved = card.get_crtc(crtc)?;
        let mut saved_connectors = Vec::new();
        for &handle in resources.connectors() {
            let conn = card.get_connector(handle, false)?;
            if conn
                .current_encoder()
                .and_then(|e| card.get_encoder(e).ok())
                .and_then(|e| e.crtc())
                == Some(crtc)
            {
                saved_connectors.push(handle);
            }
        }
        card.acquire_master_lock()
            .context("DRM master is occupied; use the guarded device trial")?;
        let mut display = Self {
            card,
            buffer: None,
            framebuffer: None,
            saved,
            saved_connectors,
            connector,
            mode,
            active: false,
        };
        let buffer = display
            .card
            .create_dumb_buffer((WIDTH as u32, HEIGHT as u32), DrmFourcc::Rgb565, 16)
            .context("RGB565 dumb buffer")?;
        display.buffer = Some(buffer);
        ensure!(
            buffer.pitch() as usize >= WIDTH * 2 && buffer.pitch().is_multiple_of(2),
            "invalid RGB565 pitch"
        );
        display.framebuffer = Some(
            display
                .card
                .add_framebuffer(&buffer, 16, 16)
                .context("RGB565 framebuffer")?,
        );
        Ok(display)
    }
}

impl Display for DrmDisplay {
    fn with_surface(
        &mut self,
        rotate: bool,
        run: impl FnOnce(&mut Surface<'_>) -> Result<()>,
    ) -> Result<()> {
        // Map once; keep the mapping borrowed from the buffer until the loop exits.
        let buffer = self.buffer.as_mut().expect("buffer created");
        let pitch = buffer.pitch() as usize;
        let mut mapping = self.card.map_dumb_buffer(buffer)?;
        ensure!(pitch <= mapping.len() / HEIGHT, "short DRM mapping");
        let fb = self.framebuffer.expect("framebuffer created");
        self.card
            .set_crtc(
                self.saved.handle(),
                Some(fb),
                (0, 0),
                &[self.connector],
                Some(self.mode),
            )
            .context("set panel CRTC")?;
        self.active = true;
        eprintln!(
            "display: 320x480 RGB565, pitch={pitch}, rotation={}",
            if rotate { 180 } else { 0 }
        );
        let mut dirty = |rects: &[Rect]| {
            let clip = |rect: &Rect| {
                let (left, top, right, bottom) = rect.edges();
                control::ClipRect::new(left, top, right, bottom)
            };
            match rects {
                [one] => self.card.dirty_framebuffer(fb, &[clip(one)]),
                many => self
                    .card
                    .dirty_framebuffer(fb, &many.iter().map(clip).collect::<Vec<_>>()),
            }
            .context("DRM DIRTYFB refresh")
        };
        run(&mut Surface::new(&mut mapping, pitch, rotate, &mut dirty)?)
    }
}

impl Drop for DrmDisplay {
    fn drop(&mut self) {
        if self.active
            && let Err(error) = self.card.set_crtc(
                self.saved.handle(),
                self.saved.framebuffer(),
                self.saved.position(),
                &self.saved_connectors,
                self.saved.mode(),
            )
        {
            eprintln!(
                "display: saved CRTC restore failed ({error}); trial guard will restart vendor UI"
            );
        }
        if let Some(fb) = self.framebuffer.take() {
            let _ = self.card.destroy_framebuffer(fb);
        }
        if let Some(buffer) = self.buffer.take() {
            let _ = self.card.destroy_dumb_buffer(buffer);
        }
        let _ = self.card.release_master_lock();
    }
}
