use crate::FRAME;
use std::io::{self, Read};

/// Upstream Luch: big-endian size, flags (bit 1: terminal error), capture time in µs.
pub fn read_frame(input: &mut impl Read, frame: &mut [u8; FRAME]) -> io::Result<()> {
    let mut header = [0; 13];
    input.read_exact(&mut header)?;
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    if header[4] & 2 != 0 && len <= 512 {
        let mut reason = vec![0; len];
        input.read_exact(&mut reason)?;
        return Err(io::Error::other(
            String::from_utf8_lossy(&reason).into_owned(),
        ));
    }
    if len != FRAME || header[4] != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Ожидался пакет Луча RAW NV12 160×90",
        ));
    }
    input.read_exact(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn packet(flag: u8, payload: &[u8]) -> Vec<u8> {
        let mut data = (payload.len() as u32).to_be_bytes().to_vec();
        data.push(flag);
        data.extend_from_slice(&123u64.to_be_bytes());
        data.extend_from_slice(payload);
        data
    }
    #[test]
    fn keeps_frame_boundaries() {
        let mut data = packet(1, &[42; FRAME]);
        data.extend(packet(1, &[33; FRAME]));
        let mut stream = data.as_slice();
        let mut frame = [0; FRAME];
        read_frame(&mut stream, &mut frame).unwrap();
        assert_eq!(frame, [42; FRAME]);
        read_frame(&mut stream, &mut frame).unwrap();
        assert_eq!(frame, [33; FRAME]);
    }
    #[test]
    fn reports_helper_error() {
        let data = packet(2, b"KMS denied");
        assert_eq!(
            read_frame(&mut data.as_slice(), &mut [0; FRAME])
                .unwrap_err()
                .to_string(),
            "KMS denied"
        );
    }
    #[test]
    fn rejects_other_formats_and_short_reads() {
        let mut frame = [0; FRAME];
        assert!(read_frame(&mut packet(1, &[7; 12]).as_slice(), &mut frame).is_err());
        assert!(read_frame(&mut &packet(1, &frame)[..23], &mut frame).is_err());
    }
}
