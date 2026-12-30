//! The exported and persisted types use a closed vocabulary. Input labels,
//! modem responses, hosts, addresses, and all identities stay out of the output.
use crate::policy::{M4_MAX_RSRP, M4_MAX_SINR, M4_MIN_RSRP, M4_MIN_RSRQ, M4_MIN_SINR};
use serde::{Deserialize, Serialize};
use serde_json::Value as V;

pub use crate::projection::{Mark, Path};
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Site {
    pub path: Path,
    pub verified: Mark,
    pub wg: Mark,
    pub ts: Mark,
    pub wg_s: Option<u64>,
    pub ts_s: Option<u64>,
    pub failures: Option<u8>,
    pub switch: bool,
    pub handshake_s: Option<u64>,
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Core {
    pub age: Option<u64>,
    pub wan: Mark,
    pub dns: Mark,
    pub proxy: Mark,
    pub proxy_s: Option<u64>,
    pub active: [Option<u32>; 3],
    pub with_rx: [Option<u32>; 3],
    pub mesh_s: Option<u64>,
    pub layout: Mark,
    pub guards: Option<u8>,
    pub sites: [Site; 3],
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Radio {
    pub at: u64,
    pub generation: u8,
    pub dbm: i16,
    pub sinr: Option<f32>,
    pub rsrq: Option<f32>,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    #[default]
    Unknown,
    Managed,
    Legacy,
    Foreign,
    Missing,
    Unsafe,
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Owner {
    pub sampler: FileState,
    pub single: Mark,
    pub raw_s: Option<u64>,
    pub installer: FileState,
    pub installer_at: u64,
    pub checked: u8,
    pub drift: u32,
    pub checked_at: u64,
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Delta {
    pub down: u64,
    pub up: u64,
    pub errors: u64,
    pub drops: u64,
}
#[derive(Default, Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Flow {
    pub link: Mark,
    pub listeners: Mark,
    pub flips: Option<u64>,
    pub elapsed: Option<u64>,
    pub wan: Option<Delta>,
    pub lan: Option<Delta>,
    pub tun: Option<Delta>,
    pub wg3_4: Option<Delta>,
    pub wg5: Option<Delta>,
    pub ts: Option<Delta>,
    pub retrans: Option<u64>,
    pub sent: Option<u64>,
    pub cpu: Option<u8>,
    pub reset: bool,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    #[default]
    Unverified,
    Expected,
    WebResponse,
    AuthRequired,
    Access,
    RateLimit,
    RemoteError,
    Redirect,
    OtherResponse,
    Timeout,
    ConnectTls,
    NoHttp,
}
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ResultRow {
    pub result: Verdict,
    pub http: Option<u16>,
    pub ms: Option<u32>,
    pub progress_s: Option<u16>,
    pub active: Option<u32>,
}
/// Only a fresh, explicit one-shot M3 test is eligible for a service verdict.
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Tests {
    pub at: u64,
    pub tick: u64,
    pub age: Option<u64>,
    pub rows: [ResultRow; 3],
}
#[derive(Default, Clone, Debug, Serialize, PartialEq)]
pub struct Sample {
    pub at: u64,
    pub tick: u64,
    pub core: Core,
    pub flow: Flow,
    pub owner: Owner,
    pub radio: Option<Radio>,
    pub business: Option<Tests>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    SensorGap,
    CoreStale,
    MeshStale,
    RouteSafety,
    SiteUnverified,
    PeerQuiet,
    WgLoss,
    WgSuspect,
    TsLoss,
    StandbyStale,
    DualLoss,
    BackupActive,
    MobileLink,
    AddressUnknown,
    DnsListener,
    WeakSignal,
    InterfaceErrors,
    LinkChange,
    TcpRetries,
    ProxyListener,
    ProxyControl,
    ProxyStale,
    ServiceAuth,
    ServiceLimit,
    ServiceBlock,
    ServiceRemote,
    ServicePath,
    ServiceMixed,
    ServiceResponse,
    MultiPath,
    UpstreamPossible,
    ProxyPossible,
    SamplerLegacy,
    SamplerChanged,
    SamplerLock,
    LedgerStale,
    InstallerReverted,
    InstallerChanged,
    ConfigDrift,
    OwnershipUnknown,
    ClockGap,
    StorageGap,
    RadioUnknown,
    CounterReset,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    pub k: Kind,
    pub s: u8,
    pub l: u8,
}
#[derive(Debug, Serialize)]
pub struct Current {
    pub schema: u8,
    pub sample: Sample,
    pub issues: Vec<Issue>,
    pub archive_ok: bool,
    pub started: u64,
    pub observed: u64,
}

// M4 archives retain their original, narrower measurement range.
fn finite(v: &V, lo: f32, hi: f32) -> Option<f32> {
    let x = v
        .as_f64()
        .map(|n| n as f32)
        .or_else(|| v.as_str()?.trim().parse().ok())?;
    (lo..=hi).contains(&x).then_some(x)
}
impl Radio {
    pub fn read(v: &V, at: u64) -> Option<Self> {
        [("nr5g", 5), ("lte", 4)]
            .into_iter()
            .find_map(|(k, generation)| {
                let dbm = finite(
                    &v[format!("{k}_rsrp")],
                    M4_MIN_RSRP as f32,
                    M4_MAX_RSRP as f32,
                )?
                .round() as i16;
                let sinr = finite(
                    &v[format!("{k}_snr")],
                    M4_MIN_SINR as f32,
                    M4_MAX_SINR as f32,
                );
                let rsrq = finite(&v[format!("{k}_rsrq")], M4_MIN_RSRQ as f32, 0.);
                Some(Radio {
                    at,
                    generation,
                    dbm,
                    sinr,
                    rsrq,
                })
            })
    }
}
