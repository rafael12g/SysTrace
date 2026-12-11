use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);
static RESIZE: AtomicBool = AtomicBool::new(false);

extern "C" fn signal(sig: i32) {
    if sig == libc::SIGWINCH { RESIZE.store(true, Ordering::Relaxed); }
    else { STOP.store(true, Ordering::Relaxed); }
}

pub struct Terminal {
    old: libc::termios,
    frame: Vec<String>,
}

impl Terminal {
    pub fn enter() -> io::Result<Self> {
        // SAFETY: fd 0 is the controlling input, buffers live across the calls.
        let old = unsafe {
            let mut t = std::mem::zeroed();
            if libc::tcgetattr(0, &mut t) != 0 { return Err(io::Error::last_os_error()); }
            for sig in [libc::SIGWINCH, libc::SIGHUP, libc::SIGINT, libc::SIGTERM] {
                libc::signal(sig, signal as *const () as libc::sighandler_t);
            }
            let old = t;
            t.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG | libc::IEXTEN);
            t.c_iflag &= !(libc::IXON | libc::ICRNL);
            t.c_cc[libc::VMIN] = 1;
            t.c_cc[libc::VTIME] = 0;
            if libc::tcsetattr(0, libc::TCSAFLUSH, &t) != 0 { return Err(io::Error::last_os_error()); }
            old
        };
        let term = Self { old, frame: vec![] };
        io::stdout().write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J")?;
        Ok(term)
    }

    pub fn size(&self) -> (usize, usize) {
        let mut ws = libc::winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: kernel writes exactly one winsize structure.
        if unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) } != 0 { return (80, 24); }
        (usize::from(ws.ws_col).clamp(1, 320), usize::from(ws.ws_row).clamp(1, 200))
    }

    pub fn draw(&mut self, frame: Vec<String>) -> io::Result<()> {
        let mut buf = String::new();
        for (i, line) in frame.iter().enumerate() {
            if self.frame.get(i) != Some(line) {
                buf.push_str(&format!("\x1b[{};1H{}\x1b[K", i + 1, line));
            }
        }
        let mut out = io::stdout().lock();
        out.write_all(buf.as_bytes())?;
        out.flush()?;
        self.frame = frame;
        Ok(())
    }

    pub fn input(&mut self, timeout: i32) -> io::Result<String> {
        let mut poll = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        if !STOP.load(Ordering::Relaxed) && !RESIZE.load(Ordering::Relaxed) {
            // SAFETY: one live pollfd for the duration of poll.
            let rc = unsafe { libc::poll(&mut poll, 1, timeout) };
            if rc < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                return Err(io::Error::last_os_error());
            }
        }
        if STOP.load(Ordering::Relaxed) { return Ok("\x03".into()); }
        if RESIZE.swap(false, Ordering::Relaxed) {
            self.frame.clear();
            io::stdout().write_all(b"\x1b[2J")?;
        }
        if poll.revents == 0 { return Ok(String::new()); }
        let mut buf = [0; 128];
        let n = io::stdin().read(&mut buf)?;
        if n == 0 { return Ok("\x03".into()); }
        Ok(String::from_utf8_lossy(&buf[..n]).into())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SAFETY: restore the settings retrieved on this descriptor.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.old); }
        let _ = io::stdout().write_all(b"\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = io::stdout().flush();
    }
}
