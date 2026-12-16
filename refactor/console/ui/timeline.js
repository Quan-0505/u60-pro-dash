'use strict';
// Journal entries contain only whitelisted effects. No address or payload
// flows through this component. Neither grouping nor proximity means cause.
(function(global){
 const keys=['config','proxies','providers','rules','connections'];
 const services=['ai','general','tg'];
 const names={config:'本机配置',proxies:'代理组',providers:'提供方',rules:'规则',connections:'实时连接',
 ai:'AI 接口',general:'Google',tg:'Telegram',proxy:'代理',e5:'E5',f50:'F50','3':'3.1','4':'4.1','5':'5.1',
 core:'M4',m2:'M2',mesh:'三地',keeper:'保活控制',links:'网络',overlay:'对端历史',peers:'对端',system:'观察器',
 business:'业务验证',endpoints:'端点观察',all:'共享接口'};
 const source={m1:'M1',m11:'M1.1',m2:'M2',m3:'M3',m4:'M4',m41:'M4.1',m42:'M4.2',wg:'WG'};
 const readings={ok:'正常',partial:'采集不完整',error:'读取失败',observed:'已读到',attention:'数据待核实',unknown:'未确认',up:'可用',down:'探测失败',bad:'异常',
 missing:'缺少字段',null:'字段为空值',timeout:'超时',json:'解析失败',shape:'结构不符',empty:'空响应',truncated:'响应截断',
 oversize:'超过读取上限',connect:'连接失败',local:'文件不可读',config:'配置不兼容',read:'读取失败',auth:'未授权',transport:'传输异常',
 http:'非预期 HTTP',server:'服务端错误',spawn:'调用失败',wg:'WireGuard',ts:'Tailscale',active:'近期有响应',quiet:'持续无响应',
 grace:'观察期',new_rx:'新连接有下行',reset:'计数回退',progress:'原连接有下行',idle:'无活动连接',baseline:'首次采样',
 fresh:'读数已恢复',stale:'读数过期',paused:'暂停调整',addressed:'地址就绪',bound:'正在监听',none:'初始记录',check:'待复核',
 '25':'25 秒','600':'600 秒',auth_required:'需要登录',expected:'符合预期',web_response:'收到 HTTP 响应',access:'访问受限',
 rate_limit:'请求受限',remote_error:'远端错误',redirect:'重定向',other_response:'其他响应',connect_tls:'连接或 TLS 失败',no_http:'无 HTTP 响应'};
 const read=k=>Object.hasOwn(readings,k)?readings[k]:'待核实',name=k=>Object.hasOwn(names,k)?names[k]:'其他';
 const flow=k=>k==='quiet'?'未见新增下行':read(k);
 const stamp=t=>global.U60Time.stamp(t,true);
 const key=e=>[e.t,e.src,e.kind,e.role,e.from,e.to,e.n].join('|');
 const int=n=>Number.isSafeInteger(n)&&n>=0;
 const token=s=>typeof s==='string'&&/^[a-z0-9_]{1,24}$/.test(s);
 function check(d){
   if(d?.schema!==42||!int(d.at)||d.health?.schema!==42||!int(d.health.at)||d.at<d.health.at||d.at-d.health.at>18||
      typeof d.health.ok!=='boolean'||!int(d.health.stored)||!int(d.health.serial)||d.health.stored>d.health.serial||!int(d.health.checkpoint)||!Array.isArray(d.health.bad)||!d.health.bad.every(token)||typeof d.health.archive!=='boolean'||d.health.ok!==!d.health.bad.length||
      !Array.isArray(d.events)||d.events.length>4096||!d.events.every((e,i)=>int(e?.t)&&e.t<=d.at&&e.t>=d.at-172800&&(!i||e.t>=d.events[i-1].t)&&
        int(e.n)&&Object.hasOwn(source,e.src)&&[e.kind,e.role,e.from,e.to].every(token)))return false;
   const p=d.proxy;
   return p===null||Boolean(int(p?.at)&&p.at<=d.at&&d.at-p.at<=95&&['ok','partial','error'].includes(p.state)&&
    [p.seq,p.elapsed_ms,p.failures,p.recovered,p.retry_count].every(int)&&p.recovered<=p.retry_count&&p.failures<=p.seq&&
    keys.every(k=>{const a=p.sources?.[k];return token(a?.result)&&token(a.first)&&typeof a.retry==='boolean'&&
     (p.state!=='ok'||a.result==='ok')&&[a.http,a.ms,a.last_good].every(int)})&&services.every(k=>{
     const r=p.roles?.[k];return token(r?.mode)&&[r.active,r.paired,r.progress,r.new_rx].every(n=>n===null||int(n));
    }));
 }
 function group(e){
  if(e.kind==='drop')return 'drops';
  if(['3','4','5','mesh'].includes(e.role)||e.kind==='guard')return 'sites';
  if(['e5','f50','keeper'].includes(e.role))return 'mobile';
  if(['capture','read','retry','flow','choice','pool','business','service'].includes(e.kind)||
   e.role==='proxy'||e.kind==='issue'&&/^(service_|proxy_)/.test(e.to==='restored'?e.from:e.to))return 'proxy';
  return 'system';
 }
 function warn(e){
  return e.kind==='issue'?e.to!=='restored'&&e.n>=2:e.kind==='drop'&&e.role==='all'||e.kind==='retry'&&e.to!=='ok'||
   (['read','guard','verify','service'].includes(e.kind)&&e.to!=='ok')||
   ['unknown','partial','error','attention','stale','check','paused','timeout','down','connect_tls','no_http','bad'].includes(e.to)||e.kind==='gap';
 }
 function title(e,say){
   const who=name(e.role),v=read(e.to);
   switch(e.kind){
    case 'start':return e.to==='first'?'时间线开始记录':'时间线恢复运行';
    case 'capture':return e.to==='ok'||e.to==='observed'?'代理采集恢复':'代理'+v;
    case 'read':return who+' · '+v;
    case 'retry':return who+' · '+(e.to==='ok'?'补读成功':'补读未恢复');
    case 'flow':return who+' · '+flow(e.to);
    case 'choice':return '代理组选择变化';
    case 'pool':return '代理组成员变化';
    case 'wan':return '蜂窝状态 · '+v;
    case 'address':return '蜂窝地址变化';
    case 'dns':return 'DNS 监听 · '+v;
    case 'path':return who+' 主路径变为 '+v;
    case 'guard':return '三地保护 · '+v;
    case 'verify':return who+' 路径核验 · '+v;
    case 'wg':return who+' WG 主路 · '+v;
    case 'standby':return who+' TS 备用 · '+v;
    case 'endpoint':return who+' '+({known:'端点已获取',cleared:'端点已清空',port:'端口变化',address:'端点地址变化'}[e.to]||'端点变化');
    case 'state':return who+' · '+v;
    case 'keepalive':return who+' 保活改为 '+v;
    case 'write':return who+' 保活控制器调整 '+e.n+' 次';
    case 'control':return '保活控制 · '+v;
    case 'drop':return e.role==='all'?'未归因的接口丢弃 +'+e.n:'疑似 '+who+' 重试结束 · 丢弃 +'+e.n;
    case 'gap':return who+(e.to==='clock'?' · 设备时间跳变':' · 观测间隔待核实');
    case 'feed':return who+' 数据源 · '+v;
    case 'business':return e.to==='stale'?'上次业务实测已过期':who+' · '+v+(e.n?' · HTTP '+e.n:'');
    case 'service':return '代理监听 · '+v;
    case 'issue':return (e.to==='restored'?'已解除 · ':'')+(say?.[e.to==='restored'?e.from:e.to]?.[0]||'M4 观测提醒');
    default:return '状态变化';
   }
 }
 function note(e,say){
   const v=e.kind==='flow'?flow:read;
   const old=e.from==='none'?'':v(e.from)+' → '+v(e.to)+'。';
   switch(e.kind){
    case 'capture':return old+(e.src==='m1'?'早期 M1 只保存汇总状态，缺少逐字段原因。':e.src==='m2'?'M2 根据当时的采集快照判断，不能单凭它确认业务中断。':'核对同一时刻的分项读取结果和业务验证。');
    case 'flow':return old+'比较两次采集中的连接标识与下行增量。空闲不代表不可用。';
    case 'retry':return old+'保留第一次读取的结果。'+(e.n?'首次响应码为 '+e.n+'。':'没有记录首次 HTTP 响应码。');
    case 'read':return old+(e.n?'本机返回 HTTP '+e.n+'。':'本轮没有可用的 HTTP 状态码。');
    case 'drop':return e.role==='all'?'没有足够证据判给某一对端，保留原始丢弃数量。':'识别到连续握手长度发送和重试停止。归因来自计数关联，无法逐包证实。';
    case 'state':return old+'以握手和接收变化为依据，持续无响应不能单独证明关机。';
    case 'keepalive':return old+'这是内核实际间隔。原有端点同步也能更新间隔，写入来源需结合控制器记录。';
    case 'write':return '累计写入量出现增量。可能包含两次采样之间的多次调整。';
    case 'endpoint':case 'address':return '相邻有效采样时检测到变化，未保存实际地址。';
    case 'gap':return e.src==='m42'?'检查点到重启、采样间隔或设备时钟出现变化。该段内没有足够证据确认网络状态。':'此段观察不连续，保留空档。';
    case 'start':return '此前记录来自设备上已有的历史资料。保活与地址的新变化从本版运行后开始记录。';
    case 'guard':return old+'当时核实到 '+e.n+' 条防漏保护。';
    case 'business':return '来自手动业务验证的结果，仅代表对应服务在采样时的响应。';
    case 'issue':return say?.[e.to==='restored'?e.from:e.to]?.[1]||'来自 M4 的独立观测。';
    default:return old+'结合原始观测和同期记录判断。';
   }
 }

 function mount({$,say,esc,openMinute,servicesPage,hasMinute,countMinute=e=>e.t,pathsAt=()=>'unknown'}){
  let data=null,hours=6,category='all',role='any',page=0,focus=null,selected=null,seen=0;
  const perPage=7,I=global.U60Incidents;
  let episodes=[],mode='group',only=false;
  const btn=(v,f)=>Array.from(document.querySelectorAll('['+v+']')).forEach(f);
  const pressed=(v,current)=>btn(v,b=>b.setAttribute('aria-pressed',String(b.getAttribute(v)===String(current))));
  const recent=d=>d?.events.findLast(e=>
    (['m1','m11'].includes(e.src)&&e.kind==='capture'&&['partial','error'].includes(e.to))||
    (e.src==='m11'&&(e.kind==='retry'||(e.kind==='read'&&e.to!=='ok'))));
  $('recentCapture').onclick=()=>{
   const e=recent(data);if(!e)return;
   category='proxy';role='any';hours=[1,6,24,48].find(h=>data.at-e.t<=3600*h)||48;
   only=false;mode='group';choose(key(e));$('logInfo').focus({preventScroll:true});$('logInfo').scrollIntoView({block:'nearest'});
  };
  function context(d){
   $('recentCapture').hidden=!recent(d);
   const mark=$('readMark'),p=d.proxy;
   $('logSync').textContent='设备 '+stamp(d.at)+' · '+
    (d.health.ok?'各观察源有新读数':'待检查的来源 '+d.health.bad.map(name).join('、'))+' · '+
    (d.health.archive?'上次存盘 '+stamp(d.health.checkpoint)+(d.health.stored===d.health.serial?'，已同步':'，有变化待存盘'):'事件存盘失败，请核实')+
    ' · 当前 '+d.events.length+' 条，最多 48 小时或 4,096 条。';
   $('sourceCells').innerHTML='';$('liveFlows').innerHTML='';
   if(!p){
    mark.className='badge warn';mark.textContent='没有新采集';
    $('sourceNote').textContent='最新读数缺失或已过期。已隐藏旧的代理数据，历史事件仍可查看。';return;
   }
   const available=p.state==='ok';
   mark.className='badge '+(available?'good':'warn');
   mark.textContent=available?'读数完整 · '+p.elapsed_ms+' ms':'数据待核实 · '+read(p.state);
   $('sourceCells').innerHTML=keys.map(k=>{
    const a=p.sources[k],ok=a.result==='ok';
    const hint=a.retry?'首次'+read(a.first)+'，补读'+read(a.result):
     ((a.http?'HTTP '+a.http+' · ':'')+(k==='config'?'本机文件':(int(a.ms)?a.ms+' ms':'—')));
    const extra=!ok?[hint,a.consecutive?'连续 '+a.consecutive+' 轮未读全':'',a.last_good?'上次完整 '+stamp(a.last_good):''].filter(Boolean).join(' · '):hint;
    return '<div class="sourceCell '+(!ok?'bad':a.retry?'once':'')+'"><span>'+name(k)+'</span><b>'+esc(ok&&a.retry?'补读成功':read(a.result))+'</b><small>'+esc(extra)+'</small></div>';
   }).join('');
   $('sourceNote').textContent='采集于 '+stamp(p.at)+' · 本次启动已采集 '+p.seq+' 轮，未读全 '+p.failures+' 轮，'+(p.retry_count?'补读 '+p.retry_count+' 次，恢复 '+p.recovered+' 次。':'未触发补读。')+
    (p.reason==='roles'?'业务角色无法唯一对应。':p.reason==='mapping'?'代理组映射不完整。':'')+
    (p.comparison==='unknown'?'连接标识缺失、过多或重复，暂停增量比较。':'');
   $('liveFlows').innerHTML=services.map(k=>{
    const r=p.roles[k];
    const desc=int(r.paired)?'可比 '+r.paired+' 条，'+r.progress+' 条有新增下行 · 新连接有下行 '+r.new_rx+' 条':
      (r.mode==='idle'?'当前没有活动连接':int(r.active)?'当前 '+r.active+' 条连接，等待可比较读数':'暂无可比较读数');
    return '<div><span>'+name(k)+'</span><strong>'+esc(flow(r.mode))+'</strong><small>'+esc(desc)+'</small></div>';
   }).join('');
  }
  function draw(){
   if(!data)return;
   pressed('data-logspan',hours);pressed('data-group',category);pressed('data-mode',mode);$('logRole').value=role;
   const summary=mode==='group';
   const keep=e=>data.at-e.t<=hours*3600&&(category==='all'||group(e)===category)&&(role==='any'||role===e.role);
   const matches=episodes.filter(a=>a.rows.some(keep));
   const captures=matches.filter(x=>x.isCapture);
   $('captureOnly').textContent=only?'显示全部事件':'采集不完整 · '+captures.length+' 段';
   $('captureOnly').setAttribute('aria-pressed',String(only));
   $('captureOnly').disabled=!only&&!captures.length;
   const hits=only?captures:matches;
   const all=only?new Set(hits.flatMap(a=>a.rows)):null;
   const raw=data.events.filter(e=>keep(e)&&(!all||all.has(e)));
   const filtered=(summary?hits:raw.map(e=>({first:e,rows:[e],last:e.t}))).slice().sort((a,b)=>b.last-a.last);
   const selectedIn=a=>focus&&a.rows.find(e=>key(e)===focus);
   if(focus){
    const i=filtered.findIndex(selectedIn);
    if(i<0)focus=null;else page=Math.floor(i/perPage);
   }
   const pages=Math.max(1,Math.ceil(filtered.length/perPage));page=Math.min(pages-1,Math.max(0,page));
   const rows=filtered.slice(page*perPage,(page+1)*perPage);
   const active=rows.find(selectedIn)||rows[0];
   selected=active&&(selectedIn(active)||active.first);
   const heading=a=>summary?I.headline(a,e=>title(e,say)):title(a.first,say);
   $('logTotal').textContent=hits.length+' 段 · '+raw.length+' 条观测';
   $('logPage').textContent=(page+1)+' / '+pages;
   $('logPrev').disabled=page===0;$('logNext').disabled=page+1>=pages;
   $('logList').innerHTML=rows.map(a=>{
    const e=a.first;
    return '<button class="logRow '+(warn(e)&&a.closed==null?'review':'')+'" data-row="'+esc(key(e))+'" aria-pressed="'+(a===active)+'"><span class="logWhen">'+stamp(e.t)+'</span><b>'+esc(heading(a))+'</b><span class="logTag">'+(a.rows.length>1?a.rows.length+' 条':esc(source[e.src]))+'</span></button>';
   }).join('')||'<p class="empty">该筛选条件下没有事件。可以扩大时段或改选全部对象。</p>';
   const detail=$('logInfo');
   if(!selected){detail.innerHTML='<p class="sub">选择左侧事件查看原始记录与分钟回放。</p>';return;}
   const z=selected;
   const near=data.events.filter(e=>Math.abs(z.t-e.t)<=30).sort((a,b)=>Math.abs(z.t-a.t)-Math.abs(z.t-b.t)).slice(0,16).sort((a,b)=>a.t-b.t);
   const resolved=countMinute(z),minute=hasMinute(resolved);
   const cross=Math.floor(resolved/60)!==Math.floor(z.t/60);
   const replay=cross?'回放计数分钟 '+global.U60Time.stamp(resolved).slice(0,5)+' ↗':'回放该分钟 ↗';
   const list=(arr,attr)=>'<div class="nearby">'+arr.map(e=>
      '<button '+attr+'="'+esc(key(e))+'" '+(e===z?'aria-current="true"':'')+'><time>'+global.U60Time.stamp(e.t)+'</time><b>'+esc(source[e.src])+'</b><span>'+esc(title(e,say))+'</span></button>').join('')+'</div>';
   const info=summary?I.explain(active):'';
   const paths=summary&&active.isCapture?pathsAt(active.start,active.last):null;
   const hint=paths==='wg'?'同期三地路径记录均为 WG。':paths==='mixed'?'同期可见 TS 承载，详见分钟回放。':paths?'同期三地路径记录不足。':'';
   const memberSet=new Set(active.rows);
   const outside=near.filter(e=>!memberSet.has(e));
   detail.innerHTML='<div class="logMeta">'+stamp(z.t)+'　·　'+esc(source[z.src])+'</div>'+
    '<h3>'+esc(heading(active))+'</h3>'+(info?'<p class="episodeNote">'+esc(info+hint)+'</p>':'')+
    (summary&&active.rows.length>1?'<div class="nearLabel">归并依据 · '+active.rows.length+' 条原始观测</div>'+list(active.rows,'data-member'):'')+
    '<p>'+esc(note(z,say))+'</p>'+
    (cross?'<p class="sub">M4 在相邻分钟记入了这次增量。采样区间和计数吻合，事件保留对端观察时间。</p>':'')+
    (minute?'<button id="goMinute" class="text">'+esc(replay)+'</button>':'<small class="noMinute">此分钟尚无 M4 回放记录</small>')+
    (outside.length?'<div class="nearLabel">前后 30 秒 · 仅供对照</div>'+list(outside,'data-near'):'');
   if($('goMinute'))$('goMinute').onclick=()=>openMinute(countMinute(z),z);
   const pick=detail.querySelector('[data-member][aria-current]');
   if(pick)pick.parentElement.scrollTop=pick.offsetTop-pick.parentElement.offsetTop-110;
  }
  function choose(id,expand=false){
   if(!data)return;
   if(expand){only=false;category='all';role='any';hours=48;}
   focus=id;draw();
   if(global.innerWidth<820)$('logInfo').scrollIntoView({block:'nearest'});
  }
  $('logList').onclick=e=>{const b=e.target.closest('[data-row]');if(b)choose(b.dataset.row);};
  $('logInfo').onclick=e=>{const m=e.target.closest('[data-member]');if(m){choose(m.dataset.member);return;}const b=e.target.closest('[data-near]');if(b)choose(b.dataset.near,true);};
  function reset(){page=0;focus=null;draw();}
  btn('data-mode',b=>b.onclick=()=>{if(selected)focus=key(selected);mode=b.dataset.mode;draw();});
  $('captureOnly').onclick=()=>{only=!only;reset();};
  btn('data-logspan',b=>b.onclick=()=>{hours=Number(b.dataset.logspan);reset()});
  btn('data-group',b=>b.onclick=()=>{category=b.dataset.group;only=false;reset();});
  $('logRole').onchange=e=>{role=e.target.value;only=false;reset()};
  $('logNext').onclick=()=>{focus=null;page++;draw();if(selected)focus=key(selected)};
  $('logPrev').onclick=()=>{focus=null;page--;draw();if(page&&selected)focus=key(selected)};
  $('jumpServices').onclick=servicesPage;
  function clear(){
   data=selected=null;episodes=[];seen=0;
   if(!$('logBody'))return;
   $('logBody').hidden=true;$('logMissing').hidden=false;
   $('logMissing').textContent='未收到可核验的时间线，已隐藏旧记录。其他视图可继续使用。';
   for(const id of ['sourceCells','logList','logInfo','liveFlows','logSync','readMark','sourceNote'])$(id).textContent='';
   $('logLink').firstElementChild.textContent='代理采集与网络事件';
   $('journalMinute').hidden=true;$('journalMinute').onclick=null;$('recentCapture').hidden=true;
  }
  return {
   clear,draw,episodes:()=>episodes,
   expire(){if(seen&&Date.now()-seen>29000)clear();},
   update(d){
    if(!check(d))return clear();
    episodes=I.group(d.events);data=d;seen=Date.now();$('logBody').hidden=false;$('logMissing').hidden=true;
    const when=d.events.at(-1);
    $('logLink').firstElementChild.textContent=(d.proxy?.state==='ok'?'代理读数完整':'代理读数待核实')+(when?'　·　'+global.U60Time.stamp(when.t)+' '+title(when,say):'');
    context(d);draw();
   },
   at(t){return data?.events.filter(e=>Math.floor(countMinute(e)/60)===Math.floor(t/60))||[];},
   show(e){only=false;choose(key(e),true);}
  };
 }
 const api={check,group,warn,title,note,mount,key};
 if(typeof module!=='undefined')module.exports=api;else global.U60Log=api;
})(typeof window==='undefined'?globalThis:window);
