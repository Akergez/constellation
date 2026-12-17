pub mod color;
pub mod luch;
pub mod strip;

pub const W: usize = 160;
pub const H: usize = 90;
pub const FRAME: usize = W * H * 3 / 2;

/// The helper emits limited-range BT.709, with one UV pair per 2×2 block.
pub fn decode(frame: &[u8; FRAME], rgb: &mut [u8; W * H * 3]) {
    for (i, pixel) in rgb.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let uv = W * H + i / W / 2 * W + (i % W & !1);
        let y = 298 * (frame[i] as i32 - 16);
        let u = frame[uv] as i32 - 128;
        let v = frame[uv + 1] as i32 - 128;
        *pixel = [y + 459 * v, y - 55 * u - 136 * v, y + 541 * u]
            .map(|c| ((c + 128) >> 8).clamp(0, 255) as u8);
    }
}

#[test]
fn limited_range_and_chroma() {
    let mut frame = [128; FRAME];
    frame[..W * H].fill(16);
    frame[0] = 235;
    frame[2] = 63;
    frame[W * H + 2..W * H + 4].copy_from_slice(&[102, 240]);
    let mut rgb = [0; W * H * 3];
    decode(&frame, &mut rgb);
    assert_eq!(&rgb[..9], &[255, 255, 255, 0, 0, 0, 255, 1, 0]);
}
