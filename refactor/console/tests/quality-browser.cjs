'use strict';
// Synthetic minute data and an in-memory viewer only.
const assert=require('node:assert/strict');
const {launch,base}=require('../desktop/open.cjs');
const {minute,t}=require('./fixture.cjs'),T=require('../ui/chart');
const {combined:snapshot}=require('./layers.cjs');
const stop=T.minute(t);
const testData=()=>{
  const data=snapshot();
  data.now.archive_ok=true;
  data.history.minutes=Array.from({length:185},(_,i)=>{
    const m=minute(stop-(185-i)*60);
    Object.assign(m,{sent:10000,retries:i%13,sinr:11.3,errors:0,dbm:-99});
    return m;
  });
  return data;
};
const local={data:testData(),connection:1,expired(){return false},lock(){},
  async call(op){
    if(op==='lock')return {locked:true};
    if(op==='touch')return {touched:true};
    const data=structuredClone(this.data);
    if(op==='frame')delete data.history;
    return {role:'viewer',connection:this.connection,data};
  }
};
async function main(){
  const session=local,read=session.call.bind(session);
  const calls=[],errors=[];
  session.call=async op=>{calls.push(op);return read(op);};
  const run=await launch({session,headless:true,role:'viewer',viewport:{width:1376,height:940}});
  const p=run.page;
  p.setDefaultTimeout(5500);
  p.on('pageerror',e=>errors.push(e.name));p.on('request',req=>{if(new URL(req.url()).origin!==base)errors.push('unexpected origin');});
  const click=sel=>p.click(sel);
  const date=()=>p.inputValue('#q9-date');
  const current=async()=>60*Number(await p.getAttribute('#q9-plot','aria-valuenow'));
  const refresh=async()=>{
    await p.click('#refresh');await p.waitForSelector('#refresh:enabled');
  };
  try{
    await p.waitForSelector('#refresh:enabled');
    await click('#tcpLink');await p.waitForSelector('#q9-plot[aria-valuenow]');
    const early=await current();
    assert.equal(await p.innerText('#title'),'重传对照');
    assert.match(await p.innerText('#q9-results'),/10 \/ 10/);
    await p.focus('#q9-plot');await p.keyboard.press('ArrowLeft');
    assert.equal(await current(),early-60);
    await p.keyboard.press('PageDown');assert.equal(await current(),early-660);
    await p.keyboard.press('ArrowRight');assert.equal(await current(),early-600);
    await p.keyboard.press('End');assert.match(await p.innerText('#q9-results'),/0 \/ 10 对/);
    await p.keyboard.press('Home');assert.equal(await current(),stop-185*60);
    await p.keyboard.press('PageUp');assert.equal(await current(),stop-175*60);
    await click('#q9-auto');
    const input=await date();
    const area=await p.locator('#q9-plot').boundingBox();
    await p.mouse.click(area.x+49+(area.width-52)*9.5/21,area.y+45);
    assert.equal(await current(),early-60);
    for(const size of [5,7,10,20,30,60]){
      await click('#q9-sizes [value="'+size+'"]');
      assert.equal(await current(),early-60);
      assert.equal(await p.locator('#q9-plot rect').count(),size*2+1);
    }
    await click('#q9-pairs summary');
    await p.waitForSelector('#q9-detail .q9-pair:not(.q9-head)');
    assert.equal(await p.locator('#q9-detail .q9-pair:not(.q9-head)').count(),60);
    assert(await p.locator('#q9-detail .q9-skip').count()>0);
    await click('#q9-pairs summary');
    for(const h of [1,24,48,6]){
      await click('#q9-hours [value="'+h+'"]');
      assert.equal(await p.getAttribute('#q9-hours [aria-pressed=true]','value'),String(h));
    }
    const pick=p.locator('#q9-rank button').first();
    const anchor=Number(await pick.getAttribute('data-at'));
    await pick.click();assert.equal(await current(),anchor);
    await click('#q9-replay');await p.waitForSelector('#back6:visible');
    assert((await p.innerText('#moment')).startsWith(T.stamp(anchor,true,false)));
    assert.match(await p.innerText('#back6'),/返回重传对照/);
    await click('#back6');assert.equal(await current(),anchor);
    assert.equal(await p.evaluate(()=>document.activeElement.id),'q9-heading');
    await click('#q9-replay');await click('#prev');
    const text=(await p.innerText('#moment')).slice(0,11);
    await click('#tcpFrom');assert.equal(T.stamp(await current(),true,false),text);
    await p.fill('#q9-date','2000-01-02T00:00');await click('#q9-jump');
    assert(await p.isVisible('#q9-msg'));
    await p.fill('#q9-date',input);await p.press('#q9-date','Enter');
    assert.equal(await current(),early);assert(!await p.isVisible('#q9-msg'));
    assert.deepEqual(calls.filter(x=>x!=='touch'),['series']);
    const hide=hidden=>p.evaluate(value=>{
      Object.defineProperty(document,'hidden',{value,configurable:true});
      document.dispatchEvent(new Event('visibilitychange'));
    },hidden);
    const pause=async selector=>{
      await hide(true);assert(await p.isHidden('#content'));
      await hide(false);await p.waitForSelector('#content:visible');await p.waitForSelector('#refresh:enabled');
      const [plot,actual]=await p.locator(selector).evaluate(svg=>[svg.viewBox.baseVal.width,svg.clientWidth]);
      assert.equal(plot,actual,'resumed width '+selector);
    };
    await pause('#q9-plot');assert.equal(await current(),early);
    await click('#q9-replay');
    await pause('#chart svg');
    await click('#back6');assert.equal(await current(),early);
    await click('#q9-sizes [value="7"]');
    await click('#q9-pairs summary');
    const row=at=>local.data.history.minutes.find(m=>m.t===at);
    row(early-60).sent=null;
    await refresh();assert.equal(await current(),early);
    assert.equal(await p.locator('#q9-detail .q9-skip').count(),1);
    assert.match(await p.innerText('#q9-results'),/6 \/ 7/);
    assert.match(await p.innerText('#q9-detail'),/计数不可核实/);
    local.data.history.minutes=local.data.history.minutes.filter(m=>m.t!==early);
    await refresh();assert.match(await p.innerText('#q9-tip'),/缺分钟/);
    assert(await p.isDisabled('#q9-replay'));
    local.data.history.minutes=local.data.history.minutes.filter(m=>m.t>early);
    await refresh();assert(!await p.isVisible('#q9-ready'));
    await click('#q9-missing button');assert(await p.isVisible('#q9-ready'));
    local.data=testData();local.data.history.invalid=1;
    await refresh();assert(!await p.isVisible('#q9-ready'));
    assert.equal(await p.textContent('#q9-results'),'');
    local.data=testData();local.data.now.archive_ok=false;
    await refresh();assert(await p.isVisible('#q9-missing'));
    local.data=testData();local.connection++;
    await refresh();assert(await p.isVisible('#q9-ready'));
    assert.equal(await p.getAttribute('#q9-auto','aria-pressed'),'true');
    await click('#q9-sizes [value="60"]');
    if(!await p.locator('#q9-pairs').evaluate(x=>x.open))await click('#q9-pairs summary');
    for(const width of [320,360,375,390,414,565,675,791,920,966,1024,1152,1280,1440]){
      await p.setViewportSize({width,height:890});
      await p.waitForTimeout(120);
      const check=await p.evaluate(()=>[document.documentElement,...document.querySelectorAll('header .wrap,.top nav,.top nav button,#q9-ready,#q9-ready article,#q9-planner,#q9-results,#q9-rank,.q9-when,.q9-n,.q9-pair,.q9-metrics')].filter(n=>n.clientWidth&&n.scrollWidth>n.clientWidth+1).map(n=>[n.id||n.className||n.tagName,n.scrollWidth,n.clientWidth]));
      assert.deepEqual(check,[],String(width)+'px overflow '+JSON.stringify(check.slice(0,4)));
    }
    await click('#lock');await p.waitForSelector('#locked');
    assert.equal(await p.locator('#tcp').count(),0);
    assert(calls.every(k=>['series','frame','touch','lock'].includes(k)));
    assert.deepEqual(errors,[]);
    console.log('PASS','offline 14 widths, missing/invalid/expired history, reconnect','6 sizes, four periods, keyboard, chart, replay, exact return, no navigation read, locked');
  }finally{await run.close()}
}
main().catch(e=>{console.error(e.name,e.message.slice(0,235),e.stack.split('\n').find(x=>x.includes('quality-browser.cjs:')));process.exitCode=1});
