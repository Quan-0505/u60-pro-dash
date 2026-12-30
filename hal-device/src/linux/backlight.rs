use crate::Backlight;
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub struct SysfsBacklight {
    path: PathBuf,
    original: String,
    max: u32,
    last: Option<u32>,
}
impl SysfsBacklight {
    pub fn open(path: &Path) -> Result<Self> {
        let original = fs::read_to_string(path)?;
        let max = fs::read_to_string(path.with_file_name("max_brightness"))?
            .trim()
            .parse::<u32>()?;
        ensure!(max > 0, "invalid backlight maximum");
        Ok(Self {
            path: path.into(),
            original,
            max,
            last: None,
        })
    }
}

impl Backlight for SysfsBacklight {
    fn set(&mut self, percent: i32) -> Result<()> {
        let value = (self.max as u64 * percent.clamp(0, 100) as u64 / 100) as u32;
        if self.last != Some(value) {
            fs::write(&self.path, value.to_string())?;
            self.last = Some(value);
        }
        Ok(())
    }
}
impl Drop for SysfsBacklight {
    fn drop(&mut self) {
        let _ = fs::write(&self.path, &self.original);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_original_level_after_session_error() -> Result<()> {
        let sys = tempfile::tempdir()?;
        let path = sys.path().join("brightness");
        fs::write(&path, "123\n")?;
        fs::write(sys.path().join("max_brightness"), "255\n")?;
        let run = || -> Result<()> {
            let mut bl = SysfsBacklight::open(&path)?;
            for (pct, raw) in [(-3, "0"), (50, "127"), (101, "255")] {
                bl.set(pct)?;
                assert_eq!(fs::read_to_string(&path)?, raw);
            }
            anyhow::bail!("session interrupted")
        };
        assert_eq!(run().unwrap_err().to_string(), "session interrupted");
        assert_eq!(fs::read_to_string(path)?, "123\n");
        Ok(())
    }

    #[test]
    fn rejects_invalid_maximum_without_writing() -> Result<()> {
        let sys = tempfile::tempdir()?;
        let path = sys.path().join("brightness");
        fs::write(&path, "67")?;
        for value in ["0", "", "-2"] {
            fs::write(sys.path().join("max_brightness"), value)?;
            assert!(SysfsBacklight::open(&path).is_err());
            assert_eq!(fs::read_to_string(&path)?, "67");
        }
        Ok(())
    }
}
