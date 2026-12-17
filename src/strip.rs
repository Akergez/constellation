use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::OnceLock;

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
    let mut bytes = Vec::with_capacity(6 + colors.len() * 3);
    bytes.extend_from_slice(b"Ada\0\0");
    bytes.push(colors.len().min(255) as u8);
    for color in colors {
        bytes.extend_from_slice(color);
    }
    bytes
}

// Normalized [hmin, hmax, vmin, vmax] in physical strip order.
fn layout() -> &'static [[f64; 4]] {
    static ZONES: OnceLock<Vec<[f64; 4]>> = OnceLock::new();
    ZONES.get_or_init(|| {
        serde_json::from_str(include_str!("layout.json")).expect("invalid LED layout")
    })
}

/// Packed RGB, top row first. Empty or incomplete frames yield black.
pub fn sample(rgb: &[u8], width: usize, height: usize) -> Vec<[u8; 3]> {
    let zones = layout();
    if width == 0 || height == 0 || width > rgb.len() / 3 / height {
        return vec![[0; 3]; zones.len()];
    }
    zones
        .iter()
        .map(|&[left, right, top, bottom]| {
            let x0 = (left * width as f64).floor() as usize;
            let x1 = (right * width as f64).ceil() as usize;
            let y0 = (top * height as f64).floor() as usize;
            let y1 = (bottom * height as f64).ceil() as usize;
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
        assert_eq!(bytes.len(), 6 + 256 * 3);
    }

    #[test]
    fn all_zones_cover_a_single_pixel() {
        let colors = sample(&[9, 17, 255], 1, 1);
        assert_eq!(colors, vec![[9, 17, 255]; 96]);
        assert_eq!(&packet(&colors)[..6], b"Ada\0\0\x60");
    }

    #[test]
    fn first_zone_averages_bottom_left_pair() {
        let mut rgb = vec![255; 40 * 10 * 3];
        let start = 9 * 40 * 3;
        rgb[start..start + 6].copy_from_slice(&[0, 20, 80, 10, 40, 100]);
        assert_eq!(sample(&rgb, 40, 10)[0], [5, 30, 90]);
    }

    #[test]
    fn invalid_frames_are_black() {
        for (w, h) in [(0, 1), (1, 0), (2, 1), (usize::MAX, 2)] {
            assert_eq!(sample(&[255; 3], w, h), vec![[0; 3]; 96]);
        }
    }
}
