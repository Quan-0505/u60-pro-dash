'use strict';
// Public status projections only. Fixed viewer actions, no automatic diagnostics.
const {Session}=require('./session.cjs');
const S=require('../ui/state.js');
const {select,validHistory}=require('../ui/rounds.js');
async function read(session,{prior=null,history=null}={}){
  if(history&&!validHistory(history))throw Error('history');
  const response=await session.call(history?'frame':'series');
  if(response?.role!=='viewer'||response.error||response.data?.error)throw Error('snapshot');
  const {now,peers,journal,at,requested,history:fresh}=select(response.data);
  const hist=requested?fresh:history&&history.at<=at&&at-history.at<=120?history:null;
  const state=S.build({now,journal,peers,previous:requested?null:prior,history:hist,role:'viewer',at});
  return {state,peers,history:hist,journal};
}
async function main(){
  const [surface='desktop',extra]=process.argv.slice(2);
  if(extra!==undefined||!['screen','web','desktop'].includes(surface))throw Error('mode');
  const session=new Session('viewer');
  try{
    const {state}=await read(session);
    console.log(JSON.stringify(S.project(state,surface),null,2));
  }finally{session.lock();}
}
if(require.main===module)main().catch(()=>{console.error('未取得已核验的只读快照。可选 desktop、screen、web。');process.exitCode=1;});
module.exports={read};
