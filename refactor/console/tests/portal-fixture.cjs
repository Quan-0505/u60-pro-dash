'use strict';
// Synthesize one verified switch and return, with only 18h of retained data.
// All windows describe the same instant. There is no device or network input.
const path=require('node:path'),fs=require('node:fs'),assert=require('node:assert/strict');
const {t}=require('./fixture.cjs');
const root=path.resolve(__dirname,'../..');
const read=p=>fs.readFileSync(path.join(root,p),'utf8').replace(/\r\n/g,'\n');
const core=t-3,until=core-core%60+60;
const review={version:7,at:t,core,logged:t-2,peers:t-4,windows:[1,6,24,48].map(hours=>{
 const minutes=Math.min(18,hours)*60,first=until-minutes*60;
 const from=until-hours*3600,leave=until-17*60+5,back=leave+29;
 const rows=[3,4,5].map(site=>{
   const switched=site===3,n=switched?2:0;
   const bins=Array.from({length:60},(_,i)=>{
     const low=from+i*hours*60,high=low+hours*60;
     if(high<=first)return '-';
     if(low<first)return 'W'; // At 48h the first retained interval is only half present.
     if(switched&&low<=leave&&leave<high)return 't';
     return 'w';
   }).join('');
   return {site,bins,changed:n,logged:n,verified:n,trips:n/2,tail:1,as_of:core,
           last:switched?back:null,last_to:switched?1:0,since:switched?back+4:first};
 });
 return {hours,minutes,first,last:core,rows,
   drops:{all:3,shared_tx:2,shared_rx:0,primary_tx:0,primary_rx:0,unknown:1,e5:1,f50:1,missing:0}};
})};
const markup=read('portal/overview.html');
const style=read('portal/overview.css')+'\n'+read('console/ui/compare.css');
const js=read('portal/overview.js'),marker='    /* @u60-compare */\n';
assert.equal(js.split(marker).length,2);
const script=js.replace(marker,()=>read('console/ui/compare.js'))
  .replace('    /* @u60-protocol */\n',()=>read('../core-protocol/browser.js'));
const exe=[
  '/usr/bin/chromium','/usr/bin/google-chrome',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe'
].find(p=>fs.existsSync(p));
async function browser(){
  const {chromium}=require(require.resolve('playwright',{paths:[path.resolve(root,'../u60-web'),__dirname]}));
  return chromium.launch({headless:true,chromiumSandbox:true,executablePath:exe || chromium.executablePath(),
    args:['--disable-background-networking','--disable-component-update','--no-proxy-server',
          '--host-resolver-rules=MAP * ~NOTFOUND','--no-first-run']});
}
module.exports={review,markup,style,script,browser};
