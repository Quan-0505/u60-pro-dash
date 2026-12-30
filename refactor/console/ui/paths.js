'use strict';
// M3.1 observes existing decisions. No path writer, DNS request or active test.
(function(root){
  const P=typeof module==='undefined'?root.U60Peers:require('./peers');
  const protocol=typeof module==='undefined'?root.U60Protocol:require('../../../core-protocol/browser.js');
  const {ROUTE_TTL,ACTIVE_TS_TTL,STANDBY_TS_TTL,GUARDS,PEER_TTL,MAX_SKEW,OBSERVER_SCHEMA}=protocol.policy;
  const int=x=>Number.isSafeInteger(x)&&x>=0;
  const valid=(n,max)=>int(n)&&n<=max;
  const path=x=>x==='wg'||x==='ts';
  const indexes=[3,4,2]; // Fixed peer order in M4.1: E5, F50, site 5, site 3, site 4
  const idsOk=s=>Array.isArray(s?.ids)&&s.ids.length===2&&s.ids.every(int)&&s.ids[0]!==s.ids[1];
  function delta(old,next){
    const blank=reason=>indexes.map(()=>({bytes:null,seconds:null,reason}));
    if(!old||!next)return blank('baseline');
    if(!P.check(old)||!P.check(next))return blank('invalid');
    const p=old.now,q=next.now,a=p.s,b=q.s;
    const dt=b.at-a.at,ticks=b.tick-a.tick,steps=q.count-p.count;
    if(![a.tick,b.tick,p.boot_sample,q.boot_sample].every(int)||a.at<p.boot_sample||q.boot_sample!==p.boot_sample||
      !idsOk(a)||!idsOk(b)||a.ids.some((id,i)=>id!==b.ids[i])||q.from>a.at||steps<=0||
      dt<=0||dt>21||ticks<=0||ticks>21||Math.abs(dt-ticks)>2||ticks<steps||ticks>8*steps||
      next.events.some(e=>e.kind==='gap'&&e.at>=a.at&&e.at<=b.at)||
      a.stats.some((s,i)=>['errors','rx_drop','tx_drop'].some(k=>s[k]>b.stats[i][k]))||
      a.peers.some((v,i)=>['rx','tx','hs'].some(k=>v[k]>b.peers[i][k])))return blank('gap');
    return indexes.map(i=>({bytes:b.peers[i].rx-a.peers[i].rx,seconds:dt,reason:'observed'}));
  }
  function changes(h,visit){
    const rows=()=>indexes.map(()=>({count:0,segments:0,samples:0,last:null,partial:false,from:null,to:null}));
    const z=rows(),prev=[null,null,null];
    const unknown=()=>rows().map(x=>({...x,count:null,partial:true}));
    if(h?.schema!==OBSERVER_SCHEMA||!int(h.at)||!Array.isArray(h.minutes)||h.minutes.length===0||
       h.minutes.length>2881||!int(h.invalid))return unknown();
    let end=0;
    for(const m of h.minutes){
      if(!int(m?.t)||!int(m.end)||m.end<m.t||m.end>h.at||m.t<=end||Math.floor(m.t/60)!==Math.floor(m.end/60)||
        !int(m.n)||!m.n||!Array.isArray(m.edges)||m.edges[0]?.t!==m.t||m.edges.length>m.n||
        (m.n===1&&m.end!==m.t))return unknown();
      const gap=Boolean(end&&m.t-end>20),sparse=P.sparse(m);
      if(gap){prev.fill(null);z.forEach(x=>x.partial=true);}
      let t=0;
      for(const e of m.edges){
        if(!int(e?.t)||e.t<m.t||e.t<=t||e.t>m.end||!Array.isArray(e.paths)||e.paths.length!==3||
           !Array.isArray(e.issues)||e.issues.some(i=>!i||typeof i.k!=='string'))return unknown();
        const discontinuity=e.issues.some(i=>['clock_gap','storage_gap','sensor_gap','mesh_stale','route_safety','counter_reset'].includes(i.k));
        for(let i=0;i<3;i++){
          const r=z[i],v=e.paths[i];
          if(sparse||discontinuity||!path(v)||e.issues.some(x=>x.k==='site_unverified'&&
             (!['3','4','5'].includes(String(x.s))||Number(x.s)===i+3))){
            visit?.(i,m,e,null,r.segments,null,true);
            r.partial=true;prev[i]=null;continue;
          }
          if(!prev[i])r.segments++;
          else if(prev[i]!==v){r.count++;r.last={at:e.t,from:prev[i],to:v};}
          visit?.(i,m,e,v,r.segments,prev[i],gap&&!t);
          r.from??=e.t;r.to=e.t;r.samples++;prev[i]=v;
        }
        t=e.t;
      }
      for(let i=0;i<3;i++)if(prev[i])z[i].to=m.end;
      end=m.end;
    }
    return z.map(x=>({...x,count:x.samples?x.count:null,partial:x.partial||h.invalid!==0||h.at-end>ROUTE_TTL}));
  }
  function evaluate({sample,peers,previous,history,stats,at=sample?.at}={}){
    const c=sample?.core||{},extra=at-sample?.at;
    const mesh=int(at)&&int(sample?.at)&&valid(extra,ROUTE_TTL)&&valid(c.mesh_s,ROUTE_TTL-extra);
    const protectedPaths=mesh&&c.layout==='ok'&&c.guards===GUARDS;
    const aligned=P.check(peers)&&int(peers.now.s.tick)&&int(sample?.tick)&&
      Math.abs((sample.at-peers.now.s.at)-(sample.tick-peers.now.s.tick))<=MAX_SKEW&&valid(at-peers.now.s.at,PEER_TTL);
    const diffs=delta(previous,aligned?peers:null),observations=stats||changes(history);
    const sites=indexes.map((i,j)=>{
      const f=c.sites?.length===3?c.sites[j]:null;
      const confirmed=protectedPaths&&f?.verified==='ok'&&path(f.path);
      const actual=confirmed?f.path:'unknown';
      const mark=(key,max)=>confirmed&&valid(f[key+'_s'],max-extra)&&['ok','bad'].includes(f[key])?f[key]:'unknown';
      const wg=mark('wg',ROUTE_TTL),ts=mark('ts',actual==='ts'?ACTIVE_TS_TTL:STANDBY_TS_TTL);
      const {current,status}=protocol.site(actual,wg,ts,mesh,protectedPaths);
      const handshake=aligned?peers.now.view[i].age:null;
      const fallbackAge=confirmed&&int(f.handshake_s)?f.handshake_s+extra:null;
      return {site:j+3,path:actual,verified:confirmed,wg,ts,status,current,
        wgAge:wg==='unknown'?null:f.wg_s+extra,tsAge:ts==='unknown'?null:f.ts_s+extra,
        consecutive:wg==='bad'&&valid(f.failures,3)?f.failures:null,
        handshake:aligned?(handshake===null?null:handshake+at-peers.now.s.at):fallbackAge,
        rx:diffs[j],changes:observations[j]};
    });
    return {at,protected:protectedPaths,guards:mesh&&int(c.guards)?c.guards:null,sites,
      online:sites.filter(x=>x.current).length,wg:sites.filter(x=>x.wg==='ok').length,
      ts:sites.filter(x=>x.ts==='ok').length,peerAt:aligned?peers.now.s.at:null};
  }
  // Require a real left and right bracket and all retained edges in between.
  // An unchanged edge persists until the last observed sample of its minute.
  function context(history,from,to){
    if(!int(from)||!int(to)||to<from||history?.schema!==OBSERVER_SCHEMA||history.invalid!==0||!Array.isArray(history.minutes))return 'unknown';
    const rows=history.minutes;
    const i=rows.findLastIndex(x=>x.t<=from),j=rows.findIndex(x=>x.end>=to);
    if(i<0||j<i||from-rows[i].end>20||rows[j].t-to>20)return 'unknown';
    const part=rows.slice(i,j+1);
    const proof=changes({schema:4,at:part.at(-1).end,minutes:part,invalid:0});
    if(proof.some(x=>x.count===null||x.partial))return 'unknown';
    const points=part.flatMap(m=>m.edges);
    const before=points.findLast(e=>e.t<=from);
    if(!before)return 'unknown';
    const active=[before,...points.filter(e=>e.t>from&&e.t<=to)];
    return active.every(e=>e.paths.every(p=>p==='wg'))?'wg':'mixed';
  }
  const api={delta,changes,evaluate,context};
  if(typeof module!=='undefined')module.exports=api;else root.U60Paths=api;
})(globalThis);
