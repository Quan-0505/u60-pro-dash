//! One process owns recovery. The stage mode only observes and uses a different
//! unprivileged front-end socket. A malformed launch can never select cold boot.
use std::{fs::{self,File,OpenOptions},io,os::unix::fs::{MetadataExt,OpenOptionsExt},os::fd::AsRawFd,path::Path};
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Mode { Stage, Adopt, Resume, Cold }
impl Mode {
    pub fn parse(input:Option<&str>)->Option<Self>{
        match input {
            Some("--stage")=>Some(Self::Stage), Some("--adopt")=>Some(Self::Adopt),
            Some("--resume")=>Some(Self::Resume), Some("--cold")=>Some(Self::Cold), _=>None
        }
    }
}
pub fn enter(mode:Mode)->io::Result<File>{
    let root=Path::new("/tmp/u60-m2");
    let meta=fs::symlink_metadata(root)?;
    if !meta.is_dir() || meta.uid()!=0 || meta.gid()!=61060 || meta.mode()&0o777!=0o710 {
        return Err(io::ErrorKind::PermissionDenied.into())
    }
    let guard=OpenOptions::new().write(true).create(true).truncate(false)
        .mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(root.join("manager.lock"))?;
    // SAFETY: the descriptor is owned until main returns or the core exits.
    if unsafe{libc::flock(guard.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0{return Err(io::ErrorKind::WouldBlock.into())}
    if mode!=Mode::Stage {
        if !Path::new("/data/u60-m2/active").is_file() || Path::new("/tmp/u60-dash-run").exists() ||
           std::env::var("ZTE_AGENT_TAILSCALE_GATEWAY").as_deref()!=Ok("1") ||
           !Path::new("/tmp/u60-m2/gateway-ready").is_file(){
            return Err(io::ErrorKind::PermissionDenied.into())
        }
        for e in fs::read_dir("/proc")?.flatten() {
            if e.file_name().to_string_lossy().parse::<u32>().is_err(){continue}
            if fs::read_link(e.path().join("exe")).is_ok_and(|p|p==Path::new("/data/local/tmp/zte-agent")){
                return Err(io::ErrorKind::AlreadyExists.into())
            }
        }
        if mode==Mode::Cold && (root.join("boot.claimed").exists() ||
            Path::new("/sys/class/net/tailscale0").exists() || Path::new("/tmp/tailscale/tailscaled.sock").exists()){
            return Err(io::ErrorKind::AlreadyExists.into())
        }
        if mode==Mode::Cold {File::create_new(root.join("boot.claimed"))?;}
        else {OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(root.join("boot.claimed"))?;}
    }
    fs::write(root.join("core.pid"),format!("{}\n",std::process::id()))?;
    fs::write(root.join("mode"),format!("{mode:?}\n"))?;
    Ok(guard)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test]fn no_implicit_cold(){for arg in [None,Some("cold"),Some("--hot"),Some(""),Some("--Cold")] {assert!(Mode::parse(arg).is_none())}assert_eq!(Mode::parse(Some("--adopt")),Some(Mode::Adopt));}
}
