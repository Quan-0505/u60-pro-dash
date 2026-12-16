'use strict';
const assert=require('node:assert/strict');
const S=require('../ui/state'),M=require('../ui/paths'),{Session}=require('../desktop/session.cjs');
const {now:v,journal:j}=require('./layers.cjs');
v.sample.at-=90;
v.sample.tick-=90;
const a=structuredClone(v);
const t=j.at;
Object.assign(a.sample,{at:t,tick:j.health.tick+t-j.health.at});
a.sample.core.mesh_s=1;
a.sample.core.age=2;
a.sample.core.sites.forEach(f=>Object.assign(f,{wg_s:2,ts_s:5}));
const state=S.build({now:a,journal:j,at:t});
assert.equal(state.version,1);assert.equal(state.schema,5);
assert.equal(state.health.capture.code,'complete');
assert.equal(state.mesh.online,3);
const screen=S.project(state,'screen'),web=S.project(state,'web');
assert(!screen.services);
assert.equal(web.services.length,3);
assert.deepEqual(screen.sites,web.sites);
assert.equal(screen.sampled.access,t-2);assert.equal(screen.sampled.routes,t-1);
const old=S.build({now:a,journal:j,at:t+31});
assert.equal(old.mesh.online,0);assert.equal(old.health.capture.code,'missing');
assert.equal(S.build({now:a}).mesh.online,3);
assert.equal(S.build({journal:j,at:t}).health.capture.code,'complete');
assert.equal(S.build({journal:j,at:t}).mesh.online,0);
assert.equal(S.build({now:v,journal:j,at:t}).mesh.online,0);
const stale=structuredClone(j);stale.health.tick-=80;
assert.equal(S.build({now:a,journal:stale}).health.capture.code,'missing');
const corrupted=structuredClone(j);corrupted.proxy.extra='should_not_be_forwarded';
a.sample.core.sites[0].extra=corrupted.proxy.extra;
assert(!JSON.stringify(S.build({now:a,journal:corrupted})).includes(corrupted.proxy.extra));
assert.equal(S.permissions('desktop','operator').probe,'confirm');
for(const x of ['desktop','screen','web','bad'])for(const r of ['viewer','operator','guest','']){
 const p=S.permissions(x,r);
 assert(!p.changeRoute&&!p.selectProxy&&!p.changeKeepalive&&!p.restart);
 if(x!=='desktop'||r!=='operator')assert(!p.audit&&!p.usage&&!p.local&&p.probe==='denied'&&!p.restrict);
}
assert.throws(()=>S.project(S.build({now:a,role:'guest'}),'desktop'));
assert.throws(()=>S.project(state,'anything'));
console.log('PASS M5 v1 timestamps, independent loss of M4 / journal, clock mismatch, reduced screen / web views and least privilege');
const m2={schema:2,sampled:t,sample_age_s:5,proxy:{state:'observed',sample_age_s:44},
 services:{wireguard:{active:true},tailscale:{state:'healthy'},mihomo:{running:true}}};
const m3={version:3,sampled:t-1,layout:true,guards:9,sites:[5,3,4].map(site=>({site,path:'wg',device:site===5?'wg-u60':'wg_u60',
 wg:'up',ts:'up',verified:true,wg_age_s:0,ts_age_s:5,reason:'primary_ok'}))};
const norm=S.legacy(m2,m3,t);
assert.deepEqual(norm.screen,{wg:'ok',ts:'ok',proxy:'complete'});
for(let i=0;i<3;i++)for(const k of ['site','path','wg','ts'])assert.equal(norm.web[i][k],screen.sites[i][k]);
assert.equal(S.legacy(null,m3,t).web[2].path,'wg');
assert.equal(S.legacy(m2,null,t).screen.proxy,'complete');
assert.equal(S.legacy(m2,m3,t+26).screen.wg,'unknown');
assert.equal(S.legacy(m2,m3,t+26).web[0].wg,'unknown');
m3.sites[1].device='wg-u60';assert.equal(S.legacy(m2,m3,t).web[0].path,'unknown');
m3.sites[0].site=3;assert(S.legacy(m2,m3,t).web.every(x=>x.path==='unknown'));
m2.services.mihomo.running=false;assert.equal(S.legacy(m2,m3,t).screen.proxy,'unknown');
const h={schema:4,invalid:0,at:199,minutes:[{t:130,end:170,n:5,edges:[{t:130,paths:['wg','wg','wg'],issues:[]}]},
 {t:180,end:190,n:2,edges:[{t:180,paths:['wg','wg','wg'],issues:[]}]}]};
assert.equal(M.context(h,135,180),'wg');assert.equal(M.context(h,129,180),'unknown');
h.minutes[1].edges[0].paths[1]='ts';assert.equal(M.context(h,135,185),'mixed');
h.minutes[1].edges[0].issues=[{k:'route_safety'}];assert.equal(M.context(h,135,185),'unknown');
console.log('PASS M2 & M3 compatibility, wrong WG link, duplicate site, stale, one absent source, ambiguous intervals');
(async()=>{
 let n=0;
 const viewer=new Session('viewer',()=>{n++;throw Error('must not connect');});
 for(const op of ['audit','probe','local','usage','restrict','control','system']){
   assert.equal((await viewer.call(op)).error,'denied');
 }
 viewer.lock();assert.equal((await viewer.call('now')).error,'locked');assert.equal(n,0);
 let role='operator',calls=[];
 const s=new Session(role,()=>({hello:async()=>String(0),close(){},request:async op=>{
  calls.push(op);if(op==='restrict')role='viewer';return {role,version:4};
 }}));
 assert.equal((await s.call('restrict')).role,'viewer');
 assert.equal((await s.call('probe')).error,'denied');assert.deepEqual(calls,['restrict']);
 s.lock();
 console.log('PASS SSH session blocks forbidden actions before connection, downgrade and lock fail closed');
})().catch(e=>{console.error(e.name);process.exitCode=1});
