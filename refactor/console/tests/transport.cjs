'use strict';
// Local byte and role tests. All child processes here are in-memory streams.
const assert=require('node:assert/strict'),{EventEmitter}=require('node:events');
const {Decoder,MAX,outputFilter}=require('../desktop/transport.cjs');
const {Wire,Session}=require('../desktop/session.cjs');
const raw=v=>Buffer.from(JSON.stringify(v));
const frame=(seq,slot,v,base=0,start=0,len=0,left=0)=>{
 const b=raw(v);
 return Buffer.concat([Buffer.from('!6 '+[seq,slot,base,start,len,left,b.length].join(' ')+':'),b.subarray(0,left),b.subarray(left+len),Buffer.from('\n')]);
};
const hello=role=>({role,version:4,generation:'a'.repeat(32)});
const h={schema:4,minutes:['楼'.repeat(3072)]};
const p={now:{schema:41},events:[]},n={schema:4},j={schema:42,events:[]};
const line=b=>b.subarray(0,-1);
function bytes(){
 assert.match(outputFilter(),/^ \| \/usr\/bin\/lua -e '/);
 const d=new Decoder();
 const a=frame(1,'h',h),b=frame(2,'h',h,1,28,3001,28),c=Buffer.concat([a,b]);
 let rows=0;
 for(let i=0;i<c.length;i++)d.push(c.subarray(i,i+1),x=>{rows++;assert.deepEqual(d.read(x,'history'),h)});
 assert.equal(rows,2);assert.equal(d.size,0);assert.equal(d.buffer,null);
 assert.equal(d.saved.size,1);assert.equal(d.meter.reused,3001);
 assert.equal(d.meter.wire,c.length);
 assert.equal(d.meter.full,2*(raw(h).length+1));
 const malformed=[
   frame(2,'h',h),frame(4,'x',h),frame(3,'j',j),frame(3,'p',p),
   frame(3,'h',{}),frame(3,'h',h,1,0,150,0),frame(3,'h',h,2,0,127,0),
   frame(3,'h',h,2,raw(h).length-100,150,0),frame(3,'x',h,2,0,135,0),
   frame(3,'h',h,2,0,raw(h).length,1),frame(3,'h',h,2),frame(3,'h',h,0,12,0,12),
   frame(3,'x',[]),Buffer.from('!6 3 x 0 0 0 0 5:{}\n'),Buffer.from('!6 3 x 0 0 0 0 3:{?}\n'),
   Buffer.from('!6 3 x 0 0 0 0 9:{"x":"\xff"}\n','latin1'),Buffer.from('garbage\n'),
   Buffer.from('!6 3 x 0 0 0 0 99999999:{}\n'),Buffer.from('!6 3 q 0 0 0 0 2:{}\n')
 ];
 for(const bad of malformed)assert.throws(()=>d.read(line(bad),'history'));
 assert.equal(d.seq,2);assert.equal(d.meter.reports,2);
 d.read(line(frame(3,'x',{error:'history'})),'history');assert.equal(d.saved.size,0);
 assert.throws(()=>d.read(line(frame(4,'h',h,2,28,3001,28)),'history'));
 d.read(line(frame(4,'h',h)),'history');
 d.read(line(frame(5,'x',{role:'viewer',version:4})),'restrict');
 assert.equal(d.saved.size,0);assert.equal(d.meter.wire,0);
 assert.throws(()=>d.push(Buffer.alloc(MAX+97,65),()=>{}));d.reset();
 console.log('PASS fragmented UTF-8, lossless reuse, '+malformed.length+' invalid headers/payloads, byte limits, meter and reset');
}
function fake(role='viewer'){
 const child=new EventEmitter(),writes=[];
 child.stdout=new EventEmitter();child.stdin=new EventEmitter();
 child.stdin.write=x=>{writes.push(x)};child.stdin.end=()=>{};child.kill=()=>{child.killed=true};
 return {w:new Wire(role,()=>child),send:(...b)=>child.stdout.emit('data',Buffer.concat(b)),writes,child};
}
async function connected(role){
 const f=fake(role),p=f.w.hello();
 f.send(frame(1,'x',hello(f.w.role)));await p;return f;
}
async function channels(){
 const {w,send,writes}=await connected();
 const first=w.request('series');
 assert.deepEqual(writes,['now\nhistory\npeers\njournal\n']);
 await assert.rejects(w.request('frame'));
 send(frame(2,'x',n),frame(3,'h',h),frame(4,'p',p),frame(5,'j',j));
 assert.deepEqual(await first,{now:n,history:h,peers:p,journal:j});
 for(const op of ['local','usage','probe','audit','restrict','now\nprobe','__proto__'])await assert.rejects(w.request(op));
 assert.equal(writes.length,1);
 const revoked=w.request('frame');
 send(frame(6,'x',n),frame(7,'x',{error:'revoked'}));
 assert.equal((await revoked).error,'revoked');assert(w.closed);assert(!w.decoder.saved.size);
 for(const bad of [[frame(2,'j',j)],[frame(2,'x',n),frame(3,'x',n)],[frame(2,'x',n),Buffer.from('!')]]){
   const f=await connected(),r=f.w.request('now');f.send(...bad);await assert.rejects(r);assert(f.child.killed);
 }
 const wrong=fake(),a=wrong.w.hello();wrong.send(frame(1,'x',hello('operator')));await assert.rejects(a);
 const idle=await connected();idle.send(frame(2,'x',n));assert(idle.w.closed);
 const half=await connected(),q=half.w.request('series');half.send(frame(2,'x',n),aBuffer());half.child.emit('exit');await assert.rejects(q);
 function aBuffer(){return frame(3,'h',h).subarray(0,1024)}
 const op=await connected('operator'),down=op.w.request('restrict');
 op.send(frame(2,'x',{role:'viewer',version:4}));await down;
 await assert.rejects(op.w.request('probe'));assert.deepEqual(op.writes,['restrict\n']);op.w.close();
 const slow=await connected();await assert.rejects(slow.w.receive(3));assert(slow.w.closed);
 console.log('PASS fixed batches, role boundary, partial read, unsolicited data, wrong hello, timeout, downgrade and revoke in batch');
}
async function sessions(){
 let t=0,gen=1,ops=[],revoke=false,down=false;
 const make=()=>({closed:false,decoder:{meter:{wire:1}},close(){this.closed=true},hello:async()=>gen,
    request:async op=>{ops.push(op);if(revoke)return {error:'revoked'};if(down)throw Error();return {version:4,role:'viewer'};}});
 const s=new Session('viewer',make,()=>t);
 assert.equal((await s.call('frame')).connection,1);assert.deepEqual(ops,['series']);
 await s.call('frame');s.wire.close();
 assert.equal((await s.call('frame')).connection,2);assert.deepEqual(ops,['series','frame','series']);
 s.wire.close();gen++;assert.equal((await s.call('frame')).error,'locked');assert.equal(ops.length,3);
 const retry=new Session('viewer',make,()=>t);down=true;
 assert.equal((await retry.call('frame')).error,'offline');down=false;
 assert.equal((await retry.call('frame')).error,'offline');t+=3000;await retry.call('frame');
 assert.equal(ops.at(-1),'series');revoke=true;
 assert.equal((await retry.call('frame')).error,'locked');revoke=false;
 const limit=new Session('operator',make,()=>t);await limit.call('usage');assert.equal((await limit.call('usage')).error,'cooldown');
 down=true;assert.equal((await limit.call('restrict')).error,'locked');down=false;
 const idle=new Session('viewer',make,()=>t);await idle.call('series');t+=720000;
 assert.equal((await idle.call('frame')).error,'locked');
 const absolute=new Session('viewer',make,()=>t);
 for(let i=1;i<12;i++){t+=600000;assert((await absolute.call('touch')).touched)}
 t+=600000;assert.equal((await absolute.call('touch')).error,'locked');
 const lock=new Session('viewer',make,()=>t),open=lock.call('series');assert.equal((await lock.call('frame')).error,'busy');
 lock.lock();assert.equal((await open).error,'locked');
 console.log('PASS fresh baseline after reconnect, changed authorization, retry delay, no privilege restore, 12m idle, 2h maximum and lock in flight');
}
(async()=>{bytes();await channels();await sessions()})().catch(e=>{console.error(e.name,e.stack.split('\n').find(x=>x.includes('transport.cjs:'))||'');process.exitCode=1});
