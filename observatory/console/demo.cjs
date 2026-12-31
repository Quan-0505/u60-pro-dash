'use strict';
// Standalone M9 example. Generate all counters locally, with no session, device
// configuration, user-provided data, browser package or remote asset.
const fs=require('node:fs'),path=require('node:path'),{createHash}=require('node:crypto');
const Q=require('./ui/quality.js'),T=require('./ui/chart.js');
const {minute,t}=require('./tests/fixture.cjs');
const stop=T.minute(t),center=stop-90*60;
function example(){
  const minutes=[];
  for(let i=-360;i<=0;i++){
    if(i===-95)continue;
    const m=minute(stop+i*60+2,i===-86?'ts':'wg');
    const j=i+360,peak=i>=-87&&i<=-83;
    Object.assign(m,{sent:2000+j%23*75,retries:peak?40+j%8:j%6,
      dbm:-93-j%6,sinr:14-j%4,down:100000+j%30*50000,up:30000+j%11*7000});
    if(i===-86)m.wg_drops=1;
    if(i===-82)m.sent=m.retries=0;
    if(i===-79){m.n=4;m.end=m.t+30;}
    if(i===0){m.n=3;m.end=m.t+20;}
    minutes.push(m);
  }
  return Q.build({schema:4,at:t,retention_s:172800,invalid:0,minutes},true);
}
const read=file=>fs.readFileSync(path.join(__dirname,'ui',file),'utf8').replace(/\r\n/g,'\n');
const hash=s=>"'sha256-"+createHash('sha256').update(s).digest('base64')+"'";
function render(){
  const html=read('index.html'),start=html.indexOf('<section id="tcp"'),end=html.indexOf('<section id="replay"');
  if(start<0||end<start)throw Error('Missing quality view');
  const view=html.slice(start,end).replace('id="tcp" hidden','id="tcp"').replace('>跟随最新<','>回到末段<');
  const style=read('style.css')+'\n'+read('quality.css')+'\n.demo{padding:24px 0}.demo p{margin:8px 0 18px;color:var(--weak)}';
  const data=example();
  if(!data)throw Error('Invalid sample');
  const script=['chart.js','quality.js','qualityPanel.js'].map(read).join('\n')+`
;(()=>{
  const frozen=U60Quality.index(${JSON.stringify(data).replaceAll('<','\\u003c')});
  const panel=U60QualityPanel.mount({box:document.getElementById('tcp'),frozen,initial:${center},size:10,hour:6});
  let timer;
  window.addEventListener('resize',()=>{
    clearTimeout(timer);timer=setTimeout(()=>panel.resize(),80);
  });
})();`;
  if(/<\/script/i.test(script)||/<\/style/i.test(style))throw Error('Unexpected asset boundary');
  return `<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; connect-src 'none'; script-src ${hash(script)}; style-src ${hash(style)}; base-uri 'none'; form-action 'none'">
<title>OpenU60 M9 · 重传对照示例</title><style>${style}</style></head>
<body><main class="wrap demo"><h1>重传对照 · 离线示例</h1>
<p>本页只使用合成数据。展开「逐对核查」可查看缺失分钟与无发送量的情况。选择右侧的时段可定位到重传较多的分钟。</p>
${view}</main><script>${script}</script></body></html>
`;
}
function save(file){
  if(!file||path.extname(file).toLowerCase()!=='.html')throw Error('Supply a new .html file outside the repository');
  const dest=path.join(fs.realpathSync(path.dirname(file)),path.basename(file));
  const rel=path.relative(fs.realpathSync(path.resolve(__dirname,'../..')),dest);
  if(!path.isAbsolute(rel)&&!rel.startsWith('..'+path.sep))throw Error('Choose an output outside the repository');
  fs.writeFileSync(dest,render(),{flag:'wx',encoding:'utf8',mode:0o600});
}
module.exports={render,example,center,save};
if(require.main===module){
  if(process.argv.length!==3)throw Error('usage: node demo.cjs ../u60-m9-demo.html');
  save(process.argv[2]);
  console.log('Wrote standalone HTML using synthetic observations.');
}
