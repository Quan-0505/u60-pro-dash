//! An in-memory index of immutable M4 slots. The original writer stays the
//! sole owner of flash storage. Key on device, inode, mode, size and both
//! nanosecond timestamps. Revalidate identity after reading every miss.
use crate::history::{KEEP,PERIOD,SLOTS,MAX_BYTES,Segment,Minute};
use crate::view::{directory,read};
use std::{collections::{BTreeMap,BTreeSet},fs,os::unix::fs::MetadataExt,path::Path,sync::Arc};
use serde::Serialize;
const ROOT:&str="/data/u60-m4/archive";
const HOT:&str="/tmp/u60-m4/recent.json";
const TOTAL_CAP:u64=3*1024*1024;
#[derive(Clone,Debug,PartialEq,Eq)]
struct Key(u64,u64,u64,i64,i64,i64,i64);
fn key(p:&str)->Option<Key>{
 let m=fs::symlink_metadata(p).ok()?;
 if !m.is_file()||m.uid()!=0||m.gid()!=0||m.nlink()!=1||m.mode()&0o7777!=0o600||m.len()==0||m.len()>MAX_BYTES as u64{return None}
 Some(Key(m.dev(),m.ino(),m.len(),m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()))
}
#[derive(Default,Serialize,Clone)]
pub struct Meter{pub opened:u64,pub reused:u64,pub bytes:u64,pub segments:u64,pub rows:u64}
type Index=BTreeMap<u64,(Key,Arc<Segment>)>;
#[derive(Default)]
pub struct Archive{stored:Index,hot:Option<(Key,Arc<Segment>)>,last:u64,pub meter:Meter}
impl Archive{
 fn load(k:Key,p:&str,old:Option<&(Key,Arc<Segment>)>,meter:&mut Meter)->Option<(Key,Arc<Segment>)>{
   if let Some((old_key,seg))=old{
      if *old_key==k{meter.reused+=1;return Some((k,seg.clone()))}
   }
   let raw=read(p,0,0o600,MAX_BYTES as u64)?;
   if key(p)?!=k{return None}
   meter.opened+=1;meter.bytes+=raw.len() as u64;
   let seg:Segment=serde_json::from_slice(&raw).ok()?;
   if !seg.valid(){return None}
   Some((k,Arc::new(seg)))
 }
 pub fn update(&mut self,at:u64,core:u64)->Option<Vec<Arc<Segment>>>{self.scan(ROOT,HOT,at,core)}
 fn scan(&mut self,dir:&str,hot:&str,at:u64,core:u64)->Option<Vec<Arc<Segment>>>{
   if at<self.last{*self=Self::default()}
   if !directory(dir,0,0o700)||!directory(Path::new(hot).parent()?.to_str()?,0,0o700){return None}
   self.meter=Meter::default();
   let mut bytes=0u64;
   let mut next=Index::new();
   let mut names=BTreeSet::new();
   let mut ordered=BTreeMap::new();
   for (i,entry) in fs::read_dir(dir).ok()?.enumerate(){
     if i>=SLOTS as usize+2{return None}
     let e=entry.ok()?;let name=e.file_name().into_string().ok()?;
     if name.starts_with('.') {continue}
     let index:u64=name.strip_prefix("part-")?.strip_suffix(".json")?.parse().ok()?;
     if index>=SLOTS||format!("part-{index:03}.json")!=name||!names.insert(index){return None}
     let file=e.path();let p=file.to_str()?;let k=key(p)?;
     bytes=bytes.checked_add(k.2)?;
     if bytes>TOTAL_CAP{return None}
     let v=Self::load(k,p,self.stored.get(&index),&mut self.meter)?;
     let seg=&v.1;
     if seg.slot%SLOTS!=index||seg.last()>at{return None}
     if seg.last()>=at.saturating_sub(KEEP){
        ordered.insert(seg.slot,seg.clone());next.insert(index,v);
     }
   }
   let fresh=Self::load(key(hot)?,hot,self.hot.as_ref(),&mut self.meter)?;
   let latest=&fresh.1;
   if latest.last()!=core||latest.last()>at{return None}
   if ordered.get(&latest.slot).is_none_or(|s:&Arc<Segment>|s.last()<=latest.last()){
       ordered.insert(latest.slot,latest.clone());
   }
   if ordered.len()>SLOTS as usize||ordered.last_key_value()?.1.last()!=core||
      core/PERIOD!=latest.slot{return None}
   self.meter.segments=ordered.len() as u64;
   self.meter.rows=ordered.values().map(|s|s.minutes.len() as u64).sum();
   self.stored=next;self.hot=Some(fresh);self.last=at;
   Some(ordered.into_values().collect())
 }
}
pub fn minutes(segments:&[Arc<Segment>],at:u64)->Vec<&Minute>{
 segments.iter().flat_map(|s|s.minutes.iter()).filter(|m|m.t>=at.saturating_sub(KEEP)&&m.end<=at).collect()
}
#[cfg(test)]
mod tests{
 use super::*;
 use std::os::unix::fs::PermissionsExt;
 fn put(path:&str,at:u64){
   fs::write(path,format!(r#"{{"schema":4,"slot":{},"minutes":[{{"t":{},"end":{},"n":1,"edges":[{{"t":{},"paths":["wg","wg","wg"],"issues":[]}}]}}]}}"#,at/600,at,at,at)).unwrap();
   fs::set_permissions(path,fs::Permissions::from_mode(0o600)).unwrap();
 }
 #[test]fn reuse_and_invalidate(){
   assert_eq!(unsafe{libc::geteuid()},0);
   let p=format!("/tmp/u60-m7-unit-{}",std::process::id());fs::create_dir(&p).unwrap();
   let dir=format!("{p}/a");fs::create_dir(&dir).unwrap();
   for d in [&p,&dir]{fs::set_permissions(d,fs::Permissions::from_mode(0o700)).unwrap();}
   let hot=format!("{p}/recent");let cold=format!("{dir}/part-001.json");
   put(&hot,1200);put(&cold,610);let mut a=Archive::default();
   assert_eq!(a.scan(&dir,&hot,1200,1200).unwrap().len(),2);assert_eq!(a.meter.opened,2);
   a.scan(&dir,&hot,1200,1200).unwrap();assert_eq!(a.meter.opened,0);
   let tmp=format!("{p}/new");put(&tmp,611);fs::rename(&tmp,&cold).unwrap();
   let seg=a.scan(&dir,&hot,1200,1200).unwrap();assert_eq!(seg[0].last(),611);assert_eq!(a.meter.opened,1);
   assert!(a.scan(&dir,&hot,1200,1199).is_none());fs::remove_file(&cold).unwrap();
   assert_eq!(a.scan(&dir,&hot,1200,1200).unwrap().len(),1);
   std::os::unix::fs::symlink(&hot,&cold).unwrap();assert!(a.scan(&dir,&hot,1200,1200).is_none());
   fs::remove_file(&cold).unwrap();put(&cold,1200);assert!(a.scan(&dir,&hot,1200,1200).is_none());
   fs::write(&cold,b"{}").unwrap();assert!(a.scan(&dir,&hot,1200,1200).is_none());
   fs::remove_file(cold).unwrap();fs::remove_file(hot).unwrap();fs::remove_dir(dir).unwrap();fs::remove_dir(p).unwrap();
 }
}
