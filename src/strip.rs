use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

pub const MAX_LEDS: usize = 255;
pub const MAX_SIDE: u8 = 100;

/// LED counts per side of the screen (physical order: left bottom→top, top left→right,
/// right top→bottom, bottom right→left).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub top: u8,
    pub bottom: u8,
    pub left: u8,
    pub right: u8,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            top: 31,
            bottom: 31,
            left: 17,
            right: 17,
        }
    }
}

impl Layout {
    pub fn total(self) -> usize {
        self.left as usize + self.top as usize + self.right as usize + self.bottom as usize
    }

    /// Clamps each side to `MAX_SIDE` and ensures the total fits in Skydimo's 1-byte count (`MAX_LEDS`).
    pub fn sanitize(mut self) -> Self {
        let mut remaining = MAX_LEDS;
        for side in [
            &mut self.top,
            &mut self.bottom,
            &mut self.left,
            &mut self.right,
        ] {
            let cap = remaining.min(MAX_SIDE as usize) as u8;
            *side = (*side).min(cap);
            remaining -= *side as usize;
        }
        self
    }

    /// Returns the maximum value a side can take without exceeding `MAX_SIDE` or `MAX_LEDS` total.
    pub fn max_for(self, current: u8) -> u8 {
        let others = self.total().saturating_sub(current as usize);
        MAX_LEDS.saturating_sub(others).min(MAX_SIDE as usize) as u8
    }

    /// Normalized `[hmin, hmax, vmin, vmax]` sampling zones in physical strip order.
    pub fn zones(self) -> Vec<[f64; 4]> {
        let mut zones = Vec::with_capacity(self.total());
        let left = self.left as usize;
        for i in 0..left {
            zones.push([
                0.0,
                0.05,
                (left - 1 - i) as f64 / left as f64,
                (left - i) as f64 / left as f64,
            ]);
        }
        let top = self.top as usize;
        for i in 0..top {
            zones.push([
                i as f64 / top as f64,
                (i + 1) as f64 / top as f64,
                0.0,
                0.08,
            ]);
        }
        let right = self.right as usize;
        for i in 0..right {
            zones.push([
                0.95,
                1.0,
                i as f64 / right as f64,
                (i + 1) as f64 / right as f64,
            ]);
        }
        let bottom = self.bottom as usize;
        for i in 0..bottom {
            zones.push([
                (bottom - 1 - i) as f64 / bottom as f64,
                (bottom - i) as f64 / bottom as f64,
                0.92,
                1.0,
            ]);
        }
        zones
    }
}

fn check(rc: libc::c_int) -> io::Result<()> {
    if rc == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Acquire the port without waiting. TIOCEXCL cannot evict existing openers.
pub fn open(path: &str) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
        .open(path)?;
    let fd = file.as_raw_fd();
    // SAFETY: file owns fd throughout; tcgetattr initializes the struct on success.
    unsafe {
        check(libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB))?;
        check(libc::ioctl(fd, libc::TIOCEXCL))?;
        let mut attrs = std::mem::MaybeUninit::uninit();
        check(libc::tcgetattr(fd, attrs.as_mut_ptr()))?;
        let mut attrs = attrs.assume_init();
        libc::cfmakeraw(&mut attrs);
        attrs.c_cflag &= !(libc::CSTOPB | libc::CRTSCTS);
        attrs.c_cflag |= libc::CLOCAL | libc::CREAD;
        check(libc::cfsetispeed(&mut attrs, libc::B115200))?;
        check(libc::cfsetospeed(&mut attrs, libc::B115200))?;
        check(libc::tcsetattr(fd, libc::TCSANOW, &attrs))?;
    }
    Ok(file)
}

pub fn packet(colors: &[[u8; 3]]) -> Vec<u8> {
    let count = colors.len().min(MAX_LEDS);
    let mut bytes = Vec::with_capacity(6 + count * 3);
    bytes.extend_from_slice(b"Ada\0\0");
    bytes.push(count as u8);
    for color in &colors[..count] {
        bytes.extend_from_slice(color);
    }
    bytes
}

/// Packed RGB, top row first. Empty or incomplete frames yield black.
pub fn sample(rgb: &[u8], width: usize, height: usize, zones: &[[f64; 4]]) -> Vec<[u8; 3]> {
    if width == 0 || height == 0 || width > rgb.len() / 3 / height {
        return vec![[0; 3]; zones.len()];
    }
    zones
        .iter()
        .map(|&[left, right, top, bottom]| {
            let x0 = ((left * width as f64).floor() as usize).min(width - 1);
            let x1 = ((right * width as f64).ceil() as usize)
                .max(x0 + 1)
                .min(width);
            let y0 = ((top * height as f64).floor() as usize).min(height - 1);
            let y1 = ((bottom * height as f64).ceil() as usize)
                .max(y0 + 1)
                .min(height);
            let mut sum = [0u64; 3];
            for y in y0..y1 {
                let row = y * width;
                for pixel in rgb[3 * (row + x0)..3 * (row + x1)].chunks_exact(3) {
                    for i in 0..3 {
                        sum[i] += u64::from(pixel[i]);
                    }
                }
            }
            let count = ((x1 - x0) * (y1 - y0)) as u64;
            sum.map(|v| (v / count) as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skydimo_header_and_rgb_order() {
        assert_eq!(packet(&[]), b"Ada\0\0\0".to_vec());
        assert_eq!(
            packet(&[[1, 2, 3], [4, 5, 6]]),
            b"Ada\0\0\x02\x01\x02\x03\x04\x05\x06".to_vec()
        );
        let bytes = packet(&[[42; 3]; 256]);
        assert_eq!(&bytes[..6], b"Ada\0\0\xff");
        assert_eq!(bytes.len(), 6 + 255 * 3);
    }

    #[test]
    fn default_layout_matches_legacy_96_zones() {
        let legacy: Vec<[f64; 4]> = serde_json::from_str(include_str!("layout.json")).unwrap();
        let generated = Layout::default().zones();
        assert_eq!(generated.len(), legacy.len());
        for (a, b) in generated.iter().zip(&legacy) {
            for i in 0..4 {
                assert!((a[i] - b[i]).abs() < 1e-4, "zone mismatch: {a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn layout_supports_zero_sides_and_clamps_total() {
        let three_sided = Layout {
            top: 20,
            bottom: 0,
            left: 10,
            right: 10,
        };
        assert_eq!(three_sided.total(), 40);
        assert_eq!(three_sided.zones().len(), 40);

        let huge = Layout {
            top: 100,
            bottom: 100,
            left: 100,
            right: 100,
        }
        .sanitize();
        assert_eq!(huge.total(), MAX_LEDS);
    }

    #[test]
    fn all_zones_cover_a_single_pixel() {
        let zones = Layout::default().zones();
        let colors = sample(&[9, 17, 255], 1, 1, &zones);
        assert_eq!(colors, vec![[9, 17, 255]; 96]);
        assert_eq!(&packet(&colors)[..6], b"Ada\0\0\x60");
    }

    #[test]
    fn first_zone_averages_bottom_left_pair() {
        let zones = Layout::default().zones();
        let mut rgb = vec![255; 40 * 10 * 3];
        let start = 9 * 40 * 3;
        rgb[start..start + 6].copy_from_slice(&[0, 20, 80, 10, 40, 100]);
        assert_eq!(sample(&rgb, 40, 10, &zones)[0], [5, 30, 90]);
    }

    #[test]
    fn invalid_frames_are_black() {
        let zones = Layout::default().zones();
        for (w, h) in [(0, 1), (1, 0), (2, 1), (usize::MAX, 2)] {
            assert_eq!(sample(&[255; 3], w, h, &zones), vec![[0; 3]; 96]);
        }
    }
}
