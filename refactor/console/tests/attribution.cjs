'use strict';
const assert=require('node:assert/strict');
const C=require('../ui/review'),D=require('../ui/reviewPanel'),{snapshot,base,drop,m41}=require('./fixture.cjs');
const read=x=>C.compile(x).drop,counts=d=>Object.fromEntries(d.detail.rows.map(x=>[x.kind,x.count]));
const checks=[];
const trial=(name,fn,expected)=>{
 const s=snapshot();fn(s);const d=read(s);
 assert.deepEqual(counts(d),expected,name);assert(d.detail.rows.reduce((a,x)=>a+x.count,0)===d.all);checks.push(name);
};
trial('normal',()=>{},{e5:1,f50:1});
trial('missing',q=>q.peers=null,{missing:2});
trial('archive',q=>q.journal.health.archive=false,{archive:2});
trial('invalid',q=>q.history.invalid=1,{archive:2});
trial('no log',q=>q.journal=null,{noLog:2});
trial('duplicate',q=>q.journal.events.splice(1,0,m41(base+72,'e5')),{ledger:1,f50:1});
trial('sample gap',q=>q.history.minutes[1].n=4,{gap:2});
trial('mismatched counter',q=>q.history.minutes[2].wg_drops=4,{e5:1,counter:4});
trial('before and across baseline',q=>{q.peers.now.from=base+121;q.peers.events.shift()},{before:1,boundary:1});
trial('unclassified',q=>{q.peers.events[0].kind='unknown';q.peers.events[0].burst=0;q.journal.events[1].role='all'},{sharedTx:1,f50:1});
trial('never double count mixed directions',q=>{
 Object.assign(q.peers.events[0],{kind:'unknown',burst:0,primary_tx:2,primary_rx:3,shared_rx:4});
 Object.assign(q.journal.events[1],{role:'all',n:10});
 q.history.minutes[1].wg_drops=10;
},{primaryTx:2,primaryRx:3,sharedRx:4,sharedTx:1,f50:1});
trial('pending',q=>{q.peers.now.s.at=base+175;for(const [i,p] of q.peers.now.s.peers.entries()){if(p.hs)p.hs-=120;q.peers.now.view[i].age=p.hs?q.peers.now.s.at-p.hs:null;}},{e5:1,notYet:1});
const q=snapshot();q.history.minutes[3].wg_drops=null;
const v=C.compile(q);assert.equal(v.drop.detail.missingMinutes,1);assert.equal(v.drop.detail.coincident,1);assert.match(D.body(v),/未按零/);
console.log('PASS M6.5',checks.length,'partitions, null counter, backup overlap, direction conservation');
