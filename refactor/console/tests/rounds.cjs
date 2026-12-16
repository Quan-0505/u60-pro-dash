'use strict';
const assert=require('node:assert/strict'),R=require('../ui/rounds');
const {snapshot,t,tick,minute}=require('./fixture.cjs');
const input=snapshot(),s=R.select(input);
assert(s.history&&s.journal&&s.peers&&s.now&&s.requested&&!s.reset);
const {history,...partial}=input;
assert(!R.select(partial).requested);
assert(R.select(input,{changed:true,estimate:t+5000}).reset);
assert.throws(()=>R.select(null),/stale/);
assert.throws(()=>R.select({...input,now:null}),/stale/);
assert(R.select({...input,history:null}).requested);
for(const fail of [x=>x.schema=5,x=>x.invalid=-1,x=>x.at=t-31,x=>x.at=t+31,x=>x.retention_s--,
  x=>x.minutes.reverse(),x=>x.minutes.push(x.minutes[0]),x=>x.minutes[0].wg_drops=-1,x=>x.minutes[0].end+=10,
  x=>x.minutes[0].edges[0].t++,x=>x.minutes[1].edges.reverse(),x=>x.minutes[1].edges[0].paths.pop(),
  x=>x.minutes[1].edges[0].issues=[null],x=>x.minutes[0].n=1,x=>x.minutes[0].n=61,
  x=>x.minutes.unshift(minute(Math.floor((t-173000)/60)*60)),x=>x.minutes=new Array(2882)]){
 const q=snapshot();fail(q.history);
 const a=R.select(q);assert.equal(a.history,null);assert(a.now&&a.peers&&a.journal);
}
for(const k of ['peers','journal']){
 const q=snapshot();(k==='peers'?q.peers.now.s:q.journal.health).tick-=4;
 const a=R.select(q);assert(!a[k]);assert(a[k==='peers'?'journal':'peers']);assert(a.history);
}
assert(!R.select({...input,peers:{error:'peers'}}).peers);
assert(!R.select({...input,journal:{error:'journal'}}).journal);
assert(!R.select({...input,journal:null}).journal);
assert(!R.select(input,{prior:input.now,estimate:t+22}).peers);
assert(!R.select(input,{prior:input.now,estimate:t+25}).reset);
assert.throws(()=>R.select(input,{prior:input.now,estimate:t+26}),/stale/);
assert.throws(()=>R.select(input,{estimate:t+31}),/stale/);
for(const mutate of [x=>x.started++,x=>x.sample.tick++,x=>x.sample.at++,x=>x.sample.tick-=7,
  x=>{x.sample.at-=126;x.sample.tick-=126;}]){
 const prior=structuredClone(input.now);mutate(prior);
 assert(R.select(input,{prior}).reset);
}
assert(R.aligned({at:t,tick},{at:t+10,tick:tick+13},10));
assert(!R.aligned({at:t,tick},{at:t+10,tick:tick+14},10));
console.log('PASS source clocks, stale and missing reports, 17 invalid histories, reconnect, recorder restart, clock drift and time rollback');
