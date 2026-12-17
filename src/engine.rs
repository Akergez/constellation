use constellation::{FRAME, H, W, decode, strip};
use std::{
    io::{self, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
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
    socket: UnixStream,
    shared: Arc<Mutex<(Options, Status)>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Session {
    pub fn start(opts: Options) -> io::Result<Self> {
        let socket =
            UnixStream::connect("/run/constellation-kms.sock").map_err(|e| match e.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
                    io::Error::other("Сокет Луча недоступен. Запустите constellation-kms.socket.")
                }
                io::ErrorKind::PermissionDenied => io::Error::other(
                    "Нет прав на сокет Луча. Проверьте владельца /run/constellation-kms.sock.",
                ),
                _ => e,
            })?;
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut input = socket.try_clone()?;
        let shared = Arc::new(Mutex::new((opts, Status::default())));
        let state = shared.clone();
        let worker = thread::spawn(move || {
            let mut nv = [0; FRAME];
            let mut rgb = [0; W * H * 3];
            let mut previous = Vec::<[f32; 3]>::new();
            let mut port = None;
            let mut retry = Instant::now();
            let mut ready = retry;
            let mut since = retry;
            let mut count = 0;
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
                    blackout(&mut port);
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
                if let Err(e) = constellation::luch::read_frame(&mut input, &mut nv) {
                    state.lock().unwrap().1.error = Some(match e.kind() {
                        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset => {
                            "Луч разорвал соединение. Проверьте журнал constellation-kms@*.service"
                                .into()
                        }
                        _ => format!("Луч: {e}"),
                    });
                    break;
                }
                last_frame = Instant::now();
                let opts = state.lock().unwrap().0;
                let mut colors = if let Some(level) = opts.test_level {
                    vec![[level; 3]; 96]
                } else {
                    decode(&nv, &mut rgb);
                    strip::sample(&rgb, W, H)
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
                    blackout(&mut port);
                    usb.clear();
                    retry = Instant::now();
                } else if port.is_none() && Instant::now() >= retry {
                    retry = Instant::now() + Duration::from_secs(3);
                    match strip::open(&device) {
                        Ok(file) => {
                            port = Some(file);
                            ready = Instant::now() + Duration::from_millis(250);
                            usb = "Подключение".into();
                        }
                        Err(e) => usb = format!("Ошибка порта: {e}"),
                    }
                } else if let Some(file) = port.as_mut()
                    && Instant::now() >= ready
                {
                    match file.write_all(&strip::packet(&colors)) {
                        Ok(()) => usb = "Идёт передача".into(),
                        Err(e) => {
                            usb = format!("Ошибка записи: {e}");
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
            blackout(&mut port);
        });
        Ok(Self {
            socket,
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
            return Err(io::Error::other("Захват Луча остановлен"));
        }
        guard.0 = opts;
        Ok(guard.1.clone())
    }
}
fn blackout(port: &mut Option<std::fs::File>) {
    if let Some(mut file) = port.take() {
        let _ = file.write_all(&strip::packet(&[[0; 3]; 96]));
    }
}
