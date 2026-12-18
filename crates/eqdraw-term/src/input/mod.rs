//! input events and the byte-level decoder

mod decode;

pub use decode::Decoder;

/// modifier keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mods(u8);

impl Mods {
    /// no modifiers.
    pub const NONE: Self = Self(0);
    /// shift.
    pub const SHIFT: Self = Self(1);
    /// alt / Meta.
    pub const ALT: Self = Self(2);
    /// control.
    pub const CTRL: Self = Self(4);

    /// returns the raw bits.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// builds modifiers from raw bits.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits & 0b111)
    }

    /// returns `true` when every bit of `other` is set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// returns the union of two modifier sets.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// returns `true` when no modifier is set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl core::ops::BitOr for Mods {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.with(rhs)
    }
}

/// a key without modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyCode {
    /// a printable character.
    Char(char),
    /// enter / Return.
    Enter,
    /// tab.
    Tab,
    /// shift+Tab.
    BackTab,
    /// backspace.
    Backspace,
    /// escape.
    Esc,
    /// insert.
    Insert,
    /// delete.
    Delete,
    /// arrow up.
    Up,
    /// arrow down.
    Down,
    /// arrow left.
    Left,
    /// arrow right.
    Right,
    /// home.
    Home,
    /// end.
    End,
    /// page up.
    PageUp,
    /// page down.
    PageDown,
    /// f1..=F20, stored as the function number.
    Function(u8),
}

/// a key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    /// which key.
    pub code: KeyCode,
    /// active modifiers.
    pub mods: Mods,
}

impl Key {
    /// creates a key with no modifiers.
    #[must_use]
    pub const fn plain(code: KeyCode) -> Self {
        Self {
            code,
            mods: Mods::NONE,
        }
    }

    /// creates a key with modifiers.
    #[must_use]
    pub const fn new(code: KeyCode, mods: Mods) -> Self {
        Self { code, mods }
    }

    /// returns the character when this is a `Char` key.
    #[must_use]
    pub const fn ch(self) -> Option<char> {
        match self.code {
            KeyCode::Char(ch) => Some(ch),
            _ => None,
        }
    }
}

/// mouse button and action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseKind {
    /// button pressed.
    Press,
    /// button released.
    Release,
    /// pointer moved with a button held.
    Drag,
    /// wheel up.
    ScrollUp,
    /// wheel down.
    ScrollDown,
    /// wheel left.
    ScrollLeft,
    /// wheel right.
    ScrollRight,
}

/// one SGR mouse event, with zero-based cell coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MouseEvent {
    /// column.
    pub x: u16,
    /// row.
    pub y: u16,
    /// what happened.
    pub kind: MouseKind,
    /// modifiers held during the event.
    pub mods: Mods,
}

/// anything the decoder can produce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// a key press.
    Key(Key),
    /// bracketed-paste payload.
    Paste(String),
    /// a mouse event.
    Mouse(MouseEvent),
    /// focus gained (`true`) or lost (`false`).
    Focus(bool),
}

#[cfg(test)]
mod tests {
    use super::{Key, KeyCode, Mods};

    #[test]
    fn modifiers_compose() {
        let mods = Mods::CTRL | Mods::ALT;
        assert!(mods.contains(Mods::CTRL));
        assert!(mods.contains(Mods::ALT));
        assert!(!mods.contains(Mods::SHIFT));
        assert_eq!(Mods::from_bits(0xff), Mods::from_bits(7));
        assert!(Mods::NONE.is_empty());
    }

    #[test]
    fn key_helpers_expose_characters() {
        assert_eq!(Key::plain(KeyCode::Char('x')).ch(), Some('x'));
        assert_eq!(Key::plain(KeyCode::Enter).ch(), None);
    }
}
