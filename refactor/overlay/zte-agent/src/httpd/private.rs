//! A privileged, local-only transport. Screen and Web have distinct sockets,
//! budgets and identities. The web peer address is in a binary frame outside
//! HTTP. No browser header can turn the browser into a local screen.
use super::{serve_http1,clamp_threads,runtime,Ctx,Peer,IDLE_TIMEOUT};
use crate::handlers::AppState;
use std::{fs,io,os::unix::fs::{PermissionsExt,MetadataExt,FileTypeExt},sync::Arc,time::Duration,net::{SocketAddr,Ipv4Addr},path::Path};
use axum::{body::Body,response::Response};
use tokio::{io::AsyncReadExt,net::{UnixListener,UnixStream},sync::Semaphore};
const WEB_UID:u32=61060;
fn address(b:[u8;10])->io::Result<SocketAddr>{
    if &b[..4]!=b"U60\x02" {return Err(io::ErrorKind::InvalidData.into())}
    Ok(SocketAddr::from((Ipv4Addr::new(b[4],b[5],b[6],b[7]),u16::from_be_bytes([b[8],b[9]]))))
}
fn bind(socket:&str,web:bool)->io::Result<UnixListener>{
    let path=Path::new(socket);
    if let Ok(m)=fs::symlink_metadata(path) {
        if !m.file_type().is_socket() || m.uid()!=0 {return Err(io::ErrorKind::PermissionDenied.into())}
        match std::os::unix::net::UnixStream::connect(path) {
            Err(e) if e.kind()==io::ErrorKind::ConnectionRefused=>fs::remove_file(path)?,
            _=>return Err(io::ErrorKind::AddrInUse.into()),
        }
    }
    let listener=UnixListener::bind(path)?;
    if web {std::os::unix::fs::chown(path, Some(0), Some(WEB_UID))?;}
    fs::set_permissions(path,fs::Permissions::from_mode(if web{0o660}else{0o600}))?;
    Ok(listener)
}
fn reject()->Response{
    Response::builder().status(403).header("connection","close").body(Body::empty()).unwrap()
}
fn stage_allows(method:&axum::http::Method,p:&str)->bool{
    match *method{
        axum::http::Method::POST=> matches!(p,"/api/auth/login"|"/api/auth/logout"),
        axum::http::Method::GET=>matches!(p,"/api/device"|"/api/events"|"/api/dashboard/events"|"/api/lan/ping"|"/api/tailscale/status"|"/api/wireguard/status"|"/api/u60/m2"|"/api/proxy/status"|"/api/dns/status"|"/api/battery"|"/api/signal"|"/api/traffic"),
        _=>false
    }
}
async fn handle(mut s:UnixStream,web:bool,stage:bool,ctx:Ctx,router:axum::Router)->io::Result<()>{
    let peer=if web {
        let mut b=[0u8;10];tokio::time::timeout(Duration::from_secs(2),s.read_exact(&mut b)).await??;
        address(b)?
    }else{SocketAddr::from((Ipv4Addr::LOCALHOST,1))};
    let svc=hyper::service::service_fn(move |mut req:hyper::Request<hyper::body::Incoming>| {
        let router=router.clone();let ctx=ctx.clone();
        async move {
            let p=req.uri().path();
            if p=="/.u60-host" && web {
                let ok=peer.ip().is_loopback() && req.headers().get("host").and_then(|v|v.to_str().ok()).is_some_and(|h|ctx.hosts.allows(h,true,&||ctx.ts.get()));
                return Ok::<_,std::convert::Infallible>(if ok {Response::builder().status(204).body(Body::empty()).unwrap()} else {reject()});
            }
            if (stage && !stage_allows(req.method(),p)) || (!web && !p.starts_with("/api/")) {
                return Ok(reject());
            }
            if !ctx.app.auth.has_password(){return Ok(reject());}
            req.extensions_mut().insert(Peer(peer));
            tower::ServiceExt::oneshot(router,req.map(Body::new)).await
        }
    });
    serve_http1(hyper_util::rt::TokioIo::new(s),svc,IDLE_TIMEOUT,std::future::pending()).await;
    Ok(())
}
async fn endpoint(socket:&'static str,web:bool,stage:bool,ctx:Ctx){
    let capacity=Arc::new(Semaphore::new(if web{72}else{12}));
    let router=if web {axum::Router::new().merge(crate::proxy::panel_http::router()).merge(crate::luci_proxy::router())
        .route(crate::tls::DOWNLOAD_CRT,axum::routing::get(crate::console::serve))
        .route(crate::tls::DOWNLOAD_PROFILE,axum::routing::get(crate::console::serve))
        .fallback(super::api::api_entry).with_state(ctx.clone())
    } else {axum::Router::new().fallback(super::api::api_entry).with_state(ctx.clone())};
    let mut retry=1;
    loop {
        let listener=match bind(socket,web){
            Ok(l)=>l,
            Err(_)=>{eprintln!("[m2] local endpoint not ready");tokio::time::sleep(Duration::from_secs(retry)).await;retry=(retry*2).min(60);continue}
        };
        loop{
            let Ok((stream,_))=listener.accept().await else{tokio::time::sleep(Duration::from_millis(250)).await;continue};
            let Ok(u)=stream.peer_cred() else{continue};
            if u.uid()!=if web{WEB_UID}else{0} {continue}
            let Ok(slot)=capacity.clone().try_acquire_owned() else{continue};
            let ctx=ctx.clone();let router=router.clone();
            tokio::spawn(async move{let _guard=slot;let _=handle(stream,web,stage,ctx,router).await;});
        }
    }
}
pub fn serve(state:Arc<AppState>,threads:usize,stage:bool)->!{
    let threads=clamp_threads(threads);
    state.cpu.sample();
    let ctx=Ctx::new(state,threads);
    let rt=runtime(threads).expect("local runtime");
    rt.block_on(async move {
        if !stage {
            let guard=super::mobile::Guard::from_env();
            tokio::spawn(super::tls::supervise(Arc::clone(&ctx.app.tls),ctx.clone(),super::Caps::new(super::Limits::of(super::MAX_CONNS)),move||guard.twin()));
        }
        let sock=if stage {"/tmp/u60-m2/test-web.sock"} else {"/tmp/u60-m2/web.sock"};
        tokio::join!(endpoint(sock,true,stage,ctx.clone()),endpoint("/tmp/u60-m2/screen.sock",false,stage,ctx));
    });
    std::process::exit(1)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn require_version(){assert!(address([0;10]).is_err());let a=address([85,54,48,2,192,0,2,1,0,80]).unwrap();assert!(!a.ip().is_loopback());assert_eq!(a.port(),80)}
    #[test]fn stage_is_not_a_writer(){use axum::http::Method;assert!(!stage_allows(&Method::POST,"/api/tailscale/disable"));assert!(!stage_allows(&Method::PUT,"/api/dns"));assert!(!stage_allows(&Method::GET,"/luci"));assert!(stage_allows(&Method::GET,"/api/events"));}
}
