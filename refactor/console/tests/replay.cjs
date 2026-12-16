'use strict';
// Exercise the incremental cursor against the full-render path on identical
// synthetic minutes. No real client, device, previous checkout or saved traces.
const assert=require('node:assert/strict');
const {launch}=require('../desktop/open.cjs');
const {minute,t}=require('./fixture.cjs');
const {combined}=require('./layers.cjs');
const T=require('../ui/chart.js');
function series(){
  const data=combined(),start=T.minute(t)-2879*60;
  data.history.minutes=Array.from({length:2879},(_,i)=>{
    const m=minute(start+i*60);
    m.down=i%41?i*730:null;m.up=i%23?i*31:null;
    m.retries=i%12;m.sent=100+i;
    if(i%17===0)m.edges[0].issues=[{k:'tcp_retries',l:2}];
    return m;
  }).filter((_,i)=>i%95!==0);
  return data;
}
async function main(){
  const calls=[],data=series(),errors=[];
  const session={lock(){},expired(){return false},async call(op){
    calls.push(op);assert.equal(op,'series');
    return {role:'viewer',data,connection:1};
  }};
  const v=await launch({session,headless:true,role:'viewer',viewport:{width:1320,height:940}});
  const p=v.page;p.setDefaultTimeout(6000);p.on('pageerror',e=>errors.push(e.name));
  try{
    await p.waitForSelector('#refresh:enabled');
    await p.waitForSelector('#miniChart svg');
    const checks=await p.evaluate(history=>{
      const $=id=>document.getElementById(id),T=window.U60Time;
      // Return to the replay after an archive is more than 12 seconds old.
      // Any unexpected navigation read would reach the in-memory session.
      const now=Date.now;
      Date.now=()=>now()+15000;
      try{
        for(let i=0;i<4;i++){
          document.querySelector('[data-page="live"]').click();
          document.querySelector('[data-page="replay"]').click();
        }
      }finally{Date.now=now;}
      const rows=[];
      for(const span of ['1','6','24','48']){
        document.querySelector('[data-span="'+span+'"]').click();
        const chart=$('chart'),base=chart.firstElementChild,cursor=$('cursor');
        const model=T.pick(history,span),list=model.list;
        const width=chart.clientWidth;
        // Verify that all static paths are identical before moving the cursor.
        const raw=document.createElement('div');
        raw.innerHTML=T.plot({...model,width});
        const paths=svg=>[...svg.querySelectorAll('path:not([stroke-dasharray])')].map(p=>p.outerHTML).join('');
        if(paths(raw)!==paths(base))throw Error('Static paths differ');
        if(list.length<48)throw Error('Incomplete synthetic history');
        const points=new Set([0,list.length-1]);
        const gap=list.findIndex(m=>m.down===null);
        if(gap>=0)points.add(gap);
        for(let j=1;j<48&&points.size<48;j++)points.add(Math.floor(j*list.length/48));
        if(points.size<48)points.add(1);
        let matches=0;
        for(const i of points){
          cursor.value=i;cursor.dispatchEvent(new Event('input',{bubbles:true}));
          if(chart.firstElementChild!==base)throw Error('Rebuilt chart during cursor movement');
          raw.innerHTML=T.plot({...model,width,chosen:i});
          const marker=svg=>[
            svg.querySelector('path[stroke-dasharray]')?.getAttribute('d'),
            ...['cx','cy'].map(k=>svg.querySelector('circle[r="4.3"]:not([visibility="hidden"])')?.getAttribute(k))
          ];
          if(JSON.stringify(marker(raw))!==JSON.stringify(marker(base))||
             !$('moment').textContent.startsWith(T.stamp(list[i].t,true,false))||
             $('prev').disabled!==(i===0)||$('next').disabled!==(i===list.length-1))throw Error('Cursor mismatch');
          matches++;
        }
        rows.push(matches);
      }
      return rows;
    },data.history);
    assert.deepEqual(checks,[48,48,48,48]);
    assert.deepEqual(errors,[]);assert.deepEqual(calls,['series']);
    console.log('PASS 192 cursor positions, four reused charts, 2848 synthetic rows, no navigation reads');
  }finally{await v.close()}
}
main().catch(e=>{console.error(e.message);process.exitCode=1});
