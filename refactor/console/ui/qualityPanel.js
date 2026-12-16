'use strict';
// All controls are local. Only the supplied callback may move to a replay.
(function(root){
  const Q=root.U60Quality,T=root.U60Time;
  const clock=t=>T.stamp(t,true,false),hm=t=>T.stamp(t,false,false);
  const asInput=t=>new Date((t+28800)*1000).toISOString().slice(0,16);
  const num=new Intl.NumberFormat('zh-CN');
  const format=n=>n==null?'—':num.format(n);
  const pct=x=>x==null?'—':x===0?'0%':x<.001?'<0.001%':x.toFixed(3)+'%';
  const signal=(n,s='')=>n==null?'—':n+s;
  const rate=n=>n==null?'—':T.speed(n*8e-6);
  const fraction=x=>format(x.retries)+' / '+format(x.sent);
  function difference(v){
    if(v==null)return '暂无可比数据';
    if(!v)return '持平';
    return Math.abs(v)<.001?(v>0?'升':'降')+'不足 0.001 个百分点':(v>0?'+':'−')+Math.abs(v).toFixed(3)+' 个百分点';
  }
  function el(tag,cls='',text){
    const node=document.createElement(tag);
    if(cls)node.className=cls;
    if(text!=null)node.textContent=text;
    return node;
  }
  function svg(parent,tag,values,label){
    const x=document.createElementNS('http://www.w3.org/2000/svg',tag);
    for(const [k,v] of Object.entries(values))x.setAttribute(k,v);
    if(label!=null)x.textContent=label;
    parent.append(x);return x;
  }
  function explain(x){
    return clock(x.t)+'　'+(x.reason?Q.reasons[x.reason]:pct(x.pct)+'　重传 / 发送 '+fraction(x)+' 段');
  }
  function paintPlot(canvas,m){
    const series=[...m.pairs.map(v=>[v.a,v.ok]).reverse(),[m.center,true],...m.pairs.map(v=>[v.b,v.ok])];
    const max=Math.max(.001,...series.map(([x])=>x.pct||0));
    const unit=10**Math.floor(Math.log10(max));
    const top=([1,1.5,2,2.5,3,4,5,6,7,8,9,10].find(v=>v*unit>=max)||10)*unit;
    const w=Math.max(220,canvas.clientWidth),x0=w<380?40:49,x1=w-3,dx=(x1-x0)/series.length;
    const y=118,high=104,middle=(x0+x1)/2;
    canvas.setAttribute('viewBox','0 0 '+w+' 148');
    canvas.replaceChildren();
    const pattern=svg(svg(canvas,'defs',{}),'pattern',{id:'q9hatch',width:6,height:6,patternUnits:'userSpaceOnUse'});
    svg(pattern,'path',{d:'M0 6L6 0',stroke:'#bfcccf','stroke-width':1.4});
    for(let i=0;i<=2;i++){
      const pos=y-high*i/2;
      svg(canvas,'line',{x1:x0,x2:x1,y1:pos,y2:pos,stroke:'#dde7e8'});
      const v=Number((top*i/2).toPrecision(4));
      svg(canvas,'text',{x:x0-7,y:pos+4,'text-anchor':'end'},v+'%');
    }
    const bar=Math.min(33,dx*.72);
    for(const [i,[x,paired]] of series.entries()){
      const center=i===m.size,c=x0+(i+.5)*dx;
      if(center)svg(canvas,'line',{x1:c,x2:c,y1:5,y2:y+4,stroke:'#a55e16','stroke-dasharray':'3 3'});
      const h=x.reason?high:Math.max(x.pct?2:1,high*x.pct/top);
      const color=x.reason?'url(#q9hatch)':center?'#b06519':i<m.size?'#477bb1':'#11816c';
      svg(canvas,'rect',{x:c-bar/2,y:y-h,width:bar,height:h,fill:color,rx:Math.min(bar*.15,2),opacity:paired||x.reason?1:.32});
      if(!paired)svg(canvas,'line',{x1:c-bar/2,x2:c+bar/2,y1:y+3,y2:y+3,stroke:'#8e9ca3','stroke-width':2});
    }
    for(const [x,i,align] of [[x0,0,'start'],[middle,m.size,'middle'],[x1,series.length-1,'end']]){
      svg(canvas,'text',{x,y:141,'text-anchor':align,class:i===m.size?'q9-accent':''},hm(series[i][0].t));
    }
    const rule=svg(canvas,'line',{x1:0,x2:0,y1:4,y2:y+3,stroke:'#375460',visibility:'hidden'});
    return event=>{
      if(!event){rule.setAttribute('visibility','hidden');return null;}
      const rect=canvas.getBoundingClientRect(),pixel=(event.clientX-rect.left)*w/rect.width;
      const i=Math.floor((pixel-x0)/dx);
      const inside=i>=0&&i<series.length;
      rule.setAttribute('visibility',inside?'visible':'hidden');
      if(!inside)return null;
      for(const k of ['x1','x2'])rule.setAttribute(k,x0+(i+.5)*dx);
      return series[i][0];
    };
  }
  function mount({box,openMinute,initial=null,size=10,hour=6,frozen=null}){
    const $=s=>box.querySelector('#q9-'+s);
    let model=null,source=null,pinned=initial,comparison=null,locate=null,dateDirty=false,plotWidth=0;
    const canvas=$('plot'),date=$('date');
    const message=s=>{$('msg').textContent=s;$('msg').hidden=!s;};
    const inBounds=t=>model&&Number.isSafeInteger(t)&&t%60===0&&t>=model.start&&t<=model.stop;
    function choices(id,values,caption,select){
      for(const n of values){
        const b=el('button','',caption(n));b.type='button';b.value=n;
        b.onclick=()=>{if(model)select(n);};
        $(id).append(b);
      }
    }
    function active(id,n){
      for(const b of $(id).children)b.setAttribute('aria-pressed',String(+b.value===n));
    }
    choices('sizes',Q.sizes,n=>n,n=>{size=n;draw();});
    choices('hours',Q.hours,h=>h+' 小时',h=>{hour=h;rank();});
    function focus(t,move=false){
      // An expired old pin must not swallow a valid link from the replay.
      if(!model&&source&&t!==null){
        const prev=source;source=null;pinned=t;update(prev,true);
      }
      if(!model)return;
      if(t!==null&&!inBounds(t)){message('该时间超出当前记录范围。');return;}
      pinned=t;dateDirty=false;message('');draw();
      if(move)$('heading').focus({preventScroll:true});
    }
    function rank(){
      if(!model)return;
      const m=Q.rank(model,hour),target=$('rank');
      const old=target.contains(document.activeElement)?document.activeElement.dataset.at:null;
      active('hours',hour);target.replaceChildren();
      const brief=el('p','q9-note',clock(m.from)+' 至 '+clock(m.to)+' · 有效 '+m.eligible+' / '+m.minutes+' 分钟');
      target.append(brief);
      for(const [i,x] of m.picks.entries()){
        const b=el('button','q9-pick'),label=el('span','q9-period');
        b.type='button';b.dataset.at=x.t;
        b.setAttribute('aria-pressed',String(x.t===(pinned??model.latest(size))));
        const a=x.t-120,z=x.t+120;
        const sameDay=clock(a).slice(0,5)===clock(z).slice(0,5);
        label.append(el('b','',clock(a)+' – '+(sameDay?hm(z):clock(z))),el('small','',fraction(x)+' 段'));
        b.append(el('span','q9-index',String(i+1).padStart(2,'0')),label,el('b','q9-percent',pct(x.pct)));
        b.onclick=()=>{
          focus(x.t,true);
          if(box.querySelector('.q9-focus').getBoundingClientRect().top<0)$('heading').scrollIntoView({block:'start'});
        };
        target.append(b);
      }
      if(!m.picks.length)target.append(el('p','q9-quiet','未找到连续 5 个可用分钟且含重传的时段。'));
      if(old)(Array.from(target.querySelectorAll('button')).find(b=>b.dataset.at===old)||
        $('hours').querySelector('[aria-pressed=true]')).focus({preventScroll:true});
    }
    function totals(m){
      const summary=$('results');summary.replaceChildren();
      const card=(label,val,sub)=>{
        const cell=el('div');
        cell.append(el('span','',label),el('strong','',val),el('small','',sub));summary.append(cell);
      };
      for(const [label,x] of [['前段',m.before],['后段',m.after]]){
        card(label+'重传占比',pct(x?.pct),x?fraction(x)+' 段':'没有配对读数');
      }
      card('后段减前段',difference(m.delta),'可比 '+m.count+' / '+size+' 对');
      $('used').textContent='配对指标';
      $('before').textContent=hm(m.center.t-size*60)+' – '+hm(m.center.t-60);
      $('after').textContent=hm(m.center.t+60)+' – '+hm(m.center.t+size*60);
      const table=$('measures');table.replaceChildren();
      for(const [k,get] of [
        ['最低 RSRP',x=>signal(x.dbm,' dBm')],['最低 SINR',x=>signal(x.sinr,' dB')],
        ['下 / 上行峰值 · Mbps',x=>rate(x.down)+' / '+rate(x.up)],
        ['WG 丢弃 / 移动错误',x=>format(x.drops)+' / '+format(x.errors)],
        ['观测到备用路径',x=>signal(x.backup,' 分钟')]
      ]){
        const tr=el('tr'),th=el('th','',k);th.scope='row';
        tr.append(th,...[m.before,m.after].map(x=>el('td','',x?get(x):'—')));table.append(tr);
      }
      $('count').textContent='逐对核查 · 跳过 '+(m.size-m.count)+' 对 · 中心分钟不参与';
      if($('pairs').open)details();
    }
    function details(){
      const list=$('detail');list.replaceChildren();
      if(!comparison)return;
      const header=el('div','q9-pair q9-head');
      header.append(el('span','','间隔'),el('span','','前段 · 重传 / 发送'),el('span','','后段 · 重传 / 发送'));
      list.append(header);
      for(const p of comparison.pairs){
        const tr=el('div','q9-pair'+(p.ok?'':' q9-skip'));
        const key=el('div','',p.i+' 分');
        if(!p.ok)key.append(el('small','','跳过'));
        tr.append(key);
        for(const x of [p.a,p.b]){
          const cell=el('div');
          cell.append(el('b','',clock(x.t)),el('span','',x.reason?Q.reasons[x.reason]:fraction(x)+' · '+pct(x.pct)));
          tr.append(cell);
        }
        list.append(tr);
      }
    }
    $('pairs').ontoggle=()=>{if($('pairs').open)details();else $('detail').replaceChildren();};
    function graph(){
      if(!model||!comparison)return;
      locate=paintPlot(canvas,comparison);plotWidth=canvas.clientWidth;
      const x=comparison.center;
      $('tip').textContent=explain(x);
      for(const [name,v] of Object.entries({min:model.start/60,max:model.stop/60,now:x.t/60,text:explain(x)}))
        canvas.setAttribute('aria-value'+name,String(v));
    }
    function draw(){
      if(!model)return;
      active('sizes',size);
      const at=pinned??model.latest(size);
      comparison=Q.compare(model,at,size);
      if(!comparison){
        const prev=source,selected=pinned;
        clear();pinned=selected;$('missing').textContent='选定分钟已超出归档范围。 ';
        const reset=el('button','text','查看最新记录');
        reset.onclick=()=>{if(source===prev){pinned=source=null;update(prev,true);}};
        source=prev;$('missing').append(reset);return;
      }
      for(const b of $('rank').querySelectorAll('button'))b.setAttribute('aria-pressed',String(+b.dataset.at===at));
      date.min=asInput(model.start);date.max=asInput(model.stop);
      if(!dateDirty)date.value=asInput(at);
      $('position').textContent=pinned===null?'自动居中':'固定中心';
      $('auto').setAttribute('aria-pressed',String(pinned===null));
      $('prev').disabled=at<=model.start;$('next').disabled=at>=model.stop;
      $('replay').hidden=!openMinute;$('replay').disabled=!comparison.center.n;
      $('asof').textContent='归档读至 '+T.stamp(model.at,true)+'。时间均为北京时间。';
      graph();totals(comparison);
    }
    function update(h,archive){
      if(!h||archive!==true){clear();return;}
      if(source===h){if(model&&canvas.clientWidth!==plotWidth)graph();return;}
      const next=Q.index(Q.build(h,archive));
      if(!next){clear();return;}
      source=h;model=next;
      $('missing').hidden=true;$('ready').hidden=false;
      rank();draw();
    }
    function clear(){
      source=model=comparison=locate=null;
      pinned=null;dateDirty=false;
      date.value='';date.removeAttribute('min');date.removeAttribute('max');
      $('ready').hidden=true;$('missing').hidden=false;
      $('missing').textContent='暂时没有可核验的分钟归档，已隐藏之前的对照。';
      for(const id of ['rank','tip','results','detail','plot','measures','asof','before','after','count'])$(id).replaceChildren();
      for(const k of ['min','max','now','text'])canvas.removeAttribute('aria-value'+k);
      message('');
    }
    $('replay').onclick=()=>{if(openMinute&&comparison?.center.n)openMinute(comparison.center.t);};
    date.oninput=()=>{dateDirty=true;message('按回车或点“定位”查看输入的分钟。');};
    function applyDate(){
      if(!model)return;
      const ts=Date.parse(date.value+':00+08:00')/1000;
      if(!date.validity.valid||!inBounds(ts)||asInput(ts)!==date.value){
        message('请输入 '+clock(model.start)+' 至 '+clock(model.stop)+' 的北京时间。');return;
      }
      date.blur();focus(ts);
    }
    date.onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();applyDate();}};
    $('jump').onclick=applyDate;
    $('auto').onclick=()=>focus(null);
    function step(n){
      if(comparison)focus(Math.min(model.stop,Math.max(model.start,comparison.center.t+n*60)));
    }
    $('prev').onclick=()=>step(-1);$('next').onclick=()=>step(1);
    canvas.onkeydown=e=>{
      if(!model)return;
      const delta={ArrowLeft:-1,ArrowRight:1,ArrowDown:-1,ArrowUp:1,PageDown:-size,PageUp:size};
      if(Object.hasOwn(delta,e.key))step(delta[e.key]);
      else if(e.key==='Home'||e.key==='End')focus(e.key==='Home'?model.start:model.stop);
      else return;
      e.preventDefault();
    };
    canvas.onpointermove=e=>{
      if(comparison)$('tip').textContent=explain(locate(e)||comparison.center);
    };
    canvas.onpointerleave=()=>{if(comparison){locate(null);$('tip').textContent=explain(comparison.center);}};
    canvas.onclick=e=>{
      const x=locate?.(e);
      if(x&&inBounds(x.t))focus(x.t);
      else if(x)message('该分钟在现有记录范围以外。');
    };
    if(frozen){
      model=frozen;$('missing').hidden=true;$('ready').hidden=false;
      rank();draw();
      return {resize:graph,focus};
    }
    return {update,clear,resize:graph,focus};
  }
  root.U60QualityPanel={mount};
})(globalThis);
