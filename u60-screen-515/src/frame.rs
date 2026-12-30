#[derive(Clone, PartialEq)]
#[repr(C)]
pub struct Frame {
    pub page: i32,
    pub theme: i32,
    pub battery: i32,
    pub brightness: i32,
    pub charging: i32,
    pub external: i32,
    pub bypass: i32,
    pub airplane: i32,
    pub data_on: i32,
    pub online: i32,
    pub bars: i32,
    pub registered: i32,
    pub rsrp: i32,
    pub sinr10: i32,
    pub bandwidth: i32,
    pub clients: i32,
    pub temp: i32,
    pub rate_known: i32,
    pub wifi_ready: i32,
    pub cpu: i32,
    pub wifi5: i32,
    pub split: i32,
    pub hst: i32,
    pub roaming: i32,
    pub rev_chg: i32,
    pub traf_pct: i32,
    pub traf_warn: i32,
    pub ca_cnt: i32,
    pub sim_slot: i32,
    pub rx: [i32;48],
    pub tx: [i32;48],
    pub carrier: [u8;80],
    pub ssid: [u8;80],
    pub today: [u8;80],
    pub month: [u8;80],
    pub power: [u8;80],
    pub radio: [u8;80],
    pub detail: [u8;80],
    pub mihomo: [u8;80],
    pub mesh: [u8;80],
    pub rat: [u8;24],
    pub wifiband: [u8;24],
    pub band: [u8;48],
}
impl Default for Frame {
    fn default() -> Self { Self {
            page: 0,
            theme: 0,
            battery: 0,
            brightness: 0,
            charging: 0,
            external: 0,
            bypass: 0,
            airplane: 0,
            data_on: 0,
            online: 0,
            bars: 0,
            registered: 0,
            rsrp: 0,
            sinr10: 0,
            bandwidth: 0,
            clients: 0,
            temp: 0,
            rate_known: 0,
            wifi_ready: 0,
            cpu: 0,
            wifi5: 0,
            split: 0,
            hst: 0,
            roaming: 0,
            rev_chg: 0,
            traf_pct: 0,
            traf_warn: 0,
            ca_cnt: 0,
            sim_slot: 0,
            rx: [0;48],
            tx: [0;48],
            carrier: [0;80],
            ssid: [0;80],
            today: [0;80],
            month: [0;80],
            power: [0;80],
            radio: [0;80],
            detail: [0;80],
            mihomo: [0;80],
            mesh: [0;80],
            rat: [0;24],
            wifiband: [0;24],
            band: [0;48],
    }}
}
const _: [();1316] = [(); std::mem::size_of::<Frame>()];
const _: [();4] = [(); std::mem::align_of::<Frame>()];
const _: [();0] = [(); std::mem::offset_of!(Frame, page)];
const _: [();4] = [(); std::mem::offset_of!(Frame, theme)];
const _: [();8] = [(); std::mem::offset_of!(Frame, battery)];
const _: [();12] = [(); std::mem::offset_of!(Frame, brightness)];
const _: [();16] = [(); std::mem::offset_of!(Frame, charging)];
const _: [();20] = [(); std::mem::offset_of!(Frame, external)];
const _: [();24] = [(); std::mem::offset_of!(Frame, bypass)];
const _: [();28] = [(); std::mem::offset_of!(Frame, airplane)];
const _: [();32] = [(); std::mem::offset_of!(Frame, data_on)];
const _: [();36] = [(); std::mem::offset_of!(Frame, online)];
const _: [();40] = [(); std::mem::offset_of!(Frame, bars)];
const _: [();44] = [(); std::mem::offset_of!(Frame, registered)];
const _: [();48] = [(); std::mem::offset_of!(Frame, rsrp)];
const _: [();52] = [(); std::mem::offset_of!(Frame, sinr10)];
const _: [();56] = [(); std::mem::offset_of!(Frame, bandwidth)];
const _: [();60] = [(); std::mem::offset_of!(Frame, clients)];
const _: [();64] = [(); std::mem::offset_of!(Frame, temp)];
const _: [();68] = [(); std::mem::offset_of!(Frame, rate_known)];
const _: [();72] = [(); std::mem::offset_of!(Frame, wifi_ready)];
const _: [();76] = [(); std::mem::offset_of!(Frame, cpu)];
const _: [();80] = [(); std::mem::offset_of!(Frame, wifi5)];
const _: [();84] = [(); std::mem::offset_of!(Frame, split)];
const _: [();88] = [(); std::mem::offset_of!(Frame, hst)];
const _: [();92] = [(); std::mem::offset_of!(Frame, roaming)];
const _: [();96] = [(); std::mem::offset_of!(Frame, rev_chg)];
const _: [();100] = [(); std::mem::offset_of!(Frame, traf_pct)];
const _: [();104] = [(); std::mem::offset_of!(Frame, traf_warn)];
const _: [();108] = [(); std::mem::offset_of!(Frame, ca_cnt)];
const _: [();112] = [(); std::mem::offset_of!(Frame, sim_slot)];
const _: [();116] = [(); std::mem::offset_of!(Frame, rx)];
const _: [();308] = [(); std::mem::offset_of!(Frame, tx)];
const _: [();500] = [(); std::mem::offset_of!(Frame, carrier)];
const _: [();580] = [(); std::mem::offset_of!(Frame, ssid)];
const _: [();660] = [(); std::mem::offset_of!(Frame, today)];
const _: [();740] = [(); std::mem::offset_of!(Frame, month)];
const _: [();820] = [(); std::mem::offset_of!(Frame, power)];
const _: [();900] = [(); std::mem::offset_of!(Frame, radio)];
const _: [();980] = [(); std::mem::offset_of!(Frame, detail)];
const _: [();1060] = [(); std::mem::offset_of!(Frame, mihomo)];
const _: [();1140] = [(); std::mem::offset_of!(Frame, mesh)];
const _: [();1220] = [(); std::mem::offset_of!(Frame, rat)];
const _: [();1244] = [(); std::mem::offset_of!(Frame, wifiband)];
const _: [();1268] = [(); std::mem::offset_of!(Frame, band)];
#[cfg(all(target_arch="aarch64",feature="device"))]
unsafe extern "C" {
    #[link_name = "u60_render_v1_289fd6f73dc69d25ea44dbdd0fc302058a0878df80a7c2e878fc7b18d1cd4581"]
    fn u60_render(input:*const Frame,size:usize,pixels:*mut u8,bytes:usize)->i32;
    #[link_name = "u60_render_rgb565_v1_289fd6f73dc69d25ea44dbdd0fc302058a0878df80a7c2e878fc7b18d1cd4581"]
    fn u60_render_rgb565(input:*const Frame,size:usize,pixels:*mut u16,count:usize)->i32;
}
