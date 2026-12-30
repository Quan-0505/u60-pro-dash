use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub enum Locale {
    #[serde(rename = "zh-Hant")]
    Traditional = 1,
    #[serde(rename = "en")]
    English = 2,
    #[serde(rename = "ja")]
    Japanese = 3,
    #[serde(rename = "ko")]
    Korean = 4,
    #[default]
    #[serde(rename = "zh-Hans", other)]
    Simplified = 0,
}
impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Self::Simplified => "zh-Hans",
            Self::Traditional => "zh-Hant",
            Self::English => "en",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        }
    }
    pub fn parse(code: &str) -> Option<Self> {
        match code {
            "zh-Hans" => Some(Self::Simplified),
            "zh-Hant" => Some(Self::Traditional),
            "en" => Some(Self::English),
            "ja" => Some(Self::Japanese),
            "ko" => Some(Self::Korean),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub follow_system: bool,
    pub night: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Dark(bool),
    System,
    Toggle,
    Wallpaper,
}

impl Theme {
    pub fn apply(&mut self, change: Change) {
        self.follow_system = change == Change::System;
        match change {
            Change::System => {}
            Change::Dark(dark) => self.dark = dark,
            Change::Toggle => self.dark = !self.dark,
            Change::Wallpaper => {
                if self.dark && self.night >= 2 {
                    self.dark = false;
                } else {
                    self.night = if self.dark { self.night + 1 } else { 0 };
                    self.dark = true;
                }
            }
        }
    }
}

pub fn wallpaper(dark: bool, night: i32) -> i32 {
    if dark { night.clamp(0, 2) } else { 3 }
}

pub fn parse_color(value: &str) -> Option<[u8; 3]> {
    let digits = value.strip_prefix('#').unwrap_or(value);
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn readable_accent(rgb: [u8; 3], dark: bool) -> [u8; 3] {
    // The exact chosen color is kept for swatches; text gets >= 4.5:1 contrast.
    let bg = if dark { [39, 52, 69] } else { [255, 255, 255] };
    let mut color = rgb;
    for _ in 0..32 {
        if contrast(color, bg) >= 4.5 {
            break;
        }
        color = color.map(|v| {
            if dark {
                v.saturating_add(8)
            } else {
                v.saturating_sub(8)
            }
        });
    }
    color
}

pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    fn luminance(rgb: [u8; 3]) -> f32 {
        let c = rgb.map(|v| {
            let n = v as f32 / 255.;
            if n <= 0.04045 {
                n / 12.92
            } else {
                ((n + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }
    let x = luminance(a);
    let y = luminance(b);
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn button_ink(rgb: [u8; 3]) -> [u8; 3] {
    if contrast(rgb, [255, 255, 255]) >= contrast(rgb, [0, 0, 0]) {
        [255, 255, 255]
    } else {
        [0, 0, 0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpaper_cycle_and_system_mode_preserve_night_preference() {
        let mut t = Theme {
            dark: false,
            follow_system: true,
            night: 2,
        };
        for id in [0, 1, 2, 3, 0, 1, 2, 3] {
            t.apply(Change::Wallpaper);
            assert_eq!(wallpaper(t.dark, t.night), id);
            assert!(!t.follow_system);
        }
        assert_eq!(t.night, 2);
        t.apply(Change::System);
        assert!(t.follow_system && !t.dark);
        t.apply(Change::Toggle);
        assert!(!t.follow_system && t.dark);
        assert_eq!(wallpaper(t.dark, t.night), 2);
        t.apply(Change::Dark(false));
        assert_eq!(wallpaper(t.dark, t.night), 3);
        assert_eq!(wallpaper(true, 99), 2);
        assert_eq!(wallpaper(true, -1), 0);
    }

    #[test]
    fn input_and_contrast_cover_both_palettes() {
        assert_eq!(parse_color("#00FF7a"), Some([0, 255, 122]));
        assert_eq!(parse_color("aa12BC"), Some([170, 18, 188]));
        for input in ["+12345", "##12345", "AABCDE0", "#蓝色", "   FFF"] {
            assert!(parse_color(input).is_none());
        }
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    let color = [r, g, b];
                    assert!(contrast(color, button_ink(color)) >= 4.5);
                    assert!(contrast([255; 3], readable_accent(color, false)) >= 4.5);
                    assert!(contrast([39, 52, 69], readable_accent(color, true)) >= 4.5);
                }
            }
        }
    }
}
