//! Safe discovery of an already-running gateway. Never infer death from a
//! timeout, timestamp, stale pidfile or the failure of a single probe.
use super::{STATE_FILE,SOCK,TAILSCALED_BIN,RUN_DIR};
use std::{io,fs,path::Path,os::fd::{AsRawFd,FromRawFd,OwnedFd},os::unix::net::UnixStream};
pub struct Lease {pub pid:u32, fd:OwnedFd}
impl Lease {
    pub fn alive(&self) -> bool {
        let mut p=libc::pollfd{fd:self.fd.as_raw_fd(),events:libc::POLLIN,revents:0};
        // SAFETY: the pidfd lives for the duration of the poll.
        unsafe {libc::poll(&mut p,1,0)<=0}
    }
    pub fn terminate_for_operator(&self,signal:i32) {
        // SAFETY: This is a verified pidfd; no fallback by PID on error.
        unsafe {libc::syscall(libc::SYS_pidfd_send_signal,self.fd.as_raw_fd(),signal,
                     std::ptr::null::<libc::siginfo_t>(),0u32);}
    }
}
fn pin(pid:u32)->io::Result<Lease>{
    if pid<=1{return Err(io::ErrorKind::InvalidInput.into())}
    // SAFETY: pidfd_open returns a new, separately owned, close-on-exec descriptor.
    let raw=unsafe{libc::syscall(libc::SYS_pidfd_open,pid,0u32)};
    if raw<0 {return Err(io::Error::last_os_error())}
    Ok(Lease{pid,fd:unsafe{OwnedFd::from_raw_fd(raw as i32)}})
}
fn expected(args:&[u8])->bool{
    let parts:Vec<_>=args.split(|c|*c==0).collect();
    parts.first()==Some(&TAILSCALED_BIN.as_bytes()) &&
    [format!("--tun=tailscale0"),format!("--socket={SOCK}"),format!("--statedir={RUN_DIR}"),format!("--state={STATE_FILE}")]
    .iter().all(|item| {
        let key=&item[..item.find('=').unwrap()+1];
        parts.iter().filter(|v|v.starts_with(key.as_bytes())).count()==1 && parts.contains(&item.as_bytes())
    })
}
fn socket_peer()->io::Result<(u32,u32)>{
    let socket=UnixStream::connect(SOCK)?;
    let mut cred=libc::ucred{pid:0,uid:0,gid:0};
    let mut len=std::mem::size_of_val(&cred) as libc::socklen_t;
    // SAFETY: socket is open, cred and len point to properly sized stack locals.
    let rc=unsafe{libc::getsockopt(socket.as_raw_fd(),libc::SOL_SOCKET,libc::SO_PEERCRED,
                         (&mut cred as *mut libc::ucred).cast(),&mut len)};
    if rc!=0 || len as usize!=std::mem::size_of_val(&cred){return Err(io::ErrorKind::InvalidData.into())}
    Ok((cred.pid as u32,cred.uid))
}
fn process()->Result<Option<u32>,&'static str>{
    let mut found=None;
    for e in fs::read_dir("/proc").map_err(|_|"proc")? {
        let e=e.map_err(|_|"pid enumeration")?;
        let Ok(n)=e.file_name().to_string_lossy().parse::<u32>() else {continue};
        let name=match fs::read(e.path().join("comm")){
            Ok(s)=>s,
            Err(err) if matches!(err.raw_os_error(),Some(libc::ENOENT)|Some(libc::ESRCH))=>continue,
            Err(_)=>return Err("unreadable process"),
        };
        if name==b"tailscaled\n" && found.replace(n).is_some(){return Err("ambiguous daemon")}
    }
    Ok(found)
}
pub fn find(orphan_only:bool)->Result<Option<Lease>,&'static str>{
    let Some(pid)=process()? else {
        if Path::new("/sys/class/net/tailscale0").exists() {return Err("live interface")}
        match socket_peer() {
            Err(e) if matches!(e.kind(),io::ErrorKind::NotFound|io::ErrorKind::ConnectionRefused)=>return Ok(None),
            _=>return Err("socket ownership"),
        }
    };
    let l=pin(pid).map_err(|_|"pidfd not available")?;
    let b=format!("/proc/{pid}");
    let exe=fs::read_link(format!("{b}/exe")).map_err(|_|"executable")?;
    let cmd=fs::read(format!("{b}/cmdline")).map_err(|_|"command")?;
    let ppid=fs::read_to_string(format!("{b}/status")).map_err(|_|"status")?
        .lines().find_map(|x|x.strip_prefix("PPid:").map(str::trim).and_then(|v|v.parse::<u32>().ok()));
    if orphan_only && ppid!=Some(1) {return Err("another supervisor owns daemon")}
    if exe!=Path::new(TAILSCALED_BIN) || !expected(&cmd) ||
        socket_peer().ok()!=Some((pid,0)) || !Path::new("/sys/class/net/tailscale0").exists() ||
        !l.alive(){return Err("identity or socket mismatch")}
    Ok(Some(l))
}
pub fn legitimate(pid:u32)->bool {
    fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|p|p==Path::new(TAILSCALED_BIN))
    && fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|b|expected(&b))
}
pub fn signal(pid:u32,sig:i32){
    if let Ok(l)=pin(pid) {
        if legitimate(pid) && l.alive() {l.terminate_for_operator(sig)}
    }
}
#[cfg(test)]mod tests {
    use super::*;
    #[test]fn reject_incomplete_and_conflicting_args(){
        let good=format!("{TAILSCALED_BIN}\0--tun=tailscale0\0--socket={SOCK}\0--statedir={RUN_DIR}\0--state={STATE_FILE}\0");
        assert!(expected(good.as_bytes()));
        assert!(!expected(format!("{good}--tun=other\0").as_bytes()));
        assert!(!expected(good.replace("tailscale0","userspace-networking").as_bytes()));
        assert!(!expected(&[]));
    }
    #[test] fn pidfd_detects_exit_without_reaping_other_owners(){
        let mut child=std::process::Command::new("sleep").arg("0.15").spawn().unwrap();
        let lease=pin(child.id()).unwrap();assert!(lease.alive());child.wait().unwrap();assert!(!lease.alive());
    }
}
