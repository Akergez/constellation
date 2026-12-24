pub mod color;
pub mod luch;
pub mod strip;

use std::{
    ffi::{CStr, c_char, c_int},
    io, ptr,
};

pub const W: usize = 256;
pub const H: usize = 144;

#[repr(C)]
struct ConstellationH264 {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn constellation_h264_new(err: *mut c_char, err_len: usize) -> *mut ConstellationH264;
    fn constellation_h264_free(d: *mut ConstellationH264);
    fn constellation_h264_flush(d: *mut ConstellationH264);
    fn constellation_h264_decode(
        d: *mut ConstellationH264,
        data: *const u8,
        len: c_int,
        y: *mut *const u8,
        u: *mut *const u8,
        v: *mut *const u8,
        w: *mut c_int,
        h: *mut c_int,
        sy: *mut c_int,
        su: *mut c_int,
        sv: *mut c_int,
        fmt: *mut c_int,
        err: *mut c_char,
        err_len: usize,
    ) -> c_int;
}

/// Decodes upstream Luch's H.264 Annex B packets via FFmpeg's libavcodec.
pub struct Decoder(*mut ConstellationH264);

// SAFETY: Decoder owns its AVCodecContext exclusively and is never shared across threads.
unsafe impl Send for Decoder {}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: self.0 was returned by constellation_h264_new and is freed once.
        unsafe { constellation_h264_free(self.0) };
    }
}

fn c_error(buf: &[c_char]) -> String {
    // SAFETY: set_err always writes a NUL-terminated string within buf.
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

impl Decoder {
    pub fn new() -> io::Result<Self> {
        let mut err = [0 as c_char; 256];
        // SAFETY: err is a valid writable buffer of err.len() bytes.
        let raw = unsafe { constellation_h264_new(err.as_mut_ptr(), err.len()) };
        if raw.is_null() {
            return Err(io::Error::other(c_error(&err)));
        }
        Ok(Self(raw))
    }

    pub fn flush(&mut self) {
        // SAFETY: self.0 is a live decoder handle.
        unsafe { constellation_h264_flush(self.0) };
    }

    /// Advances the H.264 decoder by one packet and optionally converts the frame to packed RGB.
    pub fn decode(
        &mut self,
        packet: &[u8],
        rgb: Option<&mut Vec<u8>>,
    ) -> io::Result<Option<(usize, usize)>> {
        let len = c_int::try_from(packet.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "H.264 packet too large"))?;
        let (mut y, mut u, mut v) = (ptr::null(), ptr::null(), ptr::null());
        let (mut w, mut h, mut sy, mut su, mut sv, mut fmt) = (0, 0, 0, 0, 0, 0);
        let mut err = [0 as c_char; 256];
        // SAFETY: self.0 is valid, packet is readable for len bytes, and all out pointers are valid.
        let rc = unsafe {
            constellation_h264_decode(
                self.0,
                packet.as_ptr(),
                len,
                &mut y,
                &mut u,
                &mut v,
                &mut w,
                &mut h,
                &mut sy,
                &mut su,
                &mut sv,
                &mut fmt,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if rc < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, c_error(&err)));
        }
        if rc == 0 {
            return Ok(None);
        }
        let (w, h) = (w as usize, h as usize);
        let (sy, su, sv) = (sy as usize, su as usize, sv as usize);
        if let Some(rgb) = rgb {
            let ch = h.div_ceil(2);
            // SAFETY: constellation_h264_decode validated pointers and strides against w and h.
            let y_plane = unsafe { std::slice::from_raw_parts(y, h * sy) };
            let u_plane = unsafe { std::slice::from_raw_parts(u, ch * su) };
            if fmt == 0 {
                let v_plane = unsafe { std::slice::from_raw_parts(v, ch * sv) };
                yuv420p_to_rgb(y_plane, u_plane, v_plane, (w, h), (sy, su, sv), rgb);
            } else {
                nv12_to_rgb(y_plane, u_plane, (w, h), (sy, su), rgb);
            }
        }
        Ok(Some((w, h)))
    }
}

fn bt709_pixel(y: u8, u: u8, v: u8) -> [u8; 3] {
    let luma = 298 * (y as i32 - 16);
    let cb = u as i32 - 128;
    let cr = v as i32 - 128;
    [luma + 459 * cr, luma - 55 * cb - 136 * cr, luma + 541 * cb]
        .map(|c| ((c + 128) >> 8).clamp(0, 255) as u8)
}

/// Luch encodes limited-range BT.709 YUV420p, with one chroma sample per 2×2 block.
pub fn yuv420p_to_rgb(
    y: &[u8],
    u: &[u8],
    v: &[u8],
    (w, h): (usize, usize),
    (sy, su, sv): (usize, usize, usize),
    rgb: &mut Vec<u8>,
) {
    rgb.resize(w * h * 3, 0);
    let cw = w.div_ceil(2);
    for row in 0..h {
        let y_row = &y[row * sy..row * sy + w];
        let u_row = &u[(row / 2) * su..(row / 2) * su + cw];
        let v_row = &v[(row / 2) * sv..(row / 2) * sv + cw];
        let out = &mut rgb[row * w * 3..(row + 1) * w * 3];
        for (x, pixel) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *pixel = bt709_pixel(y_row[x], u_row[x / 2], v_row[x / 2]);
        }
    }
}

/// Limited-range BT.709 NV12 (interleaved UV plane), with one chroma pair per 2×2 block.
pub fn nv12_to_rgb(
    y: &[u8],
    uv: &[u8],
    (w, h): (usize, usize),
    (sy, suv): (usize, usize),
    rgb: &mut Vec<u8>,
) {
    rgb.resize(w * h * 3, 0);
    let cw = w.div_ceil(2);
    for row in 0..h {
        let y_row = &y[row * sy..row * sy + w];
        let uv_row = &uv[(row / 2) * suv..(row / 2) * suv + cw * 2];
        let out = &mut rgb[row * w * 3..(row + 1) * w * 3];
        for (x, pixel) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let c = (x / 2) * 2;
            *pixel = bt709_pixel(y_row[x], uv_row[c], uv_row[c + 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limited_range_and_chroma() {
        let mut y = vec![16; W * H];
        let mut u = vec![128; (W / 2) * (H / 2)];
        let mut v = vec![128; (W / 2) * (H / 2)];
        y[0] = 235;
        y[2] = 63;
        u[1] = 102;
        v[1] = 240;
        let mut rgb = Vec::new();
        yuv420p_to_rgb(&y, &u, &v, (W, H), (W, W / 2, W / 2), &mut rgb);
        assert_eq!(&rgb[..9], &[255, 255, 255, 0, 0, 0, 255, 1, 0]);

        let mut uv = vec![128; W * (H / 2)];
        uv[2] = 102;
        uv[3] = 240;
        nv12_to_rgb(&y, &uv, (W, H), (W, W), &mut rgb);
        assert_eq!(&rgb[..9], &[255, 255, 255, 0, 0, 0, 255, 1, 0]);
    }

    #[test]
    fn decodes_h264_idr_and_p_frame() {
        // 16x16 white H.264 Annex B stream (SPS + PPS + IDR, followed by a P-frame).
        const IDR: &[u8] = &[
            0, 0, 0, 1, 103, 66, 192, 10, 218, 123, 1, 16, 0, 0, 3, 0, 16, 0, 0, 3, 0, 40, 241, 34,
            106, 0, 0, 0, 1, 104, 206, 15, 200, 0, 0, 1, 101, 136, 132, 58, 38, 40, 0, 8, 246, 96,
        ];
        const P_FRAME: &[u8] = &[0, 0, 0, 1, 65, 154, 32, 20, 165];

        let mut decoder = Decoder::new().unwrap();
        let mut rgb = Vec::new();
        assert_eq!(decoder.decode(IDR, Some(&mut rgb)).unwrap(), Some((16, 16)));
        assert_eq!(rgb.len(), 16 * 16 * 3);
        assert!(rgb[0] > 230 && rgb[1] > 230 && rgb[2] > 230);

        assert_eq!(decoder.decode(P_FRAME, None).unwrap(), Some((16, 16)));
        decoder.flush();
        assert_eq!(decoder.decode(IDR, Some(&mut rgb)).unwrap(), Some((16, 16)));
    }
}
