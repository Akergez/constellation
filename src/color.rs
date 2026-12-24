use crate::strip;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Calibration {
    pub gain: [u8; 3],
    /// Exponent in hundredths, so 100 is the identity curve.
    pub gamma: u16,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            gain: [100; 3],
            gamma: 100,
        }
    }
}

impl Calibration {
    pub fn apply(self, rgb: [u8; 3], brightness: u8) -> [f32; 3] {
        std::array::from_fn(|i| {
            let value = rgb[i] as f32;
            let corrected = if self.gamma == 100 {
                value
            } else {
                255. * (value / 255.).powf(self.gamma as f32 / 100.)
            };
            corrected * (self.gain[i] as f32 / 100.) * brightness as f32 / 100.
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub brightness: u8,
    pub smoothing: u8,
    pub color: Calibration,
    pub strip: strip::Layout,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            brightness: 75,
            smoothing: 50,
            color: Calibration::default(),
            strip: strip::Layout::default(),
        }
    }
}

impl Settings {
    pub fn load(data: &[u8]) -> Self {
        let mut settings = match serde_json::from_slice::<[u8; 2]>(data) {
            Ok([brightness, smoothing]) => Self {
                brightness,
                smoothing,
                ..Self::default()
            },
            Err(_) => serde_json::from_slice(data).unwrap_or_default(),
        };
        settings.brightness = settings.brightness.min(100);
        if !matches!(settings.smoothing, 0 | 50 | 80) {
            settings.smoothing = 50;
        }
        settings.color.gain = settings.color.gain.map(|v| v.min(100));
        settings.color.gamma = settings.color.gamma.clamp(50, 300);
        settings.strip = settings.strip.sanitize();
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_by_default() {
        for v in 0..=255 {
            assert_eq!(Calibration::default().apply([v; 3], 100), [v as f32; 3]);
        }
    }

    #[test]
    fn blue_trim_preserves_other_channels_and_gamma_preserves_white() {
        let color = Calibration {
            gain: [100, 100, 80],
            gamma: 200,
        };
        assert_eq!(color.apply([255; 3], 100), [255., 255., 204.]);
        assert_eq!(color.apply([0; 3], 100), [0.; 3]);
        assert_eq!(
            color.apply([128; 3], 50).map(|v| v.round() as u8),
            [32, 32, 26]
        );
    }

    #[test]
    fn upgrades_preferences_and_remembers_calibration() {
        let mut settings = Settings::load(b"[42,80]");
        assert_eq!((settings.brightness, settings.smoothing), (42, 80));
        assert_eq!(settings.color, Calibration::default());
        assert_eq!(settings.strip, strip::Layout::default());
        settings.color.gain[2] = 82;
        settings.color.gamma = 135;
        settings.strip = strip::Layout {
            top: 24,
            bottom: 0,
            left: 14,
            right: 14,
        };
        let reloaded = Settings::load(&serde_json::to_vec(&settings).unwrap());
        assert_eq!(reloaded.color, settings.color);
        assert_eq!(reloaded.strip, settings.strip);
    }
}
