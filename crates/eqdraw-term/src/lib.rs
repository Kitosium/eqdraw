//! terminal surfaces, input and frame diffs

#![deny(missing_docs)]
#![deny(clippy::all)]
#![deny(unsafe_op_in_unsafe_fn)]

use std::io;

use core::time::Duration;

pub mod ansi;
pub mod caps;
pub mod cell;
pub mod color;
pub mod diff;
pub mod input;
pub mod os;
pub mod width;

pub use caps::Caps;
pub use cell::{Attrs, Cell, Style, Surface};
pub use color::{Color, ColorDepth, Rgb};
pub use input::{Decoder, Event, Key, KeyCode, Mods, MouseEvent, MouseKind};
pub use os::{Backend, Read, Size, SystemBackend};

/// terminal buffers and event decoder; draw between `begin_frame` and `present`
#[derive(Debug)]
pub struct Terminal<B: Backend> {
    backend: B,
    size: Size,
    caps: Caps,
    depth: ColorDepth,
    previous: Surface,
    current: Surface,
    decoder: Decoder,
    events: Vec<Event>,
    event_cursor: usize,
    full_repaint: bool,
    entered: bool,
}

impl<B: Backend> Terminal<B> {
    /// wraps a backend, sizing the surfaces from the terminal.
    #[must_use]
    pub fn new(backend: B, caps: Caps) -> Option<Self> {
        let size = backend.size();
        let depth = caps.color_depth();
        let current = Surface::new(size.cols, size.rows)?;
        let previous = current.clone();
        Some(Self {
            backend,
            size,
            caps,
            depth,
            previous,
            current,
            decoder: Decoder::new(),
            events: Vec::new(),
            event_cursor: 0,
            full_repaint: true,
            entered: false,
        })
    }

    /// the detected or overridden capabilities.
    #[must_use]
    pub const fn caps(&self) -> &Caps {
        &self.caps
    }

    /// the colour depth in use.
    #[must_use]
    pub const fn color_depth(&self) -> ColorDepth {
        self.depth
    }

    /// the active backend.
    #[must_use]
    pub const fn backend(&self) -> &B {
        &self.backend
    }

    /// the active backend, mutably.
    pub const fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// the current surface, for reading.
    #[must_use]
    pub const fn surface(&self) -> &Surface {
        &self.current
    }

    /// returns `true` when output is a terminal.
    #[must_use]
    pub fn is_tty(&self) -> bool {
        self.backend.is_tty()
    }

    /// enters raw mode, the alternate screen and the input modes the terminal
    /// supports.
    pub fn enter(&mut self) -> io::Result<()> {
        self.backend.enter_raw()?;
        let setup = ansi::setup(&self.caps);
        let written = self
            .backend
            .write_all(setup.as_bytes())
            .and_then(|()| self.backend.flush());
        if let Err(error) = written {
            let _ = self.backend.leave_raw();
            return Err(error);
        }
        self.entered = true;
        self.full_repaint = true;
        Ok(())
    }

    /// restores every mode changed by [`Terminal::enter`].
    pub fn leave(&mut self) -> io::Result<()> {
        if !self.entered {
            return self.backend.leave_raw();
        }
        self.entered = false;
        let teardown = ansi::teardown(&self.caps);
        let written = self
            .backend
            .write_all(teardown.as_bytes())
            .and_then(|()| self.backend.flush());
        let restored = self.backend.leave_raw();
        written.and(restored)
    }

    /// resizes the surfaces when the terminal changed size.
    pub fn sync_size(&mut self) -> bool {
        let size = self.backend.size();
        if size == self.size {
            return false;
        }
        if size.cols == self.size.cols && size.rows == self.size.rows {
            self.size = size;
            return true;
        }
        let Some(next) = Surface::new(size.cols, size.rows) else {
            return false;
        };
        self.size = size;
        self.current = next;
        self.previous = self.current.clone();
        self.full_repaint = true;
        true
    }

    /// starts a frame and returns the blank surface to draw into.
    pub fn begin_frame(&mut self) -> &mut Surface {
        self.begin_frame_with_size().0
    }

    /// starts a frame and supplies cell metrics from the same size query.
    pub fn begin_frame_with_size(&mut self) -> (&mut Surface, Size) {
        self.sync_size();
        core::mem::swap(&mut self.previous, &mut self.current);
        self.current.clear();
        (&mut self.current, self.size)
    }

    /// writes the damage since the last presented frame.
    pub fn present(&mut self) -> io::Result<usize> {
        let frame = if self.full_repaint {
            self.full_repaint = false;
            diff::render_full(&self.current, self.depth)
        } else {
            diff::render(&self.previous, &self.current, self.depth)
        };
        if frame.is_empty() {
            return Ok(0);
        }
        self.backend.write_all(frame.as_bytes())?;
        self.backend.flush()?;
        Ok(frame.len())
    }

    fn next_event(&mut self) -> Option<Event> {
        if self.event_cursor >= self.events.len() {
            self.events.clear();
            self.event_cursor = 0;
            return None;
        }
        let event = self.events.get(self.event_cursor).cloned();
        self.event_cursor += 1;
        event
    }

    /// waits for one decoded event.
    pub fn read_event(&mut self, timeout: Duration) -> io::Result<Option<Event>> {
        loop {
            if let Some(event) = self.next_event() {
                return Ok(Some(event));
            }
            let mut buffer = [0_u8; 1024];
            match self.backend.read(&mut buffer, Some(timeout))? {
                Read::Data(count) => {
                    self.decoder.feed_into(&buffer[..count], &mut self.events);
                    if self.events.is_empty() && !self.decoder.is_pending() {
                        continue;
                    }
                    if self.events.is_empty() {
                        continue;
                    }
                }
                Read::Timeout => {
                    self.decoder.flush_into(&mut self.events);
                    if self.events.is_empty() {
                        return Ok(None);
                    }
                }
                Read::Eof => return Ok(None),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use core::time::Duration;
    use std::collections::VecDeque;
    use std::io;

    use super::{Backend, Caps, Cell, Read, Size, Terminal};

    #[derive(Debug, Default)]
    struct Scripted {
        output: Vec<u8>,
        input: VecDeque<u8>,
        size: Size,
        raw: bool,
    }

    impl Scripted {
        fn new(cols: u16, rows: u16) -> Self {
            Self {
                output: Vec::new(),
                input: VecDeque::new(),
                size: Size::new(cols, rows),
                raw: false,
            }
        }
    }

    impl Backend for Scripted {
        fn is_tty(&self) -> bool {
            true
        }

        fn size(&self) -> Size {
            self.size
        }

        fn enter_raw(&mut self) -> io::Result<()> {
            self.raw = true;
            Ok(())
        }

        fn leave_raw(&mut self) -> io::Result<()> {
            self.raw = false;
            Ok(())
        }

        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.output.extend_from_slice(bytes);
            Ok(())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], _timeout: Option<Duration>) -> io::Result<Read> {
            if self.input.is_empty() {
                return Ok(Read::Timeout);
            }
            let mut written = 0;
            while written < buf.len() {
                let Some(byte) = self.input.pop_front() else {
                    break;
                };
                buf[written] = byte;
                written += 1;
            }
            Ok(Read::Data(written))
        }
    }

    fn terminal(cols: u16, rows: u16) -> Terminal<Scripted> {
        Terminal::new(Scripted::new(cols, rows), Caps::full()).expect("terminal")
    }

    #[test]
    fn the_first_frame_is_a_full_repaint() {
        let mut terminal = terminal(4, 2);
        terminal.begin_frame().put(1, 1, Cell::new('x'));
        let written = terminal.present().expect("present");
        assert!(written > 0);
        let output = String::from_utf8_lossy(&terminal.backend().output).into_owned();
        assert!(output.contains("\x1b[2J"));
        assert!(output.contains('x'));
    }

    #[test]
    fn an_unchanged_frame_writes_nothing() {
        let mut terminal = terminal(4, 2);
        terminal.begin_frame();
        terminal.present().expect("first");
        terminal.backend_mut().output.clear();
        terminal.begin_frame();
        assert_eq!(terminal.present().expect("second"), 0);
        assert!(terminal.backend().output.is_empty());
    }

    #[test]
    fn only_the_damage_is_written_after_the_first_frame() {
        let mut terminal = terminal(8, 2);
        terminal.begin_frame().put(0, 0, Cell::new('a'));
        terminal.present().expect("first");
        terminal.backend_mut().output.clear();
        let frame = terminal.begin_frame();
        frame.put(0, 0, Cell::new('a'));
        frame.put(1, 0, Cell::new('b'));
        terminal.present().expect("second");
        let output = String::from_utf8_lossy(&terminal.backend().output).into_owned();
        assert!(output.contains('b'));
        assert!(!output.contains('a'));
    }

    #[test]
    fn enter_and_leave_toggle_raw_mode_and_sequences() {
        let mut terminal = terminal(8, 2);
        terminal.enter().expect("enter");
        assert!(terminal.backend().raw);
        let setup = String::from_utf8_lossy(&terminal.backend().output).into_owned();
        assert!(setup.contains("\x1b[?1049h"));
        assert!(setup.contains("\x1b[?2004h"));

        terminal.leave().expect("leave");
        assert!(!terminal.backend().raw);
        let teardown = String::from_utf8_lossy(&terminal.backend().output).into_owned();
        assert!(teardown.contains("\x1b[?1049l"));
    }

    #[test]
    fn font_metrics_can_change_without_resizing_the_grid() {
        let mut terminal = terminal(80, 24);
        terminal.backend_mut().size = Size::new(80, 24).with_pixels(960, 648);
        assert!(terminal.sync_size());
        let (_, size) = terminal.begin_frame_with_size();
        assert_eq!(size.cell_aspect(), 2.25);
        assert!(!terminal.sync_size());
    }

    #[test]
    fn a_resize_rebuilds_the_surfaces() {
        let mut terminal = terminal(4, 2);
        terminal.backend_mut().size = Size::new(10, 4);
        assert!(terminal.sync_size());
        assert_eq!(terminal.surface().cols(), 10);
        assert_eq!(terminal.surface().rows(), 4);
        assert!(!terminal.sync_size());
    }

    #[test]
    fn scripted_input_is_decoded_into_events() {
        let mut terminal = terminal(4, 2);
        terminal
            .backend_mut()
            .input
            .extend(b"\x1b[A".iter().copied());
        let event = terminal
            .read_event(Duration::from_millis(30))
            .expect("read")
            .expect("event");
        assert_eq!(
            event,
            super::Event::Key(super::Key::plain(super::KeyCode::Up))
        );
        assert!(
            terminal
                .read_event(Duration::from_millis(1))
                .expect("read")
                .is_none()
        );
    }
}
