//! keyboard and mouse actions

use eqdraw_term::input::{Event, Key, KeyCode, Mods, MouseKind};

/// one user intention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// nothing to do.
    None,
    /// leave the application.
    Quit,
    /// close the overlay, cancel an edit, or leave the editor.
    Cancel,
    /// insert one character into the editor.
    Insert(char),
    /// insert pasted text literally.
    Paste(String),
    /// delete the character before the caret.
    Backspace,
    /// delete the character after the caret.
    Delete,
    /// move the caret one character left.
    Left,
    /// move the caret one character right.
    Right,
    /// move the caret to the start.
    Home,
    /// move the caret to the end.
    End,
    /// commit the editor, or start editing the selected card.
    Submit,
    /// move focus forward.
    NextField,
    /// move focus backward.
    PreviousField,
    /// select the previous expression.
    SelectPrevious,
    /// select the next expression.
    SelectNext,
    /// show or hide the selected curve.
    ToggleVisible,
    /// zoom in around the view centre.
    ZoomIn,
    /// zoom out around the view centre.
    ZoomOut,
    /// pan the viewport left.
    PanLeft,
    /// pan the viewport right.
    PanRight,
    /// pan the viewport up.
    PanUp,
    /// pan the viewport down.
    PanDown,
    /// restore the default viewport.
    ResetView,
    /// toggle the help overlay.
    Help,
    /// undo the last document change.
    Undo,
    /// redo the last undone change.
    Redo,
    /// copy the selected expression.
    Copy,
    /// copy and delete the selected expression.
    Cut,
    /// paste the internal clipboard.
    PasteClipboard,
    /// write the document to disk.
    Save,
    /// choose a new save path
    SaveAs,
    /// start a blank expression.
    NewExpression,
    /// delete the selected expression.
    DeleteExpression,
    /// toggle the major grid.
    ToggleGrid,
    /// cycle through the Catppuccin flavours.
    CycleTheme,
}

/// maps one decoded event onto an action.
#[must_use]
pub fn map(event: &Event) -> Action {
    match event {
        Event::Key(key) => map_key(*key),
        Event::Paste(text) => Action::Paste(text.clone()),
        Event::Mouse(mouse) => match mouse.kind {
            MouseKind::ScrollUp => Action::ZoomIn,
            MouseKind::ScrollDown => Action::ZoomOut,
            _ => Action::None,
        },
        Event::Focus(_) => Action::None,
    }
}

fn map_key(key: Key) -> Action {
    let ctrl = key.mods.contains(Mods::CTRL);
    let shift = key.mods.contains(Mods::SHIFT);
    if ctrl {
        if let KeyCode::Char(ch) = key.code {
            return match ch.to_ascii_lowercase() {
                'q' => Action::Quit,
                'c' => Action::Copy,
                'x' => Action::Cut,
                'v' => Action::PasteClipboard,
                'z' => Action::Undo,
                'y' => Action::Redo,
                's' => Action::Save,
                'n' => Action::NewExpression,
                '+' | '=' => Action::ZoomIn,
                '-' => Action::ZoomOut,
                '0' => Action::ResetView,
                'h' => Action::ToggleVisible,
                _ => Action::None,
            };
        }
        return match key.code {
            KeyCode::Left => Action::PanLeft,
            KeyCode::Right => Action::PanRight,
            KeyCode::Up => Action::PanUp,
            KeyCode::Down => Action::PanDown,
            _ => Action::None,
        };
    }
    match key.code {
        KeyCode::Char(ch) => Action::Insert(ch),
        KeyCode::Enter => Action::Submit,
        KeyCode::Esc => Action::Cancel,
        KeyCode::Backspace => Action::Backspace,
        KeyCode::Delete => Action::Delete,
        KeyCode::Left => Action::Left,
        KeyCode::Right => Action::Right,
        KeyCode::Home => Action::Home,
        KeyCode::End => Action::End,
        KeyCode::Up => Action::SelectPrevious,
        KeyCode::Down => Action::SelectNext,
        KeyCode::Tab if shift => Action::PreviousField,
        KeyCode::Tab => Action::NextField,
        KeyCode::BackTab => Action::PreviousField,
        KeyCode::PageUp => Action::ZoomIn,
        KeyCode::PageDown => Action::ZoomOut,
        KeyCode::Function(1) => Action::Help,
        KeyCode::Function(2) => Action::SaveAs,
        _ => Action::None,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Action, map};
    use eqdraw_term::input::{Event, Key, KeyCode, Mods};

    fn key(code: KeyCode) -> Action {
        map(&Event::Key(Key::plain(code)))
    }

    fn modified(code: KeyCode, mods: Mods) -> Action {
        map(&Event::Key(Key::new(code, mods)))
    }

    #[test]
    fn printable_characters_become_insertions() {
        assert_eq!(key(KeyCode::Char('x')), Action::Insert('x'));
        assert_eq!(key(KeyCode::Char('π')), Action::Insert('π'));
        assert_eq!(key(KeyCode::Char(' ')), Action::Insert(' '));
    }

    #[test]
    fn editing_keys_are_distinct_from_movement() {
        assert_eq!(key(KeyCode::Backspace), Action::Backspace);
        assert_eq!(key(KeyCode::Delete), Action::Delete);
        assert_eq!(key(KeyCode::Left), Action::Left);
        assert_eq!(key(KeyCode::Right), Action::Right);
        assert_eq!(key(KeyCode::Home), Action::Home);
        assert_eq!(key(KeyCode::End), Action::End);
    }

    #[test]
    fn ctrl_letters_are_shortcuts() {
        assert_eq!(modified(KeyCode::Char('q'), Mods::CTRL), Action::Quit);
        assert_eq!(modified(KeyCode::Char('z'), Mods::CTRL), Action::Undo);
        assert_eq!(modified(KeyCode::Char('Z'), Mods::CTRL), Action::Undo);
        assert_eq!(modified(KeyCode::Char('y'), Mods::CTRL), Action::Redo);
        assert_eq!(modified(KeyCode::Char('s'), Mods::CTRL), Action::Save);
    }

    #[test]
    fn ctrl_arrows_pan_and_bare_arrows_select() {
        assert_eq!(modified(KeyCode::Left, Mods::CTRL), Action::PanLeft);
        assert_eq!(modified(KeyCode::Up, Mods::CTRL), Action::PanUp);
        assert_eq!(key(KeyCode::Up), Action::SelectPrevious);
        assert_eq!(key(KeyCode::Down), Action::SelectNext);
    }

    #[test]
    fn zoom_has_two_spellings() {
        assert_eq!(modified(KeyCode::Char('+'), Mods::CTRL), Action::ZoomIn);
        assert_eq!(modified(KeyCode::Char('='), Mods::CTRL), Action::ZoomIn);
        assert_eq!(modified(KeyCode::Char('-'), Mods::CTRL), Action::ZoomOut);
        assert_eq!(modified(KeyCode::Char('0'), Mods::CTRL), Action::ResetView);
    }

    #[test]
    fn tab_and_backtab_cycle_focus() {
        assert_eq!(key(KeyCode::Tab), Action::NextField);
        assert_eq!(key(KeyCode::BackTab), Action::PreviousField);
        assert_eq!(modified(KeyCode::Tab, Mods::SHIFT), Action::PreviousField);
    }

    #[test]
    fn paste_is_delivered_literally() {
        let action = map(&Event::Paste(String::from("y=sin(x)")));
        assert_eq!(action, Action::Paste(String::from("y=sin(x)")));
    }

    #[test]
    fn the_mouse_wheel_zooms() {
        use eqdraw_term::input::MouseEvent;
        let event = Event::Mouse(MouseEvent {
            x: 0,
            y: 0,
            kind: eqdraw_term::input::MouseKind::ScrollUp,
            mods: Mods::NONE,
        });
        assert_eq!(map(&event), Action::ZoomIn);
    }

    #[test]
    fn unbound_keys_are_inert() {
        assert_eq!(key(KeyCode::Insert), Action::None);
        assert_eq!(modified(KeyCode::Char('p'), Mods::CTRL), Action::None);
        assert_eq!(key(KeyCode::Function(9)), Action::None);
    }
}
