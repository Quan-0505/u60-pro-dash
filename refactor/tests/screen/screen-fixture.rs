#[cfg(test)]
fn m7_screen_report(at: u64, tick: u64) -> serde_json::Value {
    use crate::view::review::HOURS;
    let windows = HOURS.map(|h| {
        // The whole first minute belongs to the window, including when the
        // sample lands in seconds 0..5. Only the longer spans have a switch.
        let first = at / 60 * 60 + 60 - h * 3600;
        let since = (at - 29_812).max(first);
        let rows = [3, 4, 5].map(|site| {
            let c = u8::from(site == 3 && h >= 24);
            serde_json::json!({
                "site":site, "bins":"w".repeat(60), "changed":c, "logged":c,
                "verified":c, "trips":0, "last":(c == 1).then(|| since - 6),
                "last_to":c, "tail":1, "since":since, "as_of":at
            })
        });
        serde_json::json!({
            "first":first, "last":at, "hours":h, "minutes":h*60, "rows":rows,
            "drops":crate::view::review::Totals::default()
        })
    });
    serde_json::json!({"version":7,"at":at,"tick":tick,"core":at,"logged":at,
                       "peers":null,"windows":windows})
}

#[cfg(test)]
#[test]
fn review_fixture_covers_every_second() {
    use crate::view::review::Report;
    for second in 0..60 {
        let raw = m7_screen_report(1_800_000_000 + second, 86_400 + second);
        let mut report: Report = serde_json::from_value(raw).unwrap();
        assert!(report.valid(), "second {second}");
        assert_eq!(report.windows[3].rows[0].since, Some(report.core - 29_812));
        report.windows[0].first -= 1;
        assert!(!report.valid(), "out-of-window history at second {second}");
    }
}

#[cfg(test)]
#[test]
fn m5_screen_session() -> anyhow::Result<()> {
    use crate::agent::Status;
    use crate::view::{clock, Facts, Mark, Path as Route, Site, RUN, FRAME};
    use slint::{ComponentHandle, LogicalPosition, Model, platform::{PointerEventButton, WindowEvent}};
    use std::os::unix::fs::{chown, PermissionsExt};
    use std::fs;
    // Only a freshly mounted private tmpfs in the test namespace is allowed.
    assert_eq!(std::env::var("M5_LAB")?, "isolated-linux");
    assert_ne!(fs::read_link("/proc/self/ns/mnt")?,fs::read_link("/proc/1/ns/mnt")?);
    assert_ne!(fs::read_link("/proc/self/ns/net")?,fs::read_link("/proc/1/ns/net")?);
    assert!(fs::read_to_string("/proc/self/mounts")?.lines().any(|x|x.contains(" /tmp tmpfs ")));
    fs::create_dir(RUN)?;
    chown(RUN,Some(0),Some(61060))?;
    fs::set_permissions(RUN,fs::Permissions::from_mode(0o710))?;
    fn frame(mode: &str) -> anyhow::Result<()> {
        let (at,tick)=clock().unwrap();
        let ok=Mark::Ok;
        let site=Site{path:Route::Wg,wg:ok,ts:ok,wg_at:Some(at),ts_at:Some(at)};
        let mut f=Facts{version:1,at,tick,core:Some(at),access:Some(at),routes:Some(at),
            heartbeat:Some(at),proxy:Some(at),capture:"complete".into(),link:ok,wan:ok,
            dns:ok,protected:true,sites:[site;3],..Default::default()};
        match mode {
            "backup"=>{f.sites[0].path=Route::Ts;f.sites[0].wg=Mark::Bad;},
            "guard"=>f.protected=false,
            "old"=>{f.at-=7;f.tick-=7;},
            "future"=>f.at+=5,
            "clock"=>f.tick-=5,
            "primary"|"permissions"=>(),
            _=>panic!()
        }
        let stage=format!("{}.part",FRAME);
        fs::write(&stage,serde_json::to_vec(&f)?)?;
        chown(&stage,Some(0),Some(61060))?;
        fs::set_permissions(&stage,fs::Permissions::from_mode(if mode=="permissions"{0o644}else{0o640}))?;
        fs::rename(&stage,FRAME)?;
        use crate::view::review::FILE as DEST;
        fs::write(DEST,serde_json::to_vec(&m7_screen_report(at,tick))?)?;
        chown(DEST,Some(0),Some(61060))?;
        fs::set_permissions(DEST,fs::Permissions::from_mode(0o640))?;
        Ok(())
    }
    frame("primary")?;
    let display=crate::platform::install()?;
    let app=App::new(crate::config::Preferences::default(),None)?;
    let ui=&app.ui;
    let (agent,mut drain)=crate::agent::Agent::m5_fixture();
    {
        let mut state=app.state.borrow_mut();
        state.home.m5.enabled=true;
        state.agent=Some(agent);
    }
    ui.set_demo(false);
    ui.show()?;
    slint::platform::update_timers_and_animations();
    let tick=||app.state.borrow_mut().update_agent(ui);
    let visible=||app.state.borrow().home.m5.value().is_some();
    let auth=|yes,status|app.state.borrow().agent.as_ref().unwrap().m5_snapshot(yes,status);
    let swipe=|dy:f32|{
        let position=LogicalPosition::new(160.,396.);
        display.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
        let position=LogicalPosition::new(160.,396.-dy);
        display.dispatch_event(WindowEvent::PointerMoved{position});
        display.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
    };
    let badge=||ui.get_home_services().iter().find(|x|x.id=="tailscale-network");
    tick();
    assert!(ui.get_locked()&&!visible());
    crate::platform::capture(&display,false);
    ui.invoke_open("tailscale-network".into());
    assert_eq!(ui.get_view(),0);
    swipe(15.);tick();assert!(ui.get_locked()&&!visible());
    swipe(86.);tick();assert!(!ui.get_locked()&&visible());
    let entry=badge().unwrap();
    assert_eq!(entry.title,"三地互联");
    assert_eq!(entry.subtitle,"主备正常");
    assert_eq!(entry.tag,"on");
    ui.invoke_open(entry.id);
    tick();
    assert!(ui.get_m5_active()&&ui.get_tailnet_online());
    assert_eq!(ui.get_view(),4);
    assert_eq!(ui.get_heading(),"三地互联");
    assert_eq!(ui.get_tailnet_status(),"三地主备正常");
    assert_eq!(ui.get_tailnet_readings().row_count(),5);
    assert_eq!(ui.get_tailnet_readings().row_data(4).unwrap().value,"五项读全");
    let pixels=crate::platform::capture(&display,false);
    assert_eq!(pixels.len(),320*480);
    assert!(pixels.iter().any(|p|p.0!=pixels[0].0));
    let out=std::path::PathBuf::from(std::env::var("M5_SCREEN_OUTPUT")?);
    assert!(ui.get_probe_note().contains("最近 3.1 回主"));
    assert!(ui.get_probe_note().contains("8 时 16 分"));
    for (dark,name) in [(false,"route-light.png"),(true,"route-dark.png")] {
        ui.global::<Palette>().set_dark(dark);
        crate::platform::save_png(&out.join(name),&crate::platform::capture(&display,false))?;
    }
    println!("PASS M7 recent and continuity drawn after authentication");
    let mut reads=drain();
    println!("PASS screen locked, short/valid swipe, primary badge, detail navigation, five rows and RGB565");
    for (what,want) in [("backup","正在使用备用"),("guard","保护待核验"),("primary","三地主备正常")] {
        frame(what)?;ui.invoke_refresh();tick();
        assert_eq!(ui.get_tailnet_status(),want);
        if what!="primary" {assert!(ui.get_probe_note().contains("待核验"));}
        if what=="backup" {
            assert_eq!(ui.get_tailnet_readings().row_data(0).unwrap().value,"备用接管");
            assert_eq!(badge().unwrap().tag,"attention");
        }
        reads+=drain();
    }
    println!("PASS synthetic backup, protection missing, return to primary and local refresh");
    let empty=||{
        assert!(!visible()&&!ui.get_tailnet_online());
        assert_eq!(ui.get_tailnet_status(),"等待新读数");
        assert_eq!(ui.get_tailnet_readings().row_count(),2);
    };
    for what in ["old","future","clock","permissions"] {
        frame(what)?;ui.invoke_refresh();tick();empty();
    }
    fs::remove_file(FRAME)?;ui.invoke_refresh();tick();empty();
    frame("primary")?;ui.invoke_refresh();tick();assert!(visible());
    println!("PASS expiry, future frame, clock discontinuity, unsafe mode, missing file and recovery");
    auth(false,Status::Live);tick();empty();
    auth(true,Status::Reconnecting);tick();empty();
    auth(true,Status::Live);tick();assert!(visible());
    ui.set_asleep(true);tick();empty();
    ui.set_asleep(false);tick();assert!(visible());
    ui.invoke_lock_now();tick();assert!(ui.get_locked()&&!visible());
    assert_eq!(badge().unwrap().tag,"unknown");
    crate::platform::capture(&display,false);
    swipe(86.);tick();assert!(!ui.get_locked()&&visible());
    ui.invoke_navigate(0);
    app.state.borrow_mut().prefs.home.show_tailscale=false;
    tick();assert!(!visible()&&badge().is_none());
    ui.invoke_navigate(1);ui.invoke_open("tailscale".into());ui.invoke_open("tailscale-network".into());tick();
    assert_eq!(ui.get_tailnet_status(),"三地主备正常");
    ui.invoke_back();tick();assert!(!visible());
    reads+=drain();
    println!("PASS auth loss, reconnect, sleep, relock, home preference and menu navigation");
    println!("PASS {} ordinary GET requests queued only, no probe, legacy network poll, retry or mutation",reads);
    Ok(())
}
