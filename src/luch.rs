use crate::{H, W};
use std::{
    io::{self, Read},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const MAX_PACKET: usize = 4 * 1024 * 1024;

fn executable() -> PathBuf {
    if let Some(path) = std::env::var_os("LUCH_KMS").filter(|path| !path.is_empty()) {
        return path.into();
    }
    [
        "/usr/local/libexec/luch/luch-kms",
        "/var/lib/luch-kms/luch-kms",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|path| path.is_file())
    .unwrap_or_else(|| "luch-kms".into())
}

pub struct Capture(Child);

impl Capture {
    pub fn start() -> io::Result<(Self, ChildStdin, ChildStdout)> {
        let exe = executable();
        let mut cmd = Command::new(&exe);
        cmd.args([
            "--codec",
            "h264",
            "--size",
            &format!("{W}x{H}"),
            "--fps",
            "30",
            "--max-fps",
            "30",
            "--kbps",
            "1000",
            "--keepalive-ms",
            "33",
        ]);
        Self::spawn(&mut cmd).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!(
                    "Could not start {}: {e}. Check your Luch installation or set LUCH_KMS.",
                    exe.display()
                ),
            )
        })
    }

    fn spawn(cmd: &mut Command) -> io::Result<(Self, ChildStdin, ChildStdout)> {
        // Luch treats EOF on the control pipe as a request to end the session.
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let control = child.stdin.take().expect("piped stdin");
        let output = child.stdout.take().expect("piped stdout");
        Ok((Self(child), control, output))
    }

    pub fn exit_error(&mut self) -> io::Error {
        match self.0.try_wait() {
            Ok(Some(status)) if status.code() == Some(2) => io::Error::other(
                "Luch rejected the capture options. Update luch-kms and try again.",
            ),
            Ok(Some(status)) if status.code() == Some(3) => io::Error::other(
                "Luch could not open an H.264 encoder. Check the terminal output from luch-kms.",
            ),
            Ok(Some(status)) => io::Error::other(format!("Luch capture ended: {status}")),
            _ => io::Error::other(
                "Luch closed the video stream. Check the terminal output from luch-kms.",
            ),
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // A stalled GPU or a full stdout pipe can prevent Luch from polling stdin.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Upstream Luch: big-endian size, flags (bit 0: keyframe, bit 1: terminal error), capture time in µs.
pub fn read_packet(input: &mut impl Read, packet: &mut Vec<u8>) -> io::Result<()> {
    let mut header = [0; 13];
    input.read_exact(&mut header)?;
    let len = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
    if header[4] & 2 != 0 && len <= 512 {
        let mut reason = vec![0; len];
        input.read_exact(&mut reason)?;
        let reason = String::from_utf8_lossy(&reason);
        if reason.contains("CAP_SYS_ADMIN") {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "KMS access denied. Enable fast mode in Luch and try again.",
            ));
        }
        return Err(io::Error::other(reason.into_owned()));
    }
    if header[4] > 1 || len == 0 || len > MAX_PACKET {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected video packet header from Luch",
        ));
    }
    packet.resize(len, 0);
    input.read_exact(packet)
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
    fn keeps_packet_boundaries_for_key_and_delta_frames() {
        let mut data = packet(1, &[0, 0, 0, 1, 0x67, 42]);
        data.extend(packet(0, &[0, 0, 0, 1, 0x41, 33, 99]));
        let mut stream = data.as_slice();
        let mut buf = Vec::new();
        read_packet(&mut stream, &mut buf).unwrap();
        assert_eq!(buf, [0, 0, 0, 1, 0x67, 42]);
        read_packet(&mut stream, &mut buf).unwrap();
        assert_eq!(buf, [0, 0, 0, 1, 0x41, 33, 99]);
    }
    #[test]
    fn reports_helper_error() {
        let data = packet(2, b"KMS denied");
        assert_eq!(
            read_packet(&mut data.as_slice(), &mut Vec::new())
                .unwrap_err()
                .to_string(),
            "KMS denied"
        );
    }
    #[test]
    fn rejects_invalid_headers_and_short_reads() {
        let mut buf = Vec::new();
        assert!(read_packet(&mut packet(1, &[]).as_slice(), &mut buf).is_err());
        assert!(read_packet(&mut packet(4, &[7; 12]).as_slice(), &mut buf).is_err());
        assert!(read_packet(&mut &packet(1, &[7; 12])[..18], &mut buf).is_err());
    }

    #[test]
    fn permission_denied_is_not_a_socket_error() {
        let data = packet(2, b"cannot read the screen without CAP_SYS_ADMIN");
        assert_eq!(
            read_packet(&mut data.as_slice(), &mut Vec::new())
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn child_keeps_control_open_and_releases_reader_on_stop() {
        let (capture, mut control, mut stream) = Capture::spawn(&mut Command::new("cat")).unwrap();
        use std::io::Write;
        control.write_all(b"ok").unwrap();
        let mut bytes = [0; 2];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"ok");
        drop(capture);
        assert_eq!(stream.read(&mut bytes).unwrap(), 0);
    }

    #[test]
    #[ignore = "requires an installed luch-kms with KMS capture access"]
    fn decodes_live_h264_frames_from_luch() {
        let mut decoder = crate::Decoder::new().unwrap();
        let (_capture, _control, mut stream) = Capture::start().unwrap();
        let mut packet = Vec::new();
        let mut rgb = Vec::new();
        let zones = crate::strip::Layout::default().zones();
        let mut decoded = 0;
        let start = std::time::Instant::now();
        while decoded < 15 {
            read_packet(&mut stream, &mut packet).unwrap();
            if let Some((w, h)) = decoder.decode(&packet, Some(&mut rgb)).unwrap() {
                let colors = crate::strip::sample(&rgb, w, h, &zones);
                assert_eq!(colors.len(), 96);
                decoded += 1;
                if decoded == 1 || decoded == 15 {
                    eprintln!(
                        "frame {decoded}: {w}x{h}, packet {} B, zone[0]={:?}",
                        packet.len(),
                        colors[0]
                    );
                }
            }
        }
        eprintln!(
            "decoded {decoded} frames in {:.1} ms",
            start.elapsed().as_secs_f64() * 1e3
        );
    }
}
