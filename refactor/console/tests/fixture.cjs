'use strict';
// Synthetic inputs only. No device connection, system clock or local files.
const t=1800000030,tick=7200,base=Math.floor(t/60)*60-240;
const list=(n,make)=>Array.from({length:n},(_,i)=>make(i));
const journal={schema:42,at:t,proxy:null,events:[],
  health:{schema:42,at:t,tick,ok:true,stored:4,serial:4,checkpoint:t-10,bad:[],archive:true}};
const current={schema:4,started:t-3600,archive_ok:true,issues:[],sample:{
 at:t,tick,radio:{generation:5,dbm:-91,rsrq:-9,sinr:12},
 core:{age:2,mesh_s:1,layout:'ok',guards:9,wan:'ok',dns:'ok',
   sites:list(3,()=>({verified:'ok',path:'wg',wg:'ok',wg_s:2,ts:'ok',ts_s:30,handshake_s:4}))},
 flow:{link:'ok',listeners:'ok',elapsed:10,retrans:0,sent:60},
 owner:{checked:21,single:'ok',drift:0,sampler:'managed',installer:'managed',raw_s:1,
   installer_at:t-12,checked_at:t-12},business:null}};
const peer={controller:null,events:[],now:{schema:41,checking:false,count:256,
 boot_sample:t-1500,from:t-1200,
 s:{at:t,tick,ids:[1,2],guard_ok:true,site_ok:true,demand:false,
   stats:list(2,()=>({tx_drop:0,rx_drop:0,errors:0})),
   peers:list(5,i=>({hs:i<2?0:t-10,rx:i*80,tx:i*60,ka:i<2?600:25}))},
 view:list(5,i=>({state:i<2?'quiet':'primary',age:i<2?null:10,pure:0,last_rx:null}))}};
const edge=(time,path='wg',issues=[])=>({t:time,paths:[path,'wg','wg'],issues});
const minute=(time,path='wg')=>({t:time,end:time+50,n:6,edges:[edge(time,path)],wg_drops:0,errors:0,dbm:-91,up:0,down:0});
const m3=(time,from,to)=>({t:time,src:'m3',role:'3',kind:'path',from,to,n:0});
const m41=(time,role)=>({t:time,src:'m41',role,kind:'drop',from:'none',to:'recorded',n:1});
const drop=(at,kind)=>({at,kind,burst:20,shared_tx:1,shared_rx:0,primary_tx:0,primary_rx:0});
function snapshot(){
 const d=structuredClone(journal),now=structuredClone(current),p=structuredClone(peer);
 const a=base+60,b=base+120,minutes=[minute(base),minute(a),minute(b),minute(b+60)];
 minutes[1].edges.push(edge(a+10,'ts'),edge(a+30,'ts'),edge(a+40));
 minutes[1].wg_drops=1;minutes[2].wg_drops=1;
 p.events=[drop(a+12,'e5'),drop(b+17,'f50')];
 d.events=[m3(a+5,'wg','ts'),m41(a+12,'e5'),m3(a+34,'ts','wg'),m41(b+17,'f50')];
 return {now,history:{schema:4,at:t,minutes,retention_s:172800,invalid:0},peers:p,journal:d};
}
module.exports={snapshot,edge,minute,m3,m41,drop,t,tick,base};
