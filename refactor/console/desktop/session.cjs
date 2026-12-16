'use strict';
// The data plane is never proxied by this app. Only the SSH child connects
// to the device. No HTTP server, local port or Browser/CDP TCP port.
const cp = require('node:child_process');
const fs = require('node:fs');
const {performance} = require('node:perf_hooks');
const BRIDGE = '82b5e96acb0883f75eac2726383a571087e0cd9e304ab8260de78bc7e631656e';
const ROLES = ['operator','viewer'];
const ACTIONS = {
    viewer: new Set(['frame','series','now','peers','journal','history','lock']),
    operator: new Set(['frame','series','now','peers','journal','history','audit','local','usage','probe','restrict','lock']),
};
const {Decoder,outputFilter}=require('./transport.cjs');
// Names expand to fixed legacy actions. The existing device bridge checks the
// original permit, role and generation again for every line, even mid-batch.
const plans=Object.freeze({frame:['now','peers','journal'],series:['now','history','peers','journal']});
function sshBinary() {
    const paths = ['C:/Program Files/OpenSSH/ssh.exe','C:/Windows/System32/OpenSSH/ssh.exe'];
    const exe = paths.find(p=>fs.existsSync(p));
    if(!exe) throw new Error('ssh');
    return exe;
}
function spawnChannel(role) {
    if(!ROLES.includes(role)) throw new Error('role');
    // Select an already trusted local OpenSSH host. Never accept a user,
    // command, password, URL or extra option via the host setting.
    const host = process.env.U60_SSH_HOST;
    if(!host || !/^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/.test(host))throw new Error('U60_SSH_HOST');
    const remote = 'test "$(sha256sum /data/u60-m42/stage/bridge42.sh | cut -d\' \' -f1)" = '+BRIDGE+
        ' && exec sh /data/u60-m42/stage/bridge42.sh '+role+outputFilter();
    return cp.spawn(sshBinary(), ['-T','-o','StrictHostKeyChecking=yes','-o','UpdateHostKeys=no',
        '-o','BatchMode=yes','-o','ConnectTimeout=6','-o','ConnectionAttempts=1',
        '-o','ClearAllForwardings=yes','-o','ForwardAgent=no','-o','ForwardX11=no',
        '-o','LogLevel=ERROR','-o','ServerAliveInterval=15','-o','ServerAliveCountMax=2',
        host,remote],{windowsHide:true,shell:false,stdio:['pipe','pipe','ignore']});
}
class Wire {
    constructor(role, spawn = spawnChannel) {
        this.role=role;
        this.child=spawn(role);
        this.decoder=new Decoder();
        this.closed=false;
        this.child.stdout.on('data',chunk=>{
            if(this.closed)return;
            try{
                if(!this.pending)throw Error('unsolicited');
                this.decoder.push(chunk,(row,last)=>{
                    const p=this.pending;
                    if(!p)throw Error('unexpected');
                    const op=p.ops[p.index++];
                    const value=this.decoder.read(row,op);
                    if(value.error==='revoked'){
                        this.pending=null;clearTimeout(p.timer);
                        p.resolve(value);this.close();return;
                    }
                    p.result[op]=value;
                    if(p.index!==p.ops.length)return;
                    if(!last)throw Error('surplus bytes');
                    this.pending=null;clearTimeout(p.timer);
                    p.resolve(p.ops.length===1?value:p.result);
                });
            }catch{this.close();}
        });
        this.child.on('error',()=>this.close());
        this.child.once('exit',()=>this.close());
        this.child.stdin.on('error',()=>this.close());
        this.child.stdout.on('error',()=>this.close());
    }
    receive(ms,ops=['hello']) {
        return new Promise((resolve,reject)=>{
            if (this.pending||this.closed) return reject(new Error('disconnected'));
            this.pending={resolve,reject,ops,index:0,result:{},timer:setTimeout(()=>this.close(),ms)};
        });
    }
    async hello(){
        const v=await this.receive(10000);
        if(v.version!==4||v.role!==this.role||!/^[0-9a-f]{32}$/.test(v.generation||'')){
            this.close();throw new Error('wrong device');
        }
        return v.generation;
    }
    async request(op){
        if(this.closed||this.pending||!ACTIONS[this.role].has(op)) throw new Error('denied');
        const ops=Object.hasOwn(plans,op)?plans[op]:[op];
        const p=this.receive(op==='probe'?26000:op==='audit'?24000:12000,ops);
        try{this.child.stdin.write(ops.join('\n')+'\n')}catch{this.close()}

        const v=await p;
        if(op==='restrict'){
            if(v.role!=='viewer'||v.version!==4){this.close();throw new Error('denied');}
            this.role='viewer';
        }
        return v;
    }
    close(){
        if(this.closed) return;
        this.closed=true;
        if(this.pending){
            clearTimeout(this.pending.timer);
            this.pending.reject(new Error('disconnected'));
            this.pending=null;
        }
        if(this.child.stdin)this.child.stdin.end();
        if(!this.child.killed)this.child.kill();
        this.decoder.reset();
    }
}
class Session{
    constructor(role,make=r=>new Wire(r),clock=()=>performance.now()) {
        if(!ROLES.includes(role)) throw new Error('role');
        this.role=role; this.make=make;this.clock=clock;this.connection=0;
        this.birth=this.last=clock();
        this.end=false;this.busy=false;this.failures=0;this.after=0;
        this.generation=null;this.limits={};this.limitEnds={audit:30000,usage:12000,probe:90000,local:12000};
    }
    expired(){
        const n=this.clock();
        if(n-this.last>=12*60*1000 || n-this.birth>=2*60*60*1000 || n<this.last) this.lock();
        return this.end;
    }
    lock(){
        this.end=true;this.generation=null;
        if(this.wire)this.wire.close();
        this.wire=null;
    }
    async call(action) {
        if(this.expired())return {error:'locked'};
        if(action==='lock'){this.lock();return {locked:true};}
        if(action==='touch'){this.last=this.clock();return {touched:true};}
        if(!ACTIONS[this.role].has(action))return {error:'denied'};
        if(this.busy)return {error:'busy'};
        if(this.after>this.clock())return {error:'offline'};
        if(Object.hasOwn(this.limitEnds,action) && (this.limits[action]||0)>this.clock())
            return {error:'cooldown',seconds:Math.ceil((this.limits[action]-this.clock())/1000)};
        this.busy=true;
        try {
            const opening=!this.wire || this.wire.closed;
            if(opening){
                this.wire=this.make(this.role);
                const generation=await this.wire.hello();
                if(this.generation!==null&&generation!==this.generation){
                    this.lock();return {error:'locked'};
                }
                this.generation=generation;
                this.connection++;
            }
            if(this.expired())return {error:'locked'};
            if(Object.hasOwn(this.limitEnds,action))this.limits[action]=this.clock()+this.limitEnds[action];
            const res=await this.wire.request(opening&&action==='frame'?'series':action);
            if(res.error==='revoked')this.lock();
            if(this.expired())return {error:'locked'};
            if(action==='restrict'){
                if(res.role!=='viewer'||res.version!==4)throw new Error('role');
                this.role='viewer';
            }
            this.failures=0;
            if(Object.hasOwn(plans,action)){
                return {role:this.role,data:res,connection:this.connection,meter:{...this.wire.decoder.meter}};
            }
            return {role:this.role,data:res,connection:this.connection};
        }catch{
            if(this.wire)this.wire.close();
            this.wire=null;
            // On uncertain acknowledgement, never fall back to a privileged session.
            if(action==='restrict')this.lock();
            this.failures++;this.after=this.clock()+Math.min(60000,3000*2**Math.min(5,this.failures-1));
            return {error:this.end?'locked':'offline'};
        }finally{this.busy=false;}
    }
}
module.exports={Session,Wire,BRIDGE};
