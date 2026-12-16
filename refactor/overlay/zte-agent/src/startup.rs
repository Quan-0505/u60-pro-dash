#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Cold,
    HotReload,
}

impl Mode {
    fn parse(value: Option<&str>) -> Result<Self, &'static str> {
        match value {
            None | Some("cold") => Ok(Self::Cold),
            Some("hot-reload") => Ok(Self::HotReload),
            Some(_) => Err("ZTE_AGENT_STARTUP_MODE must be cold or hot-reload"),
        }
    }

    pub(crate) fn from_environment() -> Result<Self, &'static str> {
        match std::env::var("ZTE_AGENT_STARTUP_MODE") {
            Ok(value) => Self::parse(Some(&value)),
            Err(std::env::VarError::NotPresent) => Self::parse(None),
            Err(std::env::VarError::NotUnicode(_)) => Err("invalid startup mode encoding"),
        }
    }

    /// Device recovery and its event-driven workers are cold-start work.
    pub(crate) fn cold_only(self, restore: impl FnOnce()) {
        if self == Self::Cold {
            restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_mode_requires_an_explicit_valid_value() {
        assert_eq!(Mode::parse(None), Ok(Mode::Cold));
        assert_eq!(Mode::parse(Some("cold")), Ok(Mode::Cold));
        assert_eq!(Mode::parse(Some("hot-reload")), Ok(Mode::HotReload));
        assert!(Mode::parse(Some("hot_relod")).is_err());
    }

    #[test]
    fn hot_reload_does_not_invoke_device_restore() {
        Mode::HotReload.cold_only(|| panic!("hot reload called device restore"));
        let mut restored = 0;
        Mode::Cold.cold_only(|| restored += 1);
        assert_eq!(restored, 1);
    }
}
