'use strict';
const assert=require('node:assert/strict'),C=require('../ui/compare'),D=require('../ui/diagnosis');
const R=require('../ui/review'),S=require('../ui/state'),J=require('../ui/incidents'),{select}=require('../ui/rounds');
const {minute,base,t}=require('./fixture.cjs');
const {combined:snapshot}=require('./layers.cjs');
const q=select(snapshot()),m=R.compile(q),s=S.build(q);
const clone=structuredClone;
assert.equal(D.analyze(s,m).level,0);
assert.match(D.analyze(s,m).history[0].why,/29 秒/);
assert.equal(D.analyze(s,m).history[0].minute,base+60);
assert.match(D.analyze(s,m).history.at(-1).why,/共享发送 2/);
for(const [code,level] of Object.entries({both_failed:3,probe_failed:3,stale:2,standby_failed:2,standby_unknown:1,backup:2,unverified:2})){
 const z=clone(s);z.mesh.sites[2].status=code;
 const f=D.analyze(z,m);
 assert.equal(f.level,level);assert.match(f.title,/^5\.1 /);assert.equal(f.rows[0].section,'quality');
}
{
 const z=clone(s);z.mesh.guards=8;z.mesh.sites[0].status='both_failed';
 let x=D.analyze(z,m);assert.match(x.title,/路由保护/);assert(!JSON.stringify(x.rows).includes('主备探测'));
 z.sampled.routes=z.at-26;assert.match(D.analyze(z,m).title,/过期/);
 z.health.capture.complete=false;z.health.capture.code='partial';z.health.access='bad';z.health.link='bad';
 x=D.analyze(z,m);assert.equal(x.level,3);assert.match(x.title,/载波/);assert.match(x.rows.at(-1).why,/无法单独证明/);
 z.at+=31;x=D.analyze(z,m);assert(!x.scope);assert(!x.history.length);assert.match(x.title,/等待/);
}
{
 const z=clone(s),service=z.health.services[1];
 service.mixed=true;service.target.at=z.at-300;service.target.code='timeout';
 assert.match(D.analyze(z,m).rows[0].why,/同组近期有下行/);
 service.target.at--;assert.equal(D.analyze(z,m).level,0);
 service.target.at=z.at+1;assert.equal(D.analyze(z,m).level,0);
 service.target.at=z.at;service.target.code='rate_limit';assert.match(D.analyze(z,m).title,/限流/);
 for(const v of ['auth_required','web_response','expired','missing','expected','invalid','__proto__','constructor','<script>']){
    service.target.code=v;
    assert.equal(D.analyze(z,m).level,0);assert(!JSON.stringify(D.analyze(z,m)).includes(v));
 }
 z.sampled.proxy=z.at-96;assert.match(D.analyze(z,m).title,/采集待更新/);
 z.sampled.journal=null;const x=D.analyze(z,m);assert(!x.history.some(a=>a.minute||a.event));
 z.sampled.history=z.at-121;assert(!D.analyze(z,m).scope);
 assert(!D.analyze({...s,permissions:{read:false}},m).history.length);
}
{
 const e=(at,from,to)=>({t:at,src:'m11',kind:'capture',role:'proxy',from,to});
 const start=e(base,'ok','partial'),end=e(base+60,'partial','ok');
 function outcome(rows,archive=m){return D.analyze(s,archive,J.group(rows)).history.find(q=>q.event)}
 assert.match(outcome([start]).title,/未见恢复/);
 assert.match(outcome([start,end]).why,/间隔 60 秒/);
 assert.match(outcome([start,{t:base+30,kind:'gap'},end]).title,/不连续/);
 assert(!outcome([start,end],{...m,invalid:1}));
 assert(!outcome([start,end],{...m,archived:false}));
 assert(!outcome([end]));
 assert(!outcome([start,e(t,'partial','ok')]));
}
const last=Math.floor(t/60)*60+3;
const track=(a,b,i=3)=>({site:i,as_of:last,bins:a+b});
function web(h,line,minutes=h*60){
 return {hours:h,last,minutes,rows:[3,4,5].map(i=>track(line.slice(0,30),line.slice(30),i))};
}
const wp='w'.repeat(30);
const all=wp+wp;
for(const h of [1,6,24,48]){
 const from=Math.floor(last/60)*60+60-3600*h;
 const seq=Array.from({length:h*60},(_,i)=>minute(from+i*60));
 const newest=seq.at(-1);newest.end=newest.t=newest.edges[0].t=last;newest.n=1;
 const q=snapshot();q.history.at=last;q.history.minutes=seq;
 const model=R.compile(q,h),direct=C.read(web(h,all));
 assert.deepEqual(C.desktop(model),direct);
 assert.equal(direct.from,from);assert.equal(direct.mid,from+h*1800);
 assert.equal(direct.step,h*60);assert(direct.rows.every(x=>x.pairs===29&&x.before===0&&x.after===0));
 assert.equal(C.desktop({...model,invalid:1}),null);assert.equal(C.desktop({...model,archived:false}),null);
 assert.equal(C.desktop({...model,to:model.last+26}),null);
 q.history.at+=2;assert.deepEqual(C.desktop(R.compile(q,h)),direct);
 const missing=C.read(web(h,'-'.repeat(30)+wp,h*30));
 assert(missing.rows.every(r=>r.pairs===0&&/缺少/.test(C.describe(r))));
 for(const a of 'wtWTg-')for(const b of 'wtWTg-')for(const i of [0,14,28,29]){
    const v=[...all];v[i]=a;v[i+30]=b;
    const n=(60-Number(a==='-')-Number(b==='-'))*h;
    const r=C.read(web(h,v.join(''),n)).rows[0];
    const paired=i!==29&&'wt'.includes(a)&&'wt'.includes(b);
    assert.equal(r.pairs,i===29||paired?29:28);assert.equal(r.before,Number(paired&&a==='t'));
    assert.equal(r.after,Number(paired&&b==='t'));assert.equal(Boolean(r.changed),paired&&a!==b);
    if(r.changed){assert.equal(r.changed.at,from+i*h*60);assert.equal(r.changed.later-r.changed.at,h*1800)}
 }
}
for(const f of [w=>w.last++,w=>w.rows.pop(),w=>w.rows[1].site=3,w=>w.hours=2,w=>w.rows[1].bins+='-',
 w=>w.rows[1].bins='!'.repeat(60),w=>w.rows[0].bins='-'.repeat(60),w=>w.minutes=0,w=>w.minutes--]){
 const bad=web(24,all);f(bad);assert.equal(C.read(bad),null);
}
{
 const z=clone(m);z.to=z.last;z.from=Math.floor(z.last/60)*60+60-24*3600;
 const row=D.analyze(s,z).history.find(e=>e.title.includes('未参与对照'));
 assert(row);assert.equal(row.minute,base+60);
}
const x=C.read(web(6,'tw'+wp.slice(2)+'wt'+wp.slice(2))).rows[0];
assert.match(C.describe(x),/位置有变/);
console.log('PASS independent current / incident evidence, guard precedence, mixed signals, expiry and replay; 576 pair boundaries, four full windows and invalid coverage');
