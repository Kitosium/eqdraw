//! unsafe terminal calls are confined to the platform backends

use core::time::Duration;
use std::io;

#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

#[cfg(unix)]
pub use unix::SystemBackend;
#[cfg(windows)]
pub use windows::SystemBackend;

/// a terminal size in cells, plus pixel metrics when the terminal reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    /// width of one cell in pixels, or `0` when unknown.
    pub cell_width_px: u16,
    /// height of one cell in pixels, or `0` when unknown.
    pub cell_height_px: u16,
}

impl Size {
    /// the conservative fallback used when detection fails.
    pub const FALLBACK: Self = Self {
        cols: 80,
        rows: 24,
        cell_width_px: 0,
        cell_height_px: 0,
    };

    #[must_use]
    pub const fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: if cols == 0 { 1 } else { cols },
            rows: if rows == 0 { 1 } else { rows },
            cell_width_px: 0,
            cell_height_px: 0,
        }
    }

    /// adds pixel metrics, ignoring nonsensical values.
    #[must_use]
    pub fn with_pixels(mut self, width_px: u16, height_px: u16) -> Self {
        if width_px >= self.cols && height_px >= self.rows {
            self.cell_width_px = width_px / self.cols;
            self.cell_height_px = height_px / self.rows;
        }
        self
    }

    #[must_use]
    pub const fn is_usable(self) -> bool {
        self.cols >= 20 && self.rows >= 8
    }

    /// defaults to a 2:1 cell aspect ratio without pixel metrics.
    #[must_use]
    pub fn cell_aspect(self) -> f64 {
        if self.cell_width_px == 0 || self.cell_height_px == 0 {
            2.0
        } else {
            f64::from(self.cell_height_px) / f64::from(self.cell_width_px)
        }
    }
}

impl Default for Size {
    fn default() -> Self {
        Self::FALLBACK
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Data(usize),
    Timeout,
    Eof,
}

pub trait Backend {
    fn is_tty(&self) -> bool;

    fn size(&self) -> Size;

    fn enter_raw(&mut self) -> io::Result<()>;

    fn leave_raw(&mut self) -> io::Result<()>;

    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;

    fn flush(&mut self) -> io::Result<()>;

    fn read(&mut self, buf: &mut [u8], timeout: Option<Duration>) -> io::Result<Read>;
}

const PANIC_RESTORE: &[u8] =
    b"\x1b[0m\x1b[?1006l\x1b[?1002l\x1b[?1004l\x1b[?2004l\x1b[?25h\x1b[?1049l";

/// restores ansi modes even if the terminal mode lock is unavailable.
pub fn panic_restore() {
    use std::io::Write as _;
    let mut stdout = io::stdout();
    let _ = stdout.write_all(PANIC_RESTORE);
    let _ = stdout.flush();
    #[cfg(unix)]
    unix::restore_after_panic();
    #[cfg(windows)]
    windows::restore_after_panic();
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::Size;

    #[test]
    fn zero_sizes_are_clamped() {
        let size = Size::new(0, 0);
        assert_eq!((size.cols, size.rows), (1, 1));
        assert!(!size.is_usable());
    }

    #[test]
    fn fallback_is_usable() {
        assert!(Size::FALLBACK.is_usable());
        assert_eq!(Size::FALLBACK.cell_aspect(), 2.0);
    }

    #[test]
    fn pixel_metrics_produce_an_aspect_ratio() {
        let size = Size::new(80, 24).with_pixels(800, 480);
        assert_eq!(size.cell_width_px, 10);
        assert_eq!(size.cell_height_px, 20);
        assert!((size.cell_aspect() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn implausible_pixel_metrics_are_ignored() {
        let size = Size::new(80, 24).with_pixels(1, 1);
        assert_eq!(size.cell_width_px, 0);
        assert_eq!(size.cell_height_px, 0);
        assert_eq!(size.cell_aspect(), 2.0);
    }
}
