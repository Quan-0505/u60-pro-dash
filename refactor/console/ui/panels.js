'use strict';
(function(root){
  const quality={primary:'WG 主路通过',backup:'TS 备用承载',standby_unknown:'WG 通过 · 备用待核实',
    standby_failed:'WG 通过 · 备用未通过',both_failed:'主备均未通过',guard:'保护待核实',
    stale:'探测时效待核实',probe_failed:'当前探测未通过',unverified:'路径待核实'};
  function mount({$,esc,label,item,secs,stamp,peerBytes,svc,siteLabels,mark,route}){
    const time=t=>t==null?'无新读数':stamp(t);
    const layer=(name,reading,detail,tone='')=>'<div class="layer '+tone+'"><span>'+esc(name)+'</span><b>'+esc(reading)+'</b><small>'+esc(detail)+'</small></div>';
    const indicator=(name,state,ok,tip)=>layer(name,state==='ok'?ok:state==='bad'?'未通过':'待核实',tip,state==='ok'?'good':'warn');
    const replace=(id,html)=>{if($(id).innerHTML!==html)$(id).innerHTML=html;};
    const plain=(id,t)=>{if($(id).textContent!==t)$(id).textContent=t;};
    function render(state){
      const {health:h,mesh:m,sampled:t,permissions:p}=state,cap=h.capture;
      replace('healthLayers',[
        layer('采集完整性',cap.label,cap.detail,cap.complete?'good':'warn'),
        indicator('蜂窝接入',h.access,'载波与地址正常',h.link==='ok'?'已检测到载波':'载波待核实'),
        indicator('DNS 监听',h.dns,'已监听','未主动测试解析'),
        indicator('代理与控制端口',h.listener,'已监听','仅核对本机端口')
      ].join(''));
      plain('bizTip','代理采集 '+time(t.proxy)+'　·　接入 '+time(t.access)+'　·　'+
        (p.probe==='confirm'?'点击检测并确认后才会外发请求。':'只读会话，不发起业务请求。'));
      replace('biz',h.services.map(({traffic:v,target:r,hint},i)=>{
        const tone=r.code==='auth_required'?'info':['web_response','expected'].includes(r.code)?'good':
          ['missing','unverified','expired'].includes(r.code)?'':'warn';
        const observed=r.at!==null?(r.http===null?'无 HTTP 响应':'HTTP '+r.http)+' · '+r.ms+' ms · '+time(r.at):
          '没有 5 分钟内可核验的响应';
        const flowCount=v.progress!==null?v.progress+' 条原连接有新增下行':v.newRx!==null?v.newRx+' 条新连接已有下行':v.label;
        const context=v.active!==null?' · 活动 '+v.active+' 条':r.active!==null?' · 本机快照 '+r.active+' 条':'';
        return '<div class="bcard"><div class="item"><h3>'+esc(svc[i])+'</h3>'+label(r.label,tone)+'</div>'+
          '<p>'+esc(flowCount+context)+'</p><small>'+esc(observed)+'</small><div class="serviceNote">'+esc(hint)+'</div></div>';
      }).join(''));
      replace('guard',label('防泄漏规则 '+(m.guards??'—')+' / 9',m.protected?'good':'warn'));
      replace('sites','<div class="site"><span>站点</span><span>实际路径</span><span>WG 探测</span><span>TS 探测</span></div>'+
        m.sites.map((v,i)=>'<div class="site"><b>'+siteLabels[i]+'</b><div class="route '+(v.path==='ts'?'alt':'')+'">'+esc(route(v.path))+
          '<small>握手 '+esc(secs(v.handshake))+'</small></div><div>'+mark(v.wg,'通过')+'<small>'+esc(secs(v.wgAge))+'</small></div><div>'+
          mark(v.ts,'通过')+'<small>'+esc(secs(v.tsAge))+'</small></div></div>').join(''));
      replace('qualityList',m.sites.map((v,i)=>{
        const z=v.changes,rx=v.rx;
        const tag=label(quality[v.status],v.status==='primary'?'good':v.status==='backup'?'info':'warn');
        const changes=z.count===null?'无记录':z.count+' 次'+(z.partial?' · 有缺口':'');
        const recent=z.last?stamp(z.last.at,true)+' · '+route(z.last.from)+' → '+route(z.last.to):'';
        const hint=v.consecutive!==null?'WG 连续未通过 '+v.consecutive+' 次'+(v.consecutive>=3?'，已达 3 次':'，继续观察'):'';
        return '<div class="qrow"><div class="item"><h3>'+siteLabels[i]+'</h3>'+tag+'</div>'+
          item('最近 WG 握手','<b>'+esc(secs(v.handshake))+'</b>')+
          item('WG 实收','<b>'+esc(rx.bytes===null?(rx.reason==='gap'?'观测不连续':'等待可比读数'):peerBytes(rx.bytes)+' / '+rx.seconds+' 秒')+'</b>')+
          item('所见切换','<b>'+esc(changes)+'</b>')+
          (recent||hint?'<div class="qnote">'+esc([recent,hint].filter(Boolean).join(' · '))+'</div>':'')+'</div>';
      }).join(''));
      const z=m.sites[0].changes;
      const shared=m.sites.every(v=>v.changes.from===z.from&&v.changes.to===z.to);
      plain('qualityTip','路径快照 '+time(t.routes)+' · 对端计数 '+time(t.peer)+'。'+
        (!shared?'各站历史覆盖时段不同。':z.from?'切换统计 '+stamp(z.from,true)+' 至 '+stamp(z.to,true)+'。':'暂无可比切换记录。')+
        '采样间隙不推断。');
      replace('clocks5',[
        layer('设备快照',time(t.core),'M4 · 核心与接入'),
        layer('三地路径',time(t.routes),'M3 · 选路结果'),
        layer('代理采集',time(t.proxy),'M1.1 · 五项来源'),
        layer('时间线',time(t.journal),'M4.2 · 事件记录')
      ].join(''));
      replace('rights5',item('小屏 · 运行摘要',label('独立入口','info'),'原 M2 快照，仅显示服务摘要')+
        item('6060 · 站点与代理',label('独立登录','info'),'原 M2、M3 接口，桌面不代为授权')+
        item('本窗口 · 业务验证',label(p.probe==='confirm'?'需再次确认':'只读',p.probe==='confirm'?'info':''),'保留原 SSH 会话权限，不自动检测或修复'));
    }
    return {render};
  }
  root.U60Panels={mount};
})(globalThis);
