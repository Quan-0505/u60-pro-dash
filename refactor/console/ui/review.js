'use strict';
// Read-only correlation. Use the exact same gap handling as the site cards.
// The coarse minute record determines the window. An event time is never
// substituted for a sample or used to fill a missing minute.
(function(root){
  const node=typeof module!=='undefined';
  const T=node?require('./chart'):root.U60Time;
  const C=node?require('./paths'):root.U60Paths;
  const P=node?require('./peers'):root.U60Peers;
  const J=node?require('./timeline'):root.U60Log;
  const R=node?require('./rounds'):root.U60Rounds;
  const hours=[1,6,24,48],siteIDs=[3,4,5];
  function pair(edges,logs,usable){
    const index=new Map(),weight=new Map();
    for(const q of logs){
      const key=q.from+'/'+q.to+'/'+q.t;
      index.set(key,index.has(key)?null:q);
    }
    // Match in only one direction. The observation must follow the decision,
    // within the same continuous segment and with at most one possible record.
    for(const e of edges){
      let match,possible=0;
      const prefix=e.from+'/'+e.to+'/';
      for(let t=Math.max(e.earliest,e.at-20);t<=e.at;t++){
        if(!index.has(prefix+t))continue;
        match=index.get(prefix+t);possible++;
        if(match)weight.set(match,(weight.get(match)||0)+1);
      }
      if(possible===1&&match)e.match=match;
    }
    let verified=0,trips=0,last=null;
    const samples=[];
    for(const [i,e] of edges.entries()){
      const q=e.match;
      if(!usable||!q||weight.get(q)!==1)continue;
      verified++;
      const prev=edges[i-1];
      const trip=prev&&last===prev&&prev.segment===e.segment&&prev.match.index+1===q.index&&
        prev.to==='ts'&&e.to==='wg'&&q.t>prev.match.t;
      if(trip)trips++;
      samples.push({from:e.from,to:e.to,minute:e.minute,observed:e.at,at:q.t,
        seconds:trip?q.t-prev.match.t:null});
      last=e;
    }
    return {changes:edges.length,logged:logs.length,verified,trips,samples};
  }
  const A=node?require('./attribution'):root.U60Attribution;
  function compile(input,hour=24){
    const {history:h,peers:p,journal:j}=input||{};
    if(!hours.includes(hour)||!R.validHistory(h)||!h.minutes.length)return null;
    const last=h.minutes.at(-1).end;
    // Match the published core if the read spans a minute boundary.
    const {list,from,to}=T.pick(h.at-last<=25?{...h,at:last}:h,String(hour));
    if(!list.length)return null;
    const peer=P.check(p)?p:null,log=J.check(j)?j:null;
    const usable=Boolean(log?.health.ok&&log.health.archive&&h.invalid===0&&input.archive!==false);
    const records=(log?.events||[]).filter(x=>x.t>=from&&x.t<=to);
    const params={from,to,total:hour*60,hour,first:list[0].t,last:list.at(-1).end,
      available:list.length,invalid:h.invalid,archived:input.archive!==false,hasPeers:!!peer,hasLog:!!log,usable,
      evicted:log?.evicted>0,peerGaps:peer?.events.filter(e=>e.at>=from&&e.at<=to&&e.kind==='gap').length||0};
    const ways=siteIDs.map(site=>({site,events:[],tail:null,tailAt:null,
      bins:Array.from({length:60},()=>({n:0,wg:false,ts:false,gap:false,minute:null})),
      logs:records.filter(e=>e.src==='m3'&&e.kind==='path'&&e.role===String(site)).map((q,index)=>({...q,index}))}));
    const bracket=h.minutes.length-list.length;
    const part=h.minutes.slice(Math.max(0,bracket-1));
    C.changes({...h,minutes:part},(i,m,e,path,seg,prev,gap)=>{
      const w=ways[i],before=w.tailAt;
      w.tail=path;w.tailAt=e===m.edges.at(-1)?m.end:e.t;
      if(e.t<from)return;
      const b=w.bins[Math.floor((m.t-from)/(hour*60))];
      if(e.t===m.t)b.n++;
      if(gap)b.gap=true;
      if(!path){b.gap=true;return;}
      b[path]=true;
      // Prefer opening an actual backup observation, then a change, then
      // the first sampled minute. Never send a gray interval to a nearby row.
      if(path==='ts'||b.minute===null||(!b.ts&&prev&&prev!==path))b.minute=m.t;
      if(prev&&prev!==path){
        w.events.push({from:prev,to:path,minute:m.t,at:e.t,segment:seg,
          earliest:before});
      }
    });
    const sites=ways.map(w=>{
      const summary=pair(w.events,w.logs,usable);
      const bins=w.bins.map(b=>({type:b.ts?'ts':b.gap?'gap':b.wg?'wg':'empty',
        part:b.gap||(b.n>0&&b.n<hour),count:b.n,minute:b.minute}));
      const latest=summary.samples.slice(-6);
      return {site:w.site,bins,tail:w.tail,tailAt:w.tailAt,
        latestEdge:w.events.at(-1)?.minute??null,
        backup:bins.some(b=>b.type==='ts'),incomplete:bins.some(b=>b.part||!b.count),...summary,samples:latest};
    });
    const links=peer?(input.links||P.align(peer,h)):null;
    const drop=A.explain({history:h,rows:list,peers:peer,links,events:records,usable,log,from,to});
    return {...params,sites,drop};
  }
  const api={hours,compile};
  if(node)module.exports=api;else root.U60Review=api;
})(globalThis);
