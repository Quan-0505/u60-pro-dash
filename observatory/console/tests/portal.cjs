'use strict';
const assert=require('node:assert/strict');
const {review:snapshot,script,markup,browser,style:css}=require('./portal-fixture.cjs');
const compare=require('../ui/compare.js');
const now=snapshot.at;
const style='*{box-sizing:border-box}body{background:#f0f4f8;--surface:white;--ink:#1d3144;--line:#dee5ec;--surface-soft:#f2f6f9;--muted:#445b70;--accent:#12644f;--control-border:#d0dbe2;font:14px/1.5 "Microsoft YaHei",sans-serif}'+css;
const meta={review:snapshot,view:{schema:5,version:1,surface:'web',at:now,sampled:{core:snapshot.core,access:now-3,routes:now-4,proxy:now-50,peer:null,history:null,journal:now},
 permissions:{read:true,history:false,local:false,audit:false,usage:false,probe:'denied',restrict:false,changeRoute:false,selectProxy:false,changeKeepalive:false,restart:false},
 access:'ok',dns:'ok',capture:'complete',protected:true,
 sites:[3,4,5].map(site=>({site,path:'wg',wg:'ok',ts:'ok',current:true,status:'primary'})),
 services:['ai','general','tg'].map((key,i)=>({key,flow:['progress','new_rx','quiet'][i],target:['auth_required','expected','web_response'][i],at:now-90,mixed:false}))},
 until:{sites:[[now+8,now+180],[now+13,now+210],[now+17,now+135]],heartbeat:now+16,mixed:[null,null,null]}};
const base={schema:2,sampled:now-4,power:{battery_deci_c:312,source:'usb'},proxy:{sample_age_s:3,groups:['tg','ai','general','unexpected'].map((role,i)=>({role,active:i+20,flows_with_rx:15,tested_backup:2}))},interfaces:{lan:{rx:1024,tx:12345},proxy_tun:{rx:952111222323,tx:80009209100}}};
(async()=>{
 const b=await browser();
 const errors=[],requests=[];
 try{
  const page=await b.newPage({viewport:{width:1240,height:800},locale:'zh-CN',serviceWorkers:'block',offline:true});
  page.on('pageerror',e=>errors.push(e.name));
  await page.route('**/*',r=>{requests.push(1);return r.abort()});
  await page.setContent('<!doctype html><meta charset="UTF-8"><style>'+style+'</style>'+markup);
  await page.evaluate(({meta,base})=>{
   window.src=meta;window.a=base;window.clock=1000;window.queries=[];
   Object.defineProperty(performance,'now',{value:()=>window.clock});
   window.setTimeout=(cb,d)=>{window.step=cb;window.delay=d;return 1};
   window.clearTimeout=()=>{};
   window.$=id=>document.getElementById(id);window.text=(k,v)=>$(k).textContent=v;
   window.authEpoch=1;window.token='simulated';window.locked=false;
   window.lock=()=>{authEpoch++;locked=true;token='';dispatchEvent(new Event('dashboard:locked'))};
   window.api=async (p,o)=>{
     queries.push([p,o.method||'GET']);if(window.hold)return await new Promise(r=>{window.delayed=()=>r(structuredClone(src))});
     if(window.lost)throw Object.assign(Error('expired'),{auth:true});
     if(p==='/api/u60/m2')return structuredClone(a);
     if(p==='/api/u60/m5')return structuredClone(src);
     throw Error('unexpected');
   };
  },{meta,base});
  await page.addScriptTag({content:script});
  const panel=page.locator('#m2-panel');
  const state=()=>panel.locator('#m2-state').innerText();
  const verify=async(width)=>{
   await page.setViewportSize({width,height:960});
   const result=await panel.evaluate(e=>[e.scrollWidth<=e.clientWidth+1,e.getBoundingClientRect().right<=innerWidth,
    [...e.querySelectorAll('div,b,strong,small,span,button')].every(x=>!x.clientWidth||x.scrollWidth<=x.clientWidth+1)]);
   assert(result.every(Boolean),'layout '+width+' '+result);
  };
  assert.equal(await state(),'三地主备正常');
  assert((await panel.innerText()).includes('要求认证'));
  const rev=panel.locator('#m7-review');
  assert.equal(await rev.locator('.m7-route').count(),3);assert.equal(await rev.locator('.u8-station').count(),3);
  assert((await rev.innerText()).includes('回主'));
  const initial=await page.evaluate(()=>queries.length);
  for(const w of [1240,768,600,390,360,320]){
    await verify(w);
    for(const h of [1,6,48,24]){
      await rev.locator('[data-hours="'+h+'"]').click();
      const x=snapshot.windows.find(v=>v.hours===h);
      const expected=compare.read(x);
      const stations=rev.locator('.u8-station');
      for(const [i,r] of expected.rows.entries()){
        const content=await stations.nth(i).innerText();
        assert(content.includes('可比 '+r.pairs+' / 29 对'));
        if(r.pairs)assert(content.includes(r.before+' → '+r.after+' 格'));
        else assert(content.includes('缺少成对记录'));
      }
      if(h===24)assert.deepEqual(expected.rows.map(r=>r.pairs),[14,14,14]);
      if(h===48)assert(expected.rows.every(r=>r.pairs===0));
      assert((await rev.innerText()).includes('WG 接口丢弃增量 '+x.drops.all));
      assert.equal(await rev.locator('button[aria-pressed=true]').getAttribute('data-hours'),String(h));
      await verify(w);
      assert.equal(await rev.locator('.u8-station').count(),3);
      const spans=await rev.locator('.m7-track').evaluateAll(ps=>ps.map(p=>[...p.children].reduce((n,z)=>n+parseInt(z.style.gridColumn.split(' ')[1]),0)));
      assert.deepEqual(spans,[60,60,60]);
    }
  }
  assert.equal(await page.evaluate(()=>queries.length),initial);
  for(const which of ['core','count','text','since','bins','missing','bad']){
    await page.evaluate(({which,snapshot})=>{
      const r=src.review=structuredClone(snapshot),first=r.windows[0],z=first.rows[0];
      if(which==='core')r.core--;
      if(which==='count')first.drops.shared_rx++;
      if(which==='text')z.site='<svg/onload=alert(1)>';
      if(which==='since')z.since=r.core+1;
      if(which==='bins')z.bins=z.bins+'t';
      if(which==='missing')delete src.review;
      if(which==='bad')r.windows=[null,false,0,1];
      $('m2-refresh').click();
    },{which,snapshot});
    assert.equal(await state(),'三地主备正常');
    assert.equal(await rev.locator('.m7-route').count(),0);
    assert((await rev.innerText()).includes('等待同一时刻'));
  }
  await page.evaluate(d=>{src=structuredClone(d);$('m2-refresh').click()},meta);
  console.log('PASS M8 24 window/width pairs, coverage tracks, 7 malformed summaries, no extra calls');
  for(const w of [1240,768,600,390,360,320])await verify(w);
  await panel.locator('summary').click();
  const groups=panel.locator('#m2-proxy>div>b');
  const labels=await groups.allTextContents();
  assert.deepEqual(await panel.locator('.m5-service>b').allTextContents(),['AI','Google','Telegram']);
  assert.deepEqual(labels,['Telegram','AI','常规']);
  assert((await panel.locator('#m2-proxy>div').nth(2).innerText()).includes('15 / 22'));
  assert((await panel.locator('#m2-flow').innerText()).includes('代理隧道'));
  for(const w of [1240,768,600,390,360,320])await verify(w);
  await page.evaluate(()=>{a.proxy.sample_age_s=100;$('m2-refresh').click()});
  assert.equal(await groups.count(),0);
  assert((await panel.innerText()).includes('暂无可核验的代理分组读数'));
  await page.evaluate(()=>{a.proxy.sample_age_s=3;$('m2-refresh').click()});
  assert.deepEqual(await groups.allTextContents(),labels);
  await panel.locator('summary').click();
  console.log('PASS expanded group and target labels, shuffled keys, unknown roles, empty state, stale summary recovery and six widths');
  await page.evaluate(()=>{clock+=9800;step()});
  assert.equal(await panel.locator('.m2-site').first().locator('strong').innerText(),'等待新读数');
  await page.evaluate(()=>{Object.assign(src.view.sites[0],{path:'ts',status:'backup',wg:'bad'});src.view.capture='recovered';src.view.services[0].target='timeout';src.view.services[0].mixed=true;src.until.mixed[0]=src.view.at+5;$('m2-refresh').click()});
  assert.equal(await state(),'备用接管 1 站');
  assert((await panel.innerText()).includes('补读后完整'));
  assert((await panel.innerText()).includes('近期有下行'));
  await verify(320);
  await page.evaluate(()=>{src.view.protected=false;$('m2-refresh').click()});
  assert.equal(await state(),'保护待核验');assert.equal(await panel.locator('[data-grade=primary]').count(),0);
  await page.evaluate(()=>{src.view.permissions.restart=true;$('m2-refresh').click()});
  assert.equal(await state(),'等待新读数');assert.equal(await panel.locator('.m2-site').count(),0);
  await page.evaluate(d=>{src=d;$('m2-refresh').click()},meta);
  await page.evaluate(()=>{hold=true;clock+=24000;step()});
  assert.equal(await state(),'等待新读数');assert.equal(await panel.locator('.m5-service').count(),0);
  await page.evaluate(()=>{lock();delayed();hold=false;step()});
  assert.equal(await rev.evaluate(e=>e.textContent), '');assert(!(await rev.isVisible()));
  assert(!(await panel.isVisible()));assert.equal(await panel.locator('.m5-service').count(),0);
  await page.evaluate(()=>{lost=true;locked=false;token='fresh';dispatchEvent(new Event('m2:session'))});
  assert(await page.evaluate(()=>locked&&token===''));
  assert(await page.evaluate(()=>queries.every(([p,m])=>m==='GET'&&['/api/u60/m2','/api/u60/m5'].includes(p))));
  assert.equal(errors.length,0);assert.equal(requests.length,0);
  console.log('PASS 6 widths 320–1240, 3 service summaries, retry, backup, protection, mixed evidence, TTL, disconnect, delayed response, lock and 401. GET-only. No network.');
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
