use super::{Event, Key, KeyCode, Mods, MouseEvent, MouseKind};

const ESC: u8 = 0x1B;
const BEL: u8 = 0x07;

const MAX_CSI: usize = 64;
const MAX_PASTE: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Escape,
    Csi,
    Ss3,
    Osc,
    OscEscape,
    AltUtf8,
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Pending,
    Char(char),
    Invalid,
}

#[derive(Clone, Copy, Debug, Default)]
struct Utf8 {
    buf: [u8; 4],
    len: usize,
    need: usize,
}

impl Utf8 {
    fn reset(&mut self) {
        self.len = 0;
        self.need = 0;
    }

    fn is_active(&self) -> bool {
        self.len > 0
    }

    fn feed(&mut self, byte: u8) -> Step {
        if self.len == 0 {
            let need = match byte {
                0x00..=0x7F => 0,
                0xC2..=0xDF => 2,
                0xE0..=0xEF => 3,
                0xF0..=0xF4 => 4,
                _ => return Step::Invalid,
            };
            if need == 0 {
                return match char::from_u32(u32::from(byte)) {
                    Some(ch) => Step::Char(ch),
                    None => Step::Invalid,
                };
            }
            self.buf = [0; 4];
            self.buf[0] = byte;
            self.len = 1;
            self.need = need;
            return Step::Pending;
        }
        if !(0x80..=0xBF).contains(&byte) {
            self.reset();
            return Step::Invalid;
        }
        let Some(slot) = self.buf.get_mut(self.len) else {
            self.reset();
            return Step::Invalid;
        };
        *slot = byte;
        self.len += 1;
        if self.len < self.need {
            return Step::Pending;
        }
        let len = self.len;
        self.reset();
        match core::str::from_utf8(&self.buf[..len]) {
            Ok(text) => match text.chars().next() {
                Some(ch) => Step::Char(ch),
                None => Step::Invalid,
            },
            Err(_) => Step::Invalid,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Params {
    values: [u16; 6],
    len: usize,
}

impl Params {
    fn parse(bytes: &[u8]) -> Self {
        let mut parsed = Self::default();
        let mut current: Option<u32> = None;
        for &byte in bytes {
            if byte.is_ascii_digit() {
                let digit = u32::from(byte - b'0');
                current = Some(
                    current
                        .unwrap_or(0)
                        .saturating_mul(10)
                        .saturating_add(digit),
                );
            } else if byte == b';' || byte == b':' {
                parsed.push(current.unwrap_or(0));
                current = None;
            }
        }
        if current.is_some() {
            parsed.push(current.unwrap_or(0));
        }
        parsed
    }

    fn push(&mut self, value: u32) {
        if let Some(slot) = self.values.get_mut(self.len) {
            *slot = u16::try_from(value).unwrap_or(u16::MAX);
            self.len += 1;
        }
    }

    fn get(&self, index: usize) -> Option<u16> {
        if index < self.len {
            self.values.get(index).copied()
        } else {
            None
        }
    }
}

/// decodes terminal input bytes into [`Event`]s.
#[derive(Clone, Debug, Default)]
pub struct Decoder {
    state: State,
    csi: Vec<u8>,
    osc: Vec<u8>,
    paste: Vec<u8>,
    utf8: Utf8,
    paste_truncated: bool,
    csi_overflow: bool,
}

impl Decoder {
    /// creates a decoder in the ground state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// decodes a chunk of bytes and returns every completed event.
    #[must_use]
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut out = Vec::new();
        self.feed_into(bytes, &mut out);
        out
    }

    /// decodes a chunk, appending to a caller-owned buffer.
    pub fn feed_into(&mut self, bytes: &[u8], out: &mut Vec<Event>) {
        for &byte in bytes {
            self.byte(byte, out);
        }
    }

    /// ends a pending sequence after the input timeout.
    ///
    /// a pending `ESC` becomes an Escape key press; a half-received CSI, SS3
    /// or OSC sequence is discarded. A paste in progress is kept, because the
    /// payload may still be arriving.
    pub fn flush(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        self.flush_into(&mut out);
        out
    }

    /// [`Decoder::flush`] into a caller-owned buffer.
    pub fn flush_into(&mut self, out: &mut Vec<Event>) {
        match self.state {
            State::Escape => {
                self.state = State::Ground;
                out.push(Event::Key(Key::plain(KeyCode::Esc)));
            }
            State::Paste => {}
            _ => {
                self.state = State::Ground;
                self.csi.clear();
                self.osc.clear();
                self.utf8.reset();
            }
        }
    }

    /// returns `true` while a bracketed paste is being accumulated.
    #[must_use]
    pub fn is_pasting(&self) -> bool {
        self.state == State::Paste
    }

    /// returns `true` when a partially received sequence is buffered.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        !matches!(self.state, State::Ground)
    }

    fn byte(&mut self, byte: u8, out: &mut Vec<Event>) {
        match self.state {
            State::Ground => self.ground(byte, out),
            State::Escape => self.escape(byte, out),
            State::Csi => self.csi_byte(byte, out),
            State::Ss3 => self.ss3(byte, out),
            State::Osc => self.osc_byte(byte),
            State::OscEscape => self.osc_escape(byte),
            State::AltUtf8 => self.alt_utf8(byte, out),
            State::Paste => self.paste_byte(byte, out),
        }
    }

    fn ground(&mut self, byte: u8, out: &mut Vec<Event>) {
        if self.utf8.is_active() {
            match self.utf8.feed(byte) {
                Step::Char(ch) if !ch.is_control() => {
                    out.push(Event::Key(Key::plain(KeyCode::Char(ch))));
                }
                Step::Char(_) | Step::Pending | Step::Invalid => {}
            }
            return;
        }
        match byte {
            ESC => self.state = State::Escape,
            0x0D | 0x0A => out.push(Event::Key(Key::plain(KeyCode::Enter))),
            b'\t' => out.push(Event::Key(Key::plain(KeyCode::Tab))),
            0x7F | 0x08 => out.push(Event::Key(Key::plain(KeyCode::Backspace))),
            0x00 => out.push(Event::Key(Key::new(KeyCode::Char(' '), Mods::CTRL))),
            0x01..=0x1A => {
                let letter = char::from(b'a' + (byte - 1));
                out.push(Event::Key(Key::new(KeyCode::Char(letter), Mods::CTRL)));
            }
            0x1C..=0x1F => {
                let ch = match byte {
                    0x1C => '\\',
                    0x1D => ']',
                    0x1E => '^',
                    _ => '_',
                };
                out.push(Event::Key(Key::new(KeyCode::Char(ch), Mods::CTRL)));
            }
            0x20..=0x7E => out.push(Event::Key(Key::plain(KeyCode::Char(char::from(byte))))),
            _ => match self.utf8.feed(byte) {
                Step::Char(ch) if !ch.is_control() => {
                    out.push(Event::Key(Key::plain(KeyCode::Char(ch))));
                }
                Step::Char(_) | Step::Pending | Step::Invalid => {}
            },
        }
    }

    fn escape(&mut self, byte: u8, out: &mut Vec<Event>) {
        match byte {
            b'[' => {
                self.csi.clear();
                self.state = State::Csi;
            }
            b'O' => self.state = State::Ss3,
            b']' => {
                self.osc.clear();
                self.state = State::Osc;
            }
            ESC => out.push(Event::Key(Key::plain(KeyCode::Esc))),
            0x0D | 0x0A => {
                self.state = State::Ground;
                out.push(Event::Key(Key::new(KeyCode::Enter, Mods::ALT)));
            }
            b'\t' => {
                self.state = State::Ground;
                out.push(Event::Key(Key::new(KeyCode::Tab, Mods::ALT)));
            }
            0x7F | 0x08 => {
                self.state = State::Ground;
                out.push(Event::Key(Key::new(KeyCode::Backspace, Mods::ALT)));
            }
            0x01..=0x1A => {
                self.state = State::Ground;
                let letter = char::from(b'a' + (byte - 1));
                out.push(Event::Key(Key::new(
                    KeyCode::Char(letter),
                    Mods::ALT | Mods::CTRL,
                )));
            }
            0x20..=0x7E => {
                self.state = State::Ground;
                out.push(Event::Key(Key::new(
                    KeyCode::Char(char::from(byte)),
                    Mods::ALT,
                )));
            }
            _ => match self.utf8.feed(byte) {
                Step::Char(ch) => {
                    self.state = State::Ground;
                    if !ch.is_control() {
                        out.push(Event::Key(Key::new(KeyCode::Char(ch), Mods::ALT)));
                    }
                }
                Step::Pending => self.state = State::AltUtf8,
                Step::Invalid => self.state = State::Ground,
            },
        }
    }

    fn alt_utf8(&mut self, byte: u8, out: &mut Vec<Event>) {
        match self.utf8.feed(byte) {
            Step::Char(ch) => {
                self.state = State::Ground;
                if !ch.is_control() {
                    out.push(Event::Key(Key::new(KeyCode::Char(ch), Mods::ALT)));
                }
            }
            Step::Pending => {}
            Step::Invalid => self.state = State::Ground,
        }
    }

    fn csi_byte(&mut self, byte: u8, out: &mut Vec<Event>) {
        if (0x40..=0x7E).contains(&byte) {
            if self.csi_overflow {
                self.csi_overflow = false;
                self.csi.clear();
                self.state = State::Ground;
                return;
            }
            self.finish_csi(byte, out);
            return;
        }
        if byte == ESC {
            self.csi.clear();
            self.state = State::Escape;
            return;
        }
        if self.csi.len() >= MAX_CSI {
            // consume the final byte so it cannot become a key press
            self.csi.clear();
            self.csi_overflow = true;
            return;
        }
        if self.csi_overflow {
            return;
        }
        self.csi.push(byte);
    }

    fn finish_csi(&mut self, final_byte: u8, out: &mut Vec<Event>) {
        let params = Params::parse(&self.csi);
        let sgr_mouse = self.csi.first() == Some(&b'<');
        let private = self
            .csi
            .first()
            .is_some_and(|byte| matches!(byte, b'?' | b'>' | b'!' | b'='));
        self.csi.clear();
        self.state = State::Ground;

        if sgr_mouse {
            self.mouse(&params, final_byte, out);
            return;
        }
        if private {
            return;
        }
        match final_byte {
            b'A' => push_key(out, KeyCode::Up, &params),
            b'B' => push_key(out, KeyCode::Down, &params),
            b'C' => push_key(out, KeyCode::Right, &params),
            b'D' => push_key(out, KeyCode::Left, &params),
            b'H' => push_key(out, KeyCode::Home, &params),
            b'F' => push_key(out, KeyCode::End, &params),
            b'I' => out.push(Event::Focus(true)),
            b'O' => out.push(Event::Focus(false)),
            b'Z' => out.push(Event::Key(Key::plain(KeyCode::BackTab))),
            b'P' => push_key(out, KeyCode::Function(1), &params),
            b'Q' => push_key(out, KeyCode::Function(2), &params),
            b'R' => push_key(out, KeyCode::Function(3), &params),
            b'S' => push_key(out, KeyCode::Function(4), &params),
            b'~' => self.tilde(&params, out),
            _ => {}
        }
    }

    fn tilde(&mut self, params: &Params, out: &mut Vec<Event>) {
        let Some(code) = params.get(0) else {
            return;
        };
        let mods = params.get(1).map_or(Mods::NONE, mods_from);
        if code == 200 {
            self.paste.clear();
            self.paste_truncated = false;
            self.state = State::Paste;
            return;
        }
        let key = match code {
            1 | 7 => KeyCode::Home,
            2 => KeyCode::Insert,
            3 => KeyCode::Delete,
            4 | 8 => KeyCode::End,
            5 => KeyCode::PageUp,
            6 => KeyCode::PageDown,
            11..=15 => KeyCode::Function(u8::try_from(code - 10).unwrap_or(1)),
            17..=21 => KeyCode::Function(u8::try_from(code - 11).unwrap_or(6)),
            23 | 24 => KeyCode::Function(u8::try_from(code - 12).unwrap_or(11)),
            25 | 26 => KeyCode::Function(u8::try_from(code - 12).unwrap_or(13)),
            28 | 29 => KeyCode::Function(u8::try_from(code - 13).unwrap_or(15)),
            31..=34 => KeyCode::Function(u8::try_from(code - 14).unwrap_or(17)),
            _ => return,
        };
        out.push(Event::Key(Key::new(key, mods)));
    }

    fn mouse(&mut self, params: &Params, final_byte: u8, out: &mut Vec<Event>) {
        let (Some(code), Some(x), Some(y)) = (params.get(0), params.get(1), params.get(2)) else {
            return;
        };
        let mut bits = 0_u8;
        if code & 4 != 0 {
            bits |= Mods::SHIFT.bits();
        }
        if code & 8 != 0 {
            bits |= Mods::ALT.bits();
        }
        if code & 16 != 0 {
            bits |= Mods::CTRL.bits();
        }
        let kind = if code & 64 != 0 {
            match code & 3 {
                0 => MouseKind::ScrollUp,
                1 => MouseKind::ScrollDown,
                2 => MouseKind::ScrollLeft,
                _ => MouseKind::ScrollRight,
            }
        } else if final_byte == b'm' {
            MouseKind::Release
        } else if code & 32 != 0 {
            MouseKind::Drag
        } else {
            MouseKind::Press
        };
        out.push(Event::Mouse(MouseEvent {
            x: x.saturating_sub(1),
            y: y.saturating_sub(1),
            kind,
            mods: Mods::from_bits(bits),
        }));
    }

    fn ss3(&mut self, byte: u8, out: &mut Vec<Event>) {
        self.state = State::Ground;
        let key = match byte {
            b'A' => Some(KeyCode::Up),
            b'B' => Some(KeyCode::Down),
            b'C' => Some(KeyCode::Right),
            b'D' => Some(KeyCode::Left),
            b'H' => Some(KeyCode::Home),
            b'F' => Some(KeyCode::End),
            b'M' => Some(KeyCode::Enter),
            b'P' => Some(KeyCode::Function(1)),
            b'Q' => Some(KeyCode::Function(2)),
            b'R' => Some(KeyCode::Function(3)),
            b'S' => Some(KeyCode::Function(4)),
            _ => None,
        };
        if let Some(key) = key {
            out.push(Event::Key(Key::plain(key)));
        }
    }

    fn osc_byte(&mut self, byte: u8) {
        if byte == BEL {
            self.state = State::Ground;
            self.osc.clear();
        } else if byte == ESC {
            self.state = State::OscEscape;
        } else if self.osc.len() < MAX_CSI {
            self.osc.push(byte);
        }
    }

    fn osc_escape(&mut self, byte: u8) {
        if byte == b'\\' {
            self.state = State::Ground;
            self.osc.clear();
        } else if byte == ESC {
            self.state = State::OscEscape;
        } else {
            self.state = State::Osc;
        }
    }

    fn paste_byte(&mut self, byte: u8, out: &mut Vec<Event>) {
        const END: &[u8] = b"\x1b[201~";
        if self.paste.len() >= MAX_PASTE {
            self.paste.clear();
            self.paste_truncated = true;
        }
        self.paste.push(byte);
        if byte == b'~' && self.paste.ends_with(END) {
            let data_len = self.paste.len().saturating_sub(END.len());
            let text = String::from_utf8_lossy(&self.paste[..data_len]).into_owned();
            self.paste.clear();
            self.paste_truncated = false;
            self.state = State::Ground;
            out.push(Event::Paste(text));
        }
    }
}

fn push_key(out: &mut Vec<Event>, code: KeyCode, params: &Params) {
    let mods = params.get(1).map_or(Mods::NONE, mods_from);
    out.push(Event::Key(Key::new(code, mods)));
}

fn mods_from(code: u16) -> Mods {
    let bits = code.saturating_sub(1).min(7);
    Mods::from_bits(u8::try_from(bits).unwrap_or(0))
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::Decoder;
    use crate::input::{Event, Key, KeyCode, Mods, MouseKind};

    fn feed(bytes: &[u8]) -> Vec<Event> {
        Decoder::new().feed(bytes)
    }

    fn keys(bytes: &[u8]) -> Vec<Key> {
        feed(bytes)
            .into_iter()
            .filter_map(|event| match event {
                Event::Key(key) => Some(key),
                _ => None,
            })
            .collect()
    }

    fn only_key(bytes: &[u8]) -> Key {
        let mut keys = keys(bytes);
        assert_eq!(keys.len(), 1, "expected one key, got {keys:?}");
        keys.remove(0)
    }

    #[test]
    fn plain_characters_and_controls_decode() {
        assert_eq!(only_key(b"a"), Key::plain(KeyCode::Char('a')));
        assert_eq!(only_key(b"\r"), Key::plain(KeyCode::Enter));
        assert_eq!(only_key(b"\n"), Key::plain(KeyCode::Enter));
        assert_eq!(only_key(b"\t"), Key::plain(KeyCode::Tab));
        assert_eq!(only_key(b"\x7f"), Key::plain(KeyCode::Backspace));
    }

    #[test]
    fn ctrl_letters_become_control_modifiers() {
        assert_eq!(only_key(b"\x03"), Key::new(KeyCode::Char('c'), Mods::CTRL));
        assert_eq!(only_key(b"\x1a"), Key::new(KeyCode::Char('z'), Mods::CTRL));
        assert_eq!(only_key(b"\x00"), Key::new(KeyCode::Char(' '), Mods::CTRL));
    }

    #[test]
    fn arrows_decode_with_and_without_modifiers() {
        assert_eq!(only_key(b"\x1b[A"), Key::plain(KeyCode::Up));
        assert_eq!(only_key(b"\x1b[B"), Key::plain(KeyCode::Down));
        assert_eq!(only_key(b"\x1b[C"), Key::plain(KeyCode::Right));
        assert_eq!(only_key(b"\x1b[D"), Key::plain(KeyCode::Left));
        assert_eq!(only_key(b"\x1b[1;5C"), Key::new(KeyCode::Right, Mods::CTRL));
        assert_eq!(only_key(b"\x1b[1;2A"), Key::new(KeyCode::Up, Mods::SHIFT));
        assert_eq!(only_key(b"\x1b[1;3B"), Key::new(KeyCode::Down, Mods::ALT));
        assert_eq!(
            only_key(b"\x1b[1;8D"),
            Key::new(KeyCode::Left, Mods::SHIFT | Mods::ALT | Mods::CTRL)
        );
    }

    #[test]
    fn function_keys_decode_from_both_encodings() {
        assert_eq!(only_key(b"\x1bOP"), Key::plain(KeyCode::Function(1)));
        assert_eq!(only_key(b"\x1b[15~"), Key::plain(KeyCode::Function(5)));
        assert_eq!(only_key(b"\x1b[24~"), Key::plain(KeyCode::Function(12)));
        assert_eq!(
            only_key(b"\x1b[15;5~"),
            Key::new(KeyCode::Function(5), Mods::CTRL)
        );
    }

    #[test]
    fn navigation_keys_decode() {
        assert_eq!(only_key(b"\x1b[2~"), Key::plain(KeyCode::Insert));
        assert_eq!(only_key(b"\x1b[3~"), Key::plain(KeyCode::Delete));
        assert_eq!(only_key(b"\x1b[5~"), Key::plain(KeyCode::PageUp));
        assert_eq!(only_key(b"\x1b[6~"), Key::plain(KeyCode::PageDown));
        assert_eq!(only_key(b"\x1b[H"), Key::plain(KeyCode::Home));
        assert_eq!(only_key(b"\x1b[F"), Key::plain(KeyCode::End));
        assert_eq!(only_key(b"\x1b[Z"), Key::plain(KeyCode::BackTab));
    }

    #[test]
    fn alt_characters_carry_the_alt_modifier() {
        assert_eq!(only_key(b"\x1bx"), Key::new(KeyCode::Char('x'), Mods::ALT));
        assert_eq!(
            only_key(b"\x1b\x03"),
            Key::new(KeyCode::Char('c'), Mods::ALT | Mods::CTRL)
        );
    }

    #[test]
    fn sequences_split_across_reads_are_reassembled() {
        let mut decoder = Decoder::new();
        assert!(decoder.feed(b"\x1b[").is_empty());
        assert!(decoder.feed(b"1;5").is_empty());
        assert!(decoder.is_pending());
        assert_eq!(
            decoder.feed(b"C"),
            vec![Event::Key(Key::new(KeyCode::Right, Mods::CTRL))]
        );
        assert!(!decoder.is_pending());
    }

    #[test]
    fn a_lone_escape_needs_flush() {
        let mut decoder = Decoder::new();
        assert!(decoder.feed(b"\x1b").is_empty());
        assert_eq!(decoder.flush(), vec![Event::Key(Key::plain(KeyCode::Esc))]);
        assert!(!decoder.is_pending());
    }

    #[test]
    fn double_escape_emits_one_escape_and_stays_open() {
        let mut decoder = Decoder::new();
        assert_eq!(
            decoder.feed(b"\x1b\x1b"),
            vec![Event::Key(Key::plain(KeyCode::Esc))]
        );
        assert_eq!(decoder.flush(), vec![Event::Key(Key::plain(KeyCode::Esc))]);
    }

    #[test]
    fn multi_byte_characters_survive_split_reads() {
        let mut decoder = Decoder::new();
        let bytes = "é".as_bytes();
        assert_eq!(bytes.len(), 2);
        assert!(decoder.feed(&bytes[..1]).is_empty());
        assert_eq!(
            decoder.feed(&bytes[1..]),
            vec![Event::Key(Key::plain(KeyCode::Char('é')))]
        );
    }

    #[test]
    fn wide_characters_decode_as_one_key() {
        assert_eq!(only_key("漢".as_bytes()), Key::plain(KeyCode::Char('漢')));
        assert_eq!(only_key("🎉".as_bytes()), Key::plain(KeyCode::Char('🎉')));
    }

    #[test]
    fn invalid_utf8_is_dropped_without_panic() {
        let events = feed(&[0xF0, 0x28, 0x8C, 0x28]);
        assert_eq!(events, vec![Event::Key(Key::plain(KeyCode::Char('(')))]);
        assert_eq!(only_key(b"\xffa"), Key::plain(KeyCode::Char('a')));
    }

    #[test]
    fn bracketed_paste_is_delivered_literally() {
        let events = feed(b"\x1b[200~y=sin(x)\n\x1b[A\x1b[201~");
        assert_eq!(events, vec![Event::Paste(String::from("y=sin(x)\n\x1b[A"))]);
    }

    #[test]
    fn paste_state_reports_and_survives_flush() {
        let mut decoder = Decoder::new();
        assert!(decoder.feed(b"\x1b[200~abc").is_empty());
        assert!(decoder.is_pasting());
        assert!(decoder.flush().is_empty());
        assert_eq!(
            decoder.feed(b"def\x1b[201~"),
            vec![Event::Paste(String::from("abcdef"))]
        );
        assert!(!decoder.is_pasting());
    }

    #[test]
    fn oversized_paste_is_truncated_but_terminates() {
        let mut decoder = Decoder::new();
        let mut payload = b"\x1b[200~".to_vec();
        payload.extend(core::iter::repeat_n(b'x', super::MAX_PASTE + 16));
        payload.extend_from_slice(b"\x1b[201~");
        let events = decoder.feed(&payload);
        assert_eq!(events.len(), 1);
        match events.first() {
            Some(Event::Paste(text)) => assert!(text.len() <= super::MAX_PASTE),
            other => panic!("expected a paste, got {other:?}"),
        }
    }

    #[test]
    fn sgr_mouse_reports_press_drag_and_release() {
        let mut events = feed(b"\x1b[<0;10;5M");
        assert_eq!(events.len(), 1);
        match events.remove(0) {
            Event::Mouse(mouse) => {
                assert_eq!((mouse.x, mouse.y), (9, 4));
                assert_eq!(mouse.kind, MouseKind::Press);
                assert!(mouse.mods.is_empty());
            }
            other => panic!("expected a mouse event, got {other:?}"),
        }

        match feed(b"\x1b[<32;1;1M").first() {
            Some(Event::Mouse(mouse)) => assert_eq!(mouse.kind, MouseKind::Drag),
            other => panic!("expected a drag, got {other:?}"),
        }
        match feed(b"\x1b[<0;2;2m").first() {
            Some(Event::Mouse(mouse)) => assert_eq!(mouse.kind, MouseKind::Release),
            other => panic!("expected a release, got {other:?}"),
        }
    }

    #[test]
    fn mouse_wheel_and_modifiers_decode() {
        for (sequence, expected) in [
            (&b"\x1b[<64;1;1M"[..], MouseKind::ScrollUp),
            (&b"\x1b[<65;1;1M"[..], MouseKind::ScrollDown),
            (&b"\x1b[<66;1;1M"[..], MouseKind::ScrollLeft),
            (&b"\x1b[<67;1;1M"[..], MouseKind::ScrollRight),
        ] {
            match feed(sequence).first() {
                Some(Event::Mouse(mouse)) => assert_eq!(mouse.kind, expected),
                other => panic!("expected a wheel event, got {other:?}"),
            }
        }
        match feed(b"\x1b[<20;3;4M").first() {
            Some(Event::Mouse(mouse)) => {
                assert!(mouse.mods.contains(Mods::CTRL));
                assert_eq!((mouse.x, mouse.y), (2, 3));
            }
            other => panic!("expected a modified press, got {other:?}"),
        }
    }

    #[test]
    fn focus_events_decode() {
        assert_eq!(feed(b"\x1b[I"), vec![Event::Focus(true)]);
        assert_eq!(feed(b"\x1b[O"), vec![Event::Focus(false)]);
    }

    #[test]
    fn osc_sequences_are_consumed_silently() {
        assert_eq!(
            only_key(b"\x1b]52;c;YWJj\x07a"),
            Key::plain(KeyCode::Char('a'))
        );
        assert_eq!(
            only_key(b"\x1b]0;title\x1b\\b"),
            Key::plain(KeyCode::Char('b'))
        );
    }

    #[test]
    fn private_csi_sequences_are_ignored() {
        assert!(feed(b"\x1b[?1;2R").is_empty());
        assert!(feed(b"\x1b[>0c").is_empty());
    }

    #[test]
    fn unknown_sequences_do_not_stall_the_decoder() {
        assert!(feed(b"\x1b[999z").is_empty());
        assert_eq!(only_key(b"\x1b[999za"), Key::plain(KeyCode::Char('a')));
        let mut bytes = b"\x1b[".to_vec();
        bytes.extend(core::iter::repeat_n(b'1', super::MAX_CSI + 4));
        bytes.push(b'A');
        assert!(feed(&bytes).is_empty());
    }

    #[test]
    fn flush_clears_half_received_csi() {
        let mut decoder = Decoder::new();
        decoder.feed_into(b"\x1b[1;5", &mut Vec::new());
        assert!(decoder.is_pending());
        assert!(decoder.flush().is_empty());
        assert!(!decoder.is_pending());
    }
}
