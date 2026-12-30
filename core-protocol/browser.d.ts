export type TopicEvent<T> = {
  seq: number;
  age_ms: number;
  error: string | null;
  data: T | null;
};

type Traffic = {
  rx_bytes_per_second: number | null;
  tx_bytes_per_second: number | null;
  rx_bytes: number | null;
  tx_bytes: number | null;
};

export type Snapshot = {
  version: 1;
  device: {
    radio_state: "available" | "airplane" | "unknown";
    cpu_percent: number | null;
    temperature_c: number | null;
  };
  radio: {
    generation: 4 | 5 | null;
    rsrp_dbm: number | null;
    sinr_db: number | null;
    rsrq_db: number | null;
    bandwidth_mhz: number | null;
    bars: number | null;
  };
  traffic: Traffic;
  power: "unknown" | "battery" | "charging" | "external" | "bypass" | "full";
  battery_percent: number | null;
};

export type SiteView = {
  path: "wg" | "ts" | "unknown";
  wg: "ok" | "bad" | "unknown";
  ts: "ok" | "bad" | "unknown";
  current: boolean;
  status: "stale" | "guard" | "unverified" | "both_failed" | "probe_failed"
    | "backup" | "standby_failed" | "standby_unknown" | "primary";
};

declare global {
  var U60Protocol: {
    readonly policy: Readonly<Record<string, number>>;
    maxAgeMs(topic: string): number;
    freshData<T>(topic: string, event?: TopicEvent<T>): T | null;
    snapshot(topics: Partial<Record<"operating" | "signal" | "traffic" | "health" | "battery" | "charger", unknown>>): Snapshot;
    traffic(data: unknown, available?: boolean): Traffic;
    observer(sample: unknown): Snapshot;
    site(path: unknown, wg: unknown, ts: unknown, recent: boolean, guarded: boolean): SiteView;
  };
}
