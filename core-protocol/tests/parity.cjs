'use strict';
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const protocol = require('../browser.js');
const paths = require('../../observatory/console/ui/paths.js');
const inputs = [], expected = [];
function record(input, output) {
  inputs.push(input);
  expected.push(output);
}

const tx = { real_rx_speed: 1250000, real_tx_speed: 0, real_rx_bytes: 9, real_tx_bytes: 11 };
const signal = { nr5g_rsrp: '-89', nr5g_rsrq: -11, nr5g_snr: 18.5, nr5g_bandwidth: 100 };
const base = {
  signal, traffic: tx, battery: { capacity: 0, status: 'Charging' },
  health: { cpu: { overall: 0 }, thermal: { sensors: [{ temperature_c: 39 }] } },
  charger: { charger_connect: true, direct_power_supply_mode: 'enable' },
};
const good = protocol.snapshot(base);
assert.deepEqual(good, {
  version: 1,
  device: { radio_state: 'available', cpu_percent: 0, temperature_c: 39 },
  radio: { generation: 5, rsrp_dbm: -89, rsrq_db: -11, sinr_db: 18.5, bandwidth_mhz: 100, bars: 3 },
  traffic: { rx_bytes_per_second: 1250000, tx_bytes_per_second: 0, rx_bytes: 9, tx_bytes: 11 },
  power: 'bypass', battery_percent: 0,
});
function topics(update) {
  const data = { ...base, ...update };
  const result = protocol.snapshot(data);
  assert(!JSON.stringify(result).includes('private-marker'));
  record({ kind: 'topics', data }, result);
  return result;
}

for (const status of ['Full','Charging','Discharging','Unknown',null]) {
  for (const connected of [true,false,0,1,'enable','disable','1','0','false','true',null,'unknown']) {
    for (const bypass of ['enable','disable',null]) {
      for (const otg of [0,1]) {
        for (const charge of [0,1,null]) {
          const result = topics({
            battery: { status }, charger: {
              charger_connect: connected, direct_power_supply_mode: bypass,
              otg_powerbank_state: otg, charge_status: charge,
            },
          });
          if (otg || [0,false,'disable','0','false'].includes(connected))
            assert.equal(result.power, 'battery');
        }
      }
    }
  }
}
for (const op of [undefined, null, {}, { airplane: { enabled: false } }, { airplane: { enabled: true } }]) {
  for (const mode of ['SA','LTE','ENDC','OFFLINE','NO_SERVICE','SEARCH','SEARCHING','DISCONNECTED']) {
    for (const dbm of [-161,-160,-111,-110,'-95',-80,-20,-19,0,'',null,'NaN']) {
      const result = topics({ operating: op, signal: {
        ...signal, nr5g_rsrp: dbm, lte_rsrp: -97, lte_snr: -13, network_type: mode,
        network_provider: 'private-marker',
      } });
      if (result.device.radio_state !== 'available') {
        assert.equal(result.radio.rsrp_dbm, null);
        assert.equal(result.traffic.tx_bytes_per_second, null);
        assert.equal(result.traffic.rx_bytes, 9);
      }
    }
  }
}
for (const value of [false,true,'',null,{},[],'0x10','NaN','-inf','1.5e2',' -2 ', -1,0,1,100,101,
    12500000000,12500000001,Number.MAX_SAFE_INTEGER,Number.MAX_SAFE_INTEGER+1]) {
  topics({
    battery: { capacity: value, temperature_c: value },
    health: { cpu_pct: value, thermal: { sensors: [null, { temperature_c: 40 }] } },
    traffic: { real_rx_speed: value, rx_speed: 10, tx_speed: value, real_tx_bytes: value },
  });
}
for (const topic of ['signal','traffic','health','operating','battery','charger','clients','other']) {
  const ttl = protocol.maxAgeMs(topic);
  for (const age_ms of [0,ttl,ttl+1,-1,null]) {
    for (const error of [null, 'failed', false]) {
      const data = { seq: 0, data: { count: 0 }, age_ms, error };
      const answer = protocol.freshData(topic, data);
      assert.deepEqual(answer, (age_ms === 0 || age_ms === ttl) && error === null ? data.data : null);
      record({ kind: 'event', topic, data }, answer);
    }
  }
}
const observed = protocol.observer({
  flow: { cpu: 0, elapsed: 4, wan: { down: 12, up: 0 } },
  radio: { generation: 4, dbm: -98, sinr: -31, rsrq: -11 },
});
assert.equal(observed.device.cpu_percent, 0);
assert.equal(observed.traffic.rx_bytes_per_second, 3);
assert.equal(observed.traffic.tx_bytes_per_second, 0);
assert.equal(observed.radio.sinr_db, -31);
assert.equal(observed.power, 'unknown');
assert.equal(observed.traffic.rx_bytes, null);
for (const bad of [{ reset: true }, { elapsed: null }, { elapsed: 21 }]) {
  assert.equal(protocol.observer({ flow: { elapsed: 4, wan: { down: 8 }, ...bad } })
    .traffic.rx_bytes_per_second, null);
}

for (const seq of [-1, null, 1.5, Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER + 1]) {
  const data = { seq, age_ms: 0, error: null, data: { cpu: 0 } };
  record({ kind: 'event', data, topic: 'health' }, protocol.freshData('health', data));
}

for (const elapsed of [0, 1, 4, 20, 21, 2.5, null, '4']) {
  for (const reset of [true, false]) {
    for (const dbm of [-156, -155, -95, -30, -29, null]) {
      const data = {
        flow: { elapsed, reset, cpu: 0, wan: { down: 33, up: 0 } },
        radio: { generation: 4, dbm, sinr: -31, rsrq: -11 },
        battery: { capacity: 70 }, owner: { sampler: 'private-marker' },
      };
      const value = protocol.observer(data);
      assert.equal(value.battery_percent, null);
      assert(!JSON.stringify(value).includes('private-marker'));
      record({ kind: 'observer', data }, value);
    }
  }
}
for (const down of [-1, 0, null, '3', 2.5, 12500000000, 12500000001, Number.MAX_SAFE_INTEGER + 1]) {
  const data = { flow: { elapsed: 1, wan: { down } } };
  record({ kind: 'observer', data }, protocol.observer(data));
}
record({ kind: 'observer', data: null }, protocol.observer(null));

const T = 1800000000;
const marks = ['ok','bad','unknown'];
for (const path of ['wg','ts','unknown']) {
  for (const wg of marks) for (const ts of marks) {
    for (const [age, mesh_s, guards, verified, wg_s, ts_s] of [
      [0,0,9,'ok',0,0], [0,0,8,'ok',1,1], [0,0,9,'bad',1,1],
      [0,0,9,'ok',25,35], [1,0,9,'ok',25,35], [0,0,9,'ok',25,300],
      [1,0,9,'ok',25,300], [2,24,9,'ok',0,0], [26,0,9,'ok',0,0],
      [0,0,9,'ok',null,null], [0,0,9,'ok',-1,1],
    ]) {
      const row = { path, wg, ts, wg_s, ts_s, verified };
      const sample = { at: T, tick: 600, core: { sites: [row,row,row], mesh_s, layout: 'ok', guards } };
      const at = T + age;
      const out = paths.evaluate({ sample, at }).sites.map(
        ({ site, path, wg, ts, current, status }) => ({ site, path, wg, ts, current, status })
      );
      if (guards !== 9) assert(out.every(x => !x.current && x.status === 'guard'));
      record({ kind: 'mesh', data: { schema: 4, sample }, at, tick: 600 + age }, out);
    }
  }
}

if (process.argv[2]) {
  const result = spawnSync(process.argv[2], [], {
    input: JSON.stringify(inputs), encoding: 'utf8', maxBuffer: 8 * 1024 * 1024,
  });
  assert.equal(result.status, 0, result.error?.message || result.stderr);
  const actual = JSON.parse(result.stdout);
  assert.equal(actual.length, expected.length);
  for (let i=0;i<actual.length;i++)
    assert.deepEqual(actual[i], expected[i], JSON.stringify(inputs[i]));
}
console.log('PASS', inputs.length, process.argv[2] ? 'Rust/browser cases' : 'browser cases');
