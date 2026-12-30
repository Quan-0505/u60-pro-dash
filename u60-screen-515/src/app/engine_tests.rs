use super::*;
use crate::{agent::Snapshot, platform};
use screen_engine::compositor::FastResult;
use serde_json::json;

fn sample() -> Snapshot {
    Snapshot::live_fixture(&[
        ("battery", json!({"capacity":79,"temperature_c":35})),
        (
            "signal",
            json!({"nr5g_rsrp":-88,"nr5g_snr":16.2,"nr5g_action_band":"n41"}),
        ),
        (
            "traffic",
            json!({"real_rx_speed":900000,"real_tx_speed":76500}),
        ),
        (
            "operating",
            json!({"airplane":{"enabled":false},"mobile_data":{"enabled":true}}),
        ),
    ])
}

fn live_artwork(app: &App) {
    app.ui.set_connection_live(true);
    app.state
        .borrow_mut()
        .vantage
        .refresh(&app.ui, &sample(), "1 GB", "12 GB", (75, 1, 1));
}

#[test]
fn every_catalog_route_returns_through_its_own_parents() -> Result<()> {
    let _window = platform::install()?;
    let app = App::new(Preferences::default(), None)?;
    let ui = &app.ui;
    ui.invoke_swipe_unlock(true);
    assert!(!ui.get_locked());
    for code in ["zh-Hans", "zh-Hant", "en", "ja", "ko"] {
        ui.invoke_set_language(code.into());
        assert_eq!(ui.get_language().as_str(), code);
        let catalog = Catalog::load()?;
        for f in &catalog.features {
            let mut trail = vec![f.id.as_str(), f.group.as_str()];
            while let Some(group) = catalog
                .groups
                .iter()
                .find(|g| g.id == *trail.last().unwrap())
            {
                trail.push(&group.root);
            }
            let tab = catalog.tab_for(&f.group);
            ui.invoke_navigate(tab);
            assert_eq!(
                app.state.borrow().navigation.current(),
                trail.pop().unwrap()
            );
            for id in trail.iter().rev() {
                ui.invoke_open((*id).into());
                assert_eq!(app.state.borrow().navigation.current(), *id);
                assert_eq!(ui.get_tab(), tab);
                assert!(ui.get_message().is_empty(), "{id}");
            }
            for id in &trail {
                assert_eq!(app.state.borrow().navigation.current(), *id);
                ui.invoke_back();
            }
            assert_eq!(
                app.state.borrow().navigation.current(),
                navigation::ROOTS[tab as usize]
            );
        }
    }
    Ok(())
}

#[test]
fn locked_modal_and_sleep_callbacks_do_not_reach_page_commands() -> Result<()> {
    let _window = platform::install()?;
    let app = App::new(Preferences::default(), None)?;
    let ui = &app.ui;
    ui.set_demo(true);
    ui.invoke_navigate(1);
    assert_eq!(ui.get_view(), 0);
    ui.invoke_swipe_unlock(true);
    ui.invoke_navigate(2);
    ui.invoke_open("screen-security".into());
    ui.invoke_open("screen-prefs".into());
    let current = || app.state.borrow().navigation.current().to_owned();
    assert_eq!(current(), "screen-prefs");
    ui.invoke_edit("accent".into());
    assert!(ui.get_editor_visible());
    ui.invoke_back();
    ui.invoke_open("reboot".into());
    ui.invoke_vantage_bar_gesture(150., 10., 0., 80.);
    assert_eq!(ui.get_vantage_shade_target(), -480.);
    assert_eq!(current(), "screen-prefs");
    ui.invoke_power();
    assert!(ui.get_asleep() && ui.get_locked());
    assert!(!ui.get_editor_visible());
    ui.invoke_swipe_unlock(true);
    ui.invoke_navigate(0);
    assert!(ui.get_asleep() && ui.get_locked());
    ui.invoke_power_long();
    assert!(ui.get_power_menu_visible() && !ui.get_asleep() && ui.get_locked());
    ui.invoke_swipe_unlock(true);
    assert!(ui.get_locked());
    ui.invoke_power_menu_cancel();
    assert!(!ui.get_power_menu_visible());
    ui.invoke_swipe_unlock(true);
    assert_eq!(current(), "screen-prefs");
    ui.invoke_back();
    assert_eq!(current(), "screen-security");
    ui.invoke_power_long();
    ui.invoke_power_action("invalid".into());
    assert!(ui.get_power_menu_status().is_empty());
    ui.invoke_power();
    assert!(!ui.get_asleep() && !ui.get_power_menu_visible());
    Ok(())
}

#[test]
fn backend_keeps_slint_for_modals_and_resets_after_fallback() -> Result<()> {
    let _window = platform::install()?;
    let app = App::new(Preferences::default(), None)?;
    let ui = &app.ui;
    ui.invoke_swipe_unlock(true);
    live_artwork(&app);
    assert_eq!(ui.get_vantage_ready(), cfg!(u60_native));
    let mut dst = vec![0xa5; 320 * 480 * 2];
    let expected = if cfg!(u60_native) {
        FastResult::Updated(0, 480)
    } else {
        FastResult::Skipped
    };
    assert_eq!(app.fast_present(&mut dst, 640, true), expected);
    if cfg!(u60_native) {
        assert_ne!(dst, vec![0xa5; dst.len()]);
        assert_eq!(app.fast_present(&mut dst, 640, true), FastResult::Unchanged);
    } else {
        assert_eq!(dst, vec![0xa5; dst.len()]);
    }
    ui.set_confirm_visible(true);
    dst.fill(0x35);
    assert_eq!(app.fast_present(&mut dst, 640, true), FastResult::Skipped);
    assert!(dst.iter().all(|&x| x == 0x35));
    ui.set_confirm_visible(false);
    assert_eq!(app.fast_present(&mut dst, 640, true), expected);
    assert_eq!(app.fast_present(&mut dst, 640, false), FastResult::Skipped);
    assert_eq!(app.fast_present(&mut dst, 640, true), expected);
    ui.invoke_power();
    assert_eq!(app.fast_present(&mut dst, 640, true), FastResult::Skipped);
    Ok(())
}

#[cfg(u60_native)]
#[test]
fn native_shade_roundtrips_all_routes_and_preserves_a_selected_detail() -> Result<()> {
    use slint::{
        LogicalPosition,
        platform::{PointerEventButton, WindowEvent},
    };
    let window = platform::install()?;
    let app = App::new(Preferences::default(), None)?;
    let ui = &app.ui;
    ui.show()?;
    ui.invoke_swipe_unlock(true);
    live_artwork(&app);
    assert!(ui.get_vantage_ready());
    let settle = || {
        for _ in 0..64 {
            if !ui.get_vantage_animating() {
                break;
            }
            ui.invoke_vantage_anim_tick();
        }
        slint::platform::update_timers_and_animations();
        assert!(!ui.get_vantage_animating());
    };
    let swipe = |x: f32, y: f32, dy: f32| {
        let p = LogicalPosition::new(x, y);
        let q = LogicalPosition::new(x, y + dy);
        window.dispatch_event(WindowEvent::PointerPressed {
            position: p,
            button: PointerEventButton::Left,
        });
        window.dispatch_event(WindowEvent::PointerMoved { position: q });
        window.dispatch_event(WindowEvent::PointerReleased {
            position: q,
            button: PointerEventButton::Left,
        });
        settle();
    };
    let snapshot = || {
        let state = app.state.borrow();
        (
            state.navigation.current().to_owned(),
            ui.get_heading(),
            ui.get_tab(),
            ui.get_view(),
            ui.get_page_revision(),
            ui.get_entries().row_count(),
            ui.get_feature_content(),
            state.features.id.clone(),
            state.features.revision,
            crate::features::selected(&state.features.data).map(str::to_owned),
            state
                .features
                .page
                .fields
                .iter()
                .map(|f| (f.key.clone(), f.value.clone(), f.dirty()))
                .collect::<Vec<_>>(),
        )
    };
    let cycle = |toggle: bool| {
        settle();
        let before = snapshot();
        assert!(ui.get_vantage_has_statusbar());
        swipe(132., 11., 136.);
        assert_eq!(ui.get_vantage_page(), SHADE, "{}", before.0);
        assert_eq!(ui.get_vantage_shade_y(), 0.);
        if toggle {
            let dark = ui.global::<Palette>().get_dark();
            swipe(216., 50., 0.);
            assert_ne!(ui.global::<Palette>().get_dark(), dark);
            assert_eq!(ui.get_vantage_page(), SHADE);
            swipe(150., 114., 0.);
            assert_eq!(ui.get_brightness(), 54);
        }
        swipe(200., 330., -130.);
        assert_eq!(ui.get_vantage_shade_y(), -480.);
        assert_eq!(snapshot(), before);
    };
    let c = Catalog::load()?;
    for id in c
        .groups
        .iter()
        .map(|g| &g.id)
        .chain(c.features.iter().map(|f| &f.id))
    {
        ui.invoke_navigate(1);
        app.open(id)?;
        cycle(id == "screen-prefs");
        ui.invoke_back();
        assert_eq!(app.state.borrow().navigation.current(), "connect", "{id}");
    }
    ui.invoke_navigate(0);
    for id in ["connect", "proxy", "mihomo", "proxy-groups"] {
        app.open(id)?;
    }
    app.feature_data_fixture(
        "proxy-groups",
        crate::features::Data::from([
            ("status".into(), Ok(json!({"running":true}))),
            (
                "groups".into(),
                Ok(json!([{"name":"sample","selected":"A","choices":["A","B"],"selectable":true}])),
            ),
        ]),
    );
    ui.invoke_open("feature-item:sample".into());
    assert_eq!(ui.get_feature_fields().row_count(), 1);
    {
        let mut state = app.state.borrow_mut();
        assert_eq!(
            crate::features::selected(&state.features.data),
            Some("sample")
        );
        state.features.page.fields[0].value = "B".into();
        assert!(state.features.page.fields[0].dirty());
    }
    cycle(false);
    assert_eq!(ui.get_feature_fields().row_count(), 1);
    for dest in ["proxy-groups", "mihomo", "proxy", "connect", "overview"] {
        ui.invoke_back();
        assert_eq!(app.state.borrow().navigation.current(), dest);
    }
    ui.hide()?;
    Ok(())
}
