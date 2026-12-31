'use strict';
const assert=require('node:assert/strict');
const {launch,base}=require('../desktop/open.cjs');
const {snapshot}=require('./fixture.cjs'),T=require('../ui/chart.js');
const widths=[1440,1366,1180,1031,1024,930,881,880,801,640,535,455,420,390,375,360,320];
const actions=[],errors=[];
class Offline{
 constructor(){this.bundle=snapshot();this.connection=1;this.closed=false}
 async call(op){
   if(this.closed)return {error:'locked'};
   if(op==='lock'){this.lock();return {locked:true};}
   if(op==='touch')return {touched:true};
   if(this.failure)return {error:'offline'};
   const d=structuredClone(this.bundle);if(op==='frame')delete d.history;
   return {role:'viewer',data:d,connection:this.connection,meter:{reports:4,full:2048,wire:1120,reused:1080}};
 }
 expired(){return this.closed}
 lock(){this.closed=true}
}
async function run(){
 const session=new Offline();
 Object.assign(session.bundle.now.sample.flow,{cpu:0,elapsed:10,wan:{down:12500000,up:0},reset:false});
 const call=session.call.bind(session);
 session.call=async op=>{
   actions.push(op);
   if(!['series','frame','touch','lock'].includes(op)){errors.push('action');return {error:'denied'};}
   return call(op);
 };
 const r=await launch({role:'viewer',session,headless:true,viewport:{width:1366,height:900}}),p=r.page;
 p.on('pageerror',e=>errors.push(e.name));
 p.on('request',x=>{if(new URL(x.url()).origin!==base)errors.push('outbound')});
 p.setDefaultTimeout(6500);
 const refresh=async()=>{await p.click('#refresh');await p.waitForSelector('#refresh:enabled')};
 const active=h=>p.locator('[data-r6-hour="'+h+'"][aria-pressed="true"]').count();
 const review=p.locator('#review6');
 const home=async()=>{
   await p.click('#back6');assert(await review.isVisible());assert.equal(await active(24),1);
 };
 async function jump(b){
   const expected=Number(await b.getAttribute('data-r6-at'));
   await b.click();await p.waitForSelector('#back6:visible');
   assert((await p.innerText('#moment')).startsWith(T.stamp(expected,true,false)));
   await home();
 }
 try{
   await p.waitForSelector('#review6 .r6-lines');assert.equal(actions[0],'series');
   assert.equal(await p.getAttribute('#sampleAt','title'),'CPU 0% · 下行 10.0 Mbps · 上行 0 Mbps');
   assert.equal(await p.locator('.r6-track').count(),3);
   assert.equal(await p.locator('.r6-cell').count(),180);
   assert.equal(await active(24),1);
   await p.click('[data-section=review6]');
   const details=review.locator('.r65');
   assert.equal(await details.count(),1);
   await details.locator('summary').click();
   assert(await details.evaluate(x=>x.open));
   assert((await details.innerText()).includes('共享'));
   for(const width of widths){
     await p.setViewportSize({width,height:1100});
     const fits=await p.evaluate(()=>{
       if(document.documentElement.scrollWidth>innerWidth+1)return false;
       return [...document.querySelectorAll('#review6,#review6 .r6-track,#review6 .r6-box,#review6 .r6-event,#review6 .segments,.r65,.r65 li,.r65-wrap,.r65-help')].every(x=>x.scrollWidth<=x.clientWidth+1);
     });
     assert(fits,'width '+width);
   }
   await p.setViewportSize({width:1366,height:940});
   for(const h of [1,6,48,24]){
     await p.click('[data-r6-hour="'+h+'"]');assert.equal(await active(h),1);
     assert((await p.innerText('.r6-coverage')).includes('/ '+h*60+' 分钟'));
   }
   assert(await details.evaluate(x=>x.open));
   const proof=details.locator('button[data-r6-at]');
   if(await proof.count())await jump(proof.first());
   assert(await details.evaluate(x=>x.open));
   const first=p.locator('.r6-track').first(),backup=first.locator('button.r6-ts');
   {
     assert(await backup.count()>0);await jump(backup.first());
   }
   const events=p.locator('.r6-event button');
   const links=p.locator('.r6-links button');
   {assert.equal(await events.count(),2);assert.equal(await links.count(),1);}
   for(const b of [events.first(),events.last(),links.first(),links.last()]){
     if(await b.count())await jump(b);
   }
   const cell=first.locator('button[tabindex="0"]');
   await cell.focus();await p.keyboard.press('End');
   const last=await first.locator('button').last().getAttribute('data-r6-at');
   assert.equal(await p.evaluate(()=>document.activeElement.dataset.r6At),last);
   await p.keyboard.press('Enter');await p.waitForSelector('#back6:visible');await home();
   await refresh();await p.click('[data-page=manage]');assert.match(await p.innerText('#transfer6'),/少传/);
   await p.click('[data-page=live]');
   {
     session.bundle.peers.now.s.tick-=9;await refresh();
     assert.match(await review.innerText(),/对端记录暂不可用/);
     assert.equal(await p.locator('.r6-links button').count(),1);
     assert.doesNotMatch(await review.innerText(),/最近疑似/);
     session.bundle.journal=null;await refresh();
     assert.equal(await events.count(),0);assert.doesNotMatch(await review.innerText(),/29 秒/);
     session.bundle.history.minutes.reverse();await refresh();
     assert.equal(await p.locator('.r6-track').count(),0);
     assert.match(await review.innerText(),/缺少可核实/);
     await p.click('[data-page=replay]');assert(await p.isVisible('#replayMissing'));
     assert.equal(await p.locator('#record').textContent(),'');
     await p.click('[data-page=live]');
     session.bundle=snapshot();session.failure=true;await refresh();
     assert(!(await p.isVisible('#content')));assert.equal(await p.locator('#reviewBody').textContent(),'');
     assert.equal(await p.getAttribute('#sampleAt','title'),'');
     session.failure=false;session.connection++;await refresh();
     assert.equal(await events.count(),2);assert.match(await review.innerText(),/29 秒/);
     assert.match(await p.innerText('#qualityList'),/等待可比/);
   }
   await p.click('#lock');await p.waitForSelector('#locked:visible');
   assert.equal(await p.locator('#desk').count(),0);
   assert.equal(await p.locator('.r6-track').count(),0);assert.deepEqual(errors,[]);
   console.log('PASS '+'offline including gaps, stale, source isolation, recovery'+', '+widths.length+' widths 320-1440, 4 spans, event and counter jumps, keyboard, return, transfer, lock. Read batches '+actions.filter(x=>['frame','series'].includes(x)).length);
 } finally{await r.close()}
}
run().catch(e=>{console.error('surface check',e.name,e.stack.split('\n').find(x=>x.includes('surface.cjs:'))||'',errors.join(','));process.exitCode=1});
