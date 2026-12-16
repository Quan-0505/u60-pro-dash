'use strict';
const {group,headline,explain}=require('../ui/incidents');
const log=require('../ui/timeline');
const assert=require('node:assert/strict');
const {journal:data,at:clock}=require('./layers.cjs');
const event=(dt,src,kind,role,from,to)=>({t:clock-60+dt,src,kind,role,from,to,n:0});
data.events=[
 event(0,'m1','capture','proxy','ok','partial'),
 event(2,'m2','capture','proxy','observed','attention'),
 event(4,'m4','issue','all','none','proxy_control'),
 event(20,'m1','capture','proxy','partial','ok'),
 event(22,'m2','capture','proxy','attention','observed'),
 event(24,'m4','issue','all','proxy_control','restored')];
assert(log.check(data));
const saved=JSON.stringify(data);
function summary(list){
  const a=group(list),all=a.flatMap(x=>x.rows);
  assert.equal(all.length,list.length);
  assert.equal(new Set(all).size,new Set(list).size);
  for(const e of new Set(list))assert.ok(all.includes(e));
  return a;
}
const a=summary(data.events),c=a.filter(x=>x.isCapture);
assert.equal(saved,JSON.stringify(data));
assert.equal(a.length,1);
assert.equal(c.length,1);
assert.equal(c[0].rows.length,6);
assert.equal(c[0].elapsed,20);
const g=c.at(-1),r=g.rows;
assert.equal(g.span,24);
assert.equal(headline(g,log.title),'代理状态采集短暂不完整，已恢复');
assert.match(explain(g),/业务影响未知/);
assert.equal(a.filter(x=>x.first.kind==='drop').length,data.events.filter(x=>x.kind==='drop').length);
console.log('PASS synthetic capture and secondary alerts grouped once, preserving all observations');
const at=(dt,o={})=>({...r[0],t:g.start+dt,...o});
const sorted=rows=>rows.slice().sort((a,b)=>a.t-b.t);
const site=(role,t,to='down',from='up')=>at(t,{kind:'wg',src:'m3',role,from,to});
const fault=(role,t,to='service_path',from='none')=>at(t,{src:'m4',kind:'issue',role,to,from});
const independent=summary(sorted([...r,site('3',0),site('4',0),site('3',20,'up','down'),
  fault('ai',0),fault('ai',0,'service_limit'),fault('tg',0),fault('ai',20,'restored','service_limit')]));
assert.deepEqual(independent.map(x=>x.rows.length),[6,2,1,1,2,1]);
assert.equal(independent[1].closed,g.start+20);
assert.equal(independent[2].state,'open');
assert.equal(independent[3].state,'open');
const dup=summary(sorted([...r,at(2),{...r[2],t:g.start+6}]));
assert.equal(dup.length,1);
assert.equal(dup[0].elapsed,20);
assert.equal(summary(r.slice(0,3)).filter(a=>a.state==='open').length,3);
assert(summary(r.slice(3)).every(x=>x.state==='orphan'));
for(const opt of [{src:'m42',kind:'gap',to:'interval'},{src:'m42',kind:'gap',to:'clock'},
 {src:'m42',kind:'start',to:'first'},{src:'m42',kind:'feed',role:'proxy',to:'stale'},
 {src:'m4',kind:'issue',to:'storage_gap'}]){
 const blocked=summary(sorted([...r,at(8,opt)]));
 assert.equal(blocked[0].state,'gap');assert.equal(blocked[0].closed,null);
}
assert.equal(summary([r[0],{...r[3],t:g.start-1}])[0].state,'gap');
assert.equal(summary([r[0],{...r[3],from:'error'}])[0].closed,null);
assert.equal(summary(sorted([...r,at(1,{src:'m11'}),{...r[3],src:'m11'}])).length,4);
assert.equal(summary([r[0],r[1],r[3],{...r[4],t:g.start+27}]).length,2);
assert.equal(summary([r[0],r[1],r[3]]).length,2);
assert.equal(summary([at(0,{t:59}),{...r[3],t:79}])[0].elapsed,20);
assert.equal(summary([at(0),at(2,{from:'partial',to:'error'}),at(3,{from:'error',to:'ok'})])[0].state,'changed');
const f=(kind,role,t=0)=>at(t,{src:'m11',role,kind,to:'timeout'});
const retried=summary([f('read','rules'),f('retry','rules'),f('retry','providers'),f('retry','rules',1)]);
assert.deepEqual(retried.map(x=>x.rows.length),[2,1,1]);
const cap=Array.from({length:4096},(_,i)=>at(i,{kind:'drop',src:'m41',role:'all'}));
assert.equal(summary(cap).length,4096);
assert.throws(()=>group([...cap,cap[0]]));assert.equal(log.check({...data,events:[...cap,cap[0]]}),false);
console.log('PASS independent roles & causes, duplicate alerts, absent edges, orphan closures, gaps, rollback, ambiguity, cross-minute, retention, retry');
