use adapter_firmware::{DeviceAdapter, MANIFEST_VERSION, Mock, Mwrt739, PAGES, Stock515};
use serde_json::json;

fn main() {
    let rows: Vec<_> = PAGES
        .iter()
        .map(|&(cap, ids)| {
            let mut row = json!({"capability":cap,"pages":ids});
            for set in [
                Stock515::CAPABILITIES,
                Mwrt739::CAPABILITIES,
                Mock::CAPABILITIES,
            ] {
                row[serde_json::to_value(set.profile).unwrap().as_str().unwrap()] =
                    json!(set.access(cap));
            }
            row
        })
        .collect();
    println!("{}", json!({"version":MANIFEST_VERSION,"groups":rows}));
}
