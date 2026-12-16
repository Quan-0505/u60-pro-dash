#[cfg(test)]
mod rolling {
 use super::*;
 use std::os::unix::fs::PermissionsExt;
 use crate::{model::Path as Net,history::Edge};
 fn slot(t:u64)->Segment{
   let mut arc=Segment::new(t);
   for j in 0..10{
     let at=t+j*60;
     let e=Edge{t:at,paths:[Net::Wg;3],issues:vec![],http:None};
     arc.minutes.push(Minute{t:at,end:at+50,n:6,edges:vec![e],dbm:Some(-95),sinr:Some(12.0),wg_drops:Some(0),
                      up:Some(98012),down:Some(114321),retries:Some(1),sent:Some(25894),errors:Some(0)});
   }
   assert!(arc.valid());arc
 }
 fn commit(file:&str,seg:&Segment){
    let tmp=format!("{file}.new");
    fs::write(&tmp,serde_json::to_vec(seg).unwrap()).unwrap();
    fs::set_permissions(&tmp,fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(tmp,file).unwrap();
 }
 #[test]fn full_window_with_slot_reuse(){
   assert_ne!(fs::read_link("/proc/self/ns/net").unwrap(),fs::read_link("/proc/1/ns/net").unwrap());
   assert!(fs::read_to_string("/proc/self/mounts").unwrap().lines().any(|l|l.contains(" /tmp tmpfs ")));
   let p=format!("/tmp/m7-slot-{}",std::process::id());
   let dir=format!("{p}/cold");
   for d in [&p,&dir]{fs::create_dir(d).unwrap();fs::set_permissions(d,fs::Permissions::from_mode(0o700)).unwrap();}
   let hot=format!("{p}/hot");let path=|t:u64|format!("{dir}/part-{:03}.json",(t/600)%SLOTS);
   let start=1797206400/600*600;
   let mut z=Archive::default();
   for i in 0..SLOTS{let t=start+i*600;commit(&path(t),&slot(t));}
   let mut prev=0;let mut warm=0;let mut cold=0;
   for i in SLOTS..SLOTS+8{
      let t=start+i*600;
      if i>SLOTS{commit(&path(prev),&slot(prev));}
      let fresh=slot(t);commit(&hot,&fresh);prev=t;
      let mut reference=Archive::default();
      let a=z.scan(&dir,&hot,fresh.last(),fresh.last()).unwrap();
      let b=reference.scan(&dir,&hot,fresh.last(),fresh.last()).unwrap();
      assert_eq!(a,b);let rows=minutes(&a,fresh.last());assert_eq!(rows.len(),2880);
      assert_eq!(rows.last().unwrap().end,fresh.last());
      assert!(rows.windows(2).all(|q|q[0].t+60==q[1].t));
      if i>SLOTS{
         assert!(z.meter.opened<=4&&z.meter.reused>=286);
         warm+=z.meter.bytes;cold+=reference.meter.bytes;
      }
   }
   println!("PASS rolling window 2880 min, 289 disk slots plus recent, 7 rotations, warm {} cold {} bytes",warm,cold);
   assert!(warm*50<cold);
   // A missing segment cannot make a false bridge. Corrupt a slot, then repair it.
   fs::remove_file(path(prev-600)).unwrap();
   let a=z.scan(&dir,&hot,prev+590,prev+590).unwrap();
   let list=minutes(&a,prev+590);
   let r=crate::routes::route(0,&list,48,prev+600-48*3600,prev+590,&[]);
   assert_eq!(list.len(),2870);assert_eq!(r.since,Some(prev));assert!(!r.bins.ends_with('w'));
   let file=path(prev-1200);
   fs::write(&file,b"corrupt").unwrap();assert!(z.scan(&dir,&hot,prev+590,prev+590).is_none());
   commit(&file,&slot(prev-1200));assert!(z.scan(&dir,&hot,prev+590,prev+590).is_some());
   // Backwards clock, redirection, oversize and hidden entry floods cannot return stale state.
   assert!(z.scan(&dir,&hot,prev-1,prev+590).is_none());
   commit(&path(prev-600),&slot(prev-600));
   for i in 0..3 {fs::write(format!("{dir}/.scratch{i}"),b"").unwrap();}
   assert!(z.scan(&dir,&hot,prev+590,prev+590).is_none());
 }
}
