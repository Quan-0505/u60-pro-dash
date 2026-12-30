use crate::{archive::{Archive,minutes},count::{align,summarize,Events},ledger::decode,view::{review::{Report,Window,HOURS,FILE,LIMIT},*},routes::route,observed,n,private,M42,M4};
use std::io;
use serde_json::json;
const PEERS:&str="/tmp/u60-m41";
fn peer(at:u64,tick:u64)->Option<(Events,u64)>{
    let p=private(PEERS,"now.json");
    let now=crate::time(&p["s"],at,tick,21)?;
    if p["schema"]!=41{return None}
    let events:Events=serde_json::from_slice(&read("/tmp/u60-m41/events.json",0,0o600,1048576)?).ok()?;
    if events.from!=n(&p["from"])?||events.serial!=n(&p["serial"])?||!events.valid(now){return None}
    Some((events,now))
}
pub fn make(a:&mut Archive,f:&Facts)->Option<Report>{
    let (at,tick)=(f.at,f.tick);let core=f.core?;
    if core<1_700_000_000||!fresh(Some(core),at,25)||!directory(M42,0,0o700)||!directory(M4,0,0o700){return None}
    let status=private(M4,"now.json");
    if status["archive_ok"]!=true||n(&status["sample"]["at"])?!=core{return None}
    let heart=private(M42,"heartbeat.json");
    if heart["archive"]!=true||heart["ok"]!=true{return None}
    let logged=observed(&heart,42,at,tick,18)?;
    let (book,recorded)=decode(&read("/tmp/u60-m42/log.json",0,0o600,1_572_864)?).ok()?;
    if book.serial!=n(&heart["serial"])?||recorded>at{return None}
    let peer=peer(at,tick);
    let segments=a.update(at,core)?;
    let all=minutes(&segments,at);
    let signals=align(&all,peer.as_ref());
    let mut out=Report{version:core_protocol::policy::REVIEW_VERSION,at,tick,core,logged,peers:peer.as_ref().map(|p|p.1),windows:Default::default()};
    for (w,h) in out.windows.iter_mut().zip(HOURS){
        let from=core/60*60+60-h*3600;
        let k=all.partition_point(|m|m.t<from);
        let list=&all[k..];
        let part=&all[k.saturating_sub(1)..];
        *w=Window{hours:h,minutes:list.len() as u32,first:list.first()?.t,last:core,
            rows:std::array::from_fn(|i|route(i,part,h,from,core,&book.events)),
            drops:summarize(list,from,core,&book.events,&signals)?};
    }
    out.valid().then_some(out)
}
pub fn bench()->io::Result<()>{
 let mut cache=Archive::default();
 for _ in 0..5{
   let f=crate::sample().ok_or(io::ErrorKind::InvalidData)?;
   let start=std::time::Instant::now();
   let Some(r)=make(&mut cache,&f) else{return Err(io::ErrorKind::InvalidData.into())};
   let micros=start.elapsed().as_micros();
   let mut cold=Archive::default();
   let start=std::time::Instant::now();
   let Some(s)=make(&mut cold,&f) else{return Err(io::ErrorKind::InvalidData.into())};
   let base=start.elapsed().as_micros();
   if r!=s{return Err(io::ErrorKind::InvalidData.into())}
   println!("{}",json!({"ref":cold.meter,"index":cache.meter,"cold_us":base,"warm_us":micros,"same":true,
                          "bytes":serde_json::to_vec(&r)?.len(),"core":r.core}));
 }
 Ok(())
}
#[derive(Default)]
pub struct Engine{cache:Archive,last:Option<(u64,u64)>}
impl Engine{
 pub fn update(&mut self,f:&Facts){
   if self.last.is_some_and(|(t,k)|Some(t)==f.core&&f.tick>=k&&f.tick-k<12){return}
   if let Some(r)=make(&mut self.cache,f){
     if crate::publish_to(&r,FILE,f.tick,LIMIT).is_ok(){self.last=Some((r.core,f.tick));return}
   }
   // Reject stale, torn or missing evidence without affecting the existing M5 publication.
   self.last=None;
   if let Ok(m)=std::fs::symlink_metadata(FILE){
      use std::os::unix::fs::MetadataExt;
      if m.is_file()&&m.uid()==0&&m.gid()==61060&&m.nlink()==1{let _=std::fs::remove_file(FILE);}
   }
 }
}
