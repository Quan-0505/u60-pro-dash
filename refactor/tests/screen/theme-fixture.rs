
// Only appended in a private namespace, never compiled into the device build.
#[cfg(test)]
#[test]
fn quick_theme_header() -> anyhow::Result<()> {
    use slint::{ComponentHandle, LogicalPosition, platform::{PointerEventButton, WindowEvent}};
    use crate::config::Preferences;
    use std::{fs,path::PathBuf};
    assert_eq!(std::env::var("M5_LAB")?, "isolated-linux");
    for ns in ["mnt","net"] {
        assert_ne!(fs::read_link(format!("/proc/self/ns/{}",ns))?,fs::read_link(format!("/proc/1/ns/{}",ns))?);
    }
    let out=PathBuf::from(std::env::var("M5_SCREEN_OUTPUT")?);
    let session=tempfile::tempdir()?;
    let path=session.path().join("appearance.json");
    let mut prefs=Preferences::default();
    prefs.dark=false;
    prefs.follow_system=true;
    prefs.home.show_wifi=false;
    prefs.home.show_mihomo=false;
    prefs.save(&path)?;
    let window=crate::platform::install()?;
    let app=App::new(prefs.clone(),Some(path.clone()))?;
    let ui=&app.ui;
    ui.show()?;
    slint::platform::update_timers_and_animations();
    let draw=||crate::platform::capture(&window,false);
    let save=|name:&str|crate::platform::save_png(&out.join(name),&draw());
    let tap=|x:f32,y:f32|{
        draw();
        let position=LogicalPosition::new(x,y);
        window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
        window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
    };
    let dark=||ui.global::<Palette>().get_dark();
    let home=||assert_eq!(app.state.borrow().page,"overview");
    let profile=||{
        ui.set_performance_profile("performance".into());
        ui.set_performance_label("性能".into());
        ui.set_carrier_label("中国移动".into());
    };
    profile();
    assert!(ui.get_locked() && !dark() && ui.get_follow_system());
    tap(202.,48.);
    assert!(ui.get_locked() && !dark() && ui.get_follow_system());
    ui.invoke_swipe_unlock(true);
    assert!(!ui.get_locked());
    profile();
    ui.set_asleep(true);tap(202.,48.);ui.set_asleep(false);
    ui.set_pin_visible(true);tap(202.,48.);ui.set_pin_visible(false);
    assert!(!dark() && ui.get_follow_system());
    home();
    println!("PASS theme inactive when locked, sleeping or PIN visible");
    save("light.png")?;
    tap(208.,48.);
    assert!(dark() && !ui.get_follow_system());
    home();
    save("dark.png")?;
    // Merge with a concurrent settings edit. Only theme fields may change.
    crate::config::shared::patch(&path,&serde_json::json!({"brightness":83})).unwrap();
    app.state.borrow_mut().flush_preferences(ui);
    prefs.follow_system=false;prefs.dark=true;prefs.brightness=83;
    assert_eq!(serde_json::to_value(Preferences::load(&path)?)?,serde_json::to_value(&prefs)?);
    tap(178.,48.);home();
    assert!(!dark());
    app.state.borrow_mut().flush_preferences(ui);
    prefs.dark=false;
    assert_eq!(serde_json::to_value(Preferences::load(&path)?)?,serde_json::to_value(&prefs)?);
    println!("PASS theme both halves, manual override, persisted light/dark reload and concurrent brightness retained");
    for i in 0..12 {
        tap(194.,if i%2==0{30.}else{66.});
        assert_eq!(dark(),i%2==0);home();
    }
    // The compact performance pill starts at 235. Its left extension starts
    // at 232. Check the actual rendered boundary, gap, top bar and far edge.
    profile();
    for x in [161.,227.] {
        tap(x,48.);assert!(dark());home();
        tap(x,48.);assert!(!dark());home();
    }
    for x in [229.,231.] {
        tap(x,48.);assert!(!dark());home();
    }
    for (x,y) in [(233.,48.),(318.,48.),(203.,20.)] {
        tap(x,y);
        assert!(!dark());
        assert_eq!(app.state.borrow().page,"quick-controls");
        ui.invoke_back();home();profile();
    }
    println!("PASS theme boundaries, neutral gap, both edges of performance target and status bar");
    tap(270.,48.);
    assert_eq!(app.state.borrow().page,"quick-controls");
    assert!(!dark());save("controls.png")?;
    ui.invoke_back();home();
    for tab in [1,2] {
        ui.invoke_navigate(tab);tap(200.,48.);
        assert_eq!(ui.get_tab(),tab);assert!(!dark());
    }
    ui.invoke_navigate(0);home();
    ui.set_carrier_label("中国联通和中国移动测试超长运营商名称".into());
    ui.set_performance_profile("".into());ui.set_performance_label("".into());
    ui.set_thermal_limited(true);save("narrow.png")?;
    tap(176.,48.);assert!(dark());home();
    tap(280.,48.);assert!(dark());assert_eq!(app.state.borrow().page,"quick-controls");
    println!("PASS theme 12 rapid taps across full height, adjacent controls, tabs, long carrier, unknown / thermal profile");
    Ok(())
}
