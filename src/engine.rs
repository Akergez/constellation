use constellation::{Decoder, luch::Capture, strip};
use std::{
    io::{self, Write},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub struct Options {
    pub settings: constellation::color::Settings,
    pub test_level: Option<u8>,
    pub output: bool,
}
#[derive(Default, Clone)]
pub struct Status {
    pub frames: u64,
    pub fps: u64,
    pub last: Option<Instant>,
    pub colors: Vec<[u8; 3]>,
    pub usb: String,
    error: Option<String>,
}

pub struct Session {
    capture: Option<Capture>,
    shared: Arc<Mutex<(Options, Status)>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        drop(self.capture.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Session {
    pub fn start(opts: Options) -> io::Result<Self> {
        let mut decoder = Decoder::new()?;
        let (capture, mut control, mut input) = Capture::start()?;
        let shared = Arc::new(Mutex::new((opts, Status::default())));
        let state = shared.clone();
        let worker = thread::spawn(move || {
            let mut packet = Vec::new();
            let mut rgb = Vec::new();
            let mut previous = Vec::<[f32; 3]>::new();
            let mut port = None;
            let mut retry = Instant::now();
            let mut ready = retry;
            let mut since = retry;
            let mut count = 0;
            let mut decode_errors = 0u32;
            let mut layout = opts.settings.strip;
            let mut zones = layout.zones();
            let device = std::env::var("CONSTELLATION_PORT")
                .unwrap_or_else(|_| "/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0".into());
            let mut usb = String::new();
            use std::os::fd::AsRawFd;
            let mut pipe = libc::pollfd {
                fd: input.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let mut last_frame = Instant::now();
            loop {
                // Stay responsive to USB shutdown even when scanout stops producing frames.
                let output = state.lock().unwrap().0.output;
                if port.is_some() && (!output || last_frame.elapsed() >= Duration::from_secs(2)) {
                    blackout(&mut port, layout.total());
                    retry = Instant::now();
                    state.lock().unwrap().1.usb.clear();
                }
                // SAFETY: input owns the descriptor and pipe is a single writable pollfd.
                match unsafe { libc::poll(&mut pipe, 1, 150) } {
                    0 => continue,
                    -1 if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted => {
                        continue;
                    }
                    -1 => break,
                    _ => (),
                }
                if let Err(e) = constellation::luch::read_packet(&mut input, &mut packet) {
                    if e.kind() != io::ErrorKind::UnexpectedEof {
                        let msg = format!("Luch: {e}");
                        eprintln!("constellation: {msg}");
                        state.lock().unwrap().1.error = Some(msg);
                    }
                    break;
                }
                let opts = state.lock().unwrap().0;
                if opts.settings.strip != layout {
                    let old_total = layout.total();
                    if opts.settings.strip.total() < old_total
                        && let Some(file) = port.as_mut()
                        && Instant::now() >= ready
                    {
                        let _ = file.write_all(&strip::packet(&vec![[0; 3]; old_total]));
                    }
                    layout = opts.settings.strip;
                    zones = layout.zones();
                    previous.clear();
                }
                let decoded =
                    match decoder.decode(&packet, opts.test_level.is_none().then_some(&mut rgb)) {
                        Ok(Some(dims)) => {
                            decode_errors = 0;
                            dims
                        }
                        Ok(None) => continue,
                        Err(e) => {
                            decode_errors += 1;
                            eprintln!(
                                "constellation: H.264 decode error ({decode_errors}/10, {} B): {e}",
                                packet.len()
                            );
                            if decode_errors >= 10 {
                                let msg = format!("Luch: {e}");
                                state.lock().unwrap().1.error = Some(msg);
                                break;
                            }
                            decoder.flush();
                            let _ = control.write_all(b"k").and_then(|()| control.flush());
                            continue;
                        }
                    };
                last_frame = Instant::now();
                let mut colors = if let Some(level) = opts.test_level {
                    vec![[level; 3]; zones.len()]
                } else {
                    strip::sample(&rgb, decoded.0, decoded.1, &zones)
                };
                previous.resize(colors.len(), [0.; 3]);
                for (pixel, last) in colors.iter_mut().zip(&mut previous) {
                    let corrected = opts.settings.color.apply(*pixel, opts.settings.brightness);
                    for ((value, old), target) in pixel.iter_mut().zip(last).zip(corrected) {
                        *old += (target - *old) * (1. - opts.settings.smoothing as f32 / 100.);
                        *value = old.round() as u8;
                    }
                }
                if !opts.output {
                    blackout(&mut port, layout.total());
                    usb.clear();
                    retry = Instant::now();
                } else if port.is_none() && Instant::now() >= retry {
                    retry = Instant::now() + Duration::from_secs(3);
                    match strip::open(&device) {
                        Ok(file) => {
                            port = Some(file);
                            ready = Instant::now() + Duration::from_millis(250);
                            usb = "Connecting".into();
                        }
                        Err(e) => usb = format!("Serial port error: {e}"),
                    }
                } else if let Some(file) = port.as_mut()
                    && Instant::now() >= ready
                {
                    match file.write_all(&strip::packet(&colors)) {
                        Ok(()) => usb = "Sending colors".into(),
                        Err(e) => {
                            usb = format!("Write failed: {e}");
                            port = None;
                            retry = Instant::now() + Duration::from_secs(3);
                        }
                    }
                }
                let mut guard = state.lock().unwrap();
                let s = &mut guard.1;
                s.colors = colors;
                s.last = Some(Instant::now());
                s.frames += 1;
                s.usb.clone_from(&usb);
                count += 1;
                if since.elapsed().as_secs() >= 1 {
                    s.fps = (count as f64 / since.elapsed().as_secs_f64()).round() as u64;
                    count = 0;
                    since = Instant::now();
                }
            }
            blackout(&mut port, layout.total());
        });
        Ok(Self {
            capture: Some(capture),
            shared,
            worker: Some(worker),
        })
    }
    pub fn update(&mut self, opts: Options) -> io::Result<Status> {
        let mut guard = self.shared.lock().unwrap();
        if let Some(error) = guard.1.error.take() {
            return Err(io::Error::other(error));
        }
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            return Err(self.capture.as_mut().expect("active capture").exit_error());
        }
        guard.0 = opts;
        Ok(guard.1.clone())
    }
}
fn blackout(port: &mut Option<std::fs::File>, count: usize) {
    if let Some(mut file) = port.take() {
        let _ = file.write_all(&strip::packet(&vec![[0; 3]; count]));
    }
}
