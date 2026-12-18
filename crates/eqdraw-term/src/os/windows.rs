//! console mode, window size and timed reads on Windows

use core::time::Duration;
use std::io::{self, Write as _};
use std::sync::Mutex;

use super::{Backend, Read, Size};

type Handle = isize;

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;

const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
const ENABLE_LINE_INPUT: u32 = 0x0002;
const ENABLE_ECHO_INPUT: u32 = 0x0004;
const ENABLE_WINDOW_INPUT: u32 = 0x0008;
const ENABLE_MOUSE_INPUT: u32 = 0x0010;
const ENABLE_QUICK_EDIT_MODE: u32 = 0x0040;
const ENABLE_EXTENDED_FLAGS: u32 = 0x0080;
const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;
const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
const ENABLE_WRAP_AT_EOL_OUTPUT: u32 = 0x0002;

const INFINITE: u32 = 0xFFFF_FFFF;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x0000_0102;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct Coord {
    x: i16,
    y: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct SmallRect {
    left: i16,
    top: i16,
    right: i16,
    bottom: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct ConsoleScreenBufferInfo {
    size: Coord,
    cursor_position: Coord,
    attributes: u16,
    window: SmallRect,
    maximum_window_size: Coord,
}

#[allow(non_snake_case, clippy::too_many_lines)]
unsafe extern "system" {
    fn GetStdHandle(kind: u32) -> Handle;
    fn GetConsoleMode(handle: Handle, mode: *mut u32) -> i32;
    fn SetConsoleMode(handle: Handle, mode: u32) -> i32;
    fn GetConsoleScreenBufferInfo(handle: Handle, info: *mut ConsoleScreenBufferInfo) -> i32;
    fn GetConsoleFontSize(handle: Handle, font: u32) -> Coord;
    fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
}

#[derive(Clone, Copy, Debug, Default)]
struct Saved {
    input: Option<u32>,
    output: Option<u32>,
}

static SAVED: Mutex<Option<Saved>> = Mutex::new(None);

pub(super) fn restore_after_panic() {
    let Ok(mut guard) = SAVED.try_lock() else {
        return;
    };
    if let Some(saved) = guard.take() {
        apply(&saved);
    }
}

fn apply(saved: &Saved) {
    // safety: the handles are process-wide pseudo handles that stay valid for
    // the lifetime of the process.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE);
        if let Some(mode) = saved.input {
            SetConsoleMode(input, mode);
        }
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        if let Some(mode) = saved.output {
            SetConsoleMode(output, mode);
        }
    }
}

fn query_mode(handle: Handle) -> Option<u32> {
    let mut mode = 0_u32;
    // safety: `handle` is validated by the caller; `mode` is a valid out-pointer.
    let ok = unsafe { GetConsoleMode(handle, &mut mode) };
    (ok != 0).then_some(mode)
}

/// the real Windows console.
#[derive(Debug)]
pub struct SystemBackend {
    input: Handle,
    output: Handle,
    input_tty: bool,
    output_tty: bool,
    saved: Option<Saved>,
}

impl Default for SystemBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemBackend {
    /// binds to the process's standard handles.
    #[must_use]
    pub fn new() -> Self {
        // safety: both calls only fetch process-wide pseudo handles.
        let (input, output) = unsafe {
            (
                GetStdHandle(STD_INPUT_HANDLE),
                GetStdHandle(STD_OUTPUT_HANDLE),
            )
        };
        Self {
            input,
            output,
            input_tty: query_mode(input).is_some(),
            output_tty: query_mode(output).is_some(),
            saved: None,
        }
    }
}

impl Backend for SystemBackend {
    fn is_tty(&self) -> bool {
        self.output_tty
    }

    fn size(&self) -> Size {
        if !self.output_tty {
            return Size::FALLBACK;
        }
        let mut info = ConsoleScreenBufferInfo::default();
        // safety: `output` is a console handle and `info` is a valid buffer.
        let ok = unsafe { GetConsoleScreenBufferInfo(self.output, &mut info) };
        if ok == 0 {
            return Size::FALLBACK;
        }
        let cols = info
            .window
            .right
            .saturating_sub(info.window.left)
            .saturating_add(1);
        let rows = info
            .window
            .bottom
            .saturating_sub(info.window.top)
            .saturating_add(1);
        if cols <= 0 || rows <= 0 {
            return Size::FALLBACK;
        }
        #[allow(clippy::cast_sign_loss)]
        let size = Size::new(cols as u16, rows as u16);
        // safety: `output` is a console handle.
        let font = unsafe { GetConsoleFontSize(self.output, 0) };
        if font.x > 0 && font.y > 0 {
            #[allow(clippy::cast_sign_loss)]
            size.with_pixels(font.x as u16, font.y as u16)
        } else {
            size
        }
    }

    fn enter_raw(&mut self) -> io::Result<()> {
        if !self.input_tty || self.saved.is_some() {
            return Ok(());
        }
        let Some(input_mode) = query_mode(self.input) else {
            return Err(io::Error::last_os_error());
        };
        let mut saved = Saved {
            input: Some(input_mode),
            output: None,
        };

        let stripped = ENABLE_PROCESSED_INPUT
            | ENABLE_LINE_INPUT
            | ENABLE_ECHO_INPUT
            | ENABLE_WINDOW_INPUT
            | ENABLE_MOUSE_INPUT
            | ENABLE_QUICK_EDIT_MODE;
        let raw = (input_mode & !stripped) | ENABLE_EXTENDED_FLAGS | ENABLE_VIRTUAL_TERMINAL_INPUT;
        // safety: `self.input` was validated by query_mode above.
        if unsafe { SetConsoleMode(self.input, raw) } == 0 {
            return Err(io::Error::last_os_error());
        }

        if self.output_tty
            && let Some(output_mode) = query_mode(self.output)
        {
            saved.output = Some(output_mode);
            let enabled = output_mode
                | ENABLE_PROCESSED_OUTPUT
                | ENABLE_VIRTUAL_TERMINAL_PROCESSING
                | ENABLE_WRAP_AT_EOL_OUTPUT;
            // safety: `self.output` is a console handle.
            if unsafe { SetConsoleMode(self.output, enabled) } == 0 {
                // safety: `self.input` is still a valid console handle.
                unsafe { SetConsoleMode(self.input, input_mode) };
                return Err(io::Error::last_os_error());
            }
        }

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
        // safety: the handles are process-wide pseudo handles.
        let mut ok = true;
        unsafe {
            if let Some(mode) = saved.input {
                ok &= SetConsoleMode(self.input, mode) != 0;
            }
            if let Some(mode) = saved.output {
                ok &= SetConsoleMode(self.output, mode) != 0;
            }
        }
        if ok {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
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
        // safety: `self.input` is a valid handle; the call only blocks.
        let millis = timeout.map_or(INFINITE, |duration| {
            u32::try_from(duration.as_millis()).unwrap_or(INFINITE)
        });
        // safety: as above.
        let waited = unsafe { WaitForSingleObject(self.input, millis) };
        match waited {
            WAIT_TIMEOUT => return Ok(Read::Timeout),
            WAIT_OBJECT_0 => {}
            _ => return Err(io::Error::last_os_error()),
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
