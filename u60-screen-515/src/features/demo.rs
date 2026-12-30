//! Offline frames use the same read keys as the live page builders.
use super::Data;
use adapter_firmware::Mock;

pub fn timeline(id: &str) -> Option<impl Iterator<Item = Data> + '_> {
    Some((0..Mock::frame_count(id)?).map(move |i| {
        Mock::at(i)
            .readings(id)
            .into_iter()
            .map(|(key, value)| (key.into(), Ok(value)))
            .collect()
    }))
}
