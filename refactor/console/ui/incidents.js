'use strict';
// Only stable identities and explicit transitions can close an episode.
// M2 observes M1. M4's proxy_control alert is a second derivative.
// Proximity alone, missing samples, and unrelated service errors never close one.
(function (root) {
  const limits = {m2: 6, m4: 12};
  const transitions = {
    'm1/capture':['ok','partial','error'], 'm11/capture':['ok','partial','error'],
    'm2/capture':['observed','attention'], 'm11/read':['ok','*'],
    'm1/wan':['addressed','*'], 'm1/dns':['bound','*'],
    'm3/wg':['up','*'], 'm3/standby':['up','*'], 'm3/guard':['ok','*'],
    'm3/verify':['ok','*'], 'm4/service':['ok','*'], 'm42/feed':['fresh','stale']
  };
  const capture = e => (e.src==='m1'||e.src==='m11')&&e.kind==='capture'&&e.role==='proxy';
  const dependent = e => e.role==='proxy'&&e.src==='m2'&&e.kind==='capture'&&e.to==='attention' ||
    e.src==='m4'&&e.kind==='issue'&&e.role==='all'&&e.to==='proxy_control';
  const boundary = e => e.kind==='gap'||e.kind==='start'||
    e.kind==='issue'&&['clock_gap','storage_gap','sensor_gap'].some(x=>x===e.from||x===e.to)||
    e.kind==='feed'&&['proxy','core','m2'].includes(e.role);
  const token = e => [e.src,e.kind,e.role].join('/');
  function classify(e) {
    if(e.kind==='issue'&&e.src==='m4'){
      const end=e.to==='restored';
      return {id:token(e)+'/'+(end?e.from:e.to),end};
    }
    const m=transitions[e.src+'/'+e.kind];
    if(!m)return null;
    const end=e.to===m[0];
    if(!end&&m[1]!=='*'&&!m.slice(1).includes(e.to))return null;
    return {id:token(e),end};
  }
  // The transport rejects unsorted input. A discontinuity in otherwise ordered
  // records may also be explicitly marked (including a device clock rollback).
  function group(events) {
    if(!Array.isArray(events)||events.length>4096)throw new RangeError('retention');
    const segments=[],pending=new Map(),order=new Map(),retry=new Map();
    let cycle=0,last=-1;
    function stop(e){
      for(const [id,v] of pending){
        if(e?.kind==='feed'&&v.first.kind==='feed')continue;
        v.state='gap';pending.delete(id);
      }
      cycle++;
    }
    function make(e,state) {
      const a={first:e,rows:[e],start:e.t,last:e.t,closed:null,cycle,state};
      segments.push(a);return a;
    }
    function add(a,e) {a.rows.push(e);a.last=Math.max(a.last,e.t);}
    for(let i=0;i<events.length;i++){
      const e=events[i];
      if(!Number.isSafeInteger(e?.t)||e.t<0)throw new TypeError('time');
      order.set(e,i);
      if(e.t<last)stop();else if(boundary(e))stop(e);
      last=e.t;
      const k=classify(e);
      if(!k){
        const a=make(e,'record');
        if(e.kind==='retry'&&e.src==='m11'){
          const id=[cycle,e.t,e.role,e.to].join('/');
          retry.set(id,retry.has(id)?null:a);
        }
        continue;
      }
      const prev=pending.get(k.id);
      if(k.end){
        if(prev&&e.from===prev.first.to) {
          add(prev,e);prev.closed=e.t;prev.state='closed';
        }else{
          if(prev)prev.state='gap';
          make(e,'orphan');
        }
        pending.delete(k.id);
      }else if(prev&&e.to===prev.first.to){
        add(prev,e);
      }else{
        if(prev)prev.state='changed';
        const a=make(e,'open');
        // Multiple kinds of error in a row remain separate.
        pending.set(k.id,a);
      }
    }
    const removed=new Set(),byStart=new Map(),associations=new Map();
    function combine(a,b){
      for(const e of b.rows)add(a,e);
      removed.add(b);
    }
    const reads=new Map();
    for(const a of segments){
      const e=a.first;
      if(e.kind==='read'&&e.src==='m11'){
        for(const v of a.rows){
          const k=[a.cycle,v.t,v.role,v.to].join('/');
          reads.set(k,reads.has(k)?null:a);
        }
      }
      if(capture(e)&&a.closed!==null){
        const key=a.cycle+'/'+e.t;
        if(!byStart.has(key))byStart.set(key,[]);
        byStart.get(key).push(a);
      }
    }
    for(const [key,b] of retry){
      const a=reads.get(key);
      if(a&&b)combine(a,b);
    }
    for(const b of segments){
      if(!dependent(b.first)||b.closed===null)continue;
      const src=b.first.src,max=limits[src],matches=[];
      for(let t=b.start-max;t<=b.start;t++){
        for(const a of byStart.get(b.cycle+'/'+t)||[]){
          if(b.start<a.closed&&b.closed>=a.closed&&b.closed-a.closed<=max)matches.push(a);
        }
      }
      if(matches.length!==1)continue;
      const a=matches[0];
      if(!associations.has(a))associations.set(a,{});
      const deps=associations.get(a);
      deps[src]=Object.hasOwn(deps,src)?null:b;
    }
    for(const [a,deps] of associations)for(const b of Object.values(deps))if(b)combine(a,b);
    const result=segments.filter(a=>!removed.has(a));
    for(const a of result){
      a.rows.sort((x,y)=>order.get(x)-order.get(y));
      a.isCapture=capture(a.first)&&['partial','error'].includes(a.first.to);
      a.elapsed=a.closed===null?null:a.closed-a.start;
      a.span=a.last-a.start;
    }
    return result;
  }
  function headline(a,title){
    const e=a.first;
    if(a.isCapture){
      const what=e.to==='partial'?'代理状态采集'+(a.elapsed!==null&&a.elapsed<=60?'短暂':'')+'不完整':'代理状态读取失败';
      return what+(a.closed!==null?'，已恢复':a.state==='gap'?'，观测有空档':a.state==='changed'?'，读数已变化':'，未见恢复记录');
    }
    return title(e)+(a.closed!==null?(e.kind==='issue'?' · 提醒解除':' · 已恢复'):a.state==='gap'?' · 观测有空档':a.state==='open'?' · 未见恢复记录':'');
  }
  function explain(a){
    const bits=[];
    if(a.elapsed!==null)bits.push(a.isCapture?'同来源首次读全间隔 '+a.elapsed+' 秒':'同来源记录间隔 '+a.elapsed+' 秒');
    if(a.rows.length>1)bits.push('记录跨度 '+a.span+' 秒');
    if(a.rows.some(x=>x.src!==a.first.src))bits.push('关联依据为采集依赖和起止读数匹配');
    if(a.isCapture)bits.push('业务影响未知，间隔不代表断网时长');
    if(a.state==='gap'||a.state==='changed')bits.push('前后证据不连续，不推断恢复');
    if(a.state==='orphan')bits.push('留存范围内缺少匹配的起点');
    if(a.first.kind==='issue'&&a.closed!==null)bits.push('提醒解除只表示该条件不再记录');
    return bits.join('。')+(bits.length?'。':'');
  }
  const api={group,headline,explain};
  if(typeof module!=='undefined')module.exports=api;else root.U60Incidents=api;
})(globalThis);
