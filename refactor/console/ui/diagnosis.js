'use strict';
// Evidence stays in three different clocks. An old event cannot open or close
// a live warning. Only the ledger's own grouping can assert a matched end.
(function(root){
  const int=n=>Number.isSafeInteger(n)&&n>=0;
  const compare=typeof module!=='undefined'?require('./compare'):U60Compare;
  const names=['AI 接口','Google','Telegram'];
  const targets={access:'访问受限',rate_limit:'收到限流响应',remote_error:'服务端或网关返回错误',
    redirect:'收到重定向',other_response:'收到其他响应',timeout:'请求超时',connect_tls:'连接或 TLS 失败',no_http:'没有 HTTP 响应'};
  const problems={
    both_failed:[3,'主备探测都失败','先核对该地网关和上游。'],
    probe_failed:[3,'当前路径探测失败','核对实际出口与另一条路径的读数。'],
    unverified:[2,'出口未核实','路径和实际出接口尚未对齐。'],
    stale:[2,'探测已过期','等待新的路径和探测读数。'],
    backup:[2,'备用正在承载','查看主路探测及最近切换。备用可达时不能推断业务中断。'],
    standby_failed:[2,'备用探测失败','当前主路仍可达，单独核对备用路径。'],
    standby_unknown:[1,'备用待核实','当前主路仍可达，等待备用探测。']
  };
  function analyze(state,m,episodes=[],flags=[]){
    const out=[],history=[];
    const add=(level,title,why,section,at)=>out.push({level,title,why,section,at:int(at)?at:null});
    const a=state?.sampled,h=state?.health,mesh=state?.mesh;
    const fresh=(n,k)=>int(n)&&int(state?.at)&&n<=state.at&&state.at-n<=k;
    if(!state?.permissions?.read||!fresh(a?.core,30)||!h||!mesh)
      return {level:2,title:'等待新的设备读数',rows:[{title:'状态未核实',why:'请等待同一轮设备读数。',section:'sources5'}],history:[],scope:null};
    if(!fresh(a.access,25)||h.access==='unknown')add(2,'接入状态待核实','先确认移动载波与地址读数的时间。','metrics',a.access);
    else if(h.access==='bad')add(3,h.link==='bad'?'移动接口载波断开':'移动地址异常','先核对本机接入，再判断目标请求为什么失败。','metrics',a.access);
    if(fresh(a.access,25)&&h.dns!=='ok')add(h.dns==='bad'?3:2,h.dns==='bad'?'本机 DNS 未监听':'DNS 监听待核实','监听只反映本机状态，未主动发起解析。','metrics',a.access);
    if(!fresh(a.routes,25))add(2,'三地路径读数已过期','等待最新的保护规则和出接口读数。','quality',null);
    else if(!mesh.protected||mesh.guards!==9)add(3,'三地路由保护待核实','未同时核实路由布局和 9 条保护规则，暂不判断主备状态。','quality',a.routes);
    else for(const [i,x] of mesh.sites.entries()){
      if(x.status==='primary'&&x.current&&x.path==='wg'&&x.wg==='ok'&&x.ts==='ok')continue;
      const p=Object.hasOwn(problems,x.status)?problems[x.status]:problems.unverified;
      add(p[0],(3+i)+'.1 '+p[1],p[2],'quality',a.routes);
    }
    if(h.listener!=='ok')add(h.listener==='bad'?3:2,h.listener==='bad'?'代理监听异常':'代理监听待核实','请核对本机监听和采集时间。单个目标的响应无法代替监听读数。','serviceLive',a.core);
    if(!h.capture.complete||!fresh(a.proxy,95)){
      const partial=h.capture.code==='partial'&&fresh(a.proxy,95);
      add(2,partial?'代理采集未读全':'代理采集待更新',partial?'先检查未读全的分项。采集不完整无法单独证明转发异常。':'等待同轮采集。不沿用旧连接的读数。','serviceLive',partial?a.proxy:null);
    }
    for(const [i,r] of h.services.entries()){
      const target=r.target;
      if(!Object.hasOwn(targets,target.code)||!fresh(target.at,300))continue;
      const failed=['timeout','connect_tls','no_http'].includes(target.code);
      const why=failed?(r.mixed?'同组近期有下行，目标请求仍未获响应。分开核对连接和请求。':'仅这次请求未获响应，查看目标和代理组各自的时间。'):
        '已收到 HTTP 响应。请查看该目标的访问条件和状态码。';
      add(failed||target.code==='remote_error'?2:1,names[i]+' · '+targets[target.code],why,'serviceLive',target.at);
    }
    if(!fresh(a.journal,29))add(2,'事件记录待更新','时间线过期，暂不从旧事件判断是否恢复。','timeline',null);
    if(!out.length&&flags.some(x=>x.l>=2))add(2,'设备仍有提醒','请查看采集项与时间线，现有证据不足以确定原因。','callouts',a.core);
    const active=out.sort((x,y)=>y.level-x.level);
    const scope=m&&fresh(a.history,120)&&m.to<=state.at&&state.at-m.last<=120?m:null;
    if(scope){
      if(!m.archived||m.invalid||!m.usable||!fresh(a.journal,29)){
        history.push({title:'事件配对暂停',why:'缺少可核实的时间线或归档，保留已观察到的路径和计数。',section:'review6'});
      }else{
        const events=m.sites.flatMap(z=>z.samples.map(e=>({...e,site:z.site}))).sort((x,y)=>y.at-x.at);
        const recent=events[0];
        if(recent)history.push({title:recent.site+'.1 '+(recent.to==='wg'?'最近核实回主':'最近核实转备'),
          why:(recent.seconds!==null?'转备至回主决定相隔 '+recent.seconds+' 秒。':'')+'采样与切换记录已配对，不能推算断网时长。',at:recent.at,minute:recent.minute});
        const unmatched=m.sites.reduce((n,z)=>n+(z.changes-z.verified)+(z.logged-z.verified),0);
        if(unmatched)history.push({title:'另有 '+unmatched+' 条变化或事件未配对',why:'未见唯一匹配，不能推断切换或恢复。',section:'review6'});
        const cap=episodes.findLast(e=>e.isCapture&&e.start>=m.from&&e.start<=m.last&&e.last<=m.last);
        if(cap)history.push({title:cap.closed!==null?'代理采集已恢复':cap.state==='open'?'代理采集未见恢复记录':'代理采集记录不连续',
          why:(cap.closed!==null?'同来源恢复读全，间隔 '+cap.elapsed+' 秒。':'仅按留存的同来源记录判断。')+'转发影响未知。',at:cap.start,event:cap.first});
      }
      const paired=compare.desktop(m);
      if(paired){
        for(const [i,r] of paired.rows.entries()){
          const bins=m.sites[i].bins;
          const seen=bins.filter(b=>b.type==='ts').length;
          const extra=seen-r.before-r.after;
          if(!extra)continue;
          const last=bins.findLast((b,k)=>{
            if(b.type!=='ts')return false;
            const other=bins[(k+30)%60];
            return k%30===29||b.part||!['wg','ts'].includes(other.type)||other.part;
          });
          history.push({title:r.site+'.1 有 '+extra+' 格含备用但未参与对照',
            why:'全段有 '+seen+' 格观测到备用。末格所在的一对或两段记录不齐的格不参与对照。',minute:last?.minute,section:'review6'});
        }
      }
      const d=m.drop,q=d.detail;
      if(d.all||q.missingMinutes)history.push({title:'WG 接口丢弃增量 '+d.all,
        why:'共享发送 '+q.sharedTx+'，方向未明 '+q.unresolved+'。'+(q.missingMinutes?'另有 '+q.missingMinutes+' 分钟计数不全。':'')+
          '与主路异常或备用同分钟的增量 '+q.coincident+'，时间重合无法证明因果。',section:'evidence'});
      if(!history.length)history.push({title:'所选记录中未发现已配对的切换',why:'统计仅覆盖已有记录，缺失分钟不作推断。',section:'review6'});
    }else history.push({title:'等待分钟记录',why:'当前仅显示可核实的实时读数。',section:'review6'});
    const observed=h.services.filter(v=>fresh(v.target.at,300)&&
      !['expired','invalid','missing','unverified'].includes(v.target.code));
    const latest=observed.length?Math.max(...observed.map(v=>v.target.at)):null;
    const levels=[
      {label:'移动接入',value:'地址已确认，DNS 已监听',at:a.access},
      {label:'三地互联',value:'3 条主路、3 条备用通过，9 条保护已核实',at:a.routes},
      {label:'代理采集',value:h.capture.code==='recovered'?'补读后五项完整':'五项读全',at:a.proxy},
      {label:'目标请求',value:latest===null?'近 5 分钟无实测结果':'近 5 分钟有 '+observed.length+' 个目标的请求结果',at:latest}
    ];
    return {level:active[0]?.level??0,basis:active.length?[]:levels,title:active[0]?.title||'接入、代理采集和三地主备探测正常',
      rows:active,history,scope:scope?{hours:m.hour,minutes:m.available,total:m.total,last:m.last}:null};
  }
  function mount({box,stamp,go}){
    let cache='',targets=[];
    const el=(tag,t,c)=>{const e=document.createElement(tag);if(c)e.className=c;if(t!=null)e.textContent=t;return e;};
    const link=(v,title)=>{
      const btn=el('button',title+' ↗','text');
      btn.type='button';btn.dataset.why=String(targets.push(v)-1);return btn;
    };
    box.addEventListener('click',e=>{
      const b=e.target.closest('button[data-why]');
      if(b&&box.contains(b)&&targets[b.dataset.why])go(targets[b.dataset.why]);
    });
    const row=v=>{
      const x=el('div',null,'q8-row');
      x.append(el('b',v.title),el('span',v.why));
      const nav=el('div',null,'q8-nav');
      if(int(v.at))nav.append(el('time',stamp(v.at,true)));
      nav.append(link(v,v.event?'事件详情':int(v.minute)?'回放分钟':v.section==='evidence'?'计数依据':'查看读数'));
      x.append(nav);return x;
    };
    return {
      clear(){cache='';targets=[];box.replaceChildren();box.hidden=true;},
      draw(summary){
        const sig=JSON.stringify(summary);
        if(cache===sig)return;
        const expanded=box.querySelector('details')?.open??false,focus=box.contains(document.activeElement)?document.activeElement:null;
        cache=sig;targets=[];box.dataset.level=String(summary.level);
        const d=el('details'),head=el('summary'),first=summary.rows[0];
        head.append(el('b','故障分析'),el('span',summary.title+(summary.rows.length>1?' 等 '+summary.rows.length+' 项':'')),el('i'));
        d.append(head);
        const live=el('section'),past=el('section'),s=summary.scope;
        live.append(el('h3','当前读数'));
        if(!first){
          const list=el('dl',null,'q8-basis');
          for(const v of summary.basis){
            const entry=el('div'),label=el('dt',v.label),value=el('dd');
            value.append(el('span',v.value));
            if(int(v.at))value.append(el('time',stamp(v.at)));
            entry.append(label,value);list.append(entry);
          }
          live.append(list,el('p','各项时间取自各自的读数。代理采集和监听正常时，仍需单独核实目标响应。'));
        }
        for(const v of summary.rows)live.append(row(v));
        if(!first){
          const nav=el('div',null,'q8-nav');
          nav.append(link({section:'serviceLive'},'查看业务健康'),link({section:'quality'},'分站读数'));
          live.append(nav);
        }
        past.append(el('h3',s?'近 '+s.hours+' 小时 · 有记录 '+s.minutes+' / '+s.total+' 分钟':'历史线索'));
        if(s)past.append(el('p','截至 '+stamp(s.last,true)+'，时段跟随下方线路回顾。'));
        for(const v of summary.history)past.append(row(v));
        const body=el('div',null,'q8-body');body.append(live,past);d.append(body);
        d.open=expanded||(!box.childElementCount&&summary.level===3);
        box.replaceChildren(d);box.hidden=false;
        if(focus){
          const same=Array.from(d.querySelectorAll('button')).find(b=>b.dataset.why===focus.dataset.why&&b.textContent===focus.textContent);
          (same||head).focus({preventScroll:true});
        }
      }
    };
  }
  const api={analyze,mount};
  if(typeof module!=='undefined')module.exports=api;else root.U60Diagnosis=api;
})(globalThis);
