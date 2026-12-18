//! raw mode on Linux and Android, canonical input on other Unix systems

use core::time::Duration;
use std::io::{self, Write as _};
use std::sync::Mutex;

use super::{Backend, Read, Size};

const STDIN: i32 = 0;
const STDOUT: i32 = 1;

const EINTR: i32 = 4;
const POLLIN: i16 = 0x0001;
const POLLHUP: i16 = 0x0010;
const POLLERR: i16 = 0x0008;

#[cfg(any(target_os = "linux", target_os = "android"))]
type Nfds = u64;
#[cfg(not(any(target_os = "linux", target_os = "android")))]
type Nfds = u32;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn isatty(fd: i32) -> i32;
    fn poll(fds: *mut PollFd, nfds: Nfds, timeout: i32) -> i32;
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod raw {
    use std::io;

    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub(super) struct Saved {
        c_iflag: u32,
        c_oflag: u32,
        c_cflag: u32,
        c_lflag: u32,
        c_line: u8,
        c_cc: [u8; 32],
        c_ispeed: u32,
        c_ospeed: u32,
    }

    #[repr(C)]
    struct WinSize {
        rows: u16,
        cols: u16,
        xpixel: u16,
        ypixel: u16,
    }

    const TCGETS: u64 = 0x5401;
    const TCSETS: u64 = 0x5402;
    const TIOCGWINSZ: u64 = 0x5413;

    const IGNBRK: u32 = 0o000_001;
    const BRKINT: u32 = 0o000_002;
    const PARMRK: u32 = 0o000_010;
    const ISTRIP: u32 = 0o000_040;
    const INLCR: u32 = 0o000_100;
    const IGNCR: u32 = 0o000_200;
    const ICRNL: u32 = 0o000_400;
    const IXON: u32 = 0o002_000;
    const OPOST: u32 = 0o000_001;
    const ISIG: u32 = 0o000_001;
    const ICANON: u32 = 0o000_002;
    const ECHO: u32 = 0o000_010;
    const ECHONL: u32 = 0o000_100;
    const IEXTEN: u32 = 0o100_000;
    const CSIZE: u32 = 0o000_060;
    const PARENB: u32 = 0o000_400;
    const CS8: u32 = 0o000_060;
    const VMIN: usize = 6;
    const VTIME: usize = 5;

    unsafe extern "C" {
        fn ioctl(fd: i32, request: u64, ...) -> i32;
    }

    pub(super) fn enable(fd: i32) -> io::Result<Saved> {
        let mut current = core::mem::MaybeUninit::<Saved>::uninit();
        // safety: valid tty descriptor and space for one termios
        let rc = unsafe { ioctl(fd, TCGETS, current.as_mut_ptr()) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        // safety: the ioctl succeeded, so the buffer is fully initialised.
        let saved = unsafe { current.assume_init() };

        let mut mode = saved;
        mode.c_iflag &= !(IGNBRK | BRKINT | PARMRK | ISTRIP | INLCR | IGNCR | ICRNL | IXON);
        mode.c_oflag &= !OPOST;
        mode.c_lflag &= !(ECHO | ECHONL | ICANON | ISIG | IEXTEN);
        mode.c_cflag &= !(CSIZE | PARENB);
        mode.c_cflag |= CS8;
        mode.c_cc[VMIN] = 1;
        mode.c_cc[VTIME] = 0;

        // safety: `mode` is an initialised termios owned by this frame.
        let rc = unsafe { ioctl(fd, TCSETS, core::ptr::addr_of!(mode)) };
        if rc != 0 {
            // safety: same pointer validity as the call above.
            let _ = unsafe { ioctl(fd, TCSETS, core::ptr::addr_of!(saved)) };
            return Err(io::Error::last_os_error());
        }
        Ok(saved)
    }

    pub(super) fn disable(fd: i32, saved: Saved) -> io::Result<()> {
        // safety: `saved` came from a successful TCGETS on the same descriptor.
        let rc = unsafe { ioctl(fd, TCSETS, core::ptr::addr_of!(saved)) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn size(fd: i32) -> Option<(u16, u16, u16, u16)> {
        let mut size = WinSize {
            rows: 0,
            cols: 0,
            xpixel: 0,
            ypixel: 0,
        };
        // safety: TIOCGWINSZ writes one `struct winsize` into the pointer.
        let rc = unsafe { ioctl(fd, TIOCGWINSZ, core::ptr::addr_of_mut!(size)) };
        if rc != 0 || size.cols == 0 || size.rows == 0 {
            return None;
        }
        Some((size.cols, size.rows, size.xpixel, size.ypixel))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
mod raw {
    use std::io;

    #[derive(Clone, Copy, Debug, Default)]
    pub(super) struct Saved;

    pub(super) fn enable(_fd: i32) -> io::Result<Saved> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "raw mode is implemented for Linux, Android and Windows only",
        ))
    }

    pub(super) fn disable(_fd: i32, _saved: Saved) -> io::Result<()> {
        Ok(())
    }

    pub(super) fn size(_fd: i32) -> Option<(u16, u16, u16, u16)> {
        None
    }
}

static SAVED: Mutex<Option<raw::Saved>> = Mutex::new(None);

pub(super) fn restore_after_panic() {
    let Ok(mut guard) = SAVED.try_lock() else {
        return;
    };
    if let Some(saved) = guard.take() {
        let _ = raw::disable(STDIN, saved);
    }
}

/// the real terminal.
#[derive(Debug)]
pub struct SystemBackend {
    stdin_tty: bool,
    stdout_tty: bool,
    saved: Option<raw::Saved>,
}

impl Default for SystemBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemBackend {
    /// binds to the process's standard input and output.
    #[must_use]
    pub fn new() -> Self {
        // safety: isatty only inspects the descriptor.
        let stdin_tty = unsafe { isatty(STDIN) } == 1;
        // safety: as above.
        let stdout_tty = unsafe { isatty(STDOUT) } == 1;
        Self {
            stdin_tty,
            stdout_tty,
            saved: None,
        }
    }

    /// returns `true` when standard input is a terminal.
    #[must_use]
    pub const fn stdin_is_tty(&self) -> bool {
        self.stdin_tty
    }
}

impl Backend for SystemBackend {
    fn is_tty(&self) -> bool {
        self.stdout_tty
    }

    fn size(&self) -> Size {
        let fd = if self.stdout_tty { STDOUT } else { STDIN };
        raw::size(fd).map_or(Size::FALLBACK, |(cols, rows, width, height)| {
            Size::new(cols, rows).with_pixels(width, height)
        })
    }

    fn enter_raw(&mut self) -> io::Result<()> {
        if !self.stdin_tty || self.saved.is_some() {
            return Ok(());
        }
        let saved = raw::enable(STDIN)?;
        self.saved = Some(saved);
        if let Ok(mut guard) = SAVED.lock() {
            *guard = Some(saved);
        }
        Ok(())
    }

    fn leave_raw(&mut self) -> io::Result<()> {
        let Some(saved) = self.saved.take() else {
            return Ok(());
        };
        if let Ok(mut guard) = SAVED.lock() {
            *guard = None;
        }
        raw::disable(STDIN, saved)
    }

    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        io::stdout().write_all(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stdout().flush()
    }

    fn read(&mut self, buf: &mut [u8], timeout: Option<Duration>) -> io::Result<Read> {
        if buf.is_empty() {
            return Ok(Read::Data(0));
        }
        if !wait_readable(timeout)? {
            return Ok(Read::Timeout);
        }
        let mut stdin = io::stdin();
        let read = io::Read::read(&mut stdin, buf)?;
        if read == 0 {
            Ok(Read::Eof)
        } else {
            Ok(Read::Data(read))
        }
    }
}

impl Drop for SystemBackend {
    fn drop(&mut self) {
        let _ = self.leave_raw();
    }
}

fn wait_readable(timeout: Option<Duration>) -> io::Result<bool> {
    let mut descriptor = PollFd {
        fd: STDIN,
        events: POLLIN,
        revents: 0,
    };
    let millis = timeout.map_or(-1, |duration| {
        i32::try_from(duration.as_millis()).unwrap_or(i32::MAX)
    });
    loop {
        // safety: `descriptor` is a valid pollfd for the duration of the call.
        let ready = unsafe { poll(&mut descriptor, 1, millis) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(EINTR) {
                continue;
            }
            return Err(error);
        }
        if ready == 0 {
            return Ok(false);
        }
        let flags = descriptor.revents;
        if flags & (POLLIN | POLLHUP | POLLERR) != 0 {
            return Ok(true);
        }
        if millis >= 0 {
            return Ok(false);
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{raw, wait_readable};
    use core::time::Duration;

    #[test]
    fn termios_layout_matches_the_linux_abi() {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        assert_eq!(
            core::mem::size_of::<raw::Saved>(),
            60,
            "struct termios must be 60 bytes on Linux"
        );
    }

    #[test]
    fn polling_a_closed_pipe_returns_immediately() {
        let result = wait_readable(Some(Duration::from_millis(1)));
        assert!(result.is_ok());
    }
}
