use crate::{Calibration, Input, InputSource, PowerButton, input::touch::Contacts};
use anyhow::{Context, Result, bail, ensure};
use evdev::{
    AbsoluteAxisCode as Abs, EventSummary, KeyCode as Key, SynchronizationCode as Syn,
    raw_stream::RawDevice,
};
use nix::{
    libc,
    poll::{PollFd, PollFlags, PollTimeout, poll},
};
use std::{
    fs::OpenOptions,
    os::{fd::AsFd, unix::fs::OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct PowerKey {
    device: RawDevice,
    button: PowerButton,
}

pub struct Inputs {
    touch: RawDevice,
    power: Vec<PowerKey>,
    start: Instant,
    contacts: Contacts,
    dropped: bool,
    mt: bool,
}

fn open(path: &Path) -> Result<RawDevice> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    Ok(RawDevice::from_fd(file.into())?)
}

impl Inputs {
    pub fn open(touch_path: Option<&Path>, rotate: bool) -> Result<Self> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir("/dev/input")?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|s| s.to_string_lossy().starts_with("event"))
            })
            .collect();
        paths.sort();
        let mut touch = None;
        let mut power = vec![];
        for path in &paths {
            let Ok(device) = open(path) else {
                continue;
            };
            let is_touch =
                touch_path.map_or_else(|| device.name() == Some("sitronix_ts_i2c"), |p| p == path);
            if is_touch {
                touch = Some(device);
            } else if device
                .supported_keys()
                .is_some_and(|keys| keys.contains(Key::KEY_POWER))
            {
                power.push(PowerKey {
                    device,
                    button: PowerButton::default(),
                });
            }
        }
        let Some(mut touch) = touch else {
            bail!("Sitronix touch input not found; use --touch /dev/input/eventN to override");
        };
        ensure!(
            !power.is_empty(),
            "power key not found; refuse a trial without a wake button"
        );
        let axes = touch
            .supported_absolute_axes()
            .context("touch has no absolute axes")?;
        let mt = axes.contains(Abs::ABS_MT_POSITION_X) && axes.contains(Abs::ABS_MT_POSITION_Y);
        ensure!(
            !mt || axes.contains(Abs::ABS_MT_SLOT),
            "MT protocol A is not supported; expected the U60 slot protocol"
        );
        let (x, y) = if mt {
            (Abs::ABS_MT_POSITION_X, Abs::ABS_MT_POSITION_Y)
        } else {
            (Abs::ABS_X, Abs::ABS_Y)
        };
        ensure!(
            axes.contains(x) && axes.contains(y),
            "touch X/Y axes missing"
        );
        let abs = touch.get_abs_state()?;
        let ax = abs[x.0 as usize];
        let ay = abs[y.0 as usize];
        if mt {
            ensure!(
                abs[Abs::ABS_MT_SLOT.0 as usize].maximum < 16
                    && abs[Abs::ABS_MT_SLOT.0 as usize].minimum == 0,
                "unsupported slot range"
            );
        }
        let calibration =
            Calibration::new((ax.minimum, ax.maximum), (ay.minimum, ay.maximum), rotate)?;
        // Only grab touch. Power remains available to the firmware for long press/shutdown.
        touch.grab().context("exclusive touch access")?;
        eprintln!(
            "input: {} x={}..{} y={}..{} touch_rotation={} power_keys={}",
            touch.name().unwrap_or("touch"),
            ax.minimum,
            ax.maximum,
            ay.minimum,
            ay.maximum,
            if rotate { 180 } else { 0 },
            power.len()
        );
        Ok(Self {
            touch,
            power,
            start: Instant::now(),
            contacts: Contacts::new(calibration, ax.value, ay.value),
            dropped: false,
            mt,
        })
    }
}

impl InputSource for Inputs {
    fn power_held(&self) -> bool {
        self.power.iter().any(|p| p.button.held())
    }

    fn wait(&mut self, timeout: Duration) -> Result<()> {
        let mut fds = vec![PollFd::new(self.touch.as_fd(), PollFlags::POLLIN)];
        fds.extend(
            self.power
                .iter()
                .map(|p| PollFd::new(p.device.as_fd(), PollFlags::POLLIN)),
        );
        match poll(
            &mut fds,
            PollTimeout::try_from(timeout).unwrap_or(PollTimeout::MAX),
        ) {
            Err(nix::errno::Errno::EINTR) => Ok(()),
            Err(e) => Err(e.into()),
            Ok(_) => {
                ensure!(
                    !fds.iter().any(|f| f.revents().is_some_and(|r| r.intersects(
                        PollFlags::POLLERR | PollFlags::POLLHUP | PollFlags::POLLNVAL
                    ))),
                    "input device disconnected"
                );
                Ok(())
            }
        }
    }

    fn read(&mut self) -> Result<Vec<Input>> {
        let mut output = Vec::new();
        let events = match self.touch.fetch_events() {
            Ok(events) => events.collect::<Vec<_>>(),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => vec![],
            Err(e) => return Err(e.into()),
        };
        for event in events {
            let summary = event.destructure();
            if matches!(
                summary,
                EventSummary::Synchronization(_, Syn::SYN_DROPPED, _)
            ) {
                self.dropped = true;
                output.push(self.contacts.cancel());
                continue;
            }
            if self.dropped {
                if matches!(
                    summary,
                    EventSummary::Synchronization(_, Syn::SYN_REPORT, _)
                ) {
                    self.dropped = false;
                    // Reset to the kernel's current slot, but require a fresh tracking ID / press.
                    self.contacts.slot = self.touch.get_abs_state()?[Abs::ABS_MT_SLOT.0 as usize]
                        .value
                        .clamp(0, 15) as usize;
                }
                continue;
            }
            match summary {
                EventSummary::AbsoluteAxis(_, Abs::ABS_MT_SLOT, v) if self.mt => {
                    self.contacts.slot = v as usize;
                }
                EventSummary::AbsoluteAxis(_, axis, v) => {
                    let Some(c) = self.contacts.current() else {
                        continue;
                    };
                    if (self.mt && axis == Abs::ABS_MT_POSITION_X)
                        || (!self.mt && axis == Abs::ABS_X)
                    {
                        c.x = v;
                    }
                    if (self.mt && axis == Abs::ABS_MT_POSITION_Y)
                        || (!self.mt && axis == Abs::ABS_Y)
                    {
                        c.y = v;
                    }
                    if self.mt && axis == Abs::ABS_MT_TRACKING_ID {
                        c.active = v >= 0;
                    }
                }
                EventSummary::Key(_, Key::BTN_TOUCH, v) if !self.mt => {
                    if let Some(c) = self.contacts.current() {
                        c.active = v != 0;
                    }
                }
                EventSummary::Synchronization(_, Syn::SYN_REPORT, _) => {
                    output.extend(self.contacts.report())
                }
                _ => {}
            }
        }
        for power in &mut self.power {
            let events = match power.device.fetch_events() {
                Ok(events) => events.collect::<Vec<_>>(),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => vec![],
                Err(e) => return Err(e.into()),
            };
            for event in events {
                match event.destructure() {
                    EventSummary::Key(_, Key::KEY_POWER, 1) => {
                        power.button.press(self.start.elapsed())
                    }
                    EventSummary::Key(_, Key::KEY_POWER, 0) => {
                        output.extend(power.button.release(self.start.elapsed()))
                    }
                    EventSummary::Synchronization(_, Syn::SYN_DROPPED, _) => power.button.cancel(),
                    _ => {}
                }
            }
            output.extend(power.button.poll(self.start.elapsed()));
        }
        Ok(output)
    }
}

impl Drop for Inputs {
    fn drop(&mut self) {
        let _ = self.touch.ungrab();
    }
}
