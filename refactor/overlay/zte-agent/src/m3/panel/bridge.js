'use strict';
(() => {
  const p=document.getElementById('m3-entry');
  const origin='http://192.0.2.1:6060';
  const tell=text=>{document.getElementById('m3-message').textContent=text};
  let active='',closed=false,once=false;
  const owner=window.opener;
  const sockets=new Set();
  const lock=()=>{
    if(closed)return;
    closed=true;
    // Clear any sensitive DOM first, including in a background tab.
    document.body.replaceChildren();
    for(const socket of sockets){try{socket.close()}catch{}}
    sockets.clear();
    if(active){
      fetch('/session',{method:'DELETE',keepalive:true,credentials:'omit',redirect:'error',headers:headers()}).catch(()=>{});
      active='';
    }
    location.replace('/ui/');
  };
  function headers(){
    if(!active)throw Error('需要从 6060 授权');
    return {'Authorization':'Bearer '+active,'X-U60-Panel':'3'};
  }
  // Authentication data is never forwarded on redirects or to other origins.
  globalThis.panelFetch=async(url,init={})=>{
    const u=new URL(url,location.href);
    if(u.origin!==location.origin)throw Error('仅能使用本机面板');
    const res=await fetch(u,{...init,cache:'no-store',credentials:'omit',redirect:'error',headers:{...init.headers,...headers()}});
    if(res.status===401){lock();throw Error('请重新授权')}
    return res;
  };
  globalThis.panelSocket=url=>{
    if(!active||url.host!==location.host||url.protocol!=='ws:')throw Error('面板连接未获授权');
    const socket=new WebSocket(url,['u60.v3','m3.'+active]);
    sockets.add(socket);socket.addEventListener('close',()=>sockets.delete(socket));
    return socket;
  };
  window.addEventListener('pagehide',()=>{
    if(active){
      fetch('/session',{method:'DELETE',keepalive:true,credentials:'omit',redirect:'error',headers:headers()}).catch(()=>{});
      active='';
    }
  });
  window.addEventListener('pageshow',ev=>{if(ev.persisted)location.reload()});
  document.getElementById('m3-out').addEventListener('click',lock);
  window.addEventListener('message',ev=>{
    if(owner&&ev.source===owner&&ev.origin===origin&&ev.data==='u60-lock-v3')lock();
  });
  document.getElementById('provider-edit-cancel').addEventListener('click',()=>{if(!editorSaving)document.getElementById('provider-editor').close()});
  function load(src){return new Promise((yes,no)=>{const a=document.createElement('script');a.src=src;a.onload=yes;a.onerror=no;document.body.append(a)})}
  window.addEventListener('message',async ev=>{
    if(closed||!opener||once||ev.source!==opener||ev.origin!==origin||ev.data?.type!=='u60-panel-v3'||!/^[a-f0-9]{64}$/.test(ev.data.code))return;
    once=true;window.opener=null;
    try{
      const res=await fetch('/session',{method:'POST',headers:{Authorization:'Bearer '+ev.data.code},credentials:'omit',redirect:'error',signal:AbortSignal.timeout(5000)});
      if(!res.ok)throw Error('无法授权');
      const d=await res.json();if(!/^[a-f0-9]{64}$/.test(d.data?.session))throw Error('请重新授权');
      if(closed)return;
      active=d.data.session;
      for(const x of ['land','editor','dashboard','app'])await load('/ui/'+x+'.js');
      if(closed)return;
      window.dispatchEvent(new Event('u60-panel-loaded'));
      p.remove();document.body.classList.remove('m3-locked');
    }catch{tell('授权超时或未通过。请回到 6060 重新打开。')}
  });
  if(window.opener){
    tell('等待 6060 授权…');
    window.opener.postMessage('u60-panel-ready-v3',origin);
    setTimeout(()=>{if(!active&&!once)tell('未收到授权，请回到 6060 重新打开。')},8000)
  }
})();
