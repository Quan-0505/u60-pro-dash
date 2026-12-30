'use strict';
const fs=require('node:fs');
const path=require('node:path');
const {Session}=require('./session.cjs');
const chromiumFile=[
  '/usr/bin/chromium', '/usr/bin/google-chrome',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe'
].find(p=>fs.existsSync(p));
const base='https://u60.invalid';
const mime={
    '/quality.css':['quality.css','text/css; charset=utf-8'],
    '/quality.js':['quality.js','application/javascript; charset=utf-8'],
    '/qualityPanel.js':['qualityPanel.js','application/javascript; charset=utf-8'],
    '/diagnosis.css':['diagnosis.css','text/css; charset=utf-8'],
    '/diagnosis.js':['diagnosis.js','application/javascript; charset=utf-8'],
    '/compare.css':['compare.css','text/css; charset=utf-8'],
    '/compare.js':['compare.js','application/javascript; charset=utf-8'],
    '/':['index.html','text/html; charset=utf-8'],
    '/chart.js':['chart.js','application/javascript; charset=utf-8'],
    '/peers.js':['peers.js','application/javascript; charset=utf-8'],
    '/timeline.js':['timeline.js','application/javascript; charset=utf-8'],
    '/incidents.js':['incidents.js','application/javascript; charset=utf-8'],
    '/health.js':['health.js','application/javascript; charset=utf-8'],
    '/paths.js':['paths.js','application/javascript; charset=utf-8'],
    '/state.js':['state.js','application/javascript; charset=utf-8'],
    '/rounds.js':['rounds.js','application/javascript; charset=utf-8'],
    '/attribution.js':['attribution.js','application/javascript; charset=utf-8'],
    '/review.js':['review.js','application/javascript; charset=utf-8'],
    '/reviewPanel.js':['reviewPanel.js','application/javascript; charset=utf-8'],
    '/review.css':['review.css','text/css; charset=utf-8'],
    '/panels.js':['panels.js','application/javascript; charset=utf-8'],
    '/app.js':['app.js','application/javascript; charset=utf-8'],
    '/style.css':['style.css','text/css; charset=utf-8'],
    '/icon.svg':['icon.svg','image/svg+xml'],
};
const fixed={
    'content-security-policy':"default-src 'none'; connect-src 'self'; script-src 'self'; style-src 'self'; font-src 'none'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; object-src 'none'",
    'x-content-type-options':'nosniff','x-frame-options':'DENY','cache-control':'no-store',
    'referrer-policy':'no-referrer','permissions-policy':'camera=(), geolocation=(), microphone=(), usb=()'
};
async function launch({headless=false,role='viewer',session=new Session(role),viewport=null}={}){
    if(!chromiumFile && !headless)throw new Error('browser');
    const {chromium}=require(require.resolve('playwright', {
        paths:[path.resolve(__dirname, '../../../u60-web'), __dirname]
    }));
    const assets={
        '/protocol.js':{contentType:'application/javascript; charset=utf-8',
            body:fs.readFileSync(path.resolve(__dirname,'../../../core-protocol/browser.js'))}
    };
    for(const [key,[file,type]] of Object.entries(mime)){
        assets[key]={contentType:type,body:fs.readFileSync(path.join(__dirname,'..','ui',file))};
    }
    const browser=await chromium.launch({headless,executablePath:chromiumFile || chromium.executablePath(),chromiumSandbox:true,
        args:['--disable-background-networking','--disable-components','--disable-component-update',
            '--disable-default-apps','--no-first-run','--disable-sync','--disable-extensions',
            '--no-proxy-server','--host-resolver-rules=MAP * ~NOTFOUND','--window-size=1380,940','--disable-notifications']});
    try {
        const ctx=await browser.newContext({viewport,locale:'zh-CN',timezoneId:'Asia/Shanghai',
            acceptDownloads:false,serviceWorkers:'block',permissions:[]});
        await ctx.setOffline(true);
        const page=await ctx.newPage();
        const cleanup=()=>{session.lock();clearInterval(id);};
        const id=setInterval(()=>{
            if(session.expired()&&!page.isClosed()){
                cleanup();
                page.evaluate(()=>window.u60Locked?.()).catch(()=>browser.close().catch(()=>{}));
            }
        },2000);id.unref();
        ctx.on('page',other=>{if(other!==page)other.close().catch(()=>{});});
        browser.on('disconnected',cleanup);
        page.on('close',()=>{cleanup();browser.close().catch(()=>{});});
        page.on('crash',()=>{cleanup();browser.close().catch(()=>{});});
        if(ctx.routeWebSocket)await ctx.routeWebSocket('**/*',socket=>socket.close());
        // Chromium is offline. No route can fall through to the LAN, internet
        // or local HTTP servers. Only this page's main frame may invoke the bridge.
        await ctx.route('**/*',async route=>{
            const req=route.request();
            const fail=()=>route.abort().catch(()=>{});
            try{
                const u=new URL(req.url());
                if(req.frame()!==page.mainFrame()||u.origin!==base||u.username||u.password||u.search||u.hash)return fail();
                if(req.method()==='GET'&&Object.hasOwn(assets,u.pathname)){
                    await route.fulfill({status:200,headers:fixed,...assets[u.pathname]});return;
                }
                const h=req.headers();
                if(req.method()!=='POST'||req.resourceType()!=='fetch'||h.origin!==base||
                    h['x-u60-console']!=='4'||req.postDataBuffer()?.length||
                    req.frame().url()!==base+'/'||!/^\/rpc\/[a-z]{3,10}$/.test(u.pathname))return fail();
                const op=u.pathname.slice(5);
                const value=await session.call(op);
                await route.fulfill({status:200,contentType:'application/json',headers:fixed,body:JSON.stringify(value)});
            }catch{return fail();}
        });
        await page.goto(base+'/',{waitUntil:'domcontentloaded'});
        return {page,browser,ctx,session,close:async()=>{cleanup();await browser.close();}};
    }catch(e){session.lock();await browser.close().catch(()=>{});throw e;}
}
module.exports={launch,base};
async function check(role){
    const runner=await launch({role,headless:true,viewport:{width:1280,height:900}});
    try{
        await runner.page.locator('#content:not([hidden])').waitFor({timeout:11000});
        const label=await runner.page.locator('#role').innerText();
        if(label!==(role==='viewer'?'只读会话':'管理会话'))throw new Error('role');
        await runner.page.waitForFunction(()=>document.querySelector('#refresh:enabled')&&document.querySelector('#miniChart svg'),null,{timeout:13000});
        await runner.page.locator('[data-page="peers"]').click({timeout:3000});
        await runner.page.locator('#peerBody').waitFor({state:'visible',timeout:4200});
        if(await runner.page.locator('.peerTile').count()!==2||
            await runner.page.locator('.fixedRow').count()!==3)throw new Error('peers');
        await runner.page.locator('[data-page="timeline"]').click({timeout:3000});
        await runner.page.locator('#logBody:not([hidden])').waitFor({state:'visible',timeout:5000});
        if(await runner.page.locator('.sourceCell').count()!==5)throw new Error('timeline');
        if(await runner.page.locator('#review6 .r6-track').count()!==3||
           await runner.page.locator('#review6 .u8-station').count()!==3||
           await runner.page.locator('#diagnosis summary').count()!==1||
           await runner.page.locator('#review6 .r6-cell').count()!==180||
           await runner.page.locator('#qualityList .qrow').count()!==3||
           await runner.page.locator('#healthLayers .layer').count()!==4||
           await runner.page.locator('#clocks5 .layer').count()!==4||
           await runner.page.locator('#biz .bcard').count()!==3)throw new Error('dashboard');
        await runner.page.locator('[data-page="tcp"]').click({timeout:3000});
        await runner.page.locator('#q9-plot[aria-valuenow]').waitFor({state:'visible',timeout:3500});
        if(await runner.page.locator('#q9-measures tr').count()!==5)throw new Error('TCP metrics');
        console.log('PASS M9 passive TCP review, M8 diagnosis, three period comparisons and M7 grouped reads, M4.3 timeline, M1.2 health, M3.1 paths and M5 timestamps');
        console.log('PASS desktop '+role+' via trusted SSH, live status, history and five WireGuard peers');
    }finally{await runner.close();}
}
if(require.main===module){
    const [role,action]=process.argv.slice(2);
    if(!['viewer','operator'].includes(role)||![undefined,'--check'].includes(action)||process.argv.length>4){
        process.exitCode=2;
    }else{
        const job=action==='--check'?check(role):launch({role});
        job.catch(()=>{
            console.error('无法打开网络中心。请检查U60_SSH_HOST、已信任的 SSH 主机、Chromium 系浏览器、Node.js 和 Playwright。');
            process.exitCode=1;
        });
    }
}
