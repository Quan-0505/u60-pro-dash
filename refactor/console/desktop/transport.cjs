'use strict';
// The SSH host key and the existing M4.2 bridge remain authoritative. All input
// to the remote command is static and pinned. An operator never supplies source.
const fs=require('node:fs'),path=require('node:path'),{createHash}=require('node:crypto');
const {TextDecoder}=require('node:util');
const DIGEST='910679fea050f3db2a671a4c3d78d1bfb25354cf9187d5b4053a4dc6096f2768';
const MAX=8*1024*1024;
const caps={p:524288,j:524288,h:1572864};
const slots={p:'peers',h:'history',j:'journal'};
const fatal=new TextDecoder('utf-8',{fatal:true});
function outputFilter(){
  const file=path.join(__dirname,'stream.lua');
  const text=fs.readFileSync(file);
  if(createHash('sha256').update(text).digest('hex')!==DIGEST)throw Error('M6 reader changed');
  // Only static file contents enter this quoted argument. No device file is installed.
  return " | /usr/bin/lua -e '"+text.toString('utf8').replaceAll("'","'\"'\"'")+"'";
}
function requireValid(b){if(!b)throw Error('invalid read frame')}
class Decoder{
  constructor(){this.reset()}
  reset(){this.seq=0;this.saved=new Map();this.buffer=null;this.size=0;this.meter={reports:0,wire:0,full:0,reused:0}}
  push(chunk,accept){
    requireValid(Buffer.isBuffer(chunk));
    let pos=0;
    while(pos<chunk.length){
      const end=chunk.indexOf(10,pos);
      const part=chunk.subarray(pos,end<0?chunk.length:end);
      const size=this.size+part.length;
      requireValid(size<=MAX+96);
      // Bound both data bytes and object count for highly fragmented reads.
      // Never reuse a backing store still referenced by a saved baseline.
      let row=part;
      if(this.size||end<0){
        if(!this.buffer||this.buffer.length<size){
          const capacity=Math.min(MAX+96,Math.max(size,4096,(this.buffer?.length||0)*2));
          const grown=Buffer.allocUnsafe(capacity);
          if(this.size)this.buffer.copy(grown,0,0,this.size);
          this.buffer=grown;
        }
        part.copy(this.buffer,this.size);
        this.size=size;
        if(end<0)return;
        row=this.buffer.subarray(0,size);
        this.size=0;this.buffer=null;
      }
      accept(row,end+1===chunk.length);
      pos=end+1;
    }
  }
  read(row,op){
    const colon=row.indexOf(58);
    requireValid(colon>0&&colon<96);
    const m=/^!6 ([1-9]\d{0,7}) ([xhpj]) (\d{1,8}) (\d{1,8}) (\d{1,8}) (\d{1,8}) (\d{1,8})$/.exec(row.toString('latin1',0,colon));
    requireValid(m);
    const k=m[2],seq=Number(m[1]),[base,start,span,left,total]=m.slice(3).map(Number);
    const data=row.subarray(colon+1);
    requireValid(seq===this.seq+1&&total>=2&&total<=MAX&&data.length+span===total);
    requireValid(k==='x'||(op===slots[k]&&total<=caps[k]));
    let raw=data;
    if(span){
      const old=this.saved.get(k);
      requireValid(span>=128&&old&&old.seq===base&&start+span<=old.raw.length&&left<=data.length);
      raw=Buffer.concat([data.subarray(0,left),old.raw.subarray(start,start+span),data.subarray(left)],total);
    }else requireValid(!base&&!start&&!left);
    requireValid(raw[0]===123&&raw[raw.length-1]===125);
    const value=JSON.parse(fatal.decode(raw));
    requireValid(value&&typeof value==='object'&&!Array.isArray(value));
    if(k!=='x'){
      requireValid(k==='h'?value.schema===4&&Array.isArray(value.minutes):
        k==='j'?value.schema===42&&Array.isArray(value.events):value.now?.schema===41&&Array.isArray(value.events));
      this.saved.set(k,{seq,raw});
    }else if(Object.hasOwn(value,'error')||Object.hasOwn(value,'role'))this.saved.clear();
    if(op==='restrict')this.meter={reports:0,wire:0,full:0,reused:0};
    if(['now','peers','history','journal'].includes(op)){
      this.meter.reports++; this.meter.wire+=row.length+1;
      this.meter.full+=total+1; this.meter.reused+=span;
    }
    this.seq=seq;
    return value;
  }
}
module.exports={Decoder,outputFilter,MAX};
