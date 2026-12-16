'use strict';
const assert=require('node:assert/strict');
const H=require('../ui/health');
const {sample,manual,proxy,at}=require('./layers.cjs');
const live=H.evaluate({sample});
assert.deepEqual(live.services.map(x=>x.target.code),['auth_required','expected','web_response']);
assert.deepEqual(live.services.map(x=>x.traffic.code),Array(3).fill('unknown'));
assert.equal(live.services[2].target.active,0);
assert.equal(live.services[2].target.at,sample.at-8);
const passive=H.evaluate({proxy,at});
assert.deepEqual(passive.services.map(x=>x.traffic.progress),[3,2,1]);
assert(passive.services.every(x=>x.target.code==='missing'));
assert.equal(H.evaluate({sample}).dns,'ok');
assert.equal(H.evaluate({sample,at:sample.at+21}).dns,'unknown');
assert.equal(H.evaluate({sample,at:sample.at+26}).listener,'unknown');
assert.equal(H.evaluate({sample:{...sample,flow:{link:'bad'}}}).access,'bad');
console.log('PASS separate synthetic observations: manual AI 401 / Google 204 / TG 200; passive 3 / 2 / 1 with progress, no target claim');
function mod(fn,anchor=at){
 const x=structuredClone(proxy);fn(x);return H.evaluate({proxy:x,at:anchor});
}
assert.equal(mod(p=>p.at=at-95).capture.code,'complete');
assert.equal(mod(p=>p.at=at-96).capture.code,'expired');
assert.equal(mod(p=>p.at=at+1).capture.code,'invalid');
assert.equal(mod(p=>p.recovered=99).capture.code,'complete');
assert.equal(mod(p=>delete p.sources.rules).capture.code,'invalid');
assert.equal(mod(p=>Object.assign(p.sources.rules,{retry:true,first:'timeout'})).capture.code,'recovered');
function lack(p,k){
 p.state='partial';p.reason=k;
 Object.assign(p.sources[k],{result:'auth',first:'auth',http:401});
}
for(const key of ['providers','config','connections','rules','proxies']){
 const x=mod(p=>lack(p,key));
 assert.equal(x.capture.code,'partial');assert.match(x.capture.detail,/读取未授权/);
 assert.equal(x.services[0].traffic.code,key==='providers'?'progress':'unknown');
 assert.equal(x.services[0].target.code,'missing');
}
for(const mode of ['idle','baseline','quiet','new_rx','reset','unknown']){
 const x=mod(p=>{
  Object.assign(p.roles.ai,{mode,active:mode==='idle'?0:2,progress:0,reset:+(mode==='reset'),paired:mode==='idle'?0:1,new_rx:+(mode==='new_rx')});
  if(mode==='baseline'||mode==='unknown')p.comparison=mode;
 });
 assert.equal(x.services[0].traffic.code,mode);
}
assert.equal(mod(p=>p.roles.ai.progress=200).services[0].traffic.code,'unknown');
assert.equal(mod(p=>p.sources.connections.http=401).capture.code,'invalid');
assert.equal(mod(p=>p.elapsed_s=96).services[0].traffic.code,'unknown');
console.log('PASS access, DNS and listener clocks, missing, invalid, retry, unavailable fields, independent traffic, idle, reset, baseline');
function check(fn,n=0){
 const x=structuredClone(sample);fn(x.business,x.business.rows[0]);return H.evaluate({sample:x,at:x.at+n}).services[0].target;
}
for(const [code,http] of Object.entries({auth_required:401,access:403,rate_limit:429,remote_error:503,
 redirect:307,other_response:200,timeout:null,connect_tls:null,no_http:null})){
 assert.equal(check((b,r)=>Object.assign(r,{result:code,http})).code,code);
}
assert.equal(check(b=>b.tick+=4).code,'invalid');
assert.equal(check(b=>b.at+=9).code,'invalid');
assert.equal(check((b,r)=>r.http=429).code,'invalid');
assert.equal(check((b,r)=>r.result='no_http').code,'invalid');
assert.equal(check((b,r)=>r.ms=30001).code,'invalid');
assert.equal(check(b=>b.age=292).code,'auth_required');
assert.equal(check(b=>b.age=292,1).code,'expired');
assert.equal(check(b=>b.age=null).code,'invalid');
assert.equal(check(b=>b.rows.pop()).code,'invalid');
assert.equal(check((b,r)=>Object.assign(r,{ms:null,http:null,result:'unverified'})).code,'unverified');
const m={...structuredClone(manual),at:sample.at+2,tick:sample.tick+2};
const manualResult=t=>H.evaluate({sample,manual:m,at:sample.at+t}).services[0];
assert.equal(manualResult(0).target.code,'invalid');
assert.equal(manualResult(2).target.code,'auth_required');
Object.assign(m.rows[0],{http:null,result:'timeout',progress_s:90});
assert(manualResult(2).mixed);assert(!manualResult(3).mixed);
const testSample={...sample,at:at,tick:9999,business:{...m,at,tick:9999}};
testSample.business.rows[0].progress_s=null;
assert(H.evaluate({sample:testSample,proxy,at}).services[0].mixed);
testSample.business.age=285;
assert(!H.evaluate({sample:testSample,proxy,at}).services[0].mixed);
console.log('PASS targets, auth, access, throttle, redirect, remote error, no HTTP, timeout, TLS, cache age 300 / 301, mismatched clocks, mixed evidence');
