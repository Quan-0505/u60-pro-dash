use super::*;
use crate::input::touch::Contacts;
use anyhow::Result;
use std::time::Duration;

#[test]
fn damage_is_exclusive_and_checked_before_access() {
    for (left, top, right, bottom) in [
        (0, 0, 0, HEIGHT),
        (0, HEIGHT, WIDTH, HEIGHT),
        (WIDTH, 0, WIDTH + 1, 1),
        (0, 1, 1, 0),
        (1, 0, 0, 1),
        (0, 0, 1, usize::MAX),
    ] {
        assert!(Rect::new(left, top, right, bottom).is_err());
    }
    for pitch in [0, 638, 641, usize::MAX - 1] {
        assert!(MockHal::with_pitch(pitch).is_err());
    }
    let mut small = vec![0u8; WIDTH * HEIGHT * 2 - 1];
    assert!(Surface::new(&mut small, WIDTH * 2, false, &mut |_| Ok(())).is_err());
}

#[test]
fn packed_and_padded_match_for_rotated_physical_damage() -> Result<()> {
    let pixels = (0..WIDTH * HEIGHT)
        .rev()
        .map(|i| i as u16)
        .collect::<Vec<_>>();
    let regions = [
        Rect::new(0, 0, WIDTH, 2)?,
        Rect::new(3, 11, 217, 64)?,
        Rect::new(WIDTH - 1, HEIGHT - 1, WIDTH, HEIGHT)?,
    ];
    for pitch in [WIDTH * 2, WIDTH * 2 + 20] {
        let mut panel = MockHal::with_pitch(pitch)?;
        panel.with_surface(true, |surface| {
            assert!(surface.rotate());
            assert_eq!(surface.pitch(), pitch);
            surface.mapping().fill(0xa5);
            for &rect in &regions {
                surface.copy_rect(&pixels, rect)?;
            }
            surface.refresh(&regions)?;
            surface.refresh(&[])
        })?;
        assert_eq!(panel.refreshes(), &[regions.to_vec()]);
        for (y, row) in panel.frame().chunks_exact(pitch).enumerate() {
            for (x, pixel) in row.as_chunks::<2>().0.iter().enumerate() {
                let damaged = (y < 2 && x < WIDTH)
                    || ((3..217).contains(&x) && (11..64).contains(&y))
                    || (x == WIDTH - 1 && y == HEIGHT - 1);
                let expected = if damaged {
                    pixels[y * WIDTH + x].to_le_bytes()
                } else {
                    [0xa5, 0xa5]
                };
                assert_eq!(*pixel, expected);
            }
        }
    }
    Ok(())
}

#[test]
fn direct_mapping_skips_unchanged_frames_and_propagates_dirty_errors() -> Result<()> {
    let rect = Rect::new(0, 4, WIDTH, 9)?;
    let mut bytes = vec![0; WIDTH * HEIGHT * 2];
    let mut calls = 0;
    let mut dirty = |rects: &[Rect]| {
        calls += 1;
        assert_eq!(rects, &[rect]);
        anyhow::bail!("refresh failed")
    };
    let mut panel = Surface::new(&mut bytes, WIDTH * 2, true, &mut dirty)?;
    assert!(panel.copy_rect(&[1, 2], rect).is_err());
    panel.refresh(&[])?;
    panel.mapping()[4 * WIDTH * 2] = 19;
    assert_eq!(
        panel.refresh(&[rect]).unwrap_err().to_string(),
        "refresh failed"
    );
    assert_eq!(bytes[4 * WIDTH * 2], 19);
    assert_eq!(calls, 1);
    Ok(())
}

#[test]
fn calibration_rejects_bad_axes_and_clamps_extremes() -> Result<()> {
    assert!(Calibration::new((0, 0), (0, 10), false).is_err());
    assert!(Calibration::new((0, 1), (3, 1), true).is_err());
    let c = Calibration::new((i32::MIN, i32::MAX), (-20, 20), true)?;
    assert_eq!(c.map(i32::MAX, i32::MIN), Position { x: 0., y: 479. });
    assert_eq!(c.map(i32::MIN, i32::MAX), Position { x: 319., y: 0. });
    Ok(())
}

#[test]
fn contacts_ignore_duplicate_and_secondary_finger_reports() -> Result<()> {
    let mut contacts = Contacts::new(Calibration::new((0, 319), (0, 479), false)?, 8, 10);
    let p = Position { x: 8., y: 10. };
    contacts.current().unwrap().active = true;
    assert_eq!(contacts.report(), Some(Input::Pointer(Pointer::Pressed(p))));
    contacts.slot = 1;
    contacts.current().unwrap().active = true;
    assert_eq!(contacts.report(), None);
    contacts.slot = 0;
    contacts.current().unwrap().y = 12;
    let end = Position { y: 12., ..p };
    assert_eq!(contacts.report(), Some(Input::Pointer(Pointer::Moved(end))));
    contacts.current().unwrap().active = false;
    assert_eq!(
        contacts.report(),
        Some(Input::Pointer(Pointer::Released(end)))
    );
    assert_eq!(contacts.report(), None);
    Ok(())
}

#[test]
fn lost_input_requires_a_fresh_press() -> Result<()> {
    let mut contacts = Contacts::new(Calibration::new((0, 319), (0, 479), true)?, 0, 0);
    contacts.current().unwrap().active = true;
    assert!(contacts.report().is_some());
    assert_eq!(contacts.cancel(), Input::CancelPointer);
    contacts.slot = usize::MAX;
    assert!(contacts.current().is_none());
    contacts.slot = 0;
    assert!(contacts.report().is_none());
    contacts.current().unwrap().active = true;
    assert_eq!(
        contacts.report(),
        Some(Input::Pointer(Pointer::Pressed(Position {
            x: 319.,
            y: 479.
        })))
    );
    Ok(())
}

#[test]
fn power_key_preserves_short_dead_zone_and_single_long_action() -> Result<()> {
    let mut dev = MockHal::default();
    for (ms, expected) in [(899, vec![Input::Power]), (900, vec![]), (1499, vec![])] {
        dev.set_power_key(true);
        dev.wait(Duration::from_millis(ms))?;
        assert!(dev.power_held());
        assert!(dev.read()?.is_empty());
        dev.set_power_key(false);
        assert_eq!(dev.read()?, expected);
    }
    dev.set_power_key(true);
    dev.wait(Duration::from_millis(1500))?;
    assert_eq!(dev.read()?, [Input::PowerLong]);
    assert!(!dev.power_held());
    dev.wait(Duration::from_secs(2))?;
    assert!(dev.read()?.is_empty());
    dev.set_power_key(false);
    assert!(dev.read()?.is_empty());
    Ok(())
}

#[test]
fn cancelled_and_unpaired_key_events_never_toggle_power() {
    let mut button = PowerButton::default();
    assert!(button.release(Duration::ZERO).is_none());
    button.press(Duration::ZERO);
    button.cancel();
    assert!(button.poll(Duration::from_secs(2)).is_none());
    assert!(button.release(Duration::from_secs(2)).is_none());
}

#[test]
fn only_power_wakes_and_a_held_touch_cannot_leak_across_wake() -> Result<()> {
    let mut device = MockHal::default();
    let mut policy = WakePolicy::default();
    let p = Position::default();
    device.set(-1)?;
    assert_eq!(device.brightness(), 0);
    for event in [
        Input::CancelPointer,
        Input::Pointer(Pointer::Pressed(p)),
        Input::Power,
        Input::Pointer(Pointer::Moved(p)),
        Input::Pointer(Pointer::Released(p)),
        Input::Pointer(Pointer::Pressed(p)),
    ] {
        device.push(event);
    }
    let mut accepted = Vec::new();
    for input in device.read()? {
        if policy.accept(device.brightness() == 0, input) {
            accepted.push(input);
            if input == Input::Power {
                device.set(105)?;
            }
        }
    }
    assert!(policy.accept(true, Input::PowerLong));
    assert_eq!(device.brightness(), 100);
    assert_eq!(
        accepted,
        [Input::Power, Input::Pointer(Pointer::Pressed(p))]
    );
    Ok(())
}
