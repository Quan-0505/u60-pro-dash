'use strict';
// M5, version 1. All fields are projections. Never forward a source object to a
// different surface. Permission descriptions do not grant device capabilities.
(function(root){
  const browser=typeof module==='undefined';
  const {policy}=browser?root.U60Protocol:require('../../../core-protocol/browser.js');
  const H=browser?root.U60Health:require('./health');
  const M=browser?root.U60Paths:require('./paths');
  const L=browser?root.U60Log:require('./timeline');
  const int=x=>Number.isSafeInteger(x)&&x>=0;
  const age=(t,at,ttl)=>int(t)&&int(at)&&at>=t&&at-t<=ttl;
  const probe=(v,ok)=>ok?(v==='up'?'ok':v==='down'?'bad':'unknown'):'unknown';
  const since=(t,n,ttl,at)=>int(n)&&age(t-n,at,ttl)?t-n:null;
  const locked={changeRoute:false,selectProxy:false,changeKeepalive:false,restart:false};
  function permissions(surface,role){
    const desktop=surface==='desktop',op=desktop&&role==='operator';
    const read=desktop?op||role==='viewer':['screen','web'].includes(surface)&&role==='viewer';
    return {read,history:desktop&&read,local:op,audit:op,usage:op,probe:op?'confirm':'denied',restrict:op,...locked};
  }
  function build({now,journal,peers,previous,history,stats,manual,role='viewer',at=now?.sample?.at}={}){
    const sample=now?.schema===policy.OBSERVER_SCHEMA&&int(now.sample?.at)&&int(now.sample?.tick)&&age(now.sample.at,at,policy.CORE_TTL)?now.sample:null;
    const log=L.check(journal)&&age(journal.at,at,29)&&age(journal.health.at,at,29)&&
      (!sample||Math.abs((sample.at-journal.health.at)-(sample.tick-journal.health.tick))<=policy.MAX_SKEW)?journal:null;
    const health=H.evaluate({sample,proxy:log?.proxy,manual:role==='operator'?manual:null,at});
    const mesh=M.evaluate({sample,peers,previous,history,stats,at});
    return {schema:policy.VIEW_SCHEMA,version:policy.VERSION,at:int(at)?at:null,
      sampled:{core:sample?.at??null,access:since(sample?.at,sample?.core?.age,policy.ROUTE_TTL,at),
        routes:since(sample?.at,sample?.core?.mesh_s,policy.ROUTE_TTL,at),peer:mesh.peerAt,
        proxy:health.capture.at,journal:log?.at??null,history:age(history?.at,at,120)?history.at:null},
      permissions:permissions('desktop',role),health,mesh};
  }
  function project(model,surface){
    if(model?.schema!==policy.VIEW_SCHEMA||model?.version!==policy.VERSION||!model.permissions?.read)throw Error('unavailable');
    if(surface==='desktop')return model;
    if(!['screen','web'].includes(surface))throw Error('surface');
    const h=model.health,m=model.mesh;
    const base={schema:policy.VIEW_SCHEMA,version:policy.VERSION,surface,at:model.at,sampled:{...model.sampled},permissions:permissions(surface,'viewer'),
      access:h.access,dns:h.dns,capture:h.capture.code,protected:m.protected,
      sites:m.sites.map(x=>({site:x.site,path:x.path,wg:x.wg,ts:x.ts,current:x.current,status:x.status}))};
    if(surface==='web')base.services=h.services.map(v=>({key:v.key,flow:v.traffic.code,
      target:v.target.code,at:v.target.at,mixed:v.mixed}));
    return base;
  }
  // Normalize the already deployed M2 screen and M3 web inputs without claiming
  // their running processes consume v5. They use different probe age cutoffs.
  function legacy(m2,m3,at){
    const core=m2?.schema===2&&age(m2.sampled,at,25);
    const proxy=core&&since(m2.sampled,m2.proxy?.sample_age_s,95,at)!==null;
    const net=core&&since(m2.sampled,m2.sample_age_s,25,at)!==null;
    const services=m2?.services;
    const listed=x=>Array.isArray(x?.sites)&&x.sites.length===3&&[3,4,5].every(n=>x.sites.filter(v=>v?.site===n).length===1);
    const screen={wg:net&&typeof services?.wireguard?.active==='boolean'?(services.wireguard.active?'ok':'bad'):'unknown',
      ts:net&&['healthy','attention'].includes(services?.tailscale?.state)?(services.tailscale.state==='healthy'?'ok':'bad'):'unknown',
      proxy:proxy&&typeof services?.mihomo?.running==='boolean'&&
        ((services.mihomo.running&&m2.proxy.state==='observed')||(!services.mihomo.running&&m2.proxy.state==='attention'))?
        (services.mihomo.running?'complete':'partial'):'unknown'};
    const mesh=m3?.version===3&&listed(m3)&&m3.layout===true&&m3.guards===9&&age(m3.sampled,at,25);
    const web=[3,4,5].map(site=>{
      const f=mesh&&m3.sites.find(x=>x.site===site);
      const route=f?.path==='wg'?(site===5?'wg-u60':'wg_u60'):f?.path==='ts'?'tailscale0':null;
      const verified=Boolean(route&&f.verified===true&&f.device===route&&!['stale','drill','safety','policy_error'].includes(f.reason)&&
        since(m3.sampled,f.wg_age_s,25,at)!==null);
      return {site,path:verified?f.path:'unknown',wg:probe(f?.wg,verified),
        ts:probe(f?.ts,verified&&since(m3.sampled,f.ts_age_s,f.path==='ts'?35:300,at)!==null)};
    });
    return {at,screen,web,screenAt:core?m2.sampled:null,webAt:mesh?m3.sampled:null};
  }
  const api={permissions,build,project,legacy};
  if(browser)root.U60State=api;else module.exports=api;
})(globalThis);
