'use strict';
const assert=require('node:assert/strict'),Q=require('../ui/quality'),{stamp}=require('../ui/chart');
const t=Date.parse('2030-01-01T00:00:00+08:00')/1000;
const minute=(i,r=1,s=1000)=>{
  const at=t+i*60+3;
  return {t:at,end:at+50,n:6,retries:r,sent:s,errors:0,wg_drops:0,dbm:-90,sinr:13.5,down:82000,up:49000,
    edges:[{t:at,issues:[],paths:['wg','wg','wg']}]};
};
const history=(back=-70,end=70)=>({schema:4,retention_s:172800,at:t+end*60+57,invalid:0,
  minutes:Array.from({length:end-back+1},(_,j)=>minute(back+j))});
const get=h=>Q.index(Q.build(h,true));
const check=h=>Q.compare(get(h),t,5);
const h=history(),before=JSON.stringify(h);
assert.equal(Q.build(h,false),null);assert.equal(Q.build(h),null);
for(const invalid of [null,{}, {...h,invalid:1},{...h,at:0},{...h,minutes:[]},{...h,minutes:[...h.minutes,h.minutes[0]]}]){
  assert.equal(Q.build(invalid,true),null);
}
let d=get(h);
assert.equal(stamp(d.get(t-60).t,true,false),'12/31 23:59');
assert.equal(stamp(d.get(t+60).t,true,false),'01/01 00:01');
for(const a of [t+1,0,-1,null,NaN,t+50000*60])assert.equal(Q.compare(d,a,5),null);
for(const n of [1,'5',121,undefined])assert.equal(Q.compare(d,t,n),null);
assert.equal(Q.rank(d,2),null);
for(const n of Q.sizes){
  const m=Q.compare(d,t,n);
  assert.equal(m.count,n);assert.equal(m.delta,0);
  assert.equal(m.before.sent,n*1000);assert.equal(m.after.retries,n);
  assert.equal(Q.compare(d,d.latest(n),n).count,n);
}
assert.equal(JSON.stringify(h),before);
const cases=[
  [{sent:null},'counter'],[{retries:null},'counter'],[{retries:1.5},'counter'],[{sent:'0'},'counter'],
  [{retries:1001},'counter'],[{sent:Number.MAX_SAFE_INTEGER},'counter'],[{sent:0,retries:0},'idle'],
  [{retries:-1},'counter'],[{sent:NaN},'counter'],[{sent:Infinity},'counter'],[{n:5},'partial'],
  [{n:7},'partial'],[{end:t-60+49},'partial'],[{end:t-60+58},'partial']
];
for(const name of ['counter_reset','sampler_lock','sensor_gap','clock_gap','storage_gap']){
  cases.push([{edges:[{t:t-57,issues:[{k:name}],paths:['wg','ts','wg']} ]},'gap']);
}
for(const [patch,why] of cases){
  const v=history();
  Object.assign(v.minutes[69],patch);
  const c=check(v);
  assert.equal(c.count,4);assert.equal(c.pairs[0].a.reason,why);
  assert.equal(c.before.sent,4000);assert.equal(c.after.sent,4000);
}
const holes=history();
holes.minutes.splice(68,3);
const g=check(holes);
assert.equal(g.count,3);assert.equal(g.center.reason,'missing');
assert.deepEqual(g.pairs.filter(x=>x.ok).map(x=>x.i),[3,4,5]);
const edge=Q.compare(d,d.stop,10);
assert.equal(edge.center.reason,'open');assert.equal(edge.count,0);assert.equal(edge.delta,null);
assert.equal(edge.before,null);assert.equal(edge.after,null);
assert.equal(Q.compare(d,d.stop-60,7).pairs[0].b.reason,'open');
const weighted=history(-5,6);
Object.assign(weighted.minutes[4],{retries:1,sent:1});
Object.assign(weighted.minutes[5],{retries:900,sent:1000});
Object.assign(weighted.minutes[6],{dbm:0,wg_drops:null});
weighted.minutes[7].edges[0].paths[0]='unknown';
weighted.minutes[8].edges[0].paths[1]='ts';
let m=check(weighted);
assert.equal(m.before.retries,5);assert.equal(m.before.sent,4001);
assert.equal(m.before.pct,100*5/4001);
assert.equal(m.after.dbm,null);assert.equal(m.after.drops,null);
assert.equal(m.after.backup,null);assert.equal(m.after.errors,0);
weighted.minutes[7].edges[0].paths[0]='wg';
assert.equal(check(weighted).after.backup,1);
const ranked=history(-70,0);
ranked.minutes[65]=minute(-5,1,1);
ranked.minutes[63]=minute(-7,222);
ranked.minutes[57]=minute(-13,180);
ranked.minutes[44]=minute(-26,130);
ranked.minutes[0]=minute(-70,800);
ranked.minutes[70]=minute(0,900);
const peaks=Q.rank(get(ranked),1);
assert.deepEqual(peaks.picks.map(x=>x.retries),[226,184,134]);
assert.equal(peaks.eligible,60);assert.equal(peaks.minutes,60);
assert.equal(peaks.picks[0].t,t-5*60);
for(const x of peaks.picks)for(const y of peaks.picks)if(x!==y)assert(Math.abs(x.t-y.t)>=300);
const gaps=history(-20,0);gaps.minutes=gaps.minutes.filter((_,i)=>i%5);
assert.deepEqual(Q.rank(get(gaps),1).picks,[]);
const empty=history(-10,0);
for(const v of empty.minutes)v.sent=v.retries=0;
assert.equal(Q.rank(get(empty),1).pct,null);
assert.equal(Q.rank(get(empty),1).eligible,0);
const full=get(history(-2880,0));
assert.equal(full.start,t-2879*60);assert.equal(Q.rank(full,48).eligible,2879);assert.equal(Q.rank(full,48).minutes,2879);
console.log('PASS 6 widths, year boundary, '+cases.length+' exclusions, matched offsets, weighted counters, partial metrics, 5-minute ranking, 48h synthetic retention');
