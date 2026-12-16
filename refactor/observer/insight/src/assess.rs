//! Decision-free attribution. Scope 3..5 is a site, 1..3 is AI / Google / TG
//! for service findings. Severity 1 = context, 2 = check, 3 = direct fault.
//! Missing proof does not turn into a successful test, a route or a repair.
use crate::model::*;
use serde_json::Value as V;

fn age(now: u64, at: &V, limit: u64) -> Option<u64> {
    now.checked_sub(at.as_u64()?).filter(|x| *x <= limit)
}
fn combined(top: Option<u64>, delta: &V, limit: u64) -> Option<u64> {
    top?.checked_add(delta.as_u64()?).filter(|x| *x <= limit)
}
fn number(v: &V) -> Option<u32> {
    v.as_u64()?.try_into().ok()
}
fn link(state: &V, valid: bool) -> Mark {
    match (valid, state.as_str()) {
        (true, Some("up")) => Mark::Ok,
        (true, Some("down")) => Mark::Bad,
        _ => Mark::Unknown,
    }
}
pub fn core(now: u64, tick: u64, snap: &V, mesh: &V) -> Core {
    let mut c = Core::default();
    let top = age(now, &snap["sampled"], 25).filter(|_| snap["schema"] == 2);
    c.age = combined(top, &snap["sample_age_s"], 25);
    if c.age.is_some() {
        c.wan = match snap["wan"].as_str() {
            Some("addressed") => Mark::Ok,
            Some("unknown") => Mark::Bad,
            _ => Mark::Unknown,
        };
        c.dns = match snap["dns"].as_str() {
            Some("bound") => Mark::Ok,
            Some("check") => Mark::Bad,
            _ => Mark::Unknown,
        };
    }
    let p = &snap["proxy"];
    c.proxy_s = combined(top, &p["sample_age_s"], 95);
    if c.proxy_s.is_some() {
        c.proxy = match p["state"].as_str() {
            Some("observed") => Mark::Ok,
            Some("attention") => Mark::Bad,
            _ => Mark::Unknown,
        };
        if let Some(groups) = p["groups"].as_array().filter(|g| g.len() == 3) {
            for (i, name) in ["ai", "general", "tg"].iter().enumerate() {
                let mut it = groups.iter().filter(|g| g["role"] == *name);
                if let Some(g) = it.next().filter(|_| it.next().is_none()) {
                    c.active[i] = number(&g["active"]);
                    c.with_rx[i] = number(&g["flows_with_rx"])
                        .filter(|n| c.active[i].is_some_and(|a| *n <= a));
                }
            }
        }
    }
    let elapsed = age(tick, &mesh["tick"], 25);
    c.mesh_s = age(now, &mesh["sampled"], 25)
        .filter(|s| mesh["version"] == 3 && elapsed.is_some_and(|e| e.abs_diff(*s) <= 3));
    if c.mesh_s.is_none() {
        return c;
    }
    c.guards = mesh["guards"].as_u64().and_then(|x| u8::try_from(x).ok());
    c.layout = match (mesh["layout"].as_bool(), c.guards) {
        (Some(ok), Some(n)) => Mark::from(ok && n == 9),
        _ => Mark::Unknown,
    };
    let Some(rows) = mesh["sites"].as_array().filter(|g| g.len() == 3) else {
        return c;
    };
    for (i, s) in c.sites.iter_mut().enumerate() {
        let mut it = rows.iter().filter(|r| r["site"] == i + 3);
        let Some(r) = it.next().filter(|_| it.next().is_none()) else {
            continue;
        };
        if !matches!(r["path"].as_str(), Some("wg" | "ts")) {
            continue;
        }
        let backup = r["path"] == "ts";
        let expected = if backup {
            "tailscale0"
        } else if i == 2 {
            "wg-u60"
        } else {
            "wg_u60"
        };
        s.wg_s = combined(c.mesh_s, &r["wg_age_s"], 25);
        s.ts_s = combined(c.mesh_s, &r["ts_age_s"], if backup { 35 } else { 300 });
        if matches!(r["reason"].as_str(), Some("stale" | "drill") | None) || s.wg_s.is_none() {
            continue;
        }
        if r["verified"] != true
            || c.layout != Mark::Ok
            || r["device"] != expected
            || matches!(r["reason"].as_str(), Some("safety" | "policy_error"))
        {
            s.verified = Mark::Bad;
            continue;
        }
        s.verified = Mark::Ok;
        s.path = if backup { Path::Ts } else { Path::Wg };
        s.wg = link(&r["wg"], true);
        s.ts = link(&r["ts"], s.ts_s.is_some());
        s.failures = r["bad"].as_u64().filter(|b| *b <= 3).map(|b| b as u8);
        s.switch = r["changed"] == true;
    }
    c
}

pub fn valid_test(t: &Tests, now: u64, tick: u64) -> bool {
    let (Some(dt), Some(ds)) = (now.checked_sub(t.at), tick.checked_sub(t.tick)) else {
        return false;
    };
    if ds.abs_diff(dt) > 3 || dt > 300 || t.age.is_some_and(|a| a > 300 - dt) {
        return false;
    }
    t.rows.iter().enumerate().all(|(i, r)| {
        use Verdict::*;
        if r.progress_s.is_some_and(|s| s > 90)
            || r.ms.is_some_and(|m| m > 30000)
            || r.active.is_some_and(|n| n > 4096)
        {
            return false;
        }
        if r.result == Unverified {
            return r.ms.is_none() && r.http.is_none();
        }
        if t.age.is_none() || r.ms.is_none() {
            return false;
        }
        match (r.result, r.http) {
            (Timeout | ConnectTls | NoHttp, None) => true,
            (Expected, Some(204)) => i == 1,
            (WebResponse, Some(200)) => i == 2,
            (AuthRequired, Some(401)) => i == 0,
            (Access, Some(401 | 403 | 451))
            | (RateLimit, Some(429))
            | (RemoteError, Some(500..=599))
            | (Redirect, Some(300..=399))
            | (OtherResponse, Some(100..=599)) => true,
            _ => false,
        }
    })
}

pub fn diagnose(s: &Sample) -> Vec<Issue> {
    use Kind::*;
    let mut out = Vec::new();
    let mut add = |k, l, s| out.push(Issue { k, l, s });
    let (c, f, o) = (&s.core, &s.flow, &s.owner);
    if c.age.is_none() {
        add(CoreStale, 2, 0)
    }
    if c.mesh_s.is_none() {
        add(MeshStale, 2, 0)
    } else if c.layout != Mark::Ok {
        add(RouteSafety, if c.layout == Mark::Bad { 3 } else { 2 }, 0)
    }
    let mut all_down = true;
    for (i, a) in c.sites.iter().enumerate() {
        let n = i as u8 + 3;
        if a.verified != Mark::Ok {
            all_down = false;
            if c.mesh_s.is_some() && c.layout == Mark::Ok {
                add(SiteUnverified, 2, n)
            }
            continue;
        }
        if a.path == Path::Ts {
            add(BackupActive, 1, n)
        }
        if a.wg != Mark::Bad || a.ts != Mark::Bad {
            all_down = false
        }
        if a.wg == Mark::Bad && a.handshake_s.is_some_and(|v| v > 180) {
            add(PeerQuiet, 2, n)
        }
        if a.wg == Mark::Bad && a.ts == Mark::Bad {
            add(DualLoss, 3, n);
            continue;
        }
        match a.wg {
            Mark::Bad if a.failures.unwrap_or(0) >= 3 => {
                add(WgLoss, if a.path == Path::Wg { 3 } else { 2 }, n)
            }
            Mark::Bad => add(WgSuspect, 2, n),
            Mark::Unknown => add(SiteUnverified, 2, n),
            _ => {}
        }
        match a.ts {
            Mark::Bad => add(TsLoss, if a.path == Path::Ts { 3 } else { 2 }, n),
            Mark::Unknown => add(StandbyStale, if a.path == Path::Ts { 2 } else { 1 }, n),
            _ => {}
        }
    }
    if f.link == Mark::Bad {
        add(MobileLink, 3, 0)
    }
    if c.age.is_some() && c.wan != Mark::Ok {
        add(AddressUnknown, 2, 0)
    }
    if c.age.is_some() && c.dns != Mark::Ok {
        add(DnsListener, 2, 0)
    }
    if f.link == Mark::Unknown
        || f.listeners == Mark::Unknown
        || f.elapsed.is_some() && f.wan.is_none()
    {
        add(SensorGap, 2, 0)
    }
    if f.flips.is_some_and(|n| n > 0) {
        add(LinkChange, 2, 0)
    }
    if f.wan.is_some_and(|v| v.errors > 0) {
        add(InterfaceErrors, 2, 0)
    }
    if f.reset {
        add(CounterReset, 1, 0)
    }
    // Device TCP only. Forwarded traffic and loss on external servers are not measured here.
    if matches!((f.retrans,f.sent),(Some(r),Some(p)) if p>=100&&r>=10&&r.saturating_mul(10)>=p) {
        add(TcpRetries, 2, 0)
    }
    match s.radio {
        Some(v) if v.dbm <= -112 || v.sinr.is_some_and(|x| x < 0.) => add(WeakSignal, 2, 0),
        None => add(RadioUnknown, 1, 0),
        _ => {}
    }
    if f.listeners == Mark::Bad {
        add(ProxyListener, 3, 0)
    }
    match c.proxy {
        Mark::Bad => add(ProxyControl, 2, 0),
        Mark::Unknown => add(ProxyStale, 2, 0),
        _ => {}
    }
    if let Some(t) = s.business.as_ref().filter(|t| valid_test(t, s.at, s.tick)) {
        let mut failed = 0;
        let mut responded = 0;
        for (i, r) in t.rows.iter().enumerate() {
            use Verdict::*;
            let n = i as u8 + 1;
            if r.http.is_some() {
                responded += 1
            }
            match r.result {
                AuthRequired => add(ServiceAuth, 1, n),
                RateLimit => add(ServiceLimit, 2, n),
                Access => add(ServiceBlock, 2, n),
                RemoteError => add(ServiceRemote, 2, n),
                OtherResponse | Redirect => add(ServiceResponse, 2, n),
                Timeout | NoHttp | ConnectTls => {
                    let progress = r
                        .progress_s
                        .is_some_and(|p| u64::from(p) + s.at - t.at <= 90);
                    if !progress {
                        failed += 1
                    }
                    add(if progress { ServiceMixed } else { ServicePath }, 2, n)
                }
                _ => {}
            }
        }
        // Multiple failed HTTPS paths alone never prove an operator outage.
        if failed >= 2 && responded == 0 {
            if f.link == Mark::Ok && c.wan == Mark::Ok && all_down {
                add(UpstreamPossible, 2, 0)
            } else if c.proxy == Mark::Bad || f.listeners == Mark::Bad {
                add(ProxyPossible, 2, 0)
            } else {
                add(MultiPath, 2, 0)
            }
        }
    }
    match o.sampler {
        FileState::Legacy => add(SamplerLegacy, 3, 0),
        FileState::Managed => {}
        _ => add(SamplerChanged, 3, 0),
    }
    if o.single != Mark::Ok {
        add(SamplerLock, 2, 0)
    }
    if o.raw_s.is_none_or(|a| a > 24) {
        add(LedgerStale, 2, 0)
    }
    match o.installer {
        FileState::Legacy => add(InstallerReverted, 3, 0),
        FileState::Managed | FileState::Unknown => {}
        _ => add(InstallerChanged, 2, 0),
    }
    if o.drift != 0 {
        add(ConfigDrift, 2, 0)
    }
    if o.installer == FileState::Unknown || o.checked != 21 {
        add(OwnershipUnknown, 2, 0)
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.l));
    out
}
