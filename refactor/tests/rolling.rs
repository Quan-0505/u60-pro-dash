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
   let start=1_800_000_000;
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

 #[test]
 fn two_rings_and_partial_flush() {
    assert_ne!(fs::read_link("/proc/self/ns/net").unwrap(),fs::read_link("/proc/1/ns/net").unwrap());
    assert!(fs::read_to_string("/proc/self/mounts").unwrap().lines().any(|l|l.contains(" /tmp tmpfs ")));
    let p=format!("/tmp/m74-{}",std::process::id());
    let d=format!("{p}/slots");
    for dir in [&p,&d] {fs::create_dir(dir).unwrap();fs::set_permissions(dir,fs::Permissions::from_mode(0o700)).unwrap();}
    let start=1_800_000_000;
    let cold=|i:u64|format!("{d}/part-{:03}.json",((start/600)+i)%SLOTS);
    let hot=format!("{p}/current");
    for i in 0..SLOTS {commit(&cold(i),&slot(start+i*600));}
    let mut seen=Archive::default();
    let(mut cold_bytes,mut warm_bytes,mut scans,mut reused,mut bad,mut max_rows)=(0,0,0,0,0,0);
    for i in SLOTS..3*SLOTS {
       let t=start+i*600;
       let mut arc=slot(t);
       if i%17==0 {
         let m=&mut arc.minutes[1];m.edges.push(Edge{t:m.t+20,paths:[Net::Ts,Net::Wg,Net::Wg],issues:vec![],http:None});
       }
       for n in [1,4,10] {
          let mut now=arc.clone();now.minutes.truncate(n);
          if n==1 {now.minutes[0].end=t;now.minutes[0].n=1;}
          if n==4 {commit(&cold(i),&now);}
          commit(&hot,&now);
          let at=now.last();
          let state=seen.scan(&d,&hot,at,at).unwrap();
          let minutes=minutes(&state,at);
          let floor=at-at%60+60-KEEP;
          // A raw retention boundary may include the 2881st point when its
          // exact second equals the inclusive lower cut. Standard views align
          // at the next minute and must never expose 2881 displayed minutes.
          assert!((2880..=2881).contains(&minutes.len()));
          max_rows=max_rows.max(minutes.len());
          let visible:Vec<_>=minutes.iter().copied().filter(|m|m.t>=floor).collect();
          assert_eq!(visible.len(),2880);
          assert_eq!(visible[0].t,floor);
          assert_eq!(visible.last().unwrap().end,at);
          assert!(visible.windows(2).all(|w|w[1].t-w[0].t==60));
          if n==10 || i==SLOTS {
             let mut direct=Archive::default();
             let uncached=direct.scan(&d,&hot,at,at).unwrap();
             assert_eq!(state,uncached);
             if i!=SLOTS {cold_bytes+=direct.meter.bytes;warm_bytes+=seen.meter.bytes;}
          }
          if scans>0 {assert!(seen.meter.opened<=4 && seen.meter.reused>=286);}
          if n==4{reused+=1;}
          scans+=1;
       }
       commit(&cold(i),&arc);
    }
    assert!(warm_bytes*50<cold_bytes);
    let i=3*SLOTS-1;let t=start+i*600;let at=t+590;
    let file=cold(i-1);
    fs::remove_file(&file).unwrap();
    let parts=seen.scan(&d,&hot,at,at).unwrap();
    let rows=minutes(&parts,at);assert_eq!(rows.len(),2870);
    assert_eq!(crate::routes::route(0,&rows,48,t+600-KEEP,at,&[]).since,Some(t));
    bad+=1;
    commit(&file,&slot(t-600));
    for j in 1..=20 {
       let f=cold(i-j);
       // Shape still valid. Whitespace padding exercises the separate global
       // cap without crossing the single file limit or changing the reader.
       let mut x=fs::read(&f).unwrap();x.resize(MAX_BYTES-1,b' ');fs::write(&f,x).unwrap();
    }
    assert!(seen.scan(&d,&hot,at,at).is_none());bad+=1;
    for j in 1..=20 {commit(&cold(i-j),&slot(t-j*600));}
    let state=seen.scan(&d,&hot,at,at).unwrap();assert_eq!(minutes(&state,at).len(),2880);
    assert!(seen.scan(&d,&hot,at-10,at-10).is_none());bad+=1;
    let state=seen.scan(&d,&hot,at,at).unwrap();assert_eq!(minutes(&state,at).len(),2880);
    println!("PASS M7.4 {scans} snapshots / {reused} replaced slots, 2880 visible minutes, raw max {max_rows}, {bad} degradation tests, warm {warm_bytes} vs {cold_bytes} bytes (matched end-of-slot reads)");
 }
}
