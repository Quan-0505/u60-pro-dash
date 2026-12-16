//! Same conservative matches as M6.5. Units are counter increments.
//! Only public counts leave this process.
use crate::{history::{Minute,Edge},model::Kind,view::review::Totals,ledger::Event};
use serde::Deserialize;
use std::collections::BTreeMap;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerEvent{
 at:u64,kind:String,burst:u32,primary_tx:u64,primary_rx:u64,shared_tx:u64,shared_rx:u64
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Events{pub schema:u8,pub serial:u64,pub from:u64,pub events:Vec<PeerEvent>}
impl PeerEvent{
 fn count(&self)->Option<u64>{
   let n=[self.shared_tx,self.shared_rx,self.primary_tx,self.primary_rx].into_iter().try_fold(0u64,u64::checked_add)?;
   if n>9_007_199_254_740_991{return None}
   match self.kind.as_str(){
    "gap" if self.burst==0&&n==0=>Some(0),
    "unknown" if self.burst==0&&n>0=>Some(n),
    "e5"|"f50" if self.burst>=20&&self.shared_tx==1&&n==1=>Some(1),
    _=>None
   }
 }
}
impl Events{
 pub fn valid(&self,at:u64)->bool{
   self.schema==41&&self.from<=at&&self.events.len()<=4096&&
   self.events.iter().all(|e|e.at>=self.from&&e.at<=at&&e.count().is_some())&&
   self.events.windows(2).all(|w|w[0].at<=w[1].at)
 }
}
pub fn sparse(m:&Minute)->bool{
 let mut last=m.t;
 let mut min=1;
 for e in &m.edges{
    min+=(e.t-last).div_ceil(20);last=e.t
 }
 min+(m.end-last).div_ceil(20)>m.n as u64
}
pub fn lost(e:&Edge)->bool{
 e.issues.iter().any(|x|matches!(x.k,Kind::ClockGap|Kind::StorageGap|Kind::SensorGap|Kind::CounterReset))
}
fn broken(m:&Minute)->bool{sparse(m)||m.edges.iter().any(lost)}
type Signals<'a>=BTreeMap<u64,Vec<&'a PeerEvent>>;
pub fn align<'a>(minutes:&[&Minute],p:Option<&'a (Events,u64)>)->Signals<'a>{
 let mut map=Signals::new();
 let Some((p,at))=p else{return map};
 let mut seen=BTreeMap::new();
 let mut identities=BTreeMap::new();
 for e in &p.events{
    *identities.entry((e.at,&e.kind,e.count())).or_insert(0usize)+=1;
 }
 let mut bounds=Vec::new();
 for both in minutes.windows(2){
   let (prev,m)=(both[0],both[1]);
   if m.wg_drops.unwrap_or(0)==0{continue}
   let left=p.events.partition_point(|e|e.at<prev.end);
   let right=p.events.partition_point(|e|e.at<=m.end+8);
   for k in left..right{*seen.entry(k).or_insert(0usize)+=1;}
   if m.t-prev.end>20||prev.end<p.from||m.end+8>*at||broken(m)||broken(prev){continue}
   bounds.push((m,left,right));
 }
 for (m,l,r) in bounds{
   if !(l..r).all(|i|seen[&i]==1&&p.events[i].kind!="gap"){continue}
   let slice=&p.events[l..r];
   if slice.iter().try_fold(0u64,|n,e|n.checked_add(e.count()?))!=m.wg_drops{continue}
   for e in slice{
     if identities[&(e.at,&e.kind,e.count())]==1{map.entry(m.t).or_default().push(e)}
   }
 }
 map
}
pub fn summarize(rows:&[&Minute],from:u64,to:u64,log:&[Event],signals:&Signals)->Option<Totals>{
 let mut d=Totals::default();
 let mut proofs=BTreeMap::new();
 for e in log.iter().filter(|x|x.t>=from&&x.t<=to&&x.src=="m41"&&x.kind=="drop"){
    proofs.entry((e.t,e.role.as_str())).and_modify(|p|*p=None).or_insert(Some(e.n));
 }
 for m in rows{
    let Some(n)=m.wg_drops else{d.missing+=1;continue};
    d.all=d.all.checked_add(n)?;
    let Some(changes)=signals.get(&m.t) else{continue};
    for e in changes{
       let role=if e.kind=="unknown"{"all"}else{e.kind.as_str()};
       if proofs.get(&(e.at,role))!=Some(&e.count()){continue}
       if role=="e5"{d.e5+=1}else if role=="f50"{d.f50+=1}
       d.shared_rx+=e.shared_rx;d.shared_tx+=e.shared_tx;
       d.primary_rx+=e.primary_rx;d.primary_tx+=e.primary_tx;
    }
 }
 d.unknown=d.all.checked_sub(d.shared_tx+d.shared_rx+d.primary_tx+d.primary_rx)?;
 Some(d)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn peer_semantics(){
  let mut e=PeerEvent{at:40,kind:"e5".into(),burst:20,shared_tx:1,shared_rx:0,primary_tx:0,primary_rx:0};
  assert_eq!(e.count(),Some(1));e.primary_tx=1;assert_eq!(e.count(),None);
  e.kind="unknown".into();e.burst=0;assert_eq!(e.count(),Some(2));
  e.shared_tx=u64::MAX;assert_eq!(e.count(),None);
 }
}
