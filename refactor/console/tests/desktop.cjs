'use strict';
// All reads and visibility changes are synthetic. There is no live mode.
const assert=require('node:assert/strict');
const {launch,base}=require('../desktop/open.cjs');
const {base:first,minute,t}=require('./fixture.cjs');
const {combined:snapshot}=require('./layers.cjs');
const events=[],errors=[];
class Fake{
  constructor(){this.state=snapshot();this.closed=false;this.running=0;this.peak=0;this.hold=false}
  expired(){return this.closed}
  lock(){this.closed=true}
  async call(op){
    if(op==='lock'){this.lock();return {locked:true}}
    if(op==='touch')return {touched:true};
    this.running++;this.peak=Math.max(this.peak,this.running);
    const d=structuredClone(this.state);
    if(this.hold)await new Promise(resolve=>{this.send=resolve});
    if(op==='frame')delete d.history;
    this.running--;
    return {role:'viewer',data:d,connection:1};
  }
}
async function run(){
 const session=new Fake(),read=session.call.bind(session);
 session.call=async op=>{events.push(op);return await read(op)};
 const r=await launch({role:'viewer',session,headless:true,viewport:{width:1350,height:1000}}),p=r.page;
 p.setDefaultTimeout(6500);
 const body=p.locator('#diagnosis'),range=p.locator('#review6'),summary=body.locator('summary');
 p.on('pageerror',e=>{errors.push(e.name);console.log(e.name,e.message,String(e.stack).match(/[\w-]+\.js:\d+:\d+/g)?.slice(0,4))});
 p.on('request',a=>{if(new URL(a.url()).origin!==base)errors.push('outbound')});
 try{
   await summary.waitFor();if(!await body.locator('details').evaluate(e=>e.open))await summary.click();
   assert(await body.locator('details').evaluate(e=>e.open));
   assert(await body.locator('h3').count()===2);
   assert((await body.innerText()).includes('近 24 小时'));
   assert.match(await body.innerText(),/29 秒/);
   const go=body.getByText('回放分钟',{exact:false}).first();
   assert(await go.count());
   {
     await go.click();await p.waitForSelector('#back6:visible');
     assert.match(await p.innerText('#back6'),/故障分析/);
     assert((await p.innerText('#moment')).startsWith(require('../ui/chart').stamp(first+60,true,false)));
     await p.click('#back6');assert(await body.isVisible());
     assert(await body.evaluate(e=>e===document.activeElement));
   }
   for(const h of [48,1,6,24]){
     await p.click('[data-r6-hour="'+h+'"]');
     assert((await body.innerText()).includes('近 '+h+' 小时'));
     assert((await range.innerText()).includes('等待对齐'));
   }
   const buttons=events.filter(x=>!['touch','lock'].includes(x));
   assert.deepEqual(buttons,['series']);
   // Supply a current partial minute and complete the hour with primary samples.
   // A matched hour and an unmatched longer window must explain the same switch.
   session.state.history.minutes=[
     ...Array.from({length:55},(_,i)=>minute(first-60*(55-i))),
     ...session.state.history.minutes,{...minute(first+240),end:t-10,n:3}
   ];
   await p.click('#refresh');await p.waitForSelector('#refresh:enabled');
   assert.equal(await range.locator('.u8-station').count(),3);
   assert.match(await body.innerText(),/1 格含备用但未参与对照/);
   const reads=()=>events.filter(x=>['frame','series'].includes(x)).length;
   const before=reads();
   for(const h of [1,6,48,24]){
     await p.click('[data-r6-hour="'+h+'"]');
     const station=await range.locator('.u8-station').first().innerText();
     if(h===1){
       assert.match(station,/可比 29 \/ 29 对/);assert.match(station,/0 → 1 格/);
       assert.doesNotMatch(await body.innerText(),/未参与对照/);
     }else{
       assert.match(station,/缺少成对记录/);
       assert.match(await body.innerText(),/1 格含备用但未参与对照/);
     }
   }
   assert.equal(reads(),before);
   const link=body.getByText('计数依据',{exact:false}).first();
   await link.click();assert(await range.locator('.r65').evaluate(e=>e.open));
   for(const width of [1350,1031,934,801,769,741,600,480,420,390,360,320]){
     await p.setViewportSize({width,height:1050});
     assert(await p.evaluate(()=>[...document.querySelectorAll('#diagnosis, #diagnosis *, .u8-compare, .u8-compare *')].every(e=>e.clientWidth===0||e.scrollWidth<=e.clientWidth+1)&&document.documentElement.scrollWidth<=innerWidth+1),'width '+width);
     if(width===1350||width===390)assert.equal(await body.locator('.q8-basis dt').count(),4);
   }
   await p.setViewportSize({width:1280,height:960});
   {
     // Between reads the live clock may advance, but static fields stay untouched.
     await p.evaluate(()=>{
       window.staticChanges=0;
       for(const id of ['title','fresh','stats','callouts','metrics','guard']){
         new MutationObserver(c=>window.staticChanges+=c.length).observe(
           document.getElementById(id),{childList:true,subtree:true,characterData:true});
       }
     });
     await p.waitForTimeout(2200);
     assert.equal(await p.evaluate(()=>window.staticChanges),0);
     const show=async v=>p.evaluate(value=>{
       Object.defineProperty(document,'hidden',{configurable:true,value:!value});document.dispatchEvent(new Event('visibilitychange'));
     },v);
     session.hold=true;
     // The first answer must be ignored even after the tab has returned.
     session.state.now.sample.flow.link='bad';
     await p.click('#refresh');
     for(let i=0;i<60&&!session.send;i++)await p.waitForTimeout(15);
     assert(session.send);
     const n=events.filter(x=>x==='series').length;
     for(let i=0;i<6;i++){await show(false);await show(true)}
     assert.equal(events.filter(x=>x==='series').length,n);
     assert(!await p.isVisible('#content'));
     const observations=await p.evaluateHandle(()=>{
       const out=[],box=document.getElementById('diagnosis');new MutationObserver(()=>out.push(box.textContent)).observe(box,{childList:true,subtree:true});return out;
     });
     session.state=snapshot();session.hold=false;session.send();
     await p.waitForSelector('#refresh:enabled');await p.waitForSelector('#content:visible');
     assert.equal(events.filter(x=>x==='series').length,n+1);
     assert.equal(session.peak,1);assert(!JSON.stringify(await observations.jsonValue()).includes('载波断开'));
     assert(await body.locator('details').evaluate(e=>e.open));
     session.state.now.sample.flow.link='bad';
     await p.click('#refresh');await p.waitForSelector('#refresh:enabled');
     assert.match(await summary.innerText(),/载波断开/);
     const start=session.state.history.minutes[0].t;
     session.state=snapshot();
     const c=(t,from,to)=>({t,src:'m11',kind:'capture',role:'proxy',from,to,n:0});
     session.state.journal.events.unshift(c(start,'ok','partial'),c(start+20,'partial','ok'));
     await p.click('#refresh');await p.waitForSelector('#refresh:enabled');
     assert.match(await body.innerText(),/间隔 20 秒/);
     await body.getByText('事件详情',{exact:false}).click();
     assert(await p.isVisible('#timeline'));assert.match(await p.innerText('#logInfo'),/采集/);
     await p.click('[data-page=live]');
     delete session.state.journal;
     await p.click('#refresh');await p.waitForSelector('#refresh:enabled');
     assert.doesNotMatch(await body.innerText(),/间隔 20 秒|相隔 29 秒/);
     assert.match(await body.innerText(),/配对暂停/);
   }
   await p.click('#lock');await p.waitForSelector('#locked:visible');
   assert.equal(await p.locator('#diagnosis,.u8-compare').count(),0);
   assert(events.every(k=>['frame','series','touch','lock'].includes(k)));assert.deepEqual(errors,[]);
   console.log('PASS','offline concurrent hide / resume, missing journal and exact event link','12 widths, 4 scopes, minute return, drop evidence, lock, passive actions');
 }finally{await r.close()}
}
run().catch(e=>{console.error(e.name,e.stack.split('\n').find(x=>x.includes('desktop.cjs:'))||'',String(e.message).slice(0,230));process.exitCode=1});
