'use strict';
const assert=require('node:assert/strict');
const M=require('../ui/paths');
const {sample,peers:a}=require('./layers.cjs');
const {t,minute}=require('./fixture.cjs');
const history={schema:4,invalid:0,at:t,minutes:[minute(t-150),minute(t-90)]};
a.now.s.stats[0].tx_drop=2;
const b=structuredClone(a);
b.now.count++;b.now.s.at+=4;b.now.s.tick+=4;
b.now.s.peers.forEach((v,i)=>{v.rx+=[0,0,300,100,200][i];if(v.hs)b.now.view[i].age+=4});
assert.deepEqual(M.delta(a,b).map(x=>x.bytes),[100,200,300]);
assert.deepEqual(M.delta(a,b).map(x=>x.seconds),[4,4,4]);
assert(M.delta(null,b).every(x=>x.bytes===null));
assert(M.delta(b,a).every(x=>x.bytes===null));
for(const alter of [
 x=>x.now.s.ids.reverse(),x=>x.now.count--,x=>x.now.s.tick+=3,x=>x.now.boot_sample++,
 x=>x.now.s.peers[3].tx=0,x=>x.now.s.peers[4].rx--&& (x.now.s.peers[4].rx=0),
 x=>x.now.s.peers[3].hs=0,x=>x.now.s.stats[0].tx_drop=0,
 x=>x.events.push({kind:'gap',at:x.now.s.at,burst:0,shared_tx:0,shared_rx:0,primary_tx:0,primary_rx:0}),
 x=>{x.now.s.tick+=24;x.now.s.at+=24;}
]){
 const next=structuredClone(b);alter(next);assert(M.delta(a,next).every(x=>x.bytes===null));
}
const silent=structuredClone(b);silent.now.s.peers[3].rx=a.now.s.peers[3].rx;
assert.equal(M.delta(a,silent)[0].bytes,0);
console.log('PASS M4.1 synthetic snapshots 4s, site 3 / 4 / 5 bytes 100 / 200 / 300; first, unchanged, stale, gaps, clocks, restart and reset');
const site=(fn,dt=0)=>{
 const s=structuredClone(sample),c=s.core,f=c.sites[0];
 Object.assign(f,{wg_s:1,ts_s:1,handshake_s:900,path:'wg',wg:'ok',ts:'ok',verified:'ok'});
 Object.assign(c,{mesh_s:0,guards:9,layout:'ok'});
 fn(f,c);return M.evaluate({sample:s,at:s.at+dt}).sites[0];
};
assert.equal(site(()=>{}).status,'primary');
assert.equal(site(f=>f.handshake_s=7200).current,true);
assert.equal(site(f=>f.ts_s=300).status,'primary');
assert.equal(site(f=>f.ts_s=300,1).status,'standby_unknown');
assert.equal(site(f=>f.ts='bad').status,'standby_failed');
assert.equal(site(f=>f.wg_s=26).status,'stale');
assert.equal(site(f=>f.verified='unknown').current,false);
assert.equal(site((f,c)=>c.guards=8).status,'guard');
assert.equal(site((f,c)=>c.mesh_s=26).status,'stale');
assert.equal(site(f=>Object.assign(f,{path:'ts',wg:'bad',ts_s:35,failures:3})).status,'backup');
assert.equal(site(f=>Object.assign(f,{path:'ts',wg:'bad',ts_s:35}),1).status,'stale');
assert.equal(site(f=>Object.assign(f,{wg:'bad',ts:'bad'})).status,'both_failed');
assert.equal(site(f=>Object.assign(f,{wg:'bad',failures:2})).consecutive,2);
assert.equal(site(f=>Object.assign(f,{wg:'bad',failures:3})).consecutive,3);
console.log('PASS independent peer activity vs probe, standby, dual failure, WG/TS 25/35/300s, guard drift and stale mesh');
assert.deepEqual(M.changes(history).map(x=>x.count),[0,0,0]);
const edge=(t,path,issues=[])=>({t,paths:[path,'wg','wg'],issues});
const h={schema:4,at:200,invalid:0,minutes:[
 {t:140,end:170,n:4,edges:[edge(140,'wg'),edge(150,'ts'),edge(160,'ts')]},
 {t:180,end:200,n:3,edges:[edge(180,'ts'),edge(200,'wg')]}]};
assert.deepEqual(M.changes(h).map(x=>x.count),[2,0,0]);
assert.equal(M.changes(h)[0].last.at,200);
for(const k of ['site_unverified','clock_gap','mesh_stale','storage_gap','route_safety']){
 const g=structuredClone(h);g.minutes[1].edges[0].issues=[{k,s:3}];
 assert.equal(M.changes(g)[0].count,1);
 assert(M.changes(g)[0].partial);
}
const gap=structuredClone(h);
gap.minutes[1]={t:200,end:200,n:1,edges:[edge(200,'wg')]};
assert.equal(M.changes(gap)[0].count,1);assert(M.changes(gap)[0].partial);
gap.minutes.reverse();assert.equal(M.changes(gap)[0].count,null);
assert.equal(M.changes(null)[0].count,null);
console.log('PASS minute aggregation, repeated paths, unknown, invalid order, missing, coverage break and isolated failover + return');
