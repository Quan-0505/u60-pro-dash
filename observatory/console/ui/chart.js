'use strict';
// Shared by browser and offline timeline tests. Times rendered in UTC+8.
// Only sampled states are compared. Missing rows do not mean "healthy".
(function(global){
  const pad=n=>String(n).padStart(2,'0');
  function stamp(t,full=false,seconds=true){
    if(!Number.isFinite(t))return '—';
    const d=new Date((t+28800)*1000);
    return (full?pad(d.getUTCMonth()+1)+'/'+pad(d.getUTCDate())+' ':'')+
      pad(d.getUTCHours())+':'+pad(d.getUTCMinutes())+(seconds?':'+pad(d.getUTCSeconds()):'');
  }
  const minute=t=>Math.floor(t/60)*60;
  function range(now,span){
    if(span==='day'){
      const midnight=Math.floor((now+28800)/86400)*86400-28800;
      return [midnight-86400,midnight-1];
    }
    return [minute(now)+60-Number(span)*3600,now];
  }
  function pick(data,span){
    const [from,to]=range(data.at,span);
    return {from,to,list:data.minutes.filter(m=>m.t>=from&&m.t<=to)};
  }
  function endState(e,issue){
    const k=issue.k;
    const found=(...types)=>e.issues.some(i=>types.includes(i.k));
    if(found('clock_gap','storage_gap','sensor_gap'))return 'uncertain';
    if(k.startsWith('service_')){
      const status=e.http?.[issue.s-1];
      return status===[401,204,200][issue.s-1]?'recovery':'ended';
    }
    if(['upstream_possible','proxy_possible','multi_path'].includes(k))return 'ended';
    if(k==='route_safety'&&found('mesh_stale'))return 'uncertain';
    if(issue.s>=3&&issue.s<=5){
      if(e.issues.some(i=>i.s===issue.s&&i.k==='standby_stale')&&['dual_loss','ts_loss'].includes(k))return 'uncertain';
      if(e.paths[issue.s-3]==='unknown'||found('mesh_stale','route_safety'))return 'uncertain';
      if(e.issues.some(i=>i.s===issue.s&&i.l>=2&&!i.k.startsWith('service_')))return 'changed';
    }
    if(['weak_signal','radio_unknown'].includes(k)&&found('radio_unknown'))return 'uncertain';
    if(['proxy_listener','proxy_control'].includes(k)&&found('proxy_stale'))return 'uncertain';
    if(['dns_listener','address_unknown'].includes(k)&&found('core_stale'))return 'uncertain';
    if(/^(installer_|sampler_|config_drift|ledger_stale)/.test(k)&&found('ownership_unknown'))return 'uncertain';
    if(['clock_gap','storage_gap','link_change','tcp_retries','interface_errors'].includes(k))return 'ended';
    return 'recovery';
  }
  const key=i=>i.k+'.'+i.s;
  function changes(list,bracket=null){
    let last=null,through=null;
    const incidents=new Map(),out=[],switches=new Map();
    const paths=typeof module==='undefined'?global.U60Paths:require('./paths');
    const peers=typeof module==='undefined'?global.U60Peers:require('./peers');
    // Use the exact same validated site segments for the overview and replay.
    // Still expose observed issues during sparse sampling, never an inferred recovery.
    const minutes=bracket?[bracket,...list]:list;
    if(list.length)paths.changes({schema:4,minutes,at:list.at(-1).end,invalid:0},(i,m,e,v,seg,before)=>{
      if(!before||!v||before===v)return;
      if(!switches.has(e))switches.set(e,[]);
      switches.get(e).push({site:i+3,from:before,to:v});
    });
    for(let index=0;index<list.length;index++){
      const m=list[index];
      const sparse=peers.sparse(m);
      if(sparse)out.push({type:'gap',t:m.end,from:m.t,index});
      for(const e of m.edges){
        const first=e===m.edges[0];
        const gap=through!==null&&((first&&e.t-through>20)||e.t<through||
          e.issues.some(v=>['clock_gap','storage_gap','sensor_gap','counter_reset'].includes(v.k)));
        if(gap){
          out.push({type:'gap',t:e.t,from:through,index});
          last=null;incidents.clear();
        }
        if(sparse){last=null;incidents.clear();}
        for(const change of switches.get(e)||[])out.push({type:'switch',t:e.t,index,...change});
        const visible=e.issues.filter(v=>v.l>=2&&v.k!=='clock_gap');
        const open=new Set(visible.map(key));
        for(const [id,a] of incidents){
          if(!open.has(id)){
            out.push({type:endState(e,a.issue),t:e.t,index,issue:a.issue,from:a.t,partial:a.partial});
            incidents.delete(id);
          }
        }
        for(const issue of visible){
          const id=key(issue);
          if(!incidents.has(id)){
            const item={type:last?'start':'observed',t:e.t,index,issue,partial:last===null};
            incidents.set(id,item);out.push(item);
          }
        }
        last=e;through=e.t;
      }
      if(sparse){last=null;incidents.clear();}
      through=m.end;
    }
    return out.reverse();
  }
  const speed=n=>n==null?'—':n===0?'0':n<.01?'< 0.01':n.toFixed(n>=100?0:n>=10?1:2);
  function geometry({list,from,to,width=700,small=false}){
    const W=Math.max(250,Math.floor(width)), H=small?180:226;
    const x0=39,x1=W-12,y0=13,y1=H-33;
    const total=Math.max(1,Math.round((minute(to)-minute(from))/60)+1);
    const dx=(x1-x0)/total, x=t=>x0+dx*((minute(t)-minute(from))/60+.5);
    let high=.01;
    for(const m of list)high=Math.max(high,8e-6*Math.max(m.down??0,m.up??0));
    const unit=10**Math.floor(Math.log10(high));
    const max=[1,2,2.5,4,5,8,10].map(v=>v*unit).find(v=>v>=high)||high;
    const y=v=>y1-8e-6*v/max*(y1-y0);
    const xy=n=>Number(n.toFixed(2));
    return {W,H,x0,x1,y0,y1,total,dx,x,max,y,xy};
  }
  function plot({list,from,to,width=700,small=false,chosen=-1},layout){
    const {W,H,x0,x1,y0,y1,total,dx,x,max,y,xy}=layout||geometry({list,from,to,width,small});
    let body='<svg viewBox="0 0 '+W+' '+H+'" class="plot" role="img" aria-label="蜂窝接口每分钟下行及上行峰值，单位 Mbps">'+
      '<defs><linearGradient id="'+(small?'s':'l')+'fade" x1="0" x2="0" y1="0" y2="1"><stop offset="0%" stop-color="#3eb59e" stop-opacity=".23"/><stop offset="100%" stop-color="#3eb59e" stop-opacity=".02"/></linearGradient></defs>';
    const fill=(a,b)=>b-a>=.1?'<rect x="'+xy(a)+'" y="'+y0+'" width="'+xy(b-a)+'" height="'+(y1-y0)+'" fill="#ecf2f3"/>':'';
    let start=x0;
    for(const m of list){
      if(m.down===null&&m.up===null)continue;
      body+=fill(start,x(m.t)-dx/2);start=x(m.t)+dx/2;
    }
    body+=fill(start,x1);
    for(let i=0;i<=4;i++){
      const h=y1-i*(y1-y0)/4,v=max*i/4;
      const label=+v.toPrecision(2);
      body+='<path d="M'+x0+' '+h+'H'+x1+'" stroke="#dce6e8" stroke-width="1"/><text x="'+(x0-7)+'" y="'+(h+4)+'" text-anchor="end">'+label+'</text>';
    }
    let count=Math.min(total-1,Math.max(2,Math.floor((W-x0-10)/(total>1440?112:78))));
    count=Math.max(1,Math.min(count,small?5:8));
    for(let i=0;i<=count;i++){
      const t=from+Math.round((total-1)*i/count)*60;
      body+='<text x="'+xy(x0+(x1-x0)*i/count)+'" y="'+(H-7)+'" text-anchor="'+(i===0?'start':i===count?'end':'middle')+'">'+stamp(t,total>1440,false)+'</text>';
    }
    for(const [key,color] of [['down','#158a77'],['up','#5587d3']]){
      let path=[],prev=0;
      function draw(){
        if(!path.length)return;
        const [a,b]=[path[0][0],path.at(-1)[0]];
        const p='M'+path.map(row=>row.join(' ')).join('L');
        if(key==='down'&&path.length>1)body+='<path d="'+p+'L'+b+' '+y1+'H'+a+'Z" fill="url(#'+(small?'s':'l')+'fade)"/>';
        body+='<path d="'+p+'" fill="none" stroke="'+color+'" stroke-linejoin="round" stroke-linecap="round" stroke-width="'+(total>=360?1.4:2.15)+'"/>';
        if(path.length===1||dx>=14)for(const [a,b] of path)body+='<circle cx="'+a+'" cy="'+b+'" r="2.75" fill="'+color+'"/>';
        path=[];
      }
      for(const m of list){
        if(m[key]==null||minute(m.t)-prev>60)draw();
        if(m[key]!=null)path.push([xy(x(m.t)),xy(y(m[key]))]);
        prev=minute(m.t);
      }
      draw();
    }
    for(const m of list)if(m.edges.some(e=>e.issues.some(i=>i.l>=2)))body+='<rect x="'+xy(x(m.t)-Math.max(1,dx*.42))+'" y="'+(y1+3)+'" width="'+xy(Math.max(2,dx*.84))+'" height="4" rx="1" fill="#e79836"/>';
    if(chosen>=0&&list[chosen]){
      const m=list[chosen],a=xy(x(m.t));
      body+='<path d="M'+a+' '+y0+'V'+y1+'" stroke="#415a61" stroke-dasharray="4 3"/>';
      if(m.down!=null)body+='<circle cx="'+a+'" cy="'+xy(y(m.down))+'" r="4.3" stroke="white" stroke-width="1.5" fill="#158a77"/>';
    }
    return body+'</svg>';
  }
  // The minute series is immutable for a given history response and span.
  // Only move the cursor when scrubbing. Drop this reference on history loss.
  const layers=new WeakMap();
  function forget(box){layers.delete(box);box.replaceChildren();}
  function track(box,model,chosen){
    const width=box.clientWidth;
    let v=layers.get(box);
    if(!v||v.model!==model||v.width!==width||v.svg!==box.firstElementChild){
      const input={...model,width},g=geometry(input);
      box.innerHTML=plot(input,g);
      const svg=box.firstElementChild;
      const shape=(tag,attrs)=>{
        const node=document.createElementNS('http://www.w3.org/2000/svg',tag);
        for(const [k,val] of Object.entries(attrs))node.setAttribute(k,val);
        svg.append(node);return node;
      };
      const line=shape('path',{stroke:'#415a61','stroke-dasharray':'4 3'});
      const dot=shape('circle',{r:4.3,stroke:'white','stroke-width':1.5,fill:'#158a77'});
      v={model,width,g,svg,line,dot,chosen:-1};layers.set(box,v);
    }
    if(v.chosen===chosen)return;
    const {g,line,dot}=v,m=model.list[chosen];
    v.chosen=chosen;
    line.setAttribute('visibility',m?'visible':'hidden');
    dot.setAttribute('visibility',m?.down!=null?'visible':'hidden');
    if(!m)return;
    const x=g.xy(g.x(m.t));
    line.setAttribute('d','M'+x+' '+g.y0+'V'+g.y1);
    if(m.down!=null){dot.setAttribute('cx',x);dot.setAttribute('cy',g.xy(g.y(m.down)));}
  }
  function nearest(model,ratio,width){
    if(!model.list.length)return -1;
    const p=Math.max(0,Math.min(1,(ratio*width-39)/Math.max(1,width-51)));
    const t=minute(model.from)+p*(minute(model.to)-minute(model.from)+60);
    let best=0;
    for(let i=1;i<model.list.length;i++){
      if(Math.abs(minute(model.list[i].t)+30-t)<Math.abs(minute(model.list[best].t)+30-t))best=i;
    }
    return best;
  }
  const api={stamp,minute,range,pick,changes,speed,plot,nearest,track,forget};
  if(typeof module==='object'&&module.exports)module.exports=api;else global.U60Time=api;
})(globalThis);
