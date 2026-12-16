//! Local provisioning, no shell evaluation, password arguments or /proc scan.
use std::io::{Read, Error, ErrorKind, Result};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

pub fn read() -> Result<String> {
    let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open("/data/u60-m2/private/agent.env")?;
    let m = f.metadata()?;
    if !m.is_file() || m.uid()!=0 || m.mode() & 0o777 != 0o600 || m.len() > 1100 {
        return Err(Error::new(ErrorKind::PermissionDenied,"invalid credential permissions"));
    }
    let mut buf = String::new();
    f.take(1101).read_to_string(&mut buf)?;
    parse(&buf).map(str::to_owned).ok_or_else(|| Error::new(ErrorKind::InvalidData, "invalid provisioning format"))
}
fn parse(raw: &str) -> Option<&str> {
    let q=raw.trim_end_matches(['\r','\n']).strip_prefix("ZTE_AGENT_PASSWORD=")?;
    let s=match q.as_bytes().first()? {
        b'\''=>q.strip_prefix('\'')?.strip_suffix('\'')?,
        b'"'=>q.strip_prefix('"')?.strip_suffix('"')?,
        _=>return None,
    };
    (!s.is_empty() && s.len()<=1024 && !s.contains(['\r','\n','\0','\'','"','\\','$','`'])).then_some(s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn strict_literal() {
        assert_eq!(parse("ZTE_AGENT_PASSWORD='example'\n"),Some("example"));
        for x in ["", "ZTE_AGENT_PASSWORD=''", "ZTE_AGENT_PASSWORD=\"a$CMD\"", "ZTE_AGENT_PASSWORD='a'\nB='b'"] {
            assert_eq!(parse(x),None);
        }
    }
}
