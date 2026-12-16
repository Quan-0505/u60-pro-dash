//! Cache sanitized observations, never control network state or repeat an
//! external probe. Each dimension has its own evidence and freshness window.
use serde_json::{json,Value};
use std::{fs,sync::{OnceLock,RwLock},time::{Duration,Instant,SystemTime,UNIX_EPOCH},io::{Read,Write},path::Path};
static CACHE:OnceLock<RwLock<(Instant, Value)>>=OnceLock::new();
const OUT:&str="/tmp/u60-m2";
fn small(path:&str)->String{
    let mut v=String::new();
    if fs::File::open(path).and_then(|f|f.take(65536).read_to_string(&mut v)).is_err(){v.clear()}
    v
}
fn field<'a>(s:&'a str,key:&str)->&'a str {
    let mut v=s.split_ascii_whitespace().filter_map(|it|it.split_once('=')).filter(|e|e.0==key);
    let Some((_,t))=v.next() else{return ""};if v.next().is_some(){""}else{t}
}
fn n(s:&str,key:&str)->Option<u64>{field(s,key).parse().ok()}
fn age(now:u64,line:&str,max:u64)->Option<u64>{let a=now.checked_sub(n(line,"sampled")?)?;(a<=max).then_some(a)}
fn unique<'a>(s:&'a str,k:&str,v:&str)->Option<&'a str>{
    let mut m=s.lines().filter(|s|field(s,k)==v);
    let x=m.next()?;m.next().is_none().then_some(x)
}
fn obs(s:&str,k:&str,base:Option<u64>,max:u64)->(&'static str,Option<u64>){
    let delta=n(s,&format!("{k}_attempt_age")).and_then(|v|base?.checked_add(v));
    let state=match (delta,field(s,k)){
        (Some(a),"up") if a<=max=>"up",
        (Some(a),"down"|"policy_error") if a<=max=>"down",
        _=>"unknown"
    };
    (state,delta)
}
fn mesh(text:&str,now:u64)->Value{
    let header=text.lines().next().unwrap_or("");
    let a=age(now,header,25).filter(|_|field(header,"schema")=="1");
    let sites:Vec<Value>=(3..=5).map(|id|{
        let raw=unique(text,"site",&id.to_string()).unwrap_or("");
        let (wg,wa)=obs(raw,"wg",a,35);let (ts,ta)=obs(raw,"ts",a,300);
        let path=match field(raw,"path"){"wg"=>"wg","ts"=>"ts",_=>"unknown"};
        let verified=n(raw,"route_age").and_then(|v|a?.checked_add(v)).is_some_and(|d|d<=50)
            && field(raw,"via")==if path=="ts"{"tailscale0"}else if id==5{"wg-u60"}else{"wg_u60"};
        let state=match (path,field(raw,"state"),wg,ts) {
            _ if a.is_none() || !verified || path=="unknown"=>"unknown",
            ("wg","primary_ok","up","up")=>"primary",
            ("ts","using_ts",_,"up")=>"backup",
            (_, "drill"|"stale"|"unknown"|"",_,_)=>"unknown",
            _=>"degraded",
        };
        // Only advise. The existing per-site state machine retains its lease.
        let advise=match (state,wg,ts){
            ("unknown",_,_)=>"wait",
            ("backup","up",_)=>"check_recovery",
            ("backup",_,_)=>"hold_backup",
            ("primary",_,_)=>"hold_primary",
            (_,"down","up")=>"verify_backup",
            (_,"down","down")=>"retain_reject",
            _=>"check_path",
        };
        json!({"site":id,"path":if verified{path}else{"unknown"},"wg":wg,"ts":ts,
            "state":state,"wg_age_s":wa,"ts_age_s":ta,"advice":advise})
    }).collect();
    let count=|k:&str,want:&str|sites.iter().filter(|s|s[k]==want).count();
    let st=if count("state","primary")==3{"running"}else if count("state","unknown")>0{"unknown"}
        else if count("state","degraded")>0{"attention"}else{"fallback"};
    let ts=if count("ts","unknown")>0{"unknown"}else if count("ts","up")==3{"healthy"}else{"attention"};
    let wg=(count("wg","unknown")==0).then(||count("wg","up")==3);
    json!({"state":st,"sites":sites,"sample_age_s":a,
        "wan":if a.is_some() && field(header,"wan")=="addressed"{"addressed"}else{"unknown"},
        "dns":if a.is_none(){"unknown"}else if field(header,"dns_sockets")=="bound"{"bound"}else{"check"},
        "services":{"tailscale":{"state":ts},"wireguard":{"active":wg,"enabled":true}}})
}
fn proxy(text:&str,now:u64)->Value{
    let head=text.lines().next().unwrap_or("");
    let a=age(now,head,95).filter(|_|field(head,"mode")=="passive");
    let header=text.lines().nth(1).unwrap_or("");
    let ok=a.is_some() && field(header,"proxy")=="ok" && ["provider_ok","rules_ok","connections_ok"].into_iter().all(|k|field(header,k)=="1");
    let groups:Vec<Value>=["ai","general","tg"].into_iter().map(|role|{
        let g=if ok{unique(text,"role",role).unwrap_or("")}else{""};
        let flow=n(g,"rx_flows");
        let backup=n(g,"tested_backups");
        let evidence=match (flow,field(g,"current_test")){
            (Some(x),_) if x>0=>"observed_bytes",(_, "tested")=>"tested",(_, "failed")=>"prior_failure",_=>"unknown"
        };
        json!({"role":role,"flows_with_rx":flow,"active":n(g,"active"),"tested_backup":backup,
           "evidence":evidence,"intent":"unconfirmed","decision":"hold"})
    }).collect();
    let single=unique(text,"role","urltest").and_then(|g|n(g,"members")).filter(|_|ok).map(|m|m<=1);
    json!({"state":if ok{"observed"}else if a.is_none(){"unknown"}else{"attention"},
        "sample_age_s":a,"single_member":single,"groups":groups,"business":"unverified"})
}
fn counters(dev:&str)->Value {
    let mut out=serde_json::Map::new();
    for (name,li) in dev.lines().filter_map(|line|line.split_once(':')){
        let key=match name.trim(){
            "rmnet_data0"=>"cellular","br-lan"=>"lan","wlan0"=>"wifi0","wlan2"=>"wifi2","rndis0"=>"usb",
            "utun"=>"proxy_tun","wg-u60"=>"wg5","wg_u60"=>"wg34","tailscale0"=>"ts",_=>continue};
        let mut fields=li.split_ascii_whitespace();
        if let (Some(rx),Some(tx))=(fields.next().and_then(|t|t.parse::<u64>().ok()),fields.nth(7).and_then(|t|t.parse::<u64>().ok())){
            out.insert(key.into(),json!({"rx":rx,"tx":tx}));
        }
    }
    Value::Object(out)
}
fn power()->Value{
    let num=|k:&str|small(&format!("/sys/class/power_supply/{k}")).trim().parse::<i64>().ok();
    let usb=num("usb/online").filter(|x|(0..=1).contains(x)).map(|x|x==1);
    let battery=num("battery/capacity").filter(|x|(0..=100).contains(x));
    let temp=num("battery/temp").filter(|x|(-400..=1000).contains(x));
    json!({"usb_online":usb,"battery_pct":battery,"battery_deci_c":temp,
        "source":match usb {Some(true)=>"usb",Some(false)=>"battery",None=>"unknown"},"policy":"unchanged"})
}
fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
fn build()->Value{
    let stamp=now();
    let mode=small("/tmp/u60-m2/mode");
    let mut result=mesh(&small("/tmp/u60-online/status"),stamp);
    let p=proxy(&small("/tmp/u60-online/proxy"),stamp);
    result["services"]["mihomo"]=match p["state"].as_str(){
        Some("observed")=>json!({"running":true}),
        Some("attention")=>json!({"running":false,"enabled":true}),_=>json!({})
    };
    result["schema"]=json!(2);
    result["sampled"]=json!(stamp);
    result["mode"]=json!(match mode.trim(){"Adopt"=>"adopt","Resume"=>"resume","Cold"=>"cold","Stage"=>"stage",_=>"unknown"});
    result["owner"]=json!("u60d");
    result["proxy"]=p;
    result["power"]=power();
    result["interfaces"]=counters(&small("/proc/net/dev"));
    result["separate_counters"]=json!(true);
    result["actions"]=json!({"proxy_switch":false,"route_change":false,"power_change":false});
    let mut reasons=Vec::new();
    if result["sample_age_s"].is_null(){reasons.push("observer_stale")}
    if result["wan"]!="addressed"{reasons.push("wan_unconfirmed")}
    if result["dns"]!="bound"{reasons.push("dns_unconfirmed")}
    if result["proxy"]["state"]!="observed"{reasons.push("controller_unconfirmed")}
    if result["state"]!="running"{reasons.push("review_sites")}
    if result["proxy"]["single_member"]==true{reasons.push("single_member")}
    result["reasons"]=json!(reasons);
    result
}
fn signature(v:&Value)->Value{
    json!({"state":v["state"],"paths":[v["sites"][0]["state"].clone(),v["sites"][1]["state"].clone(),v["sites"][2]["state"].clone()],
        "proxy":v["proxy"]["state"],"power":v["power"]["source"],"reasons":v["reasons"]})
}
fn event(stamp:u64,mask:&Value)->std::io::Result<()>{
    let dst=Path::new(OUT).join("events.jsonl");
    if dst.metadata().is_ok_and(|m|m.len()>32768) {fs::rename(&dst,Path::new(OUT).join("events.previous"))?}
    let mut f=fs::OpenOptions::new().create(true).append(true).open(dst)?;
    writeln!(f,"{}",json!({"sampled":stamp,"observed":mask}))
}
pub fn start(){
    crate::system::spawn_named("m2-status",||{
        let mut previous=Value::Null;
        loop {
            let v=build();let stamp=Instant::now();let current=signature(&v);
            if current!=previous {let _=event(now(),&current);previous=current;}
            let tmp=Path::new(OUT).join("snapshot.new");
            if fs::write(&tmp,v.to_string()).is_ok(){let _=fs::rename(tmp,Path::new(OUT).join("snapshot.json"));}
            if let Ok(mut c)=CACHE.get_or_init(||RwLock::new((stamp,Value::Null))).write(){*c=(stamp,v);}
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}
pub fn read()->Value{
    if let Some(lock)=CACHE.get(){if let Ok(c)=lock.read(){
        let d=c.0.elapsed().as_secs();
        if d<=12 && c.1["sampled"].as_u64().is_some_and(|s|now().checked_sub(s).is_some_and(|x|x<=12)){
            let mut v=c.1.clone();v["cache_age_s"]=json!(d);return v
        }
    }}
    build()
}
#[cfg(test)]
mod tests{
    use super::*;
    const DATA:&str="schema=1 sampled=200 wan=addressed dns_sockets=bound\nsite=3 path=wg state=primary_ok via=wg_u60 route_age=5 wg=up wg_attempt_age=3 ts=up ts_attempt_age=122\nsite=4 path=wg state=primary_ok via=wg_u60 route_age=5 wg=up wg_attempt_age=2 ts=up ts_attempt_age=2\nsite=5 path=wg state=primary_ok via=wg-u60 route_age=1 wg=up wg_attempt_age=4 ts=up ts_attempt_age=2";
    #[test]fn freshness_and_path_guards(){
        assert_eq!(mesh(DATA,207)["state"],"running");
        for t in [199,226,999]{assert_eq!(mesh(DATA,t)["state"],"unknown")}
        assert_eq!(mesh(&DATA.replace("via=wg-u60","via=wg_u60"),201)["state"],"unknown");
        assert_eq!(mesh(&DATA.replace("ts_attempt_age=122","ts_attempt_age=299"),202)["state"],"attention");
        assert_eq!(mesh(&format!("{DATA}\nsite=5"),202)["state"],"unknown");
        assert_eq!(mesh(&DATA.replace("site=5","site=6"),202)["state"],"unknown");
    }
    #[test]fn sites_fail_independently(){
        let s=DATA.replace("site=4 path=wg state=primary_ok via=wg_u60 route_age=5 wg=up","site=4 path=ts state=using_ts via=tailscale0 route_age=5 wg=down");
        let v=mesh(&s,202);assert_eq!(v["sites"][0]["state"],"primary");assert_eq!(v["sites"][1]["state"],"backup");
        assert_eq!(v["sites"][2]["state"],"primary");assert_eq!(v["state"],"fallback");
        let both=mesh(&DATA.replace("wg=up","wg=down").replace("ts=up","ts=down"),204);
        assert_eq!(both["sites"][0]["advice"],"retain_reject");
    }
    #[test]fn no_proxy_inference_or_private_export(){
        let s="sampled=300 mode=passive\nproxy=ok provider_ok=1 rules_ok=1 connections_ok=1\nrole=ai rx_flows=5 current_test=unknown active=9 leaf=NeverExpose\nrole=urltest members=1\n";
        let v=proxy(s,310);
        assert_eq!(v["groups"][0]["evidence"],"observed_bytes");assert_eq!(v["groups"][0]["decision"],"hold");
        assert_eq!(v["single_member"],true);assert!(!v.to_string().contains("NeverExpose"));
        assert_eq!(proxy(s,490)["state"],"unknown");assert_eq!(proxy(s,250)["state"],"unknown");
    }
    #[test]fn never_sum_tunnel_and_wan(){
        let d=counters("rmnet_data0: 500 0 0 0 0 0 0 0 97\nutun: 400 0 0 0 0 0 0 0 60\nother: 999");
        assert_eq!(d["cellular"]["rx"],500);assert_eq!(d["cellular"]["tx"],97);
        assert_eq!(d["proxy_tun"]["rx"],400);assert!(d.get("total").is_none());
    }
}
