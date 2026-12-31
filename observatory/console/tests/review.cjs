'use strict';
const assert=require('node:assert/strict');
const {snapshot,edge,minute,m3,m41,drop,t,base}=require('./fixture.cjs');
const U=require('../ui/review'),C=require('../ui/paths'),P=require('../ui/peers');
const T=require('../ui/chart'),view=require('../ui/reviewPanel');
const one=(q,h=24)=>U.compile(q,h).sites[0],a=base+60,b=base+120;
assert.equal(U.compile({}),null);assert.equal(U.compile(snapshot(),2),null);
for(const hour of U.hours){
 const q=snapshot(),v=U.compile(q,hour);
 assert.equal(v.available,4);assert.equal(v.total,hour*60);
 assert.equal(v.sites.length,3);assert(v.sites.every(s=>s.bins.length===60));
 assert.equal(v.sites[0].bins.find(x=>x.type==='ts').minute,a);
 assert.deepEqual(v.sites.map(s=>[s.changes,s.verified,s.trips]),[[2,2,1],[0,0,0],[0,0,0]]);
 assert.equal(v.sites[0].samples[1].seconds,29);
 assert(v.sites.every(s=>s.incomplete));assert.equal(v.drop.unpaired,0);
 assert.equal(v.drop.e5,1);assert.equal(v.drop.f50,1);
 assert.equal(T.changes(q.history.minutes).filter(e=>e.type==='switch').length,2);
 assert.equal(C.context(q.history,a+5,a+44),'mixed');
 assert.match(view.body(v),/29 秒/);assert(!view.body(v,true).includes('<button'));
}
for(const bad of [
  q=>q.journal=null,q=>q.journal.health.archive=false,q=>q.history.invalid=1,q=>q.archive=false,
  q=>q.journal.events[0].role='4',
  q=>q.journal.events[0].t=a+11,
  q=>q.journal.events[2].t=a+18,
  q=>q.journal.events.splice(1,0,structuredClone(q.journal.events[0])),
  q=>q.journal.events.splice(1,0,m3(a+7,'wg','ts')),
  q=>q.journal.events.splice(1,0,m3(a+11,'ts','wg')),
  q=>q.journal.events.splice(2,1),
  q=>q.history.minutes[1].edges[1].paths[0]='unknown',
  q=>q.history.minutes[1].edges[2].issues=[{k:'clock_gap'}],
  q=>q.history.minutes[1].edges[2].issues=[{k:'site_unverified',s:'3'}],
  q=>q.history.minutes[1].edges[2].issues=[{k:'route_safety'}],
  q=>q.history.minutes[1].edges[2].issues=[{k:'mesh_stale'}]
 ]){
 const q=snapshot();bad(q);const s=one(q);
 assert(!s.trips&&s.samples.every(x=>x.seconds===null));
}
{
 const q=snapshot(),old=q.history.minutes[1];
 old.n=4;
 // Four edges before the end need at least five samples.
 assert(P.sparse(old));assert.equal(one(q).verified,0);
 old.n=6;old.edges[2].issues=[{k:'site_unverified',s:4}];
 assert.equal(one(q).trips,1);
 const list=q.history.minutes;
 list[1]={...minute(a,'ts'),n:2};
 assert(P.sparse(list[1]));
 assert.equal(C.changes(q.history)[0].count,0);
 assert.equal(C.context(q.history,base+30,b+12),'unknown');
 assert(!T.changes(list).some(e=>e.type==='switch'));
 assert(T.changes(list).some(e=>e.type==='gap'));
 assert.equal(one(q).verified,0);assert.equal(U.compile(q).drop.unpaired,1);
 list[1]={...minute(a,'ts'),n:3,end:a+20};
 assert.equal(C.changes(q.history)[0].count,1);assert.equal(T.changes(list).filter(e=>e.type==='switch').length,1);
 list[1].end=a+39;
 assert.equal(C.changes(q.history)[0].count,1); // 21 s gap is not bridged.
 list[1].end=a+40;
 assert.equal(C.changes(q.history)[0].count,2);
 assert.equal(T.changes(list.slice(1),list[0]).filter(e=>e.type==='switch').length,2);
}
{
 const q=snapshot(),from=T.range(t,'1')[0];
 q.history.minutes=[minute(from-60),minute(from,'ts'),minute(from+60)];
 q.journal.events=[m3(from-2,'wg','ts'),m3(from+58,'ts','wg')];
 const v=one(q,1);assert(v.backup);assert.equal(v.changes,2);assert.equal(v.verified,1);assert.equal(v.trips,0);
 assert.equal(one(q,6).trips,1);
 q.history.minutes.shift();assert.equal(one(q,6).trips,0);
}
const unpaired=[
 q=>q.peers=null,q=>q.journal=null,q=>q.journal.health.archive=false,q=>q.history.invalid++,
 q=>q.journal.events[1].role='f50',q=>q.journal.events[1].n++,q=>q.journal.events[1].t++,
 q=>q.journal.events.splice(1,0,m41(a+12,'e5')),
 q=>q.peers.events[0].burst--,q=>q.peers.events[0].primary_rx++,
 q=>Object.assign(q.peers.events[0],{kind:'unknown',burst:0,primary_tx:1,shared_tx:0}),
 q=>q.peers.events.unshift({...drop(a+1,'gap'),shared_tx:0,burst:0}),
 q=>q.history.minutes[1].wg_drops=2,
 q=>q.history.minutes[1].edges[0].issues=[{k:'counter_reset'}],
 q=>q.peers.now.from=a,
 q=>{q.peers.events[0].at=a+55;q.journal.events.splice(1,1);q.journal.events.splice(2,0,m41(a+55,'e5'));}
];
for(const bad of unpaired){
 const q=snapshot();bad(q);const v=U.compile(q);
 assert.equal(v.drop.e5,0);assert(v.drop.unpaired>0);
 assert.equal(v.drop.all,v.drop.e5+v.drop.f50+v.drop.unpaired);
}
{
 // Shared counter increment shortly after the previous minute's last sample.
 const q=snapshot();
 q.peers.events=[drop(a-1,'e5')];q.journal.events=[m41(a-1,'e5')];q.history.minutes[2].wg_drops=0;
 const d=U.compile(q).drop;
 assert.equal(d.e5,1);assert.equal(d.last.minute,a);assert.equal(d.last.at,a-1);
 q.peers.events.push(drop(a-1,'e5'));q.history.minutes[1].wg_drops=2;
 assert.equal(U.compile(q).drop.unpaired,2);
}
{
 const q=snapshot();
 const start=T.range(t,'48')[0];
 q.history.minutes=Array.from({length:2880},(_,i)=>minute(start+i*60));
 const m=q.history.minutes.at(-1);m.end=m.t;m.n=1;
 q.peers.events=[];q.journal.events=[];
 const full=U.compile(q,48);assert(full);assert.equal(full.available,2880);
 assert(full.sites.every(s=>s.bins.every(b=>b.count===48&&!b.part&&b.type==='wg')));
 assert.equal(full.drop.all,0);assert(!view.body(full).includes('NaN'));
}
console.log('PASS four spans up to 2880 minutes, segments and gaps, 16 invalid switch pairs, 16 ambiguous drop cases, primary increments, adjacent minutes, duplicates and clipping');
