//! Draw one synthetic signal meter without a device, display server or network.
use adapter_firmware::{DeviceAdapter, Mock};
use hal_device::{Display, HEIGHT, MockHal, Rect, WIDTH};
use screen_engine::compositor::{FastCompositor, FastResult, Rgb565, Scene, rgb8_to_565};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let snapshot = Mock::at(0).snapshot();
    let bars = snapshot.radio.bars.ok_or("signal unavailable")?;
    let mut pixels = vec![0; WIDTH * HEIGHT];
    for i in 0..usize::from(bars) {
        let x = 24 + 48 * i;
        for y in HEIGHT - (i + 1) * 48..HEIGHT {
            pixels[y * WIDTH + x..y * WIDTH + x + 32].fill(rgb8_to_565(32, 180, 96));
        }
    }

    let mut compositor = Rgb565::default();
    for slot in 0..3 {
        assert!(compositor.install(slot, pixels.clone()));
    }
    let scene = Scene::Carousel { home: 0, dx: 0 };
    let mut panel = MockHal::default();
    panel.with_surface(true, |surface| {
        let pitch = surface.pitch();
        let rotated = surface.rotate();
        let mut render = || compositor.compose(scene, surface.mapping(), pitch, rotated);
        assert_eq!(render(), FastResult::Updated(0, HEIGHT));
        assert_eq!(render(), FastResult::Unchanged);
        surface.refresh(&[Rect::new(0, 0, WIDTH, HEIGHT)?])
    })?;
    assert_eq!(panel.refreshes().len(), 1);
    assert!(bars > 0);
    for (actual, expected) in panel.frame().chunks_exact(2).zip(pixels.iter().rev()) {
        assert_eq!(actual, expected.to_le_bytes());
    }
    println!("Mock {WIDTH}x{HEIGHT} RGB565: {bars} bars, one refresh");
    Ok(())
}
