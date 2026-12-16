'use strict';
// Dashboard-only aggregation. Times, intervals, role order and counters are
// derived from versioned observations, never from peer names supplied by a URL.
(function(global){
  const number=x=>Number.isSafeInteger(x)&&x>=0;
  const flag=v=>typeof v==='boolean';
  const count=e=>e.shared_tx+e.shared_rx+e.primary_tx+e.primary_rx;
  const terms=['shared_tx','shared_rx','primary_tx','primary_rx'];
  function check(data){
    const n=data?.now,s=n?.s,c=data?.controller;
    if(n?.schema!==41||!number(s?.at)||!number(n.from)||n.from>s.at||!number(n.count)||
       ![s.guard_ok,s.site_ok,s.demand,n.checking].every(flag)||
       !Array.isArray(s.peers)||s.peers.length!==5||!Array.isArray(n.view)||n.view.length!==5||
       !Array.isArray(s.stats)||s.stats.length!==2||
       s.stats.some(x=>![x?.rx_drop,x?.tx_drop,x?.errors].every(number))||
       !Array.isArray(data.events)||data.events.length>4096)return false;
    if(c!==null&&(!s.demand||!flag(c?.ok)||!number(c.at)||Math.abs(c.at-s.at)>14||
       !Array.isArray(c.writes)||c.writes.length!==2||!c.writes.every(number)))return false;
    for(let i=0;i<5;i++){
      const p=s.peers[i],v=n.view[i];
      if(![p?.hs,p?.rx,p?.tx,p?.ka,v?.pure].every(number)||p.hs>s.at||p.ka>65535||
          (p.hs===0?v.age!==null:v.age!==s.at-p.hs)||
          (v.last_rx!==null&&!number(v.last_rx))||
          !(i<2?['active','grace','quiet','unknown'].includes(v.state):v.state==='primary'))return false;
    }
    let prior=n.from,total=0;
    for(const e of data.events){
      if(!number(e?.at)||e.at<prior||e.at>s.at||!number(e.burst)||!terms.every(t=>number(e[t])))return false;
      const sum=count(e);
      if(e.kind==='gap'){if(sum!==0||e.burst!==0)return false;}
      else if(e.kind==='unknown'){if(!sum||e.burst!==0)return false;}
      else if(!['e5','f50'].includes(e.kind)||sum!==1||e.shared_tx!==1||e.burst<20)return false;
      total+=sum;prior=e.at;
    }
    return number(total);
  }
  function aggregate(data,hours){
    if(!check(data)||![1,6,24,48].includes(hours))throw new Error('report');
    const from=Math.max(data.now.from,data.now.s.at-hours*3600);
    const rows=data.events.filter(v=>v.at>=from).reverse();
    const a={from,rows,drops:0,gaps:0,unknown:0,e5:0,f50:0,tx:0,rx:0};
    for(const e of rows){
      if(e.kind==='gap'){a.gaps++;continue;}
      a.drops+=count(e);a[e.kind]+=count(e);
      a.tx+=e.primary_tx+e.shared_tx;a.rx+=e.primary_rx+e.shared_rx;
    }
    return a;
  }
  const names={unknown:'未归因',e5:'疑似 E5',f50:'疑似 F50',gap:'观测间断'};
  const hint=e=>e.kind==='gap'?'重新建立基线，间隔内未补算':
    e.kind==='unknown'?'证据不足或同时出现多项变化':e.burst+' 次符合握手长度的发送，随后停止重试';
  const direction=e=>[['shared_tx','共享发送'],['shared_rx','共享接收'],['primary_tx','3.1 / 4.1 发送'],['primary_rx','3.1 / 4.1 接收']]
    .filter(x=>e[x[0]]).map(([k,name])=>name+' +'+e[k]).join(' · ');
  // Each recorded edge, including the first sample, plus the minute's end,
  // must fit inside the sample count with no step longer than 20 seconds.
  // The converse is not proof of continuous sampling.
  function sparse(m){
    if(!m||!number(m.n)||!number(m.t)||!number(m.end)||m.end<m.t||
        !Array.isArray(m.edges)||m.edges[0]?.t!==m.t)return true;
    let prev=m.t,min=1;
    for(const e of m.edges.slice(1)){
      if(!number(e?.t)||e.t<=prev||e.t>m.end)return true;
      min+=Math.ceil((e.t-prev)/20);prev=e.t;
    }
    return min+Math.ceil((m.end-prev)/20)>m.n;
  }
  // Only pair an M4.1 event to an M4 interval if both sides have one
  // unambiguous match. M4 accepts adjacent raw samples up to 20 s apart.
  // M4.1 may detect the change at most 8 s after it happened.
  function align(data,history){
    const matches=new Map(),groups=new Map(),counters=new Map();
    if(!data||!Array.isArray(history?.minutes))return {matches,groups,counters};
    const buckets=[],events=data.events,weight=new Map();
    let first=0;
    for(let i=1;i<history.minutes.length;i++){
      const m=history.minutes[i],prev=history.minutes[i-1];
      if(!number(m.wg_drops)||!m.wg_drops||!number(prev.end)||!number(m.t)||!number(m.end))continue;
      // A neighbouring interval can compete for the same event even when
      // that interval cannot be used as evidence in its own right.
      const unsafe=m.t<=prev.end||m.t-prev.end>20||m.end<m.t||m.end-m.t>59||prev.end<data.now.from||
        m.end+8>data.now.s.at||sparse(m)||sparse(prev)||
        m.edges?.some(e=>e.issues?.some(x=>['clock_gap','storage_gap','sensor_gap','counter_reset'].includes(x.k)));
      while(first<events.length&&events[first].at<prev.end)first++;
      const candidates=[];
      for(let j=first;j<events.length&&events[j].at<=m.end+8;j++){
        const e=events[j];candidates.push(e);weight.set(e,(weight.get(e)||0)+1);
      }
      if(!unsafe)buckets.push([m,candidates]);
    }
    for(const [m,rows] of buckets){
      if(!rows.length||rows.some(e=>e.kind==='gap'||weight.get(e)!==1)||
        rows.reduce((n,e)=>n+count(e),0)!==m.wg_drops)continue;
      groups.set(m.t,rows);
      for(const e of rows){
        matches.set(e,m.t);
        const id=[e.at,e.kind==='unknown'?'all':e.kind,count(e)].join('|');
        // Two entries with identical reduced identities cannot establish a unique match.
        counters.set(id,counters.has(id)?null:m.t);
      }
    }
    return {matches,groups,counters};
  }
  function countMinute(links,e){
    if(e?.src!=='m41'||e.kind!=='drop')return e.t;
    return links?.counters?.get([e.t,e.role,e.n].join('|'))??e.t;
  }
  function minute(data,m,links){
    if(!m)return '';
    if(!data||Math.floor(m.t/60)<Math.floor(data.now.from/60))return m.wg_drops?
      '该分钟缺少对端证据，保留原始接口计数。':'';
    const aligned=links?.groups?.get(m.t);
    const local=data.events.filter(e=>Math.floor(e.at/60)===Math.floor(m.t/60));
    const matches=aligned||local.filter(e=>!links?.matches?.has(e));
    if(!matches.length&&local.length&&!m.wg_drops)return '本分钟观测到的对端变化已计入相邻分钟，不在此重复统计。';
    if(!matches.length)return m.wg_drops?'本分钟无对应的已核实对端事件。采样可能跨分钟，请对照前后记录。':'';
    const counts={};
    for(const e of matches)counts[e.kind]=(counts[e.kind]||0)+(count(e)||1);
    const cross=matches.some(e=>Math.floor(e.at/60)!==Math.floor(m.t/60));
    const header=aligned?(cross?'相邻分钟的采样区间重合　':'同分钟观测与接口增量相符　'):'同分钟观测　';
    return header+Object.entries(counts).map(([k,v])=>names[k]+' '+v+' 次').join(' · ')+
      '。两套采样时间可能不同。';
  }
  const api={check,aggregate,align,minute,countMinute,names,hint,direction,sparse};
  if(typeof module!=='undefined'&&module.exports)module.exports=api;
  else global.U60Peers=api;
})(globalThis);
