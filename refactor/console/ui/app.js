'use strict';
(()=>{
  const $=id=>document.getElementById(id);
  const all=s=>Array.from(document.querySelectorAll(s));
  const T=window.U60Time, stamp=T.stamp;
  const esc=v=>String(v??'—').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  const label=(v,tone='')=>'<span class="badge '+tone+'">'+esc(v)+'</span>';
  const fmt=(v,d=0)=>v==null?'—':Number(v).toFixed(d);
  const secs=n=>n==null?'无新样本':n<60?n+' 秒前':n<3600?Math.floor(n/60)+' 分 '+n%60+' 秒前':Math.floor(n/3600)+' 小时前';
  const route=v=>({wg:'WireGuard',ts:'Tailscale',unknown:'未核实'})[v]||'未核实';
  const rate=n=>T.speed(n==null?null:n*8e-6);
  const svc=['AI 接口','Google','Telegram'];
  const siteLabels=['3.1','4.1','5.1'];
  let role='',view='live',latest=null,hist=null,span='1',model=null,chosen=-1,sessionClosed=false;
  let usageData=null,auditData=null,newBusiness=null,lastHist=0,notice='',polling=false,actionBusy=false;
  let wantLatest=true,connection=null;
  let armed=false,generation=0,again=false,clockTimer=null,readTimer=null;
  // Only browser work is suspended. The native session idle lock is independent.
  function suspend(){
    armed=again=false;generation++;
    clearInterval(clockTimer);clearInterval(readTimer);clearTimeout(redraw);
    if(sessionClosed)return;
    $('content').hidden=true;$('busy').hidden=false;
    $('busy').textContent='窗口已暂停，返回后将读取新状态。';
    $('title').textContent='等待新读数';$('fresh').textContent='已暂停';
    $('fresh').className='badge';$('stateDot').className='dot neutral';
  }
  function drain(){
    if(again&&armed&&!sessionClosed&&!document.hidden&&!polling&&!actionBusy){
      again=false;refresh(true);
    }
  }
  function resume(){
    if(document.hidden){suspend();return;}
    if(armed||sessionClosed)return;
    armed=true;
    if(lastGood&&(Date.now()-lastGood>26000||lastGood>Date.now()))staleUI();
    $('busy').textContent='正在读取设备，仅显示汇总数据。';
    $('fresh').textContent='更新中';
    readTimer=setInterval(()=>refresh(),12500);
    clockTimer=setInterval(tick,2000);
    again=true;drain();
  }
  let accessed=0,lastGood=0;
  const messages={
    sensor_gap:['接口样本不完整','设备接口或监听表缺少当前读数。'],
    core_stale:['网络核心样本过期','等待 M2 更新，期间无法核实 DNS 和移动地址。'],
    mesh_stale:['互联快照过期','三地当前路径和防泄漏规则需要重新核实。'],
    route_safety:['路由保护待核实','内核布局或防泄漏规则数与基线不一致，请先检查路由保护。'],
    site_unverified:['路径无法核实','路由、设备或探测时间未通过检查。'],
    peer_quiet:['主链路探测失败且握手较旧','可核对对端和传输路径，单凭握手时间无法确认对端离线。'],
    wg_loss:['WG 连续探测失败','主链路已达到连续失败阈值，请结合备用路径查看。'],
    wg_suspect:['WG 探测未通过','尚未达到连续 3 次的阈值，等待下一轮。'],
    ts_loss:['TS 探测未通过','请结合当前实际出接口判断影响范围。'],
    standby_stale:['TS 读数过期','缺少有效备用链路探测。'],
    dual_loss:['主备探测均未通过','两条路径的最近有效探测都失败，请核对该地网关与上游。'],
    backup_active:['备用链路承载','Tailscale 正在承载该地通信。'],
    mobile_link:['蜂窝接口载波断开','本机移动接口报告无载波，请查看注册状态和信号变化。'],
    address_unknown:['移动地址未确认','核心尚未确认 WAN 获得地址。'],
    dns_listener:['DNS 监听待核实','未确认本地 DNS 已绑定，外部解析仍需单独测试。'],
    weak_signal:['蜂窝信号偏弱','RSRP ≤ −112 dBm 或 SINR < 0 dB。仅作相关线索。'],
    interface_errors:['移动接口错误增加','本轮有新增接口错误，可核对相同时间的信号和重传。'],
    link_change:['移动接口载波发生变化','本轮有载波切换记录。'],
    tcp_retries:['本机 TCP 重传偏多','本轮发送至少 100 段，重传至少 10 段且占比 ≥ 10%。只统计设备的 TCP 栈。'],
    proxy_listener:['代理监听不完整','未同时发现本地代理和控制端口的有效 IPv4 监听。'],
    proxy_control:['代理读数不完整','在事件时间线核对各项采集结果，业务连通性需单独确认。'],
    proxy_stale:['代理快照过期','本轮无法确认控制器健康情况。'],
    service_auth:['收到认证要求','服务响应了请求，未校验账号、额度或应用功能。'],
    service_limit:['服务返回限流','收到 429，请稍后复测或检查服务配额。'],
    service_block:['服务返回访问限制','请求已得到 HTTP 响应，服务端或访问策略可能限制了请求。'],
    service_remote:['收到 5xx 响应','目标或中间网关返回服务错误，无法仅凭状态码区分来源。'],
    service_path:['业务测试未收到 HTTP 响应','需结合其他服务、代理监听和移动网络判断原因。'],
    service_mixed:['业务证据不一致','测试请求未收到响应，但近期有同类连接流量增长。'],
    service_response:['服务响应与预期不同','已收到响应，请查看具体 HTTP 状态。'],
    multi_path:['多个业务探测失败','当前无法区分服务路径、出口或代理问题。'],
    upstream_possible:['多条独立路径同时异常','移动接口有地址，三地主备与多个外部请求同时失败。上游可能异常，尚不能归因运营商。'],
    proxy_possible:['代理链路需要排查','多个服务请求失败，并伴随本机代理异常。'],
    sampler_legacy:['旧版采样脚本回写','发现已知旧版，请关闭旧 2333 页面，核对持锁进程和恢复资料。'],
    sampler_changed:['采样文件版本或权限异常','未自动覆盖，请保留现场并核对来源。'],
    sampler_lock:['采样器独占锁未确认','核对当前采样进程、文件及其实际内核锁。'],
    ledger_stale:['流量账本样本过期','原始采样超过 24 秒没有更新或读数缺失。'],
    installer_reverted:['旧安装逻辑已恢复','2333 的流量插件可能再次写入旧脚本。'],
    installer_changed:['插件版本变化','2333 配置与登记版本不一致，保留现有配置。'],
    config_drift:['受控配置发生变化','在管理与保护中核对变动文件，先确认是否为有意变更。'],
    ownership_unknown:['归属核验不完整','配置摘要或插件版本未能读全。'],
    clock_gap:['观测间隔异常','时间跳变或缺样，不能据此推断恢复。'],
    storage_gap:['归档未确认','部分历史可能没有持久保存，请检查可用空间与完整性。'],
    radio_unknown:['信号未读到','本轮没有可用的蜂窝测量值。'],
    counter_reset:['计数重新开始','有接口计数回退或缺样，相应区间未计算流量。']
  };
  const statusNames={managed:'登记版本',foreign:'其他版本',legacy:'旧版',unknown:'未核实',missing:'缺失',unsafe:'文件属性异常'};
  const files=['M1 活动清单','6060 进程','网络核心','小屏程序','M2 程序清单','M2 部署清单','M3 管理入口','M3 封存清单','会话管理入口','会话版本清单','互联程序','网络核验','TS 观察器','TS 策略','WG 切换入口','代理配置','代理管理脚本','2333 服务','网络配置','本机启动项','定时任务','插件启动项','6060 启动项','M2 启动项','管理隔离启动项'];
  const metric=(title,big,hint='')=>'<div class="metric"><span class="sub">'+esc(title)+'</span><b>'+esc(big)+'</b><small>'+esc(hint)+'</small></div>';
  const item=(title,value,note='')=>'<div class="item"><span>'+esc(title)+(note?'<small>'+esc(note)+'</small>':'')+'</span>'+value+'</div>';
  const icons=[
    'M4 20v-3m5 3v-7m5 7V9m5 11V4',
    'M4 6h5v5H4zM15 13h5v5h-5zM4 16h5v5H4zM9 8h8v5M9 18l6-2',
    'M2 12h5l3-8 4 16 3-8h5',
    'M12 3l8 3v6c0 4-4 7-8 9-4-2-8-5-8-9V6zM8 12l3 3 5-6'
  ];
  function stat(i,title,big,unit,tip){
    return '<article class="stat"><div class="rowhead">'+esc(title)+'<svg viewBox="0 0 24 24"><path d="'+icons[i]+'"/></svg></div>'+
      '<div class="val">'+esc(big)+'<small>'+esc(unit)+'</small></div><div class="muted">'+esc(tip)+'</div></article>';
  }
  function describe(v){
    const [title,tip]=messages[v.k]||['读数待核实','现有版本无法判断此状态。'];
    const scope=v.k.startsWith('service_')?svc[v.s-1]:v.s>=3?siteLabels[v.s-3]:'';
    return [(scope?scope+' · ':'')+title,tip];
  }
  const mark=(v,a='正常',b='未通过')=>'<span class="'+(v==='ok'?'ok':'caution')+'">'+esc(v==='ok'?a:v==='bad'?b:'未核实')+'</span>';
  const ownerOk=o=>o.single==='ok'&&o.raw_s!=null&&o.raw_s<=24&&o.sampler==='managed'&&o.installer==='managed'&&o.checked===21&&!o.drift;
  function setNotice(msg){
    notice=msg;
    $('notice').textContent=msg;
    $('notice').hidden=!msg;
  }
  function allowed(op){
    const p=window.U60State.permissions('desktop',role);
    return ['local','usage','audit','restrict'].includes(op)?p[op]===true:op==='probe'&&p.probe==='confirm';
  }
  function setRole(){
    const admin=role==='operator';
    $('role').textContent=admin?'管理会话':'只读会话';
    $('principal').innerHTML=label(admin?'SSH · 管理':'SSH · 只读',admin?'good':'info');
    $('usageBox').hidden=!admin;
    all('[data-op]').forEach(b=>{b.hidden=!allowed(b.id);b.disabled=actionBusy||b.hidden;});
  }
  function lockUI(){
    if(sessionClosed)return;
    sessionClosed=true;suspend();diagnosis.clear();tcp.clear();role='';log.clear();review.clear();
    peerData=peerLinks=previous=journal=stats=null;latest=hist=usageData=auditData=newBusiness=model=null;
    T.forget($('chart'));miniSource=shown=null;
    $('confirm')?.remove();$('desk')?.remove();
    $('locked').hidden=false;document.title='已锁定 · OpenU60';
  }
  window.u60Locked=lockUI;
  async function call(op,turn){
    if(sessionClosed)throw new Error('locked');
    let r;
    try{
      r=await fetch('/rpc/'+op,{method:'POST',headers:{'X-U60-Console':'4'},cache:'no-store'}).then(x=>x.json());
    }catch{throw new Error('offline');}
    if(sessionClosed||r.error==='locked'||r.locked){lockUI();throw new Error('locked');}
    if(turn!==undefined&&turn!==generation)return null;
    if(r.role){role=r.role==='operator'?'operator':'viewer';setRole();}
    if(r.error||r.data?.error)throw new Error(r.error||r.data.error);
    if(op==='frame'||op==='series')return r;
    return r.data;
  }
  const problems={offline:'加密通道不可用，请检查热点连接、受信任的主机密钥和设备版本。',stale:'采集时间已过期，暂时无法确认当前网络。',denied:'此会话没有该操作的权限。',busy:'另一个请求正在处理，请稍后再试。',history:'历史归档暂时不可读。',cooldown:'刚完成同类操作，请稍后再试。',local:'临时登录、业务读取或注销核验未通过，未确认新的业务结果。',usage:'账本正在更新或格式不匹配，请稍后重试。',audit:'未能完成设备核验。'};
  function warn(e){
    if(!sessionClosed)setNotice(problems[e.message]||'未能读到完整结果，请稍后刷新。');
  }
  let returnTo=null;
  const log=window.U60Log.mount({$,esc,say:messages,openMinute:(t,e)=>{returnTo=window.U60Log.key(e);jumpToMinute(t);},
    hasMinute:t=>Boolean(hist?.minutes.some(m=>T.minute(m.t)===T.minute(t))),
    countMinute:e=>P.countMinute(peerLinks,e),
    pathsAt:(a,b)=>window.U60Paths.context(hist,a,b),
    servicesPage(){change('live');$('serviceLive').scrollIntoView({block:'center'});}
  });
  $('logLink').onclick=()=>change('timeline');
  function minuteLink(){
    if(sessionClosed)return;
    const t=model?.list[chosen]?.t;
    const matches=t?log.at(t):[];
    const b=$('journalMinute');
    b.hidden=!matches.length;
    const cross=matches.some(e=>T.minute(e.t)!==T.minute(t));
    b.textContent=cross?'查看关联的 '+matches.length+' 条记录（含跨分钟采样）↗':'查看该分钟的 '+matches.length+' 条记录 ↗';
    if(!matches.length){b.onclick=null;return;}
    b.onclick=()=>{
      if(!matches.length||sessionClosed)return;
      const prior=matches.find(e=>window.U60Log.key(e)===returnTo);
      returnTo=null;
      change('timeline');log.show(prior||matches.find(e=>T.minute(e.t)!==T.minute(t))||matches[0]);$('logInfo').scrollIntoView({block:'nearest'});
    };
  }
  const P=window.U60Peers;
  let peerLinks=null;
  let peerData=null,peerHours=1,peerPage=0,peerSeen=0,anchor=null;
  const pageSize=7;
  const ki=k=>k?k+' 秒':'关闭';
  const peerBytes=b=>b<1024?b+' B':b<1048576?(b/1024).toFixed(1)+' KiB':
    b<1073741824?(b/1048576).toFixed(1)+' MiB':(b/1073741824).toFixed(2)+' GiB';
  const peerCell=(k,v)=>'<div><span class="sub">'+esc(k)+'</span><b>'+esc(v)+'</b></div>';
  const peerAge=v=>v.age===null?'暂无握手记录':secs(v.age);
  function missingPeers(){
    previous=peerData=peerLinks=null;peerSeen=0;
    if(sessionClosed)return;
    $('peerBody').hidden=true;$('peerMissing').hidden=false;
    $('peerMissing').textContent='对端记录暂不可用，已隐藏旧状态。三地路径仍可在实时概览中核对。';
    $('minute41').textContent=P.minute(null,model?.list[chosen]);minuteLink();
    $('toPeers').textContent='查看对端 ↗';
  }
  function renderPeers(){
    if(sessionClosed||!peerData)return;
    const n=peerData.now,s=n.s,c=peerData.controller;
    const approved=s.demand&&s.site_ok&&s.guard_ok&&c?.ok;
    $('peerBody').hidden=false;$('peerMissing').hidden=true;
    $('mode41').innerHTML=!s.demand?label('只观测','info'):approved?label('按需保活已启用','good'):
      label(!c?'未收到控制进程新读数':'保护条件待核实','warn');
    $('mobiles').innerHTML=['E5','F50'].map((name,i)=>{
      const p=s.peers[i],v=n.view[i];
      const target=v.state==='active'?25:v.state==='quiet'?600:null;
      const state={unknown:'保活值待核实',active:'近期有响应',grace:'观察中',quiet:'持续无响应'}[v.state];
      const tone=v.state==='active'?'good':v.state==='unknown'?'warn':'info';
      const strategy=!approved?'保持现值':!target?'暂不调整':target!==p.ka?'目标 '+ki(target):
        p.ka===600?'低频探测':'常规保活';
      return '<div class="peerTile"><div class="peerHead"><div><span class="sub">移动对端</span><h3>'+name+'</h3></div>'+
        label(state,tone)+'</div><div class="peerPair">'+peerCell('当前保活 · '+strategy,ki(p.ka))+
        peerCell('最近握手',peerAge(v))+peerCell('累计接收 / 发送',peerBytes(p.rx)+' / '+peerBytes(p.tx))+
        peerCell('最近认证活动',v.last_rx===null?'观测期内未见':secs(v.last_rx))+'</div></div>';
    }).join('');
    $('policy41').textContent='设备读数 '+stamp(s.at)+'。'+(s.demand?
      '已有近期握手或收到数据时使用 25 秒。持续无响应时使用 600 秒，保留主动访问和对端发起握手的能力。保活间隔不代表恢复时长。':
      '当前只读取对端计数，未启用自动调整。')+' 仅凭无响应无法判断是否关机。';
    $('guard41').textContent=(s.site_ok&&s.guard_ok?'主备与保护核验通过':'主备或保护条件待核实')+' · 独立于移动策略';
    peerLinks=P.align(peerData,hist);
    const a=P.aggregate(peerData,peerHours);
    $('peerMetrics').innerHTML=[
      metric('新增丢弃',a.drops,'发送 '+a.tx+' · 接收 '+a.rx),
      metric('疑似 E5',a.e5,'共享接口发送'),
      metric('疑似 F50',a.f50,'共享接口发送'),
      metric('未归因',a.unknown,a.gaps?'另有 '+a.gaps+' 处观测间断':'保留原始计数')
    ].join('');
    $('peerPeriod').textContent='观测范围　'+stamp(a.from,true)+' — '+stamp(s.at,true)+
       (n.checking?'　·　另有 1 次发送丢弃正在核对。':'　·　仅汇总观测到的变化。');
    const consistent=a.rows.reduce((k,e)=>k+(peerLinks.matches.has(e)?e.shared_tx+e.shared_rx+e.primary_tx+e.primary_rx:0),0);
    if(hist&&a.drops)$('peerPeriod').textContent+=' 与 M4 时间和计数相符 '+consistent+' 次。';
    $('toPeers').textContent=n.checking?'正在核对 1 次丢弃 ↗':'对端与保活 ↗';
    $('raw41').textContent=['wg-u60','wg_u60'].map((dev,i)=>dev+' 累计发送丢弃 '+s.stats[i].tx_drop+
      '，接收丢弃 '+s.stats[i].rx_drop+'，错误 '+s.stats[i].errors).join('。')+'。';
    const pages=Math.max(1,Math.ceil(a.rows.length/pageSize));
    if(anchor!=null){
      const i=a.rows.findIndex(x=>x.at===anchor);
      if(i>=0)peerPage=Math.floor(i/pageSize);
    }
    peerPage=Math.min(pages-1,peerPage);
    const slice=a.rows.slice(peerPage*pageSize,(peerPage+1)*pageSize);
    anchor=peerPage?slice[0]?.at:null;
    $('peerEvents').innerHTML=slice.length?slice.map(v=>{
      const jump=peerLinks.matches.get(v)??v.at;
      const shifted=T.minute(jump)!==T.minute(v.at);
      const has=hist?.minutes?.some(m=>T.minute(m.t)===T.minute(jump));
      const neutral=v.kind==='unknown'||v.kind==='gap';
      return '<div class="peerEvent"><time>'+stamp(v.at,true)+'</time>'+
        label(P.names[v.kind],neutral?'warn':'info')+'<div><b>'+esc(P.direction(v)||'无增量')+
        '</b><small>'+esc(P.hint(v))+'</small></div>'+
        (has?'<button class="text" data-time="'+jump+'" aria-label="回放 '+stamp(jump,true)+' 所在分钟">'+(shifted?'邻分钟':'回放')+' ↗</button>':
         '<small>暂无回放</small>')+'</div>';
    }).join(''):'<div class="empty">当前观测范围内没有已记录的丢弃或采样间断。</div>';
    $('peerPager').hidden=pages<=1;
    $('peerPage').textContent=(peerPage+1)+' / '+pages;
    $('peerPrev').disabled=peerPage===0;$('peerNext').disabled=peerPage+1>=pages;
  }
  function stepPeers(n){
    anchor=null;peerPage=Math.max(0,peerPage+n);renderPeers();
  }
  $('peerPrev').onclick=()=>stepPeers(-1);
  $('peerNext').onclick=()=>stepPeers(1);
  for(const b of all('[data-hours]'))b.onclick=()=>{
    peerHours=Number(b.dataset.hours);peerPage=0;anchor=null;
    for(const k of all('[data-hours]'))k.setAttribute('aria-pressed',String(k===b));
    renderPeers();
  };
  $('toPeers').onclick=()=>change('peers');
  $('peerEvents').onclick=e=>{
    const btn=e.target.closest('[data-time]');
    if(!btn||!hist||sessionClosed)return;
    jumpToMinute(Number(btn.dataset.time));
  };
  const review=window.U60ReviewPanel.mount({$,openMinute:t=>jumpToMinute(t,true),onWindow:()=>renderDiagnosis()});
  const tcp=window.U60QualityPanel.mount({box:$('tcp'),openMinute:t=>jumpToMinute(t,'tcp')});
  let origin='review6';
  const diagnosis=window.U60Diagnosis.mount({box:$('diagnosis'),stamp,go:v=>{
    if(sessionClosed||!latest||!lastGood)return;
    if(v.event){
      if(!journal?.events.some(x=>window.U60Log.key(x)===window.U60Log.key(v.event)))return;
      change('timeline');log.show(v.event);$('logInfo').scrollIntoView({block:'center'});return;
    }
    if(Number.isSafeInteger(v.minute)){jumpToMinute(v.minute,'diagnosis');return;}
    const detail=v.section==='evidence'?$('reviewBody').querySelector('.r65'):null;
    if(detail)detail.open=true;
    if(v.section==='timeline'||v.section==='sources5')change(v.section==='timeline'?'timeline':'manage');
    const dest=detail||$(v.section==='evidence'?'review6':v.section);
    if(!dest)return;
    if(!dest.hasAttribute('tabindex'))dest.tabIndex=-1;
    dest.focus({preventScroll:true});dest.scrollIntoView({block:'center'});
  }});
  function renderDiagnosis(state){
    if(!latest||!lastGood||sessionClosed)return;
    diagnosis.draw(window.U60Diagnosis.analyze(state||projection(),review.model(),log.episodes(),latest.issues));
  }
  $('back6').onclick=()=>{
    if(origin==='tcp'){
      change('tcp');
      const to=$('q9-ready').hidden?$('q9-missing'):$('q9-heading');
      to.focus({preventScroll:true});to.scrollIntoView({block:'center'});$('back6').hidden=true;return;
    }
    change('live');$(origin).focus({preventScroll:true});
    $(origin).scrollIntoView({block:'start'});$('back6').hidden=true;
  };
  function jumpToMinute(at,fromReview=false){
    if(!hist||sessionClosed)return;
    const h=['1','6','24','48'].find(k=>T.pick(hist,k).list.some(m=>T.minute(m.t)===T.minute(at)));
    if(!h){setNotice('该分钟的原始记录暂不可用，请刷新后重试。');return;}
    span=h;wantLatest=false;$('back6').hidden=!fromReview;
    origin=fromReview==='tcp'?'tcp':fromReview==='diagnosis'?'diagnosis':'review6';
    $('back6').textContent=origin==='tcp'?'← 返回重传对照':origin==='diagnosis'?'← 返回故障分析':'← 返回线路回顾';
    for(const b of all('[data-span]'))b.setAttribute('aria-pressed',String(b.dataset.span===h));
    change('replay');
    const idx=model.list.findIndex(m=>T.minute(m.t)===T.minute(at));
    if(idx>=0){choose(idx);$('moment').scrollIntoView({block:'center'});}
  };
  const panels=window.U60Panels.mount({$,esc,label,item,secs,stamp,peerBytes,svc,siteLabels,mark,route});
  let journal=null,previous=null,stats=null,deviceAt=0,received=0;
  function clock(t){
    if(!Number.isSafeInteger(t)||t<=deviceAt)return;
    deviceAt=t;received=performance.now();
  }
  function estimate(){
    return deviceAt+Math.floor(Math.max(0,performance.now()-received)/1000);
  }
  function projection(){
    return window.U60State.build({now:latest,journal,peers:peerData,previous,history:hist,stats,
      manual:newBusiness,role,at:estimate()});
  }
  function sameText(id,text){
    const node=$(id);
    if(node.textContent!==text)node.textContent=text;
  }
  function sameClass(id,value){
    const node=$(id);
    if(node.className!==value)node.className=value;
  }
  function sameHTML(id,html){
    const node=$(id);
    if(node._u8!==html){node.innerHTML=html;node._u8=html;}
  }
  function renderLive(light=false){
    const s=latest.sample,f=s.flow,o=s.owner;
    const {radio,device,traffic}=window.U60Protocol.observer(s);
    const r=radio.rsrp_dbm===null?null:radio;
    const state=projection(),{health,mesh}=state;
    const {online,ts}=mesh;
    const wg=mesh.sites.filter(v=>v.path==='wg'&&v.current).length;
    const flags=latest.issues.filter(i=>i.l>=2||['radio_unknown','standby_stale','counter_reset'].includes(i.k));
    const attention=latest.issues.some(i=>i.l>=2)||!latest.archive_ok||!mesh.protected||online!==3||
      health.access!=='ok'||health.dns!=='ok'||health.listener!=='ok'||health.capture.code==='partial';
    const stale=!lastGood||Date.now()-lastGood>26000;
    const owner=ownerOk(o);
    const prox=health.capture.complete&&health.listener==='ok';
    sameText('title',view==='live'?(stale?'当前状态待核实':attention?'网络观测有待核实项':wg===3?'三地主链路正常':online===3?'三地可达，备用链路承载中':'三地路径待核实'):view==='peers'?'对端与保活':view==='timeline'?'网络事件时间线':view==='tcp'?'重传对照':view==='replay'?'故障回放':'管理与保护');
    sameClass('stateDot','dot'+(stale?' neutral':attention?' alert':''));
    sameText('sampleAt',(stale?'上次读数 ':'采样于 ')+stamp(s.at,true));
    $('sampleAt').title=stale?'':[
      'CPU '+(device.cpu_percent==null?'—':fmt(device.cpu_percent)+'%'),
      '下行 '+rate(traffic.rx_bytes_per_second)+' Mbps',
      '上行 '+rate(traffic.tx_bytes_per_second)+' Mbps'
    ].join(' · ');
    sameClass('fresh','badge '+(stale||attention?'warn':'good'));
    sameText('fresh',stale?'读数已过期':attention?'需要关注':'已连接');
    sameHTML('stats',[
      stat(0,'蜂窝网络',r?r.generation+'G':'—',r?fmt(r.rsrp_dbm)+' dBm':'无信号读数',r?'SINR '+fmt(r.sinr_db,1)+' · RSRQ '+fmt(r.rsrq_db,1)+' dB':'等待有效测量'),
      stat(1,'站点探测',online+' / 3','通过','WG 通过 '+mesh.wg+' · TS 通过 '+ts),
      stat(2,'代理采集与监听',prox?'正常':'待核实','',health.capture.label+' · '+(health.listener==='ok'?'已监听':'监听待查')),
      stat(3,'文件归属',owner?'一致':'待核实','',o.checked+' 项配置 · '+(o.single==='ok'?'采样锁有效':'采样锁待确认'))
    ].join(''));
    sameHTML('callouts',flags.map(i=>{
      const [title,tip]=describe(i);
      return '<div class="hint '+(i.l===3?'high':'')+'"><strong>'+esc(title)+'</strong><span>'+esc(tip)+'</span></div>';
    }).join('')+(!latest.archive_ok?'<div class="hint">持久归档待核实，可能缺少部分历史。</div>':''));
    panels.render(state);
    review.update({history:hist,peers:peerData,links:peerLinks,journal,archive:latest.archive_ok});
    renderDiagnosis(state);
    if(peerData){
      const n=peerData.now;
      sameHTML('fixed41',[3,4,2].map((i,j)=>{
        const x=mesh.sites[j],ok=x.current&&x.path==='wg';
        return '<div class="fixedRow"><strong>'+siteLabels[j]+'</strong>'+
          label(ok?'WG 通过':x.current&&x.path==='ts'?'TS 承载':'待核实',ok?'good':'warn')+
          '<span>保活 '+ki(n.s.peers[i].ka)+'</span><span>握手 '+esc(secs(x.handshake))+'</span></div>';
      }).join(''));
    }
    const drops=f.wg3_4&&f.wg5?f.wg3_4.drops+f.wg5.drops:null;
    sameHTML('metrics',[
      metric('移动接口 · 载波',f.link==='ok'?'已连接':f.link==='bad'?'已断开':'未确认','WAN 地址'+(health.wan==='ok'?'已确认':'未确认')),
      metric('本地 DNS',health.dns==='ok'?'已监听':'待核实','未主动发起解析'),
      metric('设备 TCP · 重传 / 发送',fmt(f.retrans)+' / '+fmt(f.sent),'采样区间 '+fmt(f.elapsed)+' 秒'),
      metric('WG 接口 · 新增丢弃',fmt(drops),'不等于三地丢包数')
    ].join(''));
    if(!light){renderMini();renderManage();}
  }
  let miniSource=null,miniWidth=0,shown=null;
  function renderMini(){
    if(view!=='live')return;
    const width=$('miniChart').clientWidth;
    if(hist&&miniSource===hist&&miniWidth===width&&$('miniChart').firstChild)return;
    miniSource=hist;miniWidth=width;
    if(!hist?.minutes.length){
      $('miniChart').innerHTML='<p class="empty">等待历史记录</p>';
      $('rateWindow').textContent='暂无可用时段';$('trendTip').textContent='';return;
    }
    const recent=hist.minutes.slice(-60);
    const end=hist.at;
    const from=T.minute(Math.max(recent[0].t,end-3540));
    const list=recent.filter(v=>v.t>=from);
    if(!list.length){
      $('miniChart').innerHTML='<p class="empty">最近一小时缺少样本</p>';
      $('rateWindow').textContent='最近一小时';$('trendTip').textContent='';return;
    }
    $('rateWindow').textContent='Mbps · 最近 '+fmt(Math.max(1,(T.minute(end)-from)/60+1))+' 分钟';
    $('miniChart').innerHTML=T.plot({list,from,to:end,width,small:true});
    $('trendTip').textContent='下行峰值 '+rate(Math.max(...list.map(m=>m.down??0)))+' Mbps · 每分钟取样本峰值';
  }
  function renderManage(){
    const o=latest.sample.owner;
    $('ownerState').innerHTML=label(ownerOk(o)?'一致':'待核实',ownerOk(o)?'good':'warn');
    const check=(ok,a,b)=>label(ok?a:b,ok?'good':'warn');
    const op=role==='operator';
    $('permissions').innerHTML=item('实时状态、对端与 48 小时回放',label('可读取','good'))+
        item('完整性核验和用量汇总',label(op?'可执行':'已限制',op?'good':''))+
        item('业务检测与连接摘要',label(op?'可执行':'已限制',op?'good':''))+
        item('修改路由、代理节点或执行命令',label('未开放'));
    const drift=files.filter((_,i)=>(o.drift&(1<<i))!==0);
    $('ownership').innerHTML=[
      item('2333 流量插件',check(o.installer==='managed','写入已停用',statusNames[o.installer]),'最近检查 '+stamp(o.installer_at)),
      item('M1 采样脚本',check(o.sampler==='managed','版本一致',statusNames[o.sampler]),'脚本由 M1 统一维护'),
      item('实际采样进程',check(o.single==='ok'&&o.raw_s!=null&&o.raw_s<=24,'持锁并更新','待核实'),'账本更新于 '+secs(o.raw_s)),
      item('文件摘要',check(o.checked===21&&!o.drift,o.checked+' 项一致','待核实'),drift.length?drift.join('、'):'最近检查 '+stamp(o.checked_at))
    ].join('');
    $('auditTip').textContent=op?(auditData?'最近核验 '+stamp(auditData.at,true)+'。任何一项未确认时，先保留现场。':'通过设备本机核对 6060、2333、代理访问限制、完整版本清单和已有救援包。不执行恢复操作。'):'仅管理会话可以发起完整核验。只读会话仍可查看采样锁与文件摘要。';
    const labels={owner:'采样器归属',manifest:'25 项基线',active_set:'M1 活动版本',observer:'观测服务',web:'6060 入口',legacy:'2333 入口',panel:'代理面板拒绝匿名访问',backup:'小屏与网页救援包',autostart:'插件自启保留'};
    const volume=n=>n==null?'缺少记录':n>=1073741824?(n/1073741824).toFixed(2)+' GiB':(n/1048576).toFixed(1)+' MiB';
    $('usageResults').innerHTML=op&&usageData?usageData.days.map((d,i)=>
        ['down','up'].map((k,j)=>metric((i?'昨天':'今天')+(j?'上传':'下载'),volume(d.present?d[k]:null),d.day+' · 读取于 '+stamp(usageData.at))).join('')).join(''):'';
    $('auditResults').hidden=!op||!auditData;
    $('auditResults').innerHTML=op&&auditData?Object.entries(labels).map(([k,title])=>item(title,check(auditData[k]===true,'通过','未确认'))).join(''):'';
  }
  function eventRow(v){
    const text={start:'出现异常',observed:'首次观测即异常',recovery:'异常解除',uncertain:'后续证据不足',ended:'该证据不再出现',changed:'异常状态变化',switch:'路径切换',gap:'采样间隔异常'};
    const when=stamp(v.t,true);
    let info='',title=text[v.type];
    if(v.type==='gap')info='从 '+stamp(v.from,true)+' 到本次读数，不能确认期间状态。';
    else if(v.type==='switch')info=siteLabels[v.site-3]+' · '+route(v.from)+' → '+route(v.to);
    else{
      const [name,tip]=describe(v.issue);
      title+=' · '+name;
      info=v.from?('自 '+stamp(v.from,true)+' 观测到，'+(v.type==='recovery'?'本次已无同类异常。':'未推断故障已恢复。')):tip;
    }
    return '<button class="event" data-index="'+v.index+'"><span><strong>'+esc(title)+'</strong><small>'+esc(info)+'</small></span><time>'+esc(when)+'</time></button>';
  }
  function renderReplay(){
    if(!hist)return;
    if(model?.source===hist&&model.span===span){
      if(wantLatest)chosen=model.list.length-1;
      renderMoment();return;
    }
    const before=model?.list[chosen]?.t;
    model={...T.pick(hist,span),source:hist,span};
    const a=model.list;
    const prevIndex=before==null?-1:a.findIndex(m=>m.t===before);
    chosen=wantLatest||prevIndex<0?a.length-1:prevIndex;
    $('historyTitle').textContent=span==='day'?'昨日网络记录':'最近 '+span+' 小时';
    const events=T.changes(a,hist.minutes[hist.minutes.indexOf(a[0])-1]);
    const start=hist.minutes[0]?.t;
    const suffix=hist.invalid?'　'+hist.invalid+' 个归档未通过校验。':'';
    $('rangeText').textContent='归档读至 '+stamp(hist.at,true)+' · 已有 '+a.length+' 个分钟记录 · '+a.reduce((n,m)=>n+m.n,0)+' 个样本　最早可读 '+(start?stamp(start,true):'尚未采集')+suffix;
    $('eventCount').textContent=events.length+' 条';
    $('events').innerHTML=events.length?events.slice(0,300).map(eventRow).join('')+(events.length>300?'<div class="foot">仅列出最近 300 条，缩小时间范围可查看更早记录。</div>':''):
      '<div class="empty"><b>'+(a.length?'已采样时段内未记录异常或切换':'这个时段没有可用记录')+'</b>'+(a.length?'灰色时段没有有效速率样本，无法确认网络状态。':'切换时间范围后再看，历史不会向前补造。')+'</div>';
    $('cursor').max=Math.max(0,a.length-1);
    renderMoment();
  }
  function renderMoment(){
    const m=model?.list[chosen];
    minuteLink();
    $("minute41").textContent=P.minute(peerData,m,peerLinks);
    if(m)T.track($('chart'),model,chosen);
    else{
      T.forget($('chart'));
      $('chart').innerHTML='<div class="empty"><b>当前时段未采集</b>历史会随设备运行逐步积累，最多保留最近 48 小时。</div>';
    }
    $('cursor').disabled=!m;
    $('cursor').value=Math.max(0,chosen);
    $('prev').disabled=chosen<=0;
    $('next').disabled=chosen<0||chosen>=model.list.length-1;
    $('latest').disabled=$('tcpFrom').disabled=!m;
    if(shown===m&&m)return;
    shown=m;
    $('moment').textContent=m?stamp(m.t,true,false)+' · '+m.n+' 个样本':'分钟详情';
    $('record').innerHTML=m?'<div class="metrics">'+[
      metric('下行 / 上行峰值',rate(m.down)+' / '+rate(m.up),'Mbps'),
      metric('最低 RSRP / SINR',fmt(m.dbm)+' / '+fmt(m.sinr,1),'dBm / dB'),
      metric('本机重传 / 发送',fmt(m.retries)+' / '+fmt(m.sent),'TCP 段'),
      metric('WG 丢弃 / 移动错误',fmt(m.wg_drops)+' / '+fmt(m.errors),'接口计数增量')
    ].join('')+'</div>'+m.edges.map(e=>{
      const paths=e.paths.map((p,i)=>siteLabels[i]+' '+(p==='wg'?'WG':p==='ts'?'TS':'未知')).join('　');
      const codes=e.http?'<small>业务响应　'+esc(e.http.map((v,i)=>svc[i]+' '+(v||'无')).join(' · '))+'</small>':'';
      return '<div class="edge"><b>'+stamp(e.t)+'</b>　'+esc(paths)+'<br>'+codes+
        (e.issues.length?'<ul>'+e.issues.map(v=>'<li>'+esc(describe(v).join('。'))+'</li>').join('')+'</ul>':'<small>该次观测未记录异常</small>')+'</div>';
    }).join(''):'<div class="empty">无可回放的分钟</div>';
  }
  function clearHistory(){
    review.clear();tcp.clear();T.forget($('chart'));miniSource=shown=null;
    hist=stats=peerLinks=model=returnTo=null;lastHist=0;chosen=-1;wantLatest=true;
    $('replayData').hidden=true;$('replayMissing').hidden=false;
    for(const id of ['chart','record','events','minute41','miniChart'])$(id).textContent='';
  }
  function staleUI(){
    clearHistory();missingPeers();log.clear();diagnosis.clear();lastGood=0;
    previous=journal=newBusiness=usageData=auditData=null;deviceAt=0;
    $('stateDot').className='dot neutral';
    $('title').textContent='当前状态待核实';$('fresh').textContent='没有新读数';
    $('fresh').className='badge warn';
    $('sampleAt').title='';
    $('sampleAt').textContent=latest?'上次读数 '+stamp(latest.sample.at,true):'未确认设备';
    latest=null;connection=null;transfer(null);
    $('content').hidden=true;$('busy').hidden=false;
    $('busy').textContent='已隐藏过期状态，稍后将自动重试。';
  }
  function transfer(m){
    if(!m||![m.reports,m.wire,m.full,m.reused].every(n=>Number.isSafeInteger(n)&&n>=0)||!m.full){
      $('transfer6').textContent='暂无本次会话的传输统计。';return;
    }
    const saved=m.full-m.wire;
    $('transfer6').textContent='本次会话已读 '+m.reports+' 份报告，实际传输 '+peerBytes(m.wire)+
      '，逐份全文 '+peerBytes(m.full)+'。'+(saved>0?'少传 '+(100*saved/m.full).toFixed(1)+'%。':'首次读取建立基线。')+
      '统计范围为 SSH 内的状态数据，含增量帧头。';
  }
  async function refresh(force=false){
    if(sessionClosed||polling||actionBusy||!armed||document.hidden)return;
    const turn=generation;
    polling=true;$('refresh').disabled=true;
    try{
      const full=force||!hist||Date.now()-lastHist>59000||Date.now()<lastHist;
      const response=await call(full?'series':'frame',turn);
      if(turn!==generation||document.hidden||sessionClosed)return;
      const batch=window.U60Rounds.select(response.data,{
        prior:latest,estimate:lastGood?estimate():0,changed:connection!==response.connection
      });
      connection=response.connection;
      if(full&&!batch.requested)throw Error('history');
      // No await between the first state write and the last paint. Broken
      // optional reports lose their previous values immediately.
      if(batch.reset){
        clearHistory();previous=peerData=journal=newBusiness=usageData=auditData=null;
        peerSeen=deviceAt=0;anchor=null;peerPage=0;log.clear();
      }
      const s=batch.now.sample;
      if(newBusiness&&newBusiness.at<=s.at)newBusiness=null;
      latest=batch.now;lastGood=Date.now();clock(batch.at);
      if(force||['offline','stale','history'].some(k=>problems[k]===notice))setNotice('');
      if(batch.requested){
        if(batch.history){
          hist=batch.history;stats=window.U60Paths.changes(hist);lastHist=lastGood;
          $('replayMissing').hidden=true;$('replayData').hidden=false;
        }else{clearHistory();warn(new Error('history'));}
      }else if(hist&&(batch.at<hist.at||batch.at-hist.at>120))clearHistory();
      if(batch.peers){
        const d=batch.peers;
        if(peerData?.now?.s.at!==d.now.s.at||peerData?.now.count!==d.now.count)previous=peerData;
        peerData=d;peerSeen=Date.now();renderPeers();
      }else missingPeers();
      journal=batch.journal;
      if(journal)log.update(journal);else log.clear();
      // Resume with a measurable layout. Data was validated above; all draws
      // finish synchronously before the next paint, including error clearing.
      $('busy').hidden=true;$('content').hidden=false;
      if(view==='tcp')tcp.update(hist,latest.archive_ok);
      else if(!latest.archive_ok)tcp.clear();
      if(view==='replay'&&hist)renderReplay();
      minuteLink();transfer(response.meter);
      renderLive();
    }catch(e){if(!sessionClosed&&turn===generation&&!document.hidden){warn(e);staleUI();}}
    finally{polling=false;if(!sessionClosed)$('refresh').disabled=actionBusy;drain();}
  }
  function ask(title,msg,yes){
    return new Promise(resolve=>{
      const dialog=$('confirm');
      $('askTitle').textContent=title;$('askText').textContent=msg;$('yes').textContent=yes;
      dialog.returnValue='no';
      dialog.addEventListener('close',()=>resolve(dialog.returnValue==='yes'),{once:true});
      dialog.showModal();
    });
  }
  async function run(op){
    if(sessionClosed||!allowed(op)||actionBusy)return;
    if(op==='probe'&&!await ask('检测三个服务','将通过设备当前代理向 AI 接口、Google 和 Telegram 各发起一次 HTTPS 请求。使用近期缓存时不会重复请求。','开始检测'))return;
    if(op==='restrict'&&!await ask('降为只读会话','设备端将同时撤销此会话的核验和业务检测权限。重新获得权限需要关闭窗口并打开管理入口。','确认降权'))return;
    if(sessionClosed)return;
    if(!allowed(op)||actionBusy||polling){warn(new Error('busy'));return;}
    const button=$(op),old=button.textContent;
    actionBusy=true;setRole();$('refresh').disabled=true;button.textContent='处理中…';setNotice('');
    try{
      const data=await call(op);
      if(op==='restrict'){auditData=null;newBusiness=null;usageData=null;transfer(null);review.clear();}
      else if(op==='usage'){usageData=data;}
      else if(op==='audit'){auditData=data;}
      else {
        const s=latest.sample;
        if(!Number.isSafeInteger(data?.at)||!Number.isSafeInteger(data?.tick)||data.at<s.at||
            data.at>estimate()+25||Math.abs((s.at-data.at)-(s.tick-data.tick))>3)throw new Error('local');
        newBusiness=data;clock(data.at);
      }
      renderLive();
    }catch(e){warn(e);}
    finally{
      actionBusy=false;
      if(!sessionClosed){button.textContent=old;setRole();$('refresh').disabled=false;}drain();
    }
  }
  function change(page){
    view=page;
    for(const item of all('nav button')){
      const active=item.dataset.page===page;
      $(item.dataset.page).hidden=!active;
      if(active)item.setAttribute('aria-current','page');else item.removeAttribute('aria-current');
    }
    if(latest&&lastGood)renderLive();
    if(page==='peers'&&peerData)renderPeers();
    if(page==='timeline')log.draw();
    if(page==='tcp')tcp.update(hist,latest?.archive_ok);
    if(page==='replay'&&hist)renderReplay();
    // Navigating between archived views is local. Periodic reads, resume and
    // the Refresh button are the only triggers for a fresh archive here.
  }
  function choose(index){
    if(model?.list[index]){chosen=index;wantLatest=false;renderMoment();}
  }
  for(const b of all('[data-section]'))b.onclick=()=>{
    const target=b.dataset.section;
    change(target==='sources5'?'manage':['timeline','replay'].includes(target)?target:'live');
    $(target).scrollIntoView({block:'start'});
  };
  for(const b of all('nav button'))b.onclick=()=>change(b.dataset.page);
  for(const b of all('[data-span]'))b.onclick=()=>{
    span=b.dataset.span;wantLatest=true;
    all('[data-span]').forEach(t=>t.setAttribute('aria-pressed',String(b===t)));
    renderReplay();
  };
  for(const b of all('[data-op]'))b.onclick=()=>run(b.id);
  $('refresh').onclick=()=>refresh(true);
  $('tcpLink').onclick=()=>{change('tcp');$('tcp').scrollIntoView({block:'start'});};
  $('tcpFrom').onclick=()=>{
    const m=model?.list[chosen];
    if(!m||!hist||sessionClosed)return;
    change('tcp');tcp.focus(T.minute(m.t),true);
    $('tcp').scrollIntoView({block:'start'});
  };
  $('historyLink').onclick=()=>change('replay');
  $('lock').onclick=()=>{call('lock').catch(()=>{});lockUI();};
  $('cursor').oninput=e=>choose(Number(e.target.value));
  $('events').onclick=e=>{const b=e.target.closest('[data-index]');if(b)choose(Number(b.dataset.index));};
  $('chart').onclick=e=>{
    if(!model)return;
    const r=$('chart').getBoundingClientRect();
    choose(T.nearest(model,(e.clientX-r.left)/r.width,r.width));
  };
  $('prev').onclick=()=>choose(chosen-1);
  $('next').onclick=()=>choose(chosen+1);
  $('latest').onclick=()=>{choose(model.list.length-1);wantLatest=true;};
  let redraw;
  window.addEventListener('resize',()=>{
    clearTimeout(redraw);redraw=setTimeout(()=>{
      if(sessionClosed||!hist||!armed||document.hidden)return;
      if(view==='tcp')tcp.resize();else if(view==='replay'&&model)renderMoment();else if(view==='live')renderMini();
    },90);
  });
  for(const evt of ['pointerdown','keydown','wheel']){
    window.addEventListener(evt,e=>{
      if(e.isTrusted&&armed&&!document.hidden&&!sessionClosed&&Date.now()-accessed>10000){
        accessed=Date.now();call('touch').catch(()=>{});
      }
    },{passive:true});
  }
  function tick(){
    if(sessionClosed||document.hidden||!armed)return;
    log.expire();
    if(peerSeen&&(Date.now()-peerSeen>21000||estimate()-peerData.now.s.at>21))missingPeers();
    if(!lastGood)return;
    if(Date.now()-lastGood>30000||estimate()-latest.sample.at>30||Date.now()<lastGood){
      staleUI();setNotice(problems.stale);return;
    }
    if(hist&&estimate()-hist.at>120){clearHistory();renderMini();if(peerData)renderPeers();}
    if(journal&&(estimate()-journal.at>29||estimate()-journal.health.at>29)){journal=null;log.clear();}
    if(journal?.proxy&&estimate()-journal.proxy.at>95){
      journal={...journal,proxy:null};log.update(journal);
    }
    if(!polling&&!actionBusy&&latest)renderLive(true);
  }
  document.addEventListener('visibilitychange',resume);
  window.addEventListener('pagehide',suspend);
  window.addEventListener('pageshow',e=>{if(e.persisted)resume();});
  resume();
})();
