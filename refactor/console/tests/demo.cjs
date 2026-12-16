'use strict';
const assert=require('node:assert/strict');
const {browser}=require('./portal-fixture.cjs');
const {render,example,center}=require('../demo.cjs');
const Q=require('../ui/quality');
async function main(){
  const d=Q.index(example()),m=Q.compare(d,center,10);
  assert.equal(m.count,8);
  assert.deepEqual(m.pairs.filter(x=>!x.ok).map(p=>p.a.reason||p.b.reason),['missing','idle']);
  const html=render();
  assert.equal(html,render());
  assert(!/\/rpc\/|<script[^>]+src=|<link\b|WebSocket|XMLHttpRequest|\bfetch\(/.test(html));
  const b=await browser();
  try{
    const p=await b.newPage({offline:true,serviceWorkers:'block',locale:'zh-CN',
      timezoneId:'America/New_York',viewport:{width:1340,height:920}});
    const errors=[],requests=[];
    p.setDefaultTimeout(5000);
    p.on('pageerror',e=>errors.push(e.name));
    p.on('console',x=>{if(x.type()==='error')errors.push(x.text().slice(0,96));});
    p.on('request',req=>requests.push(req.resourceType()));
    await p.setContent(html);
    assert.deepEqual(errors,[]);
    const value=async()=>60*Number(await p.getAttribute('#q9-plot','aria-valuenow'));
    assert.equal(await value(),center);
    assert.match(await p.innerText('#q9-results'),/8 \/ 10/);
    assert.equal(await p.inputValue('#q9-date'),new Date((center+28800)*1000).toISOString().slice(0,16));
    assert(await p.isHidden('#q9-replay'));
    await p.click('#q9-pairs summary');
    await p.waitForSelector('#q9-detail .q9-skip');
    assert.equal(await p.locator('#q9-detail .q9-skip').count(),2);
    await p.click('#q9-rank button:first-of-type');
    assert.equal(await value(),Q.rank(d,6).picks[0].t);
    await p.press('#q9-plot','ArrowLeft');
    assert.equal(await value(),Q.rank(d,6).picks[0].t-60);
    for(const width of [320,390,768,1024,1440]){
      await p.setViewportSize({width,height:900});await p.waitForTimeout(120);
      assert(await p.evaluate(()=>{
        const plot=document.querySelector('#q9-plot');
        return document.documentElement.scrollWidth<=innerWidth+1&&plot.clientWidth===plot.viewBox.baseVal.width;
      }));
    }
    assert.deepEqual(requests,[]);assert.deepEqual(errors,[]);
    console.log('PASS standalone synthetic M9 demo, five widths, no requests, keyboard, missing minutes and timezone');
  }finally{await b.close()}
}
main().catch(e=>{console.error(e.message);process.exitCode=1});
