use eqdraw_term::input::{Event, Key, KeyCode, Mods, MouseKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    Cancel,
    Insert(char),
    Paste(String),
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Submit,
    NextField,
    PreviousField,
    SelectPrevious,
    SelectNext,
    ToggleVisible,
    ZoomIn,
    ZoomOut,
    PanLeft,
    PanRight,
    PanUp,
    PanDown,
    ResetView,
    Help,
    Settings,
    Undo,
    Redo,
    Copy,
    Cut,
    PasteClipboard,
    Save,
    SaveAs,
    NewExpression,
    NewFileTab,
    CloseFileTab,
    PreviousFileTab,
    NextFileTab,
    DeleteExpression,
    ToggleGrid,
    CycleTheme,
}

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
                ',' | 'p' => Action::Settings,
                'q' => Action::Quit,
                'c' => Action::Copy,
                'x' => Action::Cut,
                'v' => Action::PasteClipboard,
                'z' => Action::Undo,
                'y' => Action::Redo,
                's' => Action::Save,
                'n' => Action::NewExpression,
                't' => Action::NewFileTab,
                'w' => Action::CloseFileTab,
                'b' => Action::PreviousFileTab,
                'f' => Action::NextFileTab,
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
        KeyCode::Function(3) => Action::Settings,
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
    fn settings_shortcuts_open_the_menu() {
        assert_eq!(key(KeyCode::Function(3)), Action::Settings);
        assert_eq!(modified(KeyCode::Char('p'), Mods::CTRL), Action::Settings);
        assert_eq!(modified(KeyCode::Char(','), Mods::CTRL), Action::Settings);
    }

    #[test]
    fn document_tab_shortcuts_decode_separately_from_page_zoom() {
        let mut decoder = eqdraw_term::Decoder::new();
        let actions: Vec<_> = decoder
            .feed(b"\x02\x06\x1b[5~\x1b[6~")
            .iter()
            .map(map)
            .collect();
        assert_eq!(
            actions,
            [
                Action::PreviousFileTab,
                Action::NextFileTab,
                Action::ZoomIn,
                Action::ZoomOut
            ]
        );
        for code in [KeyCode::PageUp, KeyCode::PageDown] {
            assert_eq!(modified(code, Mods::CTRL), Action::None);
        }
    }

    #[test]
    fn unbound_keys_are_inert() {
        assert_eq!(key(KeyCode::Insert), Action::None);
        assert_eq!(modified(KeyCode::Char('g'), Mods::CTRL), Action::None);
        assert_eq!(key(KeyCode::Function(9)), Action::None);
    }
}
