'use strict';
// A minute carries aggregates. Keep no event contents, identifiers or addresses.
// A green path, an interface drop and a TCP retransmission are separate evidence.
(function(root){
  const node=typeof module!=='undefined';
  const rounds=node?require('./rounds'):root.U60Rounds;
  const {minute}=node?require('./chart'):root.U60Time;
  const sizes=[5,7,10,20,30,60], hours=[1,6,24,48];
  const reasons={open:'本分钟未结束',future:'尚未采集',missing:'缺分钟',partial:'采样不全',
    gap:'计数或采样中断',counter:'计数不可核实',idle:'无发送段'};
  const breaks=new Set(['clock_gap','storage_gap','sensor_gap','counter_reset','sampler_lock']);
  // Reserve headroom for every possible 48-hour sum. No floating counter repair.
  const count=n=>Number.isSafeInteger(n)&&n>=0&&n<=Math.floor(Number.MAX_SAFE_INTEGER/2880)?n:null;
  const signal=(n,lo,hi)=>Number.isFinite(n)&&n>=lo&&n<=hi?n:null;
  function row(m,stop){
    const t=minute(m.t),sent=count(m.sent),retries=count(m.retries);
    const paths=m.edges.flatMap(e=>e.paths);
    const backup=paths.includes('ts')?true:paths.includes('unknown')?null:false;
    const reason=t>=stop?'open':
      m.edges.some(e=>e.issues.some(i=>breaks.has(i.k)))?'gap':
      m.n!==6||m.t-t>9||m.end-t<50||m.end-m.t<48||m.end-m.t>52?'partial':
      sent===null||retries===null||retries>sent?'counter':sent===0?'idle':null;
    return {t,n:m.n,reason,sent,retries,pct:reason?null:100*retries/sent,
      drops:count(m.wg_drops),errors:count(m.errors),down:count(m.down),up:count(m.up),
      dbm:signal(m.dbm,-155,-30),sinr:signal(m.sinr,-35,55),backup};
  }
  // Follow the exact same 48 h boundary as the replay. A fixed selection is a
  // clock minute, never an array index. No interpolation over missing rows.
  function build(h,archive){
    if(archive!==true||!rounds.validHistory(h)||h.invalid||!h.minutes.length||
       h.at<172800||h.at>253402214399)return null;
    const stop=minute(h.at),start=Math.max(minute(h.minutes[0].t),stop-2879*60);
    const rows=h.minutes.filter(m=>m.t>=start).map(m=>row(m,stop));
    if(!rows.length)return null;
    return {at:h.at,start,stop,rows};
  }
  function index(snapshot){
    if(!snapshot)return null;
    const {at,start,stop,rows}=snapshot,map=new Map(rows.map(x=>[x.t,x]));
    const get=t=>map.get(t)||{t,n:0,reason:t>=stop?'future':'missing',pct:null};
    return {at,start,stop,get,latest:n=>Math.max(start,stop-(n+1)*60)};
  }
  function summarize(rows){
    if(!rows.length)return null;
    const sum=k=>rows.reduce((a,v)=>a+v[k],0);
    const metric=(k,op)=>rows.every(x=>x[k]!==null)?op(...rows.map(x=>x[k])):null;
    const sent=sum('sent'),retries=sum('retries');
    return {sent,retries,pct:100*retries/sent,minutes:rows.length,
      dbm:metric('dbm',Math.min),sinr:metric('sinr',Math.min),
      down:metric('down',Math.max),up:metric('up',Math.max),
      errors:metric('errors',()=>sum('errors')),drops:metric('drops',()=>sum('drops')),
      backup:rows.every(x=>x.backup!==null)?sum('backup'):null};
  }
  function compare(d,anchor,size){
    if(!d||!sizes.includes(size)||!Number.isSafeInteger(anchor)||anchor%60||
       anchor<d.start||anchor>d.stop)return null;
    const pairs=[];
    for(let i=1;i<=size;i++){
      const a=d.get(anchor-i*60),b=d.get(anchor+i*60);
      pairs.push({i,a,b,ok:!a.reason&&!b.reason});
    }
    const used=pairs.filter(x=>x.ok);
    const before=summarize(used.map(x=>x.a)),after=summarize(used.map(x=>x.b));
    return {center:d.get(anchor),size,pairs,before,after,count:used.length,
      delta:before?after.pct-before.pct:null};
  }
  // Rank complete, non-overlapping five-minute runs by retransmitted segments.
  // A single quiet minute with a tiny denominator cannot win by percentage.
  function rank(d,h){
    if(!d||!hours.includes(h))return null;
    // The replay's 2880 slots include the open minute. Never count a
    // minute outside that boundary against the coverage of the 48 h view.
    const minutes=Math.min(h*60,2879);
    const all=[],from=d.stop-minutes*60;
    let eligible=0,observed=0,run=[],retries=0,sent=0;
    for(let t=from;t<d.stop;t+=60){
      const x=d.get(t);
      if(x.n)observed++;
      if(x.reason){run=[];continue;}
      eligible++;retries+=x.retries;sent+=x.sent;
      run.push(x);
      if(run.length<5)continue;
      const total=run.reduce((a,v)=>a+v.retries,0);
      if(total)all.push({t:t-120,total,rows:run.slice()});
      run.shift();
    }
    all.sort((a,b)=>b.total-a.total||b.t-a.t);
    const picks=[];
    for(const x of all){
      if(picks.every(y=>Math.abs(y.t-x.t)>=300))picks.push({t:x.t,...summarize(x.rows)});
      if(picks.length===3)break;
    }
    return {from,to:d.stop-60,h,picks,eligible,observed,minutes,sent,retries,pct:sent?100*retries/sent:null};
  }
  const api={sizes,hours,reasons,build,index,compare,rank};
  if(node)module.exports=api;else root.U60Quality=api;
})(globalThis);
