'use strict';
// Advance a virtual browser clock. Only the two simulated reads are permitted.
const assert=require('node:assert/strict');
const {review:meta,script,markup,browser}=require('./portal-fixture.cjs');
const inputs=()=>{
 const now=meta.at;
 return {review:meta,view:{schema:5,version:1,surface:'web',at:now,sampled:{core:meta.core,access:now-2,routes:now-2,proxy:now-8,journal:now},
  permissions:{read:true,history:false,local:false,audit:false,usage:false,probe:'denied',restrict:false,changeRoute:false,selectProxy:false,changeKeepalive:false,restart:false},
  access:'ok',dns:'ok',capture:'complete',protected:true,
  sites:[3,4,5].map(site=>({site,path:'wg',wg:'ok',ts:'ok',current:true,status:'primary'})),
  services:['ai','general','tg'].map(key=>({key,flow:'progress',target:'expected',at:now-60,mixed:false}))},
  until:{sites:[[now+18,now+180],[now+20,now+210],[now+20,now+135]],heartbeat:now+30,mixed:[null,null,null]}};
};
async function bench(browser){
 const p=await browser.newPage({serviceWorkers:'block',offline:true});
 const errors=[];
 await p.route('**/*',r=>{errors.push('request');return r.abort()});
 p.on('pageerror',e=>errors.push(e.name));
 try{
   await p.setContent(markup);
   await p.evaluate(seed=>{
     let seq=0;window.t=0;window.pending=new Map;window.executed=0;window.reads=[];
     const plan=(fn,ms,again)=>{const id=++seq;pending.set(id,{fn,when:t+ms,ms,again});return id};
     window.setInterval=(f,ms)=>plan(f,ms,true);window.setTimeout=(f,ms)=>plan(f,ms,false);
     window.clearInterval=window.clearTimeout=id=>pending.delete(id);
     Object.defineProperty(performance,'now',{value:()=>t});
     window.advance=async duration=>{
       const goal=t+duration;
       for(;;){
         const e=[...pending.entries()].sort((a,b)=>a[1].when-b[1].when)[0];
         if(!e||e[1].when>goal)break;
         const [id,r]=e;t=r.when;
         if(r.again)r.when+=r.ms;else pending.delete(id);
         executed++;if(executed>500)throw Error('loop');
         r.fn();for(let i=0;i<8;i++)await Promise.resolve();
       }
       t=goal;return [executed,reads.length,pending.size];
     };
     window.$=id=>document.getElementById(id);window.text=(k,v)=>$(k).textContent=v;
     window.authEpoch=1;window.token='simulated';window.locked=false;window.waiting=[];
     window.lock=()=>{authEpoch++;locked=true;token='';dispatchEvent(new Event('dashboard:locked'))};
     window.hide=v=>{Object.defineProperty(document,'hidden',{configurable:true,value:v});document.dispatchEvent(new Event('visibilitychange'))};
     window.api=async (path,opt)=>{
       reads.push({path,t});
       if(opt.method||!['/api/u60/m2','/api/u60/m5'].includes(path))throw Error('unexpected read');
       if(window.hold)return await new Promise(r=>waiting.push(()=>r(null)));
       if(path.endsWith('m2'))return {schema:2,sampled:seed.view.at,power:{}};
       return structuredClone(seed);
     };
   },inputs());
   await p.addScriptTag({content:script});
   const result=await p.evaluate(async()=>{
     const v=await advance(89999),status=$('m2-panel').dataset.m5;
     hide(true);
     const h=await advance(90000);
     hide(false);await Promise.resolve();await Promise.resolve();const r=await advance(1);
     return {status,visibleCallbacks:v[0],visibleGets:v[1],hiddenCallbacks:h[0]-v[0],hiddenGets:h[1]-v[1],hiddenTimers:h[2],resumeGets:r[1]-h[1]};
   });
   assert.equal(result.status,'ready');assert.equal(result.hiddenGets,0);assert.equal(result.resumeGets,2);
   {
     assert.equal(result.hiddenTimers,0);
     const races=await p.evaluate(async()=>{
        const settle=async()=>{for(let i=0;i<12;i++)await Promise.resolve()};
        const start=reads.length;
        hold=true;$('m2-refresh').click();await settle();
        for(let i=0;i<5;i++){hide(true);hide(false)}
        const inflight=waiting.length;hold=false;waiting.splice(0).forEach(x=>x());await settle();
        const good=$('m2-panel').dataset.m5,delta=reads.length-start;
        $('m2-panel').dataset.viewHidden='true';dispatchEvent(new Event('dashboard:navigate'));
        const off=pending.size,cleared=$('m7-review').textContent==='';
        delete $('m2-panel').dataset.viewHidden;dispatchEvent(new Event('dashboard:navigate'));await settle();
        hold=true;$('m2-refresh').click();lock();waiting.splice(0).forEach(x=>x());await settle();
        await advance(60000);
        return {inflight,delta,good,off,cleared,locked:$('m2-panel').hidden&&!$('m7-review').textContent,timers:pending.size};
     });
     assert.deepEqual(races,{inflight:2,delta:4,good:'ready',off:0,cleared:true,locked:true,timers:0});
   }
   assert.deepEqual(errors,[]);return result;
 }finally{await p.close()}
}
(async()=>{
 const b=await browser();
 try{
   const result=await bench(b);
   assert.equal(result.visibleGets,12);
   assert(result.visibleCallbacks>0&&result.visibleCallbacks<=12);
   assert.equal(result.hiddenCallbacks,0);
   console.log('PASS 6060 card, 12 visible GETs, no hidden callbacks or reads, concurrent resume, leave, lock and stale response');
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
