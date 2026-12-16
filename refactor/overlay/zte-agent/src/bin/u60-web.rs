//! A separate unprivileged 6060 listener. No service initialization, file
//! credentials, network manager or control utility is linked into this binary.
#![allow(dead_code)]
#[path="../boottime.rs"] mod boottime;
#[path="../httpd/mobile.rs"] mod mobile;
#[path="../httpd/guard.rs"] mod guard;
#[path="../static_assets.rs"] mod static_assets;
#[path="../front_console.rs"] mod front_console;
mod server {
    #[derive(Clone,Copy,Debug,Eq,PartialEq)] pub enum Method { Get, Post, Put, Delete, Other }
}
use axum::{body::Body,extract::Request,response::Response};
use axum::http::{header,HeaderMap,HeaderValue,StatusCode};
use std::{io,net::{SocketAddr,IpAddr},sync::{Arc,Mutex},collections::HashMap,time::Duration};
use tokio::{net::{TcpListener,UnixStream},io::AsyncWriteExt};
use hyper_util::rt::{TokioIo,TokioTimer};

const WEB_UID:u32=61060;
const SOCKET:&str="/tmp/u60-m2/web.sock";
const STAGE_SOCKET:&str="/tmp/u60-m2/test-web.sock";
const VERSION:&str="u60-web/7.1";
#[path="../m3/access.rs"] mod access;
#[path="../m3/pulse.rs"] mod pulse;
#[path="../m5_view.rs"] mod view;
struct Slots(Mutex<HashMap<IpAddr,usize>>);
struct Slot(Arc<Slots>,IpAddr);
impl Slots {
    fn take(self:&Arc<Self>,ip:IpAddr)->Option<Slot> {
        let mut map=self.0.lock().ok()?;
        let used:usize=map.values().sum();
        if used>=64 || (!ip.is_loopback() && (used>=56 || map.get(&ip).copied().unwrap_or(0)>=16)) {return None}
        *map.entry(ip).or_insert(0)+=1;
        Some(Slot(self.clone(),ip))
    }
}
impl Drop for Slot {
    fn drop(&mut self){
        if let Ok(mut m)=self.0.0.lock() {
            if let Some(n)=m.get_mut(&self.1) { *n-=1;if *n==0 {m.remove(&self.1);} }
        }
    }
}
fn refuse(code:u16)->Response {
    Response::builder().status(code).header(header::CACHE_CONTROL,"no-store")
        .header(header::CONTENT_TYPE,"application/json").header(header::CONNECTION,"close")
        .body(Body::from(r#"{"ok":false,"error":"request unavailable"}"#)).unwrap()
}
fn remove_hop(h:&mut HeaderMap,upgrade:bool){
    for name in ["connection","proxy-connection","keep-alive","proxy-authorization",
        "proxy-authenticate","te","trailer","transfer-encoding","upgrade",
        "forwarded","x-forwarded-for","x-forwarded-host","x-forwarded-proto","x-real-ip"] { h.remove(name); }
    if upgrade {
        h.insert(header::CONNECTION,HeaderValue::from_static("upgrade"));
        h.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
    }
}
fn frame(addr:SocketAddr)->io::Result<[u8;10]>{
    let IpAddr::V4(ip)=addr.ip() else {return Err(io::ErrorKind::InvalidInput.into())};
    let mut b=[0u8;10]; b[..4].copy_from_slice(b"U60\x02");
    b[4..8].copy_from_slice(&ip.octets()); b[8..].copy_from_slice(&addr.port().to_be_bytes()); Ok(b)
}
async fn forward(mut req:Request, addr:SocketAddr, path:&'static str)->Result<Response,Box<dyn std::error::Error+Send+Sync>>{
    let mut socket=tokio::time::timeout(Duration::from_secs(2), UnixStream::connect(path)).await??;
    if socket.peer_cred()?.uid()!=0 {return Err(io::Error::from(io::ErrorKind::PermissionDenied).into())}
    socket.write_all(&frame(addr)?).await?;
    let (mut tx,conn)=hyper::client::conn::http1::handshake::<_,Body>(TokioIo::new(socket)).await?;
    tokio::spawn(async move {let _=conn.with_upgrades().await;});
    let upgrade=req.method()==axum::http::Method::GET && req.headers().get(header::UPGRADE)
        .is_some_and(|s|s.as_bytes().eq_ignore_ascii_case(b"websocket"));
    let down=upgrade.then(||hyper::upgrade::on(&mut req));
    remove_hop(req.headers_mut(),upgrade);
    req.extensions_mut().clear();
    let mut res=tx.send_request(req).await?;
    let switching=res.status()==StatusCode::SWITCHING_PROTOCOLS;
    if switching {
        let Some(down)=down else {return Ok(refuse(502))};
        let up=hyper::upgrade::on(&mut res);
        tokio::spawn(async move {
            if let Ok((a,b))=tokio::try_join!(down,up){
                let _=tokio::io::copy_bidirectional(&mut TokioIo::new(a),&mut TokioIo::new(b)).await;
            }
        });
    }
    remove_hop(res.headers_mut(),switching);
    Ok(res.map(Body::new))
}
async fn dispatch(req:Request,addr:SocketAddr,hosts:&guard::HostPolicy,path:&'static str)->Response {
    let h=req.headers();
    if req.uri().authority().is_some() || h.get_all(header::HOST).iter().count()!=1 ||
        h.get_all(header::AUTHORIZATION).iter().count()>1 || req.method()==axum::http::Method::CONNECT {
        return refuse(400)
    }
    let Some(host)=h.get(header::HOST).and_then(|s|s.to_str().ok()) else {return refuse(400)};
    let local=addr.ip().is_loopback();
    let allowed=hosts.allows(host,local,&Vec::new);
    if req.uri().path()=="/.u60-host" {return refuse(404)}
    if !allowed {
        if !local {return refuse(403)}
        let verify=hyper::Request::builder().method("GET").uri("/.u60-host").header("host",host).body(Body::empty()).unwrap();
        if !matches!(forward(verify,addr,path).await,Ok(res) if res.status()==204){return refuse(403)}
    }
    let p=req.uri().path();
    if p=="/api/u60/m5" || p.starts_with("/api/u60/m3/") {
        return access::console(req,addr,path,STAGING.load(std::sync::atomic::Ordering::Relaxed)).await;
    }
    let static_path=p=="/" || p=="/console" || p.starts_with("/console/") || p=="/ui" || p.starts_with("/ui/");
    let cert=matches!(p,"/ui/https/u60-pro-ca.crt"|"/ui/https/u60-pro-ca.mobileconfig");
    let get=matches!(*req.method(),axum::http::Method::GET|axum::http::Method::HEAD);
    if get && static_path && !cert {
        if h.contains_key(header::TRANSFER_ENCODING)|| h.get(header::CONTENT_LENGTH).is_some_and(|s| s!="0"){return refuse(400)}
        return front_console::serve(req);
    }
    if STAGING.load(std::sync::atomic::Ordering::Relaxed) && path==SOCKET &&
         !matches!((req.method().as_str(),p),("POST","/api/auth/login"|"/api/auth/logout")|
            ("GET","/api/lan/ping"|"/api/vpn/wireguard"|"/api/u60/m2"|"/api/tailscale/status"|"/api/dashboard/events")){return refuse(403)}
    let revoked=if *req.method()==axum::http::Method::POST && p=="/api/auth/logout"{
        h.get(header::AUTHORIZATION).cloned()
    }else{None};
    let response=forward(req,addr,path).await.unwrap_or_else(|_|refuse(503));
    if matches!(response.status().as_u16(),200|401){
        if let Some(parent)=revoked {access::revoke(&parent);}
    }
    response
}
fn drop_user()->io::Result<()> {
    // SAFETY: called before the first thread or socket. A failed drop is fatal.
    unsafe {
        if libc::geteuid()==0 && (libc::setgroups(0,std::ptr::null())!=0 ||
            libc::setgid(WEB_UID)!=0 || libc::setuid(WEB_UID)!=0) {return Err(io::Error::last_os_error())}
        if libc::geteuid()!=WEB_UID || libc::getegid()!=WEB_UID ||
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS,1,0,0,0)!=0 ||
            libc::prctl(libc::PR_SET_DUMPABLE,0,0,0,0)!=0 {
            return Err(io::ErrorKind::PermissionDenied.into())
        }
    }
    Ok(())
}
async fn run(bind:&str,path:&'static str)->io::Result<()>{
    let listener=TcpListener::bind(bind).await?;
    let stage=bind=="127.0.0.1:16060";
    STAGING.store(stage,std::sync::atomic::Ordering::Relaxed);
    if path==SOCKET {tokio::spawn(access::serve(path,stage));}
    let mut mobile=mobile::Guard::from_env();
    let hosts=Arc::new(guard::HostPolicy::from_env_with(""));
    let slots=Arc::new(Slots(Mutex::new(HashMap::new())));
    loop {
        let (stream,peer)=match listener.accept().await {
            Ok(pair)=>pair, Err(_)=>{tokio::time::sleep(Duration::from_millis(100)).await;continue}
        };
        if !mobile.admit(peer,||stream.local_addr().ok()).await || (!peer.ip().is_loopback() && mobile::mobile_served()) {continue}
        let Some(slot)=slots.take(peer.ip()) else {continue};
        let _=stream.set_nodelay(true);
        let hosts=hosts.clone();
        tokio::spawn(async move {
            let _slot=slot;
            let svc=hyper::service::service_fn(move |req:hyper::Request<hyper::body::Incoming>| {
                let hosts=hosts.clone();
                async move { Ok::<_,std::convert::Infallible>(dispatch(req.map(Body::new),peer,&hosts,path).await) }
            });
            let _=hyper::server::conn::http1::Builder::new().timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(120)).max_buf_size(65536)
                .serve_connection(TokioIo::new(stream),svc).with_upgrades().await;
        });
    }
}
static STAGING:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
fn main()->io::Result<()>{
    let (bind,path)=match std::env::args().nth(1).as_deref(){
        Some("--serve")=>("0.0.0.0:6060",SOCKET),
        Some("--preview")=>("127.0.0.1:16060",SOCKET),
        Some("--stage")=>("127.0.0.1:16060",STAGE_SOCKET),
        Some("--version")=>{println!("{VERSION}");return Ok(())},
        _=>return Err(io::ErrorKind::InvalidInput.into())
    };
    drop_user()?;
    tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(4).build()?.block_on(run(bind,path))
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn real_peer_frame(){assert_eq!(frame("192.0.2.33:443".parse().unwrap()).unwrap(),[85,54,48,2,192,0,2,33,1,187]);}
    #[test]fn slots_return(){let v=Arc::new(Slots(Mutex::new(HashMap::new())));let ip="192.0.2.1".parse().unwrap();let held:Vec<_>=(0..16).map(|_|v.take(ip).unwrap()).collect();assert!(v.take(ip).is_none());drop(held);assert!(v.take(ip).is_some());}
    #[test]fn hop_does_not_override_peer(){ let mut h=HeaderMap::new();h.insert("x-real-ip","127.0.0.1".parse().unwrap());h.insert("origin","http://example.invalid".parse().unwrap());remove_hop(&mut h,false);assert!(!h.contains_key("x-real-ip"));assert!(h.contains_key("origin"));}
}
