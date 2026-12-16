'use strict';
// Classify the direction only when the entire minute has an unambiguous,
// fully observed interval. No packet attribution, no changes to peer policy.
(function(root){
 const P=typeof module!=='undefined'?require('./peers'):root.U60Peers;
 const labels={
    e5:'疑似 E5 重试',f50:'疑似 F50 重试',sharedTx:'共享发送，来源未知',sharedRx:'共享接收',
    primaryTx:'3.1 / 4.1 发送',primaryRx:'3.1 / 4.1 接收',
    before:'早于对端采集',boundary:'跨过采集起点',notYet:'等待对端采样',missing:'缺少对端记录',
    gap:'采样不连续',counter:'计数或时间窗不唯一',ledger:'缺少唯一事件记录',archive:'归档待核实',
    noLog:'事件记录不可用',cut:'超出所选时间'
 };
 const count=e=>e.primary_tx+e.primary_rx+e.shared_tx+e.shared_rx;
 const breaks=m=>P.sparse(m)||m.edges.some(e=>e.issues.some(v=>['clock_gap','storage_gap','sensor_gap','counter_reset'].includes(v.k)));
 function explain({history,rows,peers,links,events,usable,log,from,to}){
   const d={all:0,e5:0,f50:0,unpaired:0,last:null,lastUnpaired:null};
   const group={},byTime=new Map();
   const ctx={sharedTx:0,sharedRx:0,primaryTx:0,primaryRx:0,unresolved:0,
     missingMinutes:0,coincident:0,from:peers?.now.from??null,rows:[]};
   for(const e of events)if(e.src==='m41'&&e.kind==='drop'){
     const id=e.t+'|'+e.role;
     byTime.set(id,byTime.has(id)?null:e.n);
   }
   const record=(k,n,m,e)=>{
     if(!n)return;
     if(!Object.hasOwn(labels,k))throw Error('kind');
     const g=group[k]??={kind:k,count:0};
     g.count+=n;g.minute=m.t;g.at=e?.at??null;
     if(k==='e5'||k==='f50'){
       d[k]+=n;d.last={minute:m.t,at:e.at,role:k};ctx.sharedTx+=n;
     }else{
       d.lastUnpaired=m.t;
       if(['primaryTx','primaryRx','sharedTx','sharedRx'].includes(k))ctx[k]+=n;
       else ctx.unresolved+=n;
     }
   };
   let i=history.minutes.length-rows.length;
   for(const m of rows){
     const prev=history.minutes[i++-1],n=m.wg_drops;
     if(n===null){ctx.missingMinutes++;continue;}
     if(!n)continue;
     d.all+=n;
     if(m.edges.some(e=>e.paths.includes('ts')||e.issues.some(v=>['wg_loss','dual_loss','backup_active'].includes(v.k))))ctx.coincident+=n;
     const fromPeer=peers?.now.from;
     // A minute ending before the peer baseline cannot be assigned to
     // either interface. A reset or the leading cut also breaks the delta.
     const reason=!peers?'missing':m.end<fromPeer?'before':!prev||prev.end<fromPeer?'boundary':
        m.t-prev.end>20||breaks(prev)||breaks(m)?'gap':m.end+8>peers.now.s.at?'notYet':
        !log?'noLog':!usable?'archive':null;
     if(reason){record(reason,n,m);continue;}
     const batch=links.groups.get(m.t);
     if(!batch||!batch.length||batch.reduce((a,x)=>a+count(x),0)!==n){
       const gap=peers.events.some(e=>e.kind==='gap'&&e.at>=prev.end&&e.at<=m.end+8);
       record(gap?'gap':'counter',n,m);continue;
     }
     for(const e of batch){
       const role=e.kind==='unknown'?'all':e.kind,k=count(e);
       if(e.at<from||e.at>to){record('cut',k,m);continue;}
       if(links.matches.get(e)!==m.t||links.counters.get([e.at,role,k].join('|'))!==m.t){
         record('counter',k,m);continue;
       }
       if(byTime.get(e.at+'|'+role)!==k){record('ledger',k,m);continue;}
       if((role==='e5'||role==='f50')&&e.shared_tx===1&&k===1&&e.burst>=20)record(role,1,m,e);
       else{
         record('sharedTx',e.shared_tx,m,e);record('sharedRx',e.shared_rx,m,e);
         record('primaryTx',e.primary_tx,m,e);record('primaryRx',e.primary_rx,m,e);
       }
     }
   }
   ctx.rows=Object.keys(labels).filter(k=>group[k]).map(k=>group[k]);
   d.unpaired=d.all-d.e5-d.f50;
   if(!Number.isSafeInteger(d.all)||d.unpaired<0||
      ctx.primaryTx+ctx.primaryRx+ctx.sharedTx+ctx.sharedRx+ctx.unresolved!==d.all||
      ctx.rows.reduce((a,g)=>a+g.count,0)!==d.all)throw Error('counter');
   d.detail=ctx;return d;
 }
 const api={explain,labels};
 if(typeof module!=='undefined')module.exports=api;else root.U60Attribution=api;
})(globalThis);
