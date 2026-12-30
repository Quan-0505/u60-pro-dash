'use strict';
// M1.2. Pure interpretation of the existing M1.1, M4 and optional M3 result.
// Keep each evidence layer independent. No URL, socket, selector or remediation.
(function(root){
  const {policy}=typeof module==='undefined'?root.U60Protocol:require('../../../core-protocol/browser.js');
  const roles=['ai','general','tg'];
  const names={config:'配置',proxies:'代理组',providers:'提供方',rules:'规则',connections:'连接'};
  const int=n=>Number.isSafeInteger(n)&&n>=0;
  const within=(age,max)=>int(age)&&age<=max;
  const observed=(time,at,max)=>int(time)&&int(at)&&within(at-time,max);
  const labels={
    missing:'无近期实测',expired:'实测过期',invalid:'响应待核实',unverified:'未实测',
    expected:'符合预期',web_response:'网页响应',auth_required:'要求认证',access:'访问受限',
    rate_limit:'服务限流',remote_error:'远端错误',redirect:'重定向',other_response:'其他响应',
    timeout:'请求超时',connect_tls:'连接或 TLS 失败',no_http:'没有 HTTP 响应'
  };
  const flowLabels={unknown:'暂无可比读数',idle:'当前空闲',baseline:'首次采样',quiet:'未见新增下行',
      progress:'原连接有下行',new_rx:'新连接有下行',reset:'计数回退'};
  function capture(p,at){
    const fallback=code=>({code,label:{missing:'无新读数',expired:'采集过期',invalid:'读数待核实'}[code],
       at:null,complete:false,comparable:false,retries:[],missing:[],detail:'等待可核验的分项数据'});
    if(!p)return fallback('missing');
    if(!int(p.at)||!int(at)||at<p.at)return fallback('invalid');
    if(at-p.at>policy.PROXY_TTL)return fallback('expired');
    const missing=[],retries=[];
    for(const key of Object.keys(names)){
      const v=p.sources?.[key];
      if(!v||typeof v.result!=='string'||!v.result||typeof v.first!=='string'||!v.first||
         typeof v.retry!=='boolean'||(!v.retry&&v.result!==v.first)||(v.retry&&v.first==='ok')||
         (v.result==='ok'&&(key==='config'?v.http!==0:v.http!==200)))return fallback('invalid');
      if(v.result!=='ok')missing.push(key);
      if(v.retry)retries.push(key);
    }
    const mapped=p.controller==='available'&&p.mapped_missing===0&&!['roles','mapping'].includes(p.reason);
    const complete=p.state==='ok'&&!missing.length&&mapped&&p.reason==='none';
    if(retries.length>1||p.state==='ok'&&!complete||!['ok','partial','error'].includes(p.state))return fallback('invalid');
    const comparable=mapped&&!missing.some(k=>k!=='providers')&&['none','providers'].includes(p.reason);
    const code=complete?(retries.length?'recovered':'complete'):'partial';
    let detail=missing.map(k=>names[k]+(p.sources[k].result==='auth'?'读取未授权':'未读全'));
    if(!mapped)detail.push('分组映射待核实');
    if(retries.length&&!missing.includes(retries[0]))detail.push(names[retries[0]]+'补读成功');
    return {code,label:{complete:'五项读全',partial:'采集不完整',recovered:'补读后完整'}[code],at:p.at,
      complete,comparable,retries,missing,detail:detail.join(' · ')||(complete?'首读完整':'原因待核实')};
  }
  function flow(p,key,cap){
    const v=p?.roles?.[key];
    const empty={code:'unknown',label:flowLabels.unknown,active:null,progress:null,newRx:null,at:null};
    if(!cap.comparable||!int(v?.active)||!Object.hasOwn(flowLabels,v.mode))return empty;
    let code='unknown';
    if(v.active===0&&v.mode==='idle'&&[v.paired,v.progress,v.new_rx,v.reset].every(n=>n===0||n===null))code='idle';
    else if(v.active>0&&v.mode==='baseline'&&p.comparison==='baseline')code='baseline';
    else if(p.comparison==='paired'&&int(p.elapsed_s)&&p.elapsed_s>0&&p.elapsed_s<=policy.PROXY_TTL&&
       [v.progress,v.new_rx,v.paired,v.reset].every(int)&&v.progress+v.reset<=v.paired&&v.paired+v.new_rx<=v.active){
      const mode=v.progress?'progress':v.new_rx?'new_rx':v.reset?'reset':'quiet';
      if(v.mode===mode&&v.active)code=mode;
    }
    if(code==='unknown')return empty;
    return {code,label:flowLabels[code],active:v.active,
      progress:code==='progress'?v.progress:null,newRx:code==='new_rx'?v.new_rx:null,at:p.at};
  }
  function httpCode(i,h){
    if(i===0&&h===401)return 'auth_required';
    if(i===1&&h===204)return 'expected';
    if(i===2&&h===200)return 'web_response';
    if([401,403,451].includes(h))return 'access';
    if(h===429)return 'rate_limit';
    if(h>=300&&h<=399)return 'redirect';
    if(h>=500&&h<=599)return 'remote_error';
    return 'other_response';
  }
  function targets(sample,manual,at){
    const s=sample||{};
    const empty=(code,active=null)=>({code,label:labels[code],http:null,ms:null,at:null,active,progress:false});
    const all=code=>roles.map(()=>empty(code));
    const useManual=manual&&int(manual.at)&&manual.at>=s.at;
    const b=useManual?manual:s.business;
    if(!b)return all('missing');
    if(![s.at,s.tick,b.at,b.tick,at].every(int)||!Array.isArray(b.rows)||b.rows.length!==3||
       b.at>at||(!useManual&&b.at>s.at)||Math.abs((s.at-b.at)-(s.tick-b.tick))>policy.MAX_SKEW||
       (b.age!==null&&!int(b.age)))return all('invalid');
    const age=at-b.at;
    if(age>policy.TARGET_TTL)return all('expired');
    return b.rows.map((r,i)=>{
      if(!r||!(r.active===null||within(r.active,4096))||!(r.progress_s===null||within(r.progress_s,policy.PROGRESS_TTL)))return empty('invalid');
      const active=age<=policy.PROGRESS_TTL?r.active:null;
      if(r.result==='unverified'&&r.http===null&&r.ms===null)return empty('unverified',active);
      if(!int(b.age)||!within(r.ms,30000))return empty('invalid');
      if(b.age+age>policy.TARGET_TTL)return empty('expired',active);
      const ok=r.http===null?['timeout','connect_tls','no_http'].includes(r.result):
          int(r.http)&&r.http>=100&&r.http<=599&&httpCode(i,r.http)===r.result;
      if(!ok)return empty('invalid');
      return {code:r.result,label:labels[r.result],http:r.http,ms:r.ms,at:b.at-b.age,active,
        progress:int(r.progress_s)&&r.progress_s+age<=policy.PROGRESS_TTL};
    });
  }
  function evaluate({sample,proxy=null,manual=null,at=sample?.at}={}){
    const s=sample||{},c=s.core||{},f=s.flow||{};
    const recent=observed(s.at,at,policy.ROUTE_TTL),core=recent&&within(c.age,policy.ROUTE_TTL-(at-s.at));
    const mark=(v,fresh)=>fresh&&['ok','bad'].includes(v)?v:'unknown';
    const link=mark(f.link,recent),wan=mark(c.wan,core),dns=mark(c.dns,core),listener=mark(f.listeners,recent);
    const access=link==='ok'&&wan==='ok'?'ok':[link,wan].includes('bad')?'bad':'unknown';
    const cap=capture(proxy,at),results=targets(s,manual,at);
    const services=roles.map((key,i)=>{
      const traffic=flow(proxy,key,cap),target=results[i];
      const noHttp=['timeout','connect_tls','no_http'].includes(target.code);
      const signal=target.progress||(['progress','new_rx'].includes(traffic.code)&&
        int(target.at)&&Math.abs(traffic.at-target.at)<=policy.PROGRESS_TTL);
      const mixed=noHttp&&signal;
      const hint=mixed?'请求未获响应，同组近期有下行，需复核':
        noHttp?'请求未获响应，原因待核实':target.code==='auth_required'?'收到认证要求，未校验登录':
        target.code==='web_response'?'仅验证网页响应，未验证消息':
        target.code==='expected'?'本次请求得到预期响应':
        target.code==='remote_error'?'目标或中间网关返回错误':
        target.code==='rate_limit'?'收到限流响应，配额未知':
        target.http!==null?'已收到 HTTP 响应':'业务可用性未知';
      return {key,traffic,target,mixed,hint};
    });
    return {at,capture:cap,access,link,wan,dns,listener,services};
  }
  const api={evaluate,capture,targets,flow};
  if(typeof module!=='undefined')module.exports=api;else root.U60Health=api;
})(globalThis);
