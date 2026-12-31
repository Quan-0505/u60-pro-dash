  // The dashboard receives public M5 projections, never private M4 input.
  // One read on entry, while visible, or on explicit refresh. There is no
  // implicit POST, failover, restart or external business check.
  (() => {
    const panel=$('m2-panel'),button=$('m2-refresh');
    if(!panel||!button)return;
    const roles=['ai','general','tg'],targetsByRole=['AI','Google','Telegram'],groupLabels=['AI','常规','Telegram'];
    const marks=['ok','bad','unknown'];
    const grades={primary:'主备正常',backup:'备用接管',stale:'等待新读数',guard:'保护待查',
      both_failed:'主备探测失败',probe_failed:'当前探测失败',unverified:'路径待核验',
      standby_failed:'备用探测失败',standby_unknown:'备用待查'};
    const capture={complete:'五项读全',recovered:'补读后完整',partial:'未读全',expired:'已过期',missing:'无新读数',invalid:'待核验'};
    const flow={unknown:'暂无可比读数',idle:'当前空闲',quiet:'未见新增下行',progress:'原连接有下行',
      baseline:'首次采样',new_rx:'新连接有下行',reset:'计数回退'};
    const targets={missing:'无近期实测',expired:'实测过期',invalid:'响应待核验',unverified:'未实测',expected:'符合预期',
      auth_required:'要求认证',web_response:'网页响应',access:'访问受限',rate_limit:'服务限流',remote_error:'远端错误',
      redirect:'重定向',other_response:'其他响应',timeout:'请求超时',connect_tls:'连接或 TLS 失败',no_http:'没有 HTTP 响应'};
    const el=(tag,value,css)=>{const e=document.createElement(tag);if(value!=null)e.textContent=value;if(css)e.className=css;return e};
    const row=(k,v)=>{const r=el('div');r.append(el('b',k),el('span',v));return r};
    const num=x=>Number.isSafeInteger(x)&&x>=0;
    const okTime=t=>t===null||num(t);
    const valid=(n,t,ttl)=>num(t)&&n>=t&&n-t<=ttl;
    const at=t=>num(t)?[Math.floor(t/3600+8)%24,Math.floor(t/60)%60,t%60].map(n=>String(n).padStart(2,'0')).join(':'):'—';
    const bytes=n=>{if(!num(n))return '—';let i=0;while(n>=1024&&i<4){n/=1024;i++}return n.toFixed(i===0?0:1)+' '+['B','KiB','MiB','GiB','TiB'][i]};
    const keys=['changeRoute','selectProxy','changeKeepalive','restart','local','audit','usage','history','restrict'];
    /* @u60-protocol */
    const {policy,site}=globalThis.U60Protocol;
    /* @u60-compare */

    // M8.2 using M7 review data. One optional, bounded summary within the existing authenticated read.
    const range=[1,6,24,48],review=el('section',null,'m7-review');
    review.id='m7-review';review.hidden=true;review.setAttribute('aria-label','线路回顾');
    $('m5-services').after(review);
    let hours=24;
    const match=(r,v,n)=>{
      if(r?.version!==policy.REVIEW_VERSION||r.core!==v.sampled.core||!valid(n,r.core,policy.ROUTE_TTL)||!valid(n,r.at,policy.REVIEW_TTL)||
        !valid(r.at,r.core,policy.ROUTE_TTL)||!valid(r.at,r.logged,policy.HEARTBEAT_TTL)||(r.peers!==null&&!valid(r.at,r.peers,policy.PEER_TTL))||
        !Array.isArray(r.windows)||r.windows.length!==4)return false;
      return r.windows.every((w,i)=>{
        const d=w?.drops,h=range[i],low=r.core-r.core%60+60-h*3600;
        return w?.hours===h&&num(w.minutes)&&w.minutes>0&&w.minutes<=h*60&&num(w.first)&&
          w.first>=low&&w.first<=r.core&&w.last===r.core&&d&&
          ['all','shared_tx','shared_rx','primary_tx','primary_rx','unknown','e5','f50','missing'].every(k=>num(d[k]))&&
          d.e5+d.f50<=d.shared_tx&&d.missing<=w.minutes&&
          d.shared_tx+d.shared_rx+d.primary_tx+d.primary_rx+d.unknown===d.all&&
          Array.isArray(w.rows)&&w.rows.length===3&&w.rows.every((z,j)=>z?.site===j+3&&
            typeof z.bins==='string'&&/^[wtWTg-]{60}$/.test(z.bins)&&z.bins.length===60&&z.as_of===w.last&&
            ['changed','logged','verified','trips','tail','last_to'].every(k=>num(z[k]))&&
            z.verified<=Math.min(z.changed,z.logged)&&z.trips<=z.verified/2&&z.tail<=2&&
            (z.verified===0?z.last===null&&z.last_to===0:
              num(z.last)&&z.last>=low&&z.last<=w.last&&(z.last_to===1||z.last_to===2))&&
            (z.since===null||num(z.since)&&z.since>=Math.max(low,z.last||0)&&z.since<=w.last&&z.tail>0));
      });
    };
    const ago=(t,end)=>['今天','昨天','前天'][Math.floor((end+28800)/86400)-Math.floor((t+28800)/86400)]+' '+at(t);
    const span=secs=>secs<60?'不足 1 分':(secs>=3600?Math.floor(secs/3600)+' 时 ':'')+Math.floor(secs%3600/60)+' 分';
    function showReview(frame,sites){
      review.hidden=false;
      const head=el('div',null,'m7-head'),title=el('h3','线路回顾');
      head.append(title);review.append(head);
      if(!frame){head.append(el('span','等待同一时刻的可核验记录'));return}
      const w=frame.windows[range.indexOf(hours)],d=w.drops,choices=el('div',null,'m7-period');
      choices.setAttribute('role','group');choices.setAttribute('aria-label','回顾时段');
      for(const h of range){
        const btn=el('button',h+' 时');btn.type='button';btn.dataset.hours=String(h);
        btn.setAttribute('aria-pressed',String(hours===h));
        btn.addEventListener('click',()=>{
          if(h===hours||!current||!active())return;
          hours=h;drawn='';draw();review.querySelector('[aria-pressed=true]')?.focus({preventScroll:true});
        });
        choices.append(btn);
      }
      head.append(choices);
      const caption=el('div',null,'m7-caption');
      caption.append(el('span','有记录 '+w.minutes+' / '+hours*60+' 分钟'),el('span','截至 '+at(frame.core)));
      review.append(caption);
      const legend=el('div',null,'m7-legend');
      for(const [code,label] of [['w','主线'],['t','含备用'],['g','待核验'],['-','无记录'],['W','部分记录']]){
        const key=el('span',label);key.dataset.code=code;legend.append(key);
      }
      review.append(legend);
      w.rows.forEach((z,i)=>{
        const box=el('div',null,'m7-route'),label=el('div',null,'m7-label');
        const steady=frame.windows[3].rows[i],s=sites[i];
        const aligned=s.current&&steady.since!==null&&steady.tail===(s.path==='wg'?1:2);
        label.append(el('b',z.site+'.1'),el('span','核实切换 '+z.verified+' 次 · 往返 '+z.trips+' 次'),
          el('span',aligned?'连续观测 '+span(w.last-steady.since)+' 未变':'连续时长待核验'));
        const bar=el('div',null,'m7-track');
        bar.setAttribute('role','img');
        const names={w:'主线',W:'主线，部分记录',t:'含备用',T:'含备用，部分记录',g:'待核验','-':'无记录'};
        const intervals=[];
        for(let j=0;j<60;){
          const k=z.bins[j],start=j;
          while(j<60&&z.bins[j]===k)j++;
          const band=el('i');band.dataset.code=k;band.style.gridColumn='span '+(j-start);
          const first=w.last-w.last%60+60-(60-start)*hours*60;
          const last=Math.min(w.last,first+(j-start)*hours*60-1);
          const name=ago(first,w.last)+' 至 '+ago(last,w.last)+' '+names[k];
          intervals.push(name);band.title=name;bar.append(band);
        }
        bar.setAttribute('aria-label',z.site+'.1 '+intervals.join('，'));
        box.append(label,bar);
        if(z.last!==null)box.append(el('span','最近核实 '+ago(z.last,w.last)+(z.last_to===1?' 回主':' 转备'),'m7-last'));
        if(z.changed!==z.verified||z.logged!==z.verified)
          box.append(el('span','另有采样变化 '+(z.changed-z.verified)+' 次、事件 '+(z.logged-z.verified)+' 条未配对','m7-last'));
        review.append(box);
      });
      const caption2=el('div',null,'m7-caption');
      caption2.append(el('span',ago(frame.core-frame.core%60+60-hours*3600,w.last)),el('span','每格 '+hours+' 分钟'),el('span',at(w.last)));
      review.append(caption2);
      const box=el('section');
      U60Compare.paint(box,U60Compare.read(w));review.append(box);
      const counts=el('div',null,'m7-totals');
      counts.append(el('b','WG 接口丢弃增量 '+d.all),el('span','共享口 发 '+d.shared_tx+' / 收 '+d.shared_rx),
          el('span','3、4 站 发 '+d.primary_tx+' / 收 '+d.primary_rx),el('span','接口未明 '+d.unknown));
      let notes=frame.peers===null?'终端记录待核验':'共享口发送中，疑似 E5 '+d.e5+'、F50 '+d.f50+'，其余 '+(d.shared_tx-d.e5-d.f50);
      if(d.missing)notes+='。另有 '+d.missing+' 分钟计数不完整';
      counts.append(el('small',notes+'。接口计数不能判定业务中断。'));
      review.append(counts,el('div','连续时长按最近 48 小时计算，遇缺口重新计时。','m7-help'));
    }
    const checked=d=>{
      const v=d?.view,s=v?.sampled,p=v?.permissions,u=d?.until;
      return v?.schema===policy.VIEW_SCHEMA&&v.version===policy.VERSION&&v.surface==='web'&&num(v.at)&&p?.read===true&&p.probe==='denied'&&keys.every(k=>p[k]===false)&&
        s&&['core','access','routes','proxy','journal'].every(k=>okTime(s[k])&&(s[k]===null||s[k]<=v.at))&&
        marks.includes(v.access)&&marks.includes(v.dns)&&Object.hasOwn(capture,v.capture)&&typeof v.protected==='boolean'&&
        Array.isArray(v.sites)&&v.sites.length===3&&Array.isArray(u?.sites)&&u.sites.length===3&&okTime(u.heartbeat)&&
        v.sites.every((r,i)=>r?.site===i+3&&['wg','ts','unknown'].includes(r.path)&&marks.includes(r.wg)&&marks.includes(r.ts)&&
          Object.hasOwn(grades,r.status)&&typeof r.current==='boolean'&&Array.isArray(u.sites[i])&&u.sites[i].length===2&&u.sites[i].every(okTime))&&
        Array.isArray(v.services)&&v.services.length===3&&Array.isArray(u.mixed)&&u.mixed.length===3&&u.mixed.every(okTime)&&
        v.services.every((r,i)=>r?.key===roles[i]&&Object.hasOwn(flow,r.flow)&&Object.hasOwn(targets,r.target)&&okTime(r.at)&&typeof r.mixed==='boolean');
    };
    let current=null,power=null,seq=0,busy=false,due=0,auxDue=0,stamp=0,drawn='';
    const active=()=>!document.hidden&&panel.dataset.viewHidden!=='true'&&token&&!locked;
    const erase=()=>{review.hidden=true;review.replaceChildren();for(const k of ['sites','links','proxy','flow','line','note'])$('m2-'+k).replaceChildren();
      $('m5-services').replaceChildren();text('m5-clock','');text('m5-focus','');$('m2-advanced').hidden=true;drawn=''};
    const clear=()=>{
      seq++;hours=24;current=null;power=null;due=auxDue=stamp=0;panel.hidden=true;button.disabled=false;
      panel.dataset.m5='locked';erase();text('m2-state','读取中');
    };
    const waiting=()=>{
      current=null;erase();text('m2-state','等待新读数');panel.hidden=false;panel.dataset.m5='waiting';
      text('m2-line','本机快照暂不可用，当前接入、代理和三地路径尚未核验。');
      text('m2-note','可在网络页查看原有的 WireGuard 和代理信息。');
    };
    function machine(x,n){
      if(!x||x.schema!==2||!valid(n,x.sampled,60)){text('m2-flow','接口样本待更新');return}
      const interfaceLabels={cellular:'蜂窝',lan:'热点桥',wifi0:'Wi-Fi 1',wifi2:'Wi-Fi 2',usb:'USB 网卡',proxy_tun:'代理隧道',wg34:'WG 3 / 4',wg5:'WG 5',ts:'TS 备用'};
      for(const [k,l] of Object.entries(interfaceLabels)){
        const r=x.interfaces?.[k];if(r)$('m2-flow').append(row(l,'接收 '+bytes(r.rx)+' · 发送 '+bytes(r.tx)));
      }
      const p=x.power??{};
      const temp=Number.isSafeInteger(p.battery_deci_c)&&p.battery_deci_c>=-400&&p.battery_deci_c<1300?' · '+(p.battery_deci_c/10).toFixed(1)+' °C':'';
      $('m2-flow').append(row('供电 · '+at(x.sampled),(p.source==='usb'?'USB 供电':p.source==='battery'?'电池供电':'未知')+temp));
      if(!Array.isArray(x.proxy?.groups)||!num(x.proxy.sample_age_s)||!valid(n,x.sampled-x.proxy.sample_age_s,policy.PROXY_TTL))return;
      for(const g of x.proxy.groups){
        const i=roles.indexOf(g?.role);if(i<0)continue;
        const count=v=>num(v)?String(v):'—';
        $('m2-proxy').append(row(groupLabels[i],'有下行记录 '+count(g.flows_with_rx)+' / '+count(g.active)+' · 测过的备选 '+count(g.tested_backup)));
      }
      if(x.proxy.single_member===true)$('m2-proxy').append(row('分组','自动组只有一个成员'));
    }
    const probe=v=>v==='ok'?'正常':v==='bad'?'探测失败':'待核验';
    function draw(){
      if(!current||!active())return;
      const elapsed=Math.max(0,performance.now()-stamp);
      if(elapsed>=22000){waiting();return}
      const {view:v,until:u}=current,n=v.at+Math.floor(elapsed/1000),s=v.sampled;
      const recent=valid(n,s.core,policy.ROUTE_TTL),access=recent&&valid(n,s.access,policy.ROUTE_TTL),routes=recent&&valid(n,s.routes,policy.ROUTE_TTL);
      const guarded=routes&&v.protected;
      const proxy=valid(n,s.proxy,policy.PROXY_TTL)&&num(u.heartbeat)&&n<=u.heartbeat;
      const cap=proxy?v.capture:s.proxy===null?v.capture:'expired';
      const sites=v.sites.map((r,i)=>{
        const path=guarded?r.path:'unknown',known=path!=='unknown';
        const mark=(k,j)=>known&&num(u.sites[i][j])&&n<=u.sites[i][j]?r[k]:'unknown';
        return site(path,mark('wg',0),mark('ts',1),routes,guarded);
      });
      const services=v.services.map((r,i)=>({
        flow:proxy?r.flow:'unknown',target:r.at!==null&&!valid(n,r.at,policy.TARGET_TTL)?'expired':r.target,
        mixed:r.mixed&&num(u.mixed[i])&&n<=u.mixed[i]&&valid(n,r.at,policy.TARGET_TTL)
      }));
      const aux=!!power&&valid(n,power.sampled,60),auxProxy=aux&&num(power.proxy?.sample_age_s)&&valid(n,power.sampled-power.proxy.sample_age_s,policy.PROXY_TTL);
      const historyOk=match(current.review,v,n);
      const signature=JSON.stringify([sites,services,access,cap,aux,auxProxy,historyOk,hours,v.at,s.core,current.review?.core]);
      if(signature===drawn)return;
      const keepFocus=review.contains(document.activeElement);
      erase();drawn=signature;panel.dataset.m5='ready';
      const up=sites.filter(r=>r.current).length,bak=sites.filter(r=>r.status==='backup').length;
      text('m2-state',!routes?'等待新读数':!guarded?'保护待核验':up!==3?'当前探测 '+up+'/3':bak?'备用接管 '+bak+' 站':
        sites.every(r=>r.status==='primary')?'三地主备正常':'主路正常 · 备用待查');
      text('m5-clock',routes?'路径 '+at(s.routes):'路径待更新');
      text('m5-focus',guarded?'9 条保护已核验':'保护未核实');
      $('m5-focus').dataset.ready=String(guarded);
      sites.forEach((r,i)=>{
        const card=el('div',null,'m2-site');card.dataset.grade=['primary','backup'].includes(r.status)?r.status:
          ['stale','unverified'].includes(r.status)?'unknown':'degraded';
        const line=r.path==='wg'?'WG 主线':r.path==='ts'?'TS 备用':'路径未知';
        card.append(el('b',(3+i)+'.1'),el('strong',grades[r.status]),el('small',line));
        $('m2-sites').append(card);
        $('m2-links').append(row((3+i)+'.1','WG '+probe(r.wg)+' · TS '+probe(r.ts)));
      });
      const line=[access&&v.access==='ok'?'接入正常':access&&v.access==='bad'?'接入异常':'接入待核验',
        access&&v.dns==='ok'?'DNS 已监听':access&&v.dns==='bad'?'DNS 未监听':'DNS 待核验','代理采集 · '+capture[cap]];
      if(proxy)line.push('采集 '+at(s.proxy));
      for(const t of line)$('m2-line').append(el('span',t));
      services.forEach((r,i)=>{
        const z=el('div',null,'m5-service'),target=v.services[i].at;
        const tag=r.mixed?' · 近期有下行':'';
        z.append(el('b',targetsByRole[i]),el('span',flow[r.flow]),el('small',targets[r.target]+(valid(n,target,policy.TARGET_TTL)?' '+at(target):'')+tag));
        $('m5-services').append(z);
      });
      text('m2-note','同一连接的新增下行与目标响应分开显示。认证要求不代表登录成功，Telegram 网页响应不代表消息送达。');
      showReview(historyOk?current.review:null,sites);
      if(keepFocus)review.querySelector('[aria-pressed=true]')?.focus({preventScroll:true});
      machine(power,n);
      if(!$('m2-proxy').childElementCount)text('m2-proxy','暂无可核验的代理分组读数');
      $('m2-advanced').hidden=!(location.hostname==='192.0.2.1'&&location.protocol==='http:');
      panel.hidden=false;
    }
    // A single timeout serves time-to-live boundaries and the original
    // 10s / 30s reads. No interval is left running while this panel is hidden.
    let timer=null,queued=false,visible=false,session=-1;
    function cancel(){if(timer!==null)clearTimeout(timer);timer=null;}
    function schedule(){
      cancel();
      if(!visible||!active())return;
      const now=performance.now();
      let next=busy?Infinity:Math.max(now,due);
      if(current){
        const {view:v,until:u,review:r}=current,s=v.sampled;
        const expire=(value,age=0)=>{
          if(!num(value))return;
          const end=stamp+(value+age+1-v.at)*1000;
          if(end>now)next=Math.min(next,end);
        };
        expire(s.core,policy.ROUTE_TTL);expire(s.access,policy.ROUTE_TTL);expire(s.routes,policy.ROUTE_TTL);expire(s.proxy,policy.PROXY_TTL);
        expire(u.heartbeat);
        for(const limits of u.sites)for(const at of limits)expire(at);
        for(const at of u.mixed)expire(at);
        for(const x of v.services)expire(x.at,policy.TARGET_TTL);
        expire(r?.at,policy.REVIEW_TTL);expire(r?.core,policy.ROUTE_TTL);
        expire(power?.sampled,60);
        if(num(power?.sampled)&&num(power?.proxy?.sample_age_s))expire(power.sampled-power.proxy.sample_age_s,policy.PROXY_TTL);
        if(stamp+22000>now)next=Math.min(next,stamp+22000);
        else next=now;
      }
      if(Number.isFinite(next))timer=setTimeout(step,Math.max(2,Math.ceil(next-now)));
    }
    function step(){
      cancel();
      if(!active()){leave();return;}
      draw();
      if(!busy&&performance.now()>=due)refresh();
      else schedule();
    }
    async function refresh(force=false){
      if(busy||!visible||!active()||(!force&&performance.now()<due))return;
      const id=++seq,epoch=authEpoch,start=performance.now(),readExtras=force||start>=auxDue;
      busy=true;button.disabled=true;due=start+10000;schedule();
      try{
        const [result,extra]=await Promise.allSettled([api('/api/u60/m5',{timeoutMs:3500}),
          readExtras?api('/api/u60/m2',{timeoutMs:3500}):Promise.resolve(power)]);
        if(id!==seq||epoch!==authEpoch||!visible||!active())return;
        if(result.reason?.auth||extra.reason?.auth){lock();return}
        if(readExtras){power=extra.value||null;auxDue=start+30000}
        if(!checked(result.value)){waiting();return}
        current=result.value;stamp=start;drawn='';draw();
      }catch{if(id===seq&&epoch===authEpoch&&visible&&active())waiting()}
      finally{
        busy=false;
        if(visible&&active()){
          button.disabled=false;
          if(queued){queued=false;refresh(true)}
          else schedule();
        }
      }
    }
    function leave(){
      cancel();queued=false;visible=false;session=-1;
      clear();
    }
    function enter(){
      if(!active()){leave();return;}
      if(visible&&session===authEpoch)return;
      leave();visible=true;session=authEpoch;
      if(busy){queued=true;button.disabled=true;}
      else refresh(true);
    }
    window.addEventListener('dashboard:locked',leave);
    window.addEventListener('dashboard:navigate',enter);
    window.addEventListener('m2:session',enter);
    document.addEventListener('visibilitychange',enter);
    window.addEventListener('pagehide',leave);
    window.addEventListener('pageshow',e=>{if(e.persisted)enter()});
    button.addEventListener('click',()=>refresh(true));
    enter();
  })();
