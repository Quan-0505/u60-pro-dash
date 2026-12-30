// Browser adapter for v1. Only normalized measurements and public path states leave this module.
(() => {
  'use strict';
  // @policy
  const policy = Object.freeze({
    VERSION: 1,
    OBSERVER_SCHEMA: 4,
    VIEW_SCHEMA: 5,
    REVIEW_VERSION: 7,
    GUARDS: 9,
    FRAME_TTL: 6,
    CORE_TTL: 30,
    ROUTE_TTL: 25,
    ACTIVE_TS_TTL: 35,
    STANDBY_TS_TTL: 300,
    HEARTBEAT_TTL: 18,
    PROXY_TTL: 95,
    TARGET_TTL: 300,
    PROGRESS_TTL: 90,
    MAX_SKEW: 3,
    TRAFFIC_MS: 2000,
    SIGNAL_MS: 4000,
    OPERATING_MS: 5000,
    POWER_MS: 10000,
    CLIENTS_MS: 20000,
    OTHER_MS: 60000,
    MIN_RSRP: -160.0,
    MAX_RSRP: -20.0,
    MAX_RATE: 12500000000.0,
    REVIEW_TTL: 24,
    PEER_TTL: 21,
    MESH_VERSION: 3,
    STREAM_IDLE: 45,
    FLOW_SECONDS: 20,
    M4_MIN_RSRP: -155.0,
    M4_MAX_RSRP: -30.0,
    M4_MIN_SINR: -35.0,
    M4_MAX_SINR: 55.0,
    M4_MIN_RSRQ: -40.0,
    STRONG_DBM: -80.0,
    GOOD_DBM: -95.0,
    FAIR_DBM: -110.0,
    MAX_SAFE_INTEGER: 9007199254740991,
  });
  // @end-policy

  function number(value, min = -Infinity, max = Infinity) {
    if (typeof value === 'string' && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(value.trim()))
      value = Number(value);
    return Number.isFinite(value) && min <= value && value <= max ? value : null;
  }

  function flag(value) {
    if ([true, 1, '1', 'true', 'enable'].includes(value)) return true;
    if ([false, 0, '0', 'false', 'disable'].includes(value)) return false;
    return null;
  }

  function power(battery, charger) {
    const connected = flag(charger?.charger_connect);
    const bypass = flag(charger?.direct_power_supply_mode);
    const status = battery?.status;
    if (connected === false || flag(charger?.otg_powerbank_state)) return 'battery';
    if (connected) {
      if (bypass) return 'bypass';
      if (status === 'Full') return 'full';
      const charging = number(charger.charge_status);
      return charging === 1 || (charging === null && status === 'Charging') ? 'charging' : 'external';
    }
    if (status === 'Charging' || status === 'Full')
      return bypass ? 'bypass' : status === 'Full' ? 'full' : 'charging';
    return status === 'Discharging' ? 'battery' : 'unknown';
  }

  function maxAgeMs(topic) {
    switch (topic) {
      case 'traffic': return policy.TRAFFIC_MS;
      case 'signal': case 'health': return policy.SIGNAL_MS;
      case 'battery': case 'charger': return policy.POWER_MS;
      case 'operating': return policy.OPERATING_MS;
      case 'clients': return policy.CLIENTS_MS;
      default: return policy.OTHER_MS;
    }
  }

  // Age at delivery. The SSE server suppresses unchanged samples.
  function freshData(topic, event) {
    return event?.error == null && Number.isSafeInteger(event?.seq) && event.seq >= 0 &&
      Number.isSafeInteger(event.age_ms) && event.age_ms >= 0 && event.age_ms <= maxAgeMs(topic)
      ? event.data ?? null : null;
  }

  function bars(dbm) {
    return dbm === null ? null : dbm >= policy.STRONG_DBM ? 4 : dbm >= policy.GOOD_DBM ? 3 : dbm >= policy.FAIR_DBM ? 2 : 1;
  }

  function radio(signal) {
    const off = ['NO_SERVICE','OFFLINE','DISCONNECTED','SEARCH','SEARCHING'].includes(signal?.network_type);
    const nr = number(signal?.nr5g_rsrp, policy.MIN_RSRP, policy.MAX_RSRP);
    const lte = number(signal?.lte_rsrp, policy.MIN_RSRP, policy.MAX_RSRP);
    const key = nr !== null ? 'nr5g' : 'lte';
    const dbm = off ? null : nr ?? lte;
    return {
      generation: dbm === null ? null : nr !== null ? 5 : 4,
      rsrp_dbm: dbm,
      sinr_db: off ? null : number(signal?.[key + '_snr'], -30, 60),
      rsrq_db: off ? null : number(signal?.[key + '_rsrq'], -50, 0),
      bandwidth_mhz: off ? null : number(signal?.[key + '_bandwidth'], 1, 400),
      bars: off ? 0 : bars(dbm),
    };
  }

  function traffic(raw, available = true) {
    const speed = key => available
      ? number(raw?.['real_' + key + '_speed'] ?? raw?.[key + '_speed'], 0, policy.MAX_RATE) : null;
    return {
      rx_bytes_per_second: speed('rx'),
      tx_bytes_per_second: speed('tx'),
      rx_bytes: number(raw?.real_rx_bytes, 0, Number.MAX_SAFE_INTEGER),
      tx_bytes: number(raw?.real_tx_bytes, 0, Number.MAX_SAFE_INTEGER),
    };
  }

  function snapshot({ operating, signal, traffic: raw, health, battery, charger }) {
    const airplane = operating?.airplane?.enabled;
    const available = operating === undefined || airplane === false;
    let temp = number(battery?.temperature_c);
    const sensors = health?.thermal?.sensors;
    if (temp === null && Array.isArray(sensors)) {
      for (const sensor of sensors) {
        const value = number(sensor?.temperature_c, -40, 150);
        if (value !== null && (temp === null || value > temp)) temp = value;
      }
    }
    return {
      version: policy.VERSION,
      device: {
        radio_state: available ? 'available' : airplane === true ? 'airplane' : 'unknown',
        cpu_percent: number(number(health?.cpu?.overall) ?? health?.cpu_pct, 0, 100),
        temperature_c: number(temp, -50, 110),
      },
      radio: radio(available ? signal : null),
      traffic: traffic(raw, available),
      power: power(battery, charger),
      battery_percent: number(battery?.capacity, 0, 100),
    };
  }

  // M4 has interval deltas, no charging feed and no lifetime byte counters.
  function observer(sample) {
    const { flow, radio: measured } = sample ?? {};
    const dt = flow?.elapsed;
    const rate = key => {
      const bytes = flow?.wan?.[key];
      if (flow?.reset != null && flow.reset !== false) return null;
      return Number.isSafeInteger(bytes) && bytes >= 0 && Number.isSafeInteger(dt)
        && dt >= 1 && dt <= policy.FLOW_SECONDS ? bytes / dt : null;
    };
    const value = snapshot({ operating: null, health: { cpu_pct: flow?.cpu } });
    value.traffic = traffic({ rx_speed: rate('down'), tx_speed: rate('up') });
    const dbm = number(measured?.dbm, policy.M4_MIN_RSRP, policy.M4_MAX_RSRP);
    if (dbm !== null && [4, 5].includes(measured.generation)) {
      value.device.radio_state = 'available';
      value.radio = {
        generation: measured.generation, rsrp_dbm: dbm,
        sinr_db: number(measured.sinr, policy.M4_MIN_SINR, policy.M4_MAX_SINR), rsrq_db: number(measured.rsrq, policy.M4_MIN_RSRQ, 0),
        bandwidth_mhz: null, bars: bars(dbm),
      };
    }
    return value;
  }

  function site(path, wg, ts, recent, guarded) {
    if (!recent || !guarded || !['wg', 'ts'].includes(path)) path = 'unknown';
    const mark = v => path !== 'unknown' && ['ok', 'bad'].includes(v) ? v : 'unknown';
    wg = mark(wg);
    ts = mark(ts);
    const bearing = path === 'ts' ? ts : wg;
    const current = bearing === 'ok';
    const status = !recent ? 'stale' : !guarded ? 'guard' : path === 'unknown' ? 'unverified' :
      wg === 'bad' && ts === 'bad' ? 'both_failed' : bearing === 'bad' ? 'probe_failed' :
      !current ? 'stale' : path === 'ts' ? 'backup' : ts === 'bad' ? 'standby_failed' :
      ts === 'unknown' ? 'standby_unknown' : 'primary';
    return { path, wg, ts, current, status };
  }

  const api = Object.freeze({ policy, maxAgeMs, freshData, snapshot, traffic, observer, site });
  if (typeof module === 'object' && module.exports) module.exports = api;
  else globalThis.U60Protocol = api;
})();
