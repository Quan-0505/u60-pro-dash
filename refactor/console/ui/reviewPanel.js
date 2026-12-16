'use strict';
(function(root){
  const node=typeof module!=='undefined';
  const T=node?require('./chart'):root.U60Time;
  const U=node?require('./review'):root.U60Review;
  const stamp=(t,sec=false)=>T.stamp(t,true,sec);
  const kind={wg:'主线 WG',ts:'见备用 TS',gap:'待核实',empty:'无记录'};
  const tick=(t,s)=>'<time>'+stamp(t,s)+'</time>';
  const path=v=>v==='ts'?'TS':'WG';
  // Markup is derived exclusively from numeric timestamps/counters and local
  // enum labels. Nothing from a free-text field is interpolated.
  function button(t,label,plain){
    return !plain&&Number.isSafeInteger(t)?'<button type="button" class="text" data-r6-at="'+t+'">'+label+' ↗</button>':label;
  }
  function track(m,s,plain){
    const valid=s.bins.map(b=>b.minute!=null);
    let cursor=s.bins.findLastIndex(b=>b.type==='ts');
    if(cursor<0)cursor=valid.lastIndexOf(true);
    const cells=s.bins.map((b,i)=>{
      const t=m.from+i*m.hour*60,until=Math.min(m.to,t+m.hour*60-1);
      const desc=s.site+'.1　'+stamp(t)+' – '+stamp(until)+'　'+kind[b.type]+(b.part?'，记录不完整':'')+
        '，'+b.count+' / '+m.hour+' 分钟'+(b.minute!==null?'　查看 '+stamp(b.minute)+' 的采样':'');
      const tag=plain||!valid[i]?'span':'button';
      const key=tag==='button'?' tabindex="'+(i===cursor?'0':'-1')+'" data-r6-at="'+b.minute+'" aria-label="'+desc+'"':'';
      return '<'+tag+' class="r6-cell r6-'+b.type+(b.part?' r6-part':'')+'" data-bin="'+i+'" title="'+desc+'"'+key+'></'+tag+'>';
    }).join('');
    const note=s.verified?'核对到 '+s.verified+' 次切换':s.changes||s.logged?'有待核记录':s.backup?'见备用采样':s.bins.some(b=>b.type==='wg')?'仅见主线':'待核实';
    return '<div class="r6-row"><b>'+s.site+'.1</b><div class="r6-track" role="group" aria-label="'+s.site+'.1 线路分布" data-r6-site="'+s.site+'">'+cells+
      '</div><span class="'+(s.backup?'r6-warm':'')+'">'+note+'</span></div>';
  }
  function pathCard(m,plain){
    const rows=m.sites.flatMap(s=>s.samples.map(q=>({...q,site:s.site}))).sort((a,b)=>a.at-b.at).slice(-4);
    const sum=k=>m.sites.reduce((n,s)=>n+s[k],0);
    const count=sum('verified'),changes=sum('changes'),logged=sum('logged'),trips=sum('trips');
    const mismatches=changes>count||logged>count;
    const uncertain=m.sites.filter(s=>s.backup&&(!s.verified||s.tail!=='wg'||s.trips*2!==s.verified));
    const notice=[];
    if(!m.hasLog)notice.push('事件记录暂不可用。');
    else if(!m.usable)notice.push('采集或归档待核实，暂不做跨来源配对。');
    if(mismatches)notice.push('待核对的分钟变化 '+(changes-count)+' 条，选路事件 '+(logged-count)+' 条。');
    for(const s of uncertain)notice.push(s.site+'.1 见备用采样，'+(s.tail==='ts'?'末次仍为备用。':'部分切换缺少完整记录。'));
    const title=count?'核对到 '+count+' 次切换'+(trips?'，含 '+trips+' 次切出后返回':''):
      mismatches||uncertain.length||!m.usable?'切换记录待核对':'已有采样未见切换';
    const notes=rows.map(q=>'<div class="r6-event"><b>'+q.site+'.1</b>'+tick(q.at,true)+
      '<span>'+path(q.from)+' → '+path(q.to)+'</span>'+button(q.minute,'采样 '+T.stamp(q.observed,false,true),plain)+'</div>'+
      (q.seconds!==null?'<div class="r6-duration">两条选路记录相隔 <b>'+q.seconds+' 秒</b>，不能据此推算断网时长。</div>':'')).join('');
    const unpaired=m.sites.filter(s=>s.latestEdge&&s.changes>s.verified).map(s=>
      button(s.latestEdge,'查看 '+s.site+'.1 最近变化',plain)).join('　');
    return '<section class="r6-box"><h3>'+title+'</h3>'+notes+
      (notice.length?'<p class="r6-warm">'+notice.join('')+'</p>':'')+unpaired+
      '<p class="r6-note">'+(count>rows.length?'展示最近 4 条。':'')+'按站点和方向核对选路事件与随后 20 秒内的分钟采样。缺少前后记录时不推算时长。</p></section>';
  }
  function counterCard(m,plain){
    const d=m.drop;
    const parts=[['疑似 E5',d.e5,'#416ba4'],['疑似 F50',d.f50,'#8870b7'],['未归因',d.unpaired,'#afbfc7']];
    let pos=0;
    const bars=parts.map(([,n,c])=>{
      const w=d.all?n/d.all*100:0,left=pos;pos+=w;
      return '<rect x="'+left+'" width="'+w+'" height="8" fill="'+c+'"/>';
    }).join('');
    const labels=parts.map(([k,n],i)=>'<span><i class="r6-d'+i+'"></i>'+k+' <b>'+n+'</b></span>').join('');
    const links=[];
    if(d.last)links.push(button(d.last.minute,'最近疑似重试 '+stamp(d.last.at),plain));
    if(d.lastUnpaired)links.push(button(d.lastUnpaired,'最近未归因 '+stamp(d.lastUnpaired),plain));
    return '<section class="r6-box"><h3>WG 接口丢弃增量 <b>'+d.all+'</b></h3>'+
      '<svg class="r6-bar" aria-hidden="true" viewBox="0 0 100 8" preserveAspectRatio="none">'+bars+'</svg>'+
      '<div class="r6-key">'+labels+'</div><div class="r6-links">'+links.join('')+'</div>'+
      (!m.hasPeers?'<p class="r6-warm">对端记录暂不可用。</p>':'')+
      '<p class="r6-note">合计两个接口的收发计数。仅在共享接口发送增量、对端重试特征和事件记录相符时标记疑似来源。无法证明逐包归属或设备开关机。</p></section>';
  }
  const A=node?require('./attribution'):root.U60Attribution;
  function detail(m,plain){
    const d=m.drop.detail;
    if(!d)return '';
    const chips=[['共享发送',d.sharedTx],['共享接收',d.sharedRx],['3.1 / 4.1 收发',d.primaryTx+d.primaryRx],['方向待核实',d.unresolved]];
    const summary=chips.map(([name,value])=>'<span>'+name+' <b>'+value+'</b></span>').join('');
    const rows=d.rows.map(x=>'<li><span>'+A.labels[x.kind]+'</span><b>'+x.count+'</b>'+
      button(x.minute,'最近 '+stamp(x.at??x.minute),plain)+'</li>').join('');
    return '<details class="r65"><summary><strong>丢弃计数依据</strong>'+summary+'</summary>'+
      '<div class="r65-wrap"><ul>'+rows+'</ul><div class="r65-help">'+
      (d.from?'<p>对端采集从 '+stamp(d.from,true)+' 起可查。</p>':'')+
      (d.missingMinutes?'<p class="r6-warm">'+d.missingMinutes+' 个分钟缺少接口增量，未按零计算。</p>':'')+
      '<p>在有记录的分钟内，'+d.coincident+' 次增量与备用承载或主路异常出现在同一分钟。时间重合无法证明因果。</p>'+
      '<p>共享接口还承载 5.1。方向明确时也不能仅凭这个数字判断站点丢包。重试只计入共享发送一次。</p></div></div></details>';
  }
  function body(m,plain=false){
    if(!m)return '<p class="empty">缺少可核实的分钟记录，暂无法回顾线路。</p>';
    const warnings=[];
    if(m.invalid)warnings.push('归档中有 '+m.invalid+' 份异常数据');
    if(m.peerGaps)warnings.push('对端采样间断 '+m.peerGaps+' 次');
    if(m.evicted)warnings.push('部分早期事件已移出');
    if(!m.archived)warnings.push('持久归档待核实');
    if(m.to-m.last>25)warnings.push('末次采样距归档时间超过 25 秒');
    if(m.sites.some(s=>s.bins.some(b=>b.part)))warnings.push('斜纹标出记录不全或连续性待核实的区间');
    const legend=Object.entries(kind).map(([k,name])=>'<span><i class="r6-'+k+'"></i>'+name+'</span>').join('');
    const tracks=m.sites.map(s=>track(m,s,plain)).join('');
    const mid=m.from+m.hour*1800;
    return '<div class="r6-top"><div class="r6-coverage"><strong>'+m.available+' / '+m.total+' 分钟有记录</strong><span>'+stamp(m.first,true)+' – '+stamp(m.last,true)+'</span></div><div class="r6-key">'+legend+'</div></div>'+
      '<div class="r6-lines">'+tracks+'<div class="r6-axis"><span>'+stamp(m.from)+'</span><span>'+stamp(mid)+'</span><span>'+stamp(m.to)+'</span></div></div>'+
      '<div class="r6-guide"><span>每格 '+m.hour+' 分钟。'+(plain?'':'点击色块可回放，优先定位备用采样。')+'</span>'+
      (warnings.length?'<span class="r6-warm">'+warnings.join('。')+'。</span>':'')+'</div>'+
      '<div class="r6-pair">'+pathCard(m,plain)+counterCard(m,plain)+'</div>'+detail(m,plain);
  }
  function mount({$,openMinute,onWindow}){
    let source=null,hour=24,model=null;
    const area=$('reviewBody'),menu=Array.from($('review6').querySelectorAll('[data-r6-hour]'));
    function draw(){
      for(const b of menu)b.setAttribute('aria-pressed',String(Number(b.dataset.r6Hour)===hour));
      model=U.compile(source,hour);
      const html=body(model);
      if(area._rendered===html)return;
      const focused=area.contains(document.activeElement)?document.activeElement:null;
      const site=focused?.closest('[data-r6-site]')?.dataset.r6Site,at=focused?.dataset.r6At;
      const open=area.querySelector('.r65')?.open,wasSummary=focused?.tagName==='SUMMARY';
      area.innerHTML=html;area._rendered=html;
      if(model){
        const compare=document.createElement('section');
        U60Compare.paint(compare,U60Compare.desktop(model));
        area.querySelector('.r6-pair').before(compare);
      }
      if(open&&area.querySelector('.r65'))area.querySelector('.r65').open=true;
      if(wasSummary&&area.querySelector('.r65 summary')){area.querySelector('.r65 summary').focus({preventScroll:true});return;}
      if(focused){
        const root=site?area.querySelector('[data-r6-site="'+site+'"]'):area;
        const next=root?.querySelector('[data-r6-at="'+at+'"]')||root?.querySelector('button[tabindex="0"]')||menu.find(b=>Number(b.dataset.r6Hour)===hour);
        if(site&&next.dataset.bin)selectCell(next);
        next.focus({preventScroll:true});
      }
    }
    function selectCell(b){
      for(const e of b.parentElement.querySelectorAll('button'))e.tabIndex=b===e?0:-1;
    }
    for(const b of menu)b.onclick=()=>{hour=Number(b.dataset.r6Hour);draw();onWindow?.();};
    area.onclick=e=>{
      const b=e.target.closest('button[data-r6-at]');
      if(b&&source)openMinute(Number(b.dataset.r6At));
    };
    area.onkeydown=e=>{
      const b=e.target.closest('button[data-bin]');
      if(!b||!['ArrowLeft','ArrowRight','Home','End'].includes(e.key))return;
      e.preventDefault();
      const cells=Array.from(b.parentElement.querySelectorAll('button'));
      const i=e.key==='Home'?0:e.key==='End'?cells.length-1:cells.indexOf(b)+(e.key==='ArrowLeft'?-1:1);
      if(cells[i]){selectCell(cells[i]);cells[i].focus();}
    };
    return {
      update(next){
        if(source&&Object.keys(next).every(k=>next[k]===source[k]))return;
        source=next;draw();
      },
      model:()=>model,
      clear(){source=model=null;area.textContent='';area._rendered=null;$('back6').hidden=true;}
    };
  }
  const api={mount,body};
  if(node)module.exports=api;else root.U60ReviewPanel=api;
})(globalThis);
