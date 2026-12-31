'use strict';
// Entirely constructed in memory. No external request or machine-local fixture.
const {snapshot,t,tick}=require('./fixture.cjs');
const {now,journal,peers}=snapshot();
const sample=now.sample;
sample.core.age=5;
const manual={at:t-8,tick:tick-8,age:0,rows:[
  {http:401,result:'auth_required',ms:25,active:1,progress_s:null},
  {http:204,result:'expected',ms:26,active:1,progress_s:null},
  {http:200,result:'web_response',ms:27,active:0,progress_s:null}
]};
sample.business=structuredClone(manual);
const keys=['config','proxies','providers','rules','connections'];
const proxy={at:t,seq:42,state:'ok',controller:'available',mapped_missing:0,reason:'none',
 elapsed_s:20,comparison:'paired',elapsed_ms:10,failures:0,recovered:0,retry_count:0,
 sources:Object.fromEntries(keys.map(k=>[k,{result:'ok',first:'ok',retry:false,http:k==='config'?0:200,ms:2,last_good:t}])),
 roles:Object.fromEntries(['ai','general','tg'].map((k,i)=>{
   const n=[3,2,1][i];return [k,{mode:'progress',active:n,paired:n,progress:n,new_rx:0,reset:0}];
 }))};
journal.proxy=proxy;
function combined(){
  const bundle=snapshot();
  bundle.now.sample.business=structuredClone(manual);
  bundle.journal.proxy=structuredClone(proxy);
  return bundle;
}
module.exports={sample,manual,proxy,at:t,now,journal,peers,combined};
