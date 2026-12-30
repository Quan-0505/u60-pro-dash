//! Host-only differential test. One JSON array on stdin, one reply on stdout.
use core_protocol::{
    projection::{Facts, project},
    telemetry::{Snapshot, TopicEvent, max_age_ms},
};
use serde_json::{Value, json};
use std::io;

fn main() {
    let cases: Vec<Value> = serde_json::from_reader(io::stdin().lock()).unwrap();
    let outputs: Vec<Value> = cases
        .iter()
        .map(|case| {
            let raw = &case["data"];
            match case["kind"].as_str().unwrap() {
                "topics" => json!(Snapshot::read(
                    raw.get("operating"),
                    &raw["signal"],
                    &raw["traffic"],
                    &raw["health"],
                    &raw["battery"],
                    &raw["charger"]
                )),
                "observer" => json!(Snapshot::from_observer(raw)),
                "event" => {
                    let ttl = max_age_ms(case["topic"].as_str().unwrap());
                    json!(
                        TopicEvent::read(raw)
                            .filter(|e| e.error.is_none() && e.age_ms <= ttl)
                            .and_then(|e| e.data)
                    )
                }
                "mesh" => {
                    let at = case["at"].as_u64().unwrap();
                    let tick = case["tick"].as_u64().unwrap();
                    let facts = Facts::from_observer(raw, at, tick);
                    let screen = project(&facts, at, tick, false).unwrap();
                    let web = project(&facts, at, tick, true).unwrap();
                    assert_eq!(screen["sites"], web["view"]["sites"]);
                    screen["sites"].clone()
                }
                _ => panic!("unknown differential input"),
            }
        })
        .collect();
    serde_json::to_writer(io::stdout().lock(), &outputs).unwrap();
}
