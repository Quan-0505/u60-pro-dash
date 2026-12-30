use anyhow::Result;
use hal_device::{Display, HEIGHT, Rect, WIDTH};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RenderingRotation, Rgb565Pixel};

pub fn run(
    display: &mut impl Display,
    window: &MinimalSoftwareWindow,
    rotate: bool,
    mut fast: impl FnMut(&mut [u8], usize, bool) -> crate::vantage::FastResult,
    mut on_perf: impl FnMut(u64, u64),
    mut tick: impl FnMut() -> Result<bool>,
) -> Result<()> {
    display.with_surface(rotate, |surface| {
        let pitch = surface.pitch();
        let rotate = surface.rotate();
        // Render into an owned buffer, then copy only damaged pixels to the mmap.
        // No alignment casts or unsafe aliasing of device memory are needed.
        let mut pixels = vec![Rgb565Pixel(0); WIDTH * HEIGHT];
        let mut presented = false;
        let mut was_fast = false;
        let mut need_full = false;
        while tick()? {
            let mut result = Ok(());
            let t0 = std::time::Instant::now();
            match fast(surface.mapping(), pitch, rotate) {
                crate::vantage::FastResult::Unchanged => {
                    was_fast = true;
                }
                crate::vantage::FastResult::Updated(y1, y2) => {
                    was_fast = true;
                    let copy_us = t0.elapsed().as_micros() as u64;
                    let t1 = std::time::Instant::now();
                    result = surface.refresh(&[Rect::new(0, y1, WIDTH, y2)?]);
                    let dirty_us = t1.elapsed().as_micros() as u64;
                    on_perf(copy_us, dirty_us);
                    if result.is_ok() && !presented {
                        eprintln!("display: first frame submitted");
                        presented = true;
                    }
                }
                crate::vantage::FastResult::Skipped => {
                    if was_fast {
                        was_fast = false;
                        need_full = true;
                        window.request_redraw();
                    }
                    window.draw_if_needed(|renderer| {
                        if need_full {
                            renderer.set_repaint_buffer_type(
                                slint::platform::software_renderer::RepaintBufferType::NewBuffer,
                            );
                        }
                        renderer.set_rendering_rotation(if rotate {
                            RenderingRotation::Rotate180
                        } else {
                            RenderingRotation::NoRotation
                        });
                        let region = renderer.render(&mut pixels, WIDTH);
                        if need_full {
                            renderer.set_repaint_buffer_type(
                                slint::platform::software_renderer::RepaintBufferType::ReusedBuffer,
                            );
                            need_full = false;
                        }
                        let mut clips = Vec::new();
                        for (origin, size) in region.iter() {
                            let x1 = origin.x.max(0) as usize;
                            let y1 = origin.y.max(0) as usize;
                            let x2 = (x1 + size.width as usize).min(WIDTH);
                            let y2 = (y1 + size.height as usize).min(HEIGHT);
                            if x2 <= x1 || y2 <= y1 {
                                continue;
                            }
                            let rect = match Rect::new(x1, y1, x2, y2) {
                                Ok(rect) => rect,
                                Err(e) => {
                                    result = Err(e);
                                    return;
                                }
                            };
                            clips.push(rect);
                        }
                        if !clips.is_empty() {
                            result = surface.present(bytemuck::cast_slice(&pixels), &clips);
                            if result.is_ok() && !presented {
                                eprintln!("display: first frame submitted");
                                presented = true;
                            }
                        }
                    });
                }
            }
            result?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_pixels_respect_pitch_and_exclusive_edges() {
        let pixels = vec![Rgb565Pixel(0x1234); WIDTH * HEIGHT];
        let pitch = WIDTH * 2 + 32;
        let mut panel = hal_device::MockHal::with_pitch(pitch).unwrap();
        let corner = Rect::new(319, 479, 320, 480).unwrap();
        panel
            .with_surface(true, |surface| {
                surface.mapping().fill(0xaa);
                surface.copy_rect(bytemuck::cast_slice(&pixels), corner)?;
                surface.refresh(&[corner])
            })
            .unwrap();
        assert_eq!(panel.refreshes(), &[vec![corner]]);
        let mapping = panel.frame();
        let offset = 479 * pitch + 319 * 2;
        assert_eq!(&mapping[offset..offset + 2], &[0x34, 0x12]);
        assert!(mapping[..offset].iter().all(|b| *b == 0xaa));
        assert!(mapping[offset + 2..].iter().all(|b| *b == 0xaa));
    }

    #[test]
    fn mock_panel_handoff_redraws_every_pixel_after_fast_path() -> Result<()> {
        use crate::{app::App, config::Preferences, platform, vantage::FastResult};
        use slint::ComponentHandle;

        let window = platform::install()?;
        let app = App::new(Preferences::default(), None)?;
        app.ui.show()?;
        slint::platform::update_timers_and_animations();
        let pitch = WIDTH * 2 + 16;
        let mut panel = hal_device::MockHal::with_pitch(pitch)?;
        let mut ticks = 0;
        let mut phase = 0;
        let mut reports = 0;
        run(
            &mut panel,
            &window,
            true,
            |map, stride, rotate| {
                assert_eq!(stride, pitch);
                assert!(rotate);
                phase += 1;
                match phase {
                    1 => {
                        map.fill(0xa5);
                        FastResult::Updated(0, HEIGHT)
                    }
                    2 => FastResult::Unchanged,
                    _ => FastResult::Skipped,
                }
            },
            |_, _| reports += 1,
            || {
                ticks += 1;
                Ok(ticks <= 3)
            },
        )?;
        assert_eq!(reports, 1);
        assert_eq!(panel.refreshes().len(), 2);
        assert_eq!(panel.refreshes()[0], [Rect::new(0, 0, WIDTH, HEIGHT)?]);
        let expected = platform::capture(&window, true);
        assert!(expected.iter().any(|pixel| pixel.0 != expected[0].0));
        for (row, pixels) in panel
            .frame()
            .chunks_exact(pitch)
            .zip(expected.chunks_exact(WIDTH))
        {
            assert_eq!(&row[..WIDTH * 2], bytemuck::cast_slice::<_, u8>(pixels));
            assert!(row[WIDTH * 2..].iter().all(|&b| b == 0xa5));
        }
        app.ui.hide()?;
        Ok(())
    }
}
