'use strict';
// A snapshot is assembled from separately guarded device reports. Validate
// their clocks before exposing any cross-source result. No client wall-clock
// comparison to the device, and no partial commit across reconnects.
(function(root){
 const node=typeof module!=='undefined';
 const P=node?require('./peers'):root.U60Peers;
 const J=node?require('./timeline'):root.U60Log;
 const int=n=>Number.isSafeInteger(n)&&n>=0;
 const aligned=(a,b,limit)=>int(a?.at)&&int(b?.at)&&int(a.tick)&&int(b.tick)&&
    Math.abs(a.at-b.at)<=limit&&Math.abs((a.at-b.at)-(a.tick-b.tick))<=3;
 function validHistory(h){
   if(h?.schema!==4||!int(h.at)||!int(h.invalid)||h.retention_s!==172800||
      !Array.isArray(h.minutes)||h.minutes.length>2881)return false;
   let last=-1;
   for(const m of h.minutes){
     const minute=Math.floor(m?.t/60);
     if(!int(m?.t)||!int(m.end)||m.end<m.t||m.end>h.at||minute<=last||
        minute!==Math.floor(m.end/60)||m.end<h.at-172860||
        !int(m.n)||!m.n||m.n>60||!Array.isArray(m.edges)||m.edges[0]?.t!==m.t||
        m.edges.length>m.n||m.n>m.end-m.t+1||(m.n===1&&m.t!==m.end)||(m.wg_drops!==null&&!int(m.wg_drops))||
        [m.up,m.down].some(v=>v!=null&&(!Number.isFinite(v)||v<0)))return false;
     let time=m.t-1;
     for(const e of m.edges){
       if(!int(e?.t)||e.t<=time||e.t>m.end||!Array.isArray(e.paths)||e.paths.length!==3||
          !e.paths.every(v=>['wg','ts','unknown'].includes(v))||
          (e.http!=null&&(!Array.isArray(e.http)||e.http.length!==3))||
          !Array.isArray(e.issues)||!e.issues.every(x=>typeof x?.k==='string'))return false;
       time=e.t;
     }
     last=minute;
   }
   return true;
 }
 function checkedHistory(h,at,skew=30){
   return validHistory(h)&&int(at)&&Math.abs(h.at-at)<=skew?h:null;
 }
 function select(bundle,{prior=null,estimate=0,changed=false}={}){
   const now=bundle?.now,s=now?.sample,b=prior?.sample;
   if(now?.schema!==4||!int(s?.at)||!int(s.tick)||!s.core||!Array.isArray(s.core.sites)||
      !s.owner||!s.flow||!Array.isArray(now.issues))throw Error('stale');
   const reset=Boolean(changed||b&&(s.at<b.at||s.tick<b.tick||now.started!==prior.started||!aligned(s,b,125)));
   if(!reset&&b&&s.tick===b.tick&&estimate-s.at>25)throw Error('stale');
   const p=bundle.peers,j=bundle.journal;
   const peers=P.check(p)&&aligned(p.now.s,s,28)?p:null;
   const journal=J.check(j)&&Math.abs(j.at-s.at)<=30&&aligned(j.health,s,30)?j:null;
   const requested=Object.hasOwn(bundle,'history');
   const history=requested?checkedHistory(bundle.history,s.at):null;
   const at=Math.max(s.at,journal?.at||0,peers?.now.s.at||0,history?.at||0,reset?0:estimate);
   if(!int(at)||at-s.at>30)throw Error('stale');
   return {now,at,reset,requested,history,
     peers:peers&&at-peers.now.s.at<=21?peers:null,
     journal:journal&&at-journal.at<=29&&at-journal.health.at<=29?journal:null};
 }
 const api={aligned,validHistory,checkedHistory,select};
 if(node)module.exports=api;else root.U60Rounds=api;
})(globalThis);
