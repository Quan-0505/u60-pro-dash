use crate::{history::{Minute,Edge},model::{Path,Kind},ledger::Event,view::review::Row,count::{sparse,lost}};
fn code(p:Path)->u8{match p{Path::Wg=>1,Path::Ts=>2,_=>0}}
fn name(p:u8)->&'static str{if p==1{"wg"}else{"ts"}}
fn observed(e:&Edge,i:usize)->u8{
 if lost(e)||e.issues.iter().any(|v|matches!(v.k,Kind::MeshStale|Kind::RouteSafety)||
     v.k==Kind::SiteUnverified&&(v.s==0||v.s==i as u8+3||v.s<3)){return 0}
 code(e.paths[i])
}
struct Switch{at:u64,after:u64,from:u8,to:u8,segment:u32}
#[derive(Clone,Copy,Default)]
struct Bin{n:u64,path:u8,gap:bool}
impl Bin{
 fn glyph(self,h:u64)->char{
    match self.path{
     2 if self.gap||self.n<h=>'T',2=>'t',
     _ if self.gap=>'g',1 if self.n<h=>'W',1=>'w',_=>'-'
    }
 }
}
pub fn route(i:usize,list:&[&Minute],h:u64,from:u64,core:u64,log:&[Event])->Row{
 let site=(i+3).to_string();
 let logs:Vec<&Event>=log.iter().filter(|e|e.t>=from&&e.t<=core&&e.src=="m3"&&e.kind=="path"&&e.role==site).collect();
 let mut row=Row{site:i as u8+3,logged:logs.len() as u32,as_of:core,..Default::default()};
 let mut tracks=[Bin::default();60];let mut changes=Vec::new();
 let mut prev=0;let mut time=0;let mut segment=0;
 for m in list{
    let gap=time!=0&&m.t-time>20;
    if gap{prev=0;segment+=1;row.since=None;}
    let thin=sparse(m);
    for e in &m.edges{
       let path=if thin{0}else{observed(e,i)};
       if e.t>=from{
          let b=&mut tracks[((m.t-from)/(h*60))as usize];
          if e.t==m.t{b.n+=1;}
          b.path=b.path.max(path);
          if gap||path==0{b.gap=true}
          if path==0{row.since=None}
          else if prev!=path||row.since.is_none(){row.since=Some(e.t)}
          if prev!=0&&path!=0&&prev!=path{
             changes.push(Switch{at:e.t,after:time,from:prev,to:path,segment})
          }
       }
       if path==0{segment+=1;}
       prev=path;time=e.t;
    }
    time=m.end;
 }
 row.tail=prev;row.bins=tracks.iter().map(|b|b.glyph(h)).collect();
 row.changed=changes.len() as u32;
 let mut matches=Vec::new();let mut weight=vec![0usize;logs.len()];
 for ch in &changes{
    let a=logs.partition_point(|q|q.t<ch.after.max(ch.at.saturating_sub(20)));
    let b=logs.partition_point(|q|q.t<=ch.at);
    let mut count=0;let mut index=0;
    for k in a..b{
       let q=logs[k];
       if q.from==name(ch.from)&&q.to==name(ch.to){weight[k]+=1;count+=1;index=k;}
    }
    matches.push((count==1).then_some(index));
 }
 let mut paired=vec![false;logs.len()];
 for (e,ch) in changes.iter().enumerate(){
    let Some(j)=matches[e].filter(|&k|weight[k]==1)else{continue};
    paired[j]=true;
    row.verified+=1;row.last=Some(logs[j].t);row.last_to=ch.to;
    if ch.to==1&&e!=0&&j>0&&paired[j-1]&&matches[e-1]==Some(j-1)&&
        changes[e-1].segment==ch.segment&&changes[e-1].to==2&&logs[j-1].t<logs[j].t{row.trips+=1;}
 }
 if let Some(start)=row.since{
   // Never bridge a decision that is only present in the event book.
   if logs.iter().enumerate().any(|(idx,v)|!paired[idx]&&v.t>=start){row.since=None}
 }
 row
}
#[cfg(test)]
mod tests{
 use super::*;
 fn edge(t:u64,p:Path)->Edge{Edge{t,paths:[p,Path::Wg,Path::Wg],issues:vec![],http:None}}
 fn log(t:u64,from:&str,to:&str)->Event{
    Event{src:"m3".into(),kind:"path".into(),role:"3".into(),from:from.into(),to:to.into(),n:0,t}
 }
 #[test] fn trips(){
   let mut m=Minute{t:600,end:650,n:6,edges:vec![edge(600,Path::Wg),edge(610,Path::Ts),edge(640,Path::Wg)],..Default::default()};
   let mut l=vec![log(605,"wg","ts"),log(634,"ts","wg")];
   let r=route(0,&[&m],1,600,650,&l);
   assert_eq!((r.verified,r.trips,r.since,r.last),(2,1,Some(640),Some(634)));
   assert_eq!(r.bins.chars().next(),Some('t'));
   assert_eq!(route(1,&[&m],1,600,650,&l).changed,0);
   l.push(log(648,"wg","ts"));assert_eq!(route(0,&[&m],1,600,650,&l).since,None);
   l.insert(1,log(609,"wg","ts"));assert_eq!(route(0,&[&m],1,600,650,&l).trips,0);
   m.n=3;let r=route(0,&[&m],1,600,650,&l);assert_eq!((r.changed,r.since),(0,None));
 }
 #[test]fn sparse(){
   for d in [19,20,21,39]{
     let prev=Minute{t:540,end:600-d,n:6,edges:vec![edge(540,Path::Wg)],..Default::default()};
     let m=Minute{t:600,end:600,n:1,edges:vec![edge(600,Path::Ts)],..Default::default()};
     let l=vec![log(598,"wg","ts")];
     let r=route(0,&[&prev,&m],1,540,600,&l);
     assert_eq!(r.verified,u32::from(d<=20));assert_eq!(r.since,Some(600));
   }
 }
}
