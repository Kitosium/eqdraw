//! terminal escape sequences

use core::fmt::Write as _;

use crate::cell::{Attrs, Cell, Style};
use crate::color::{Color, ColorDepth};

/// SGR reset.
pub const RESET: &str = "\x1b[0m";
/// erase the screen.
pub const CLEAR: &str = "\x1b[2J";
/// move the cursor to the top-left cell.
pub const HOME: &str = "\x1b[H";
/// hide the cursor.
pub const CURSOR_HIDE: &str = "\x1b[?25l";
/// show the cursor.
pub const CURSOR_SHOW: &str = "\x1b[?25h";
/// enter the alternate screen buffer.
pub const ALT_SCREEN_ENTER: &str = "\x1b[?1049h";
/// leave the alternate screen buffer.
pub const ALT_SCREEN_LEAVE: &str = "\x1b[?1049l";
/// enable bracketed paste.
pub const PASTE_ON: &str = "\x1b[?2004h";
/// disable bracketed paste.
pub const PASTE_OFF: &str = "\x1b[?2004l";
/// enable button-event and SGR mouse reporting.
pub const MOUSE_ON: &str = "\x1b[?1002h\x1b[?1006h";
/// disable mouse reporting.
pub const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1002l";
/// enable focus reporting.
pub const FOCUS_ON: &str = "\x1b[?1004h";
/// disable focus reporting.
pub const FOCUS_OFF: &str = "\x1b[?1004l";
/// begin a synchronised update.
pub const SYNC_BEGIN: &str = "\x1b[?2026h";
/// end a synchronised update.
pub const SYNC_END: &str = "\x1b[?2026l";

/// appends a cursor-position sequence for a zero-based cell.
pub fn push_cursor(out: &mut String, x: u16, y: u16) {
    let _ = write!(out, "\x1b[{};{}H", u32::from(y) + 1, u32::from(x) + 1);
}

/// builds the sequence that puts the terminal into interactive mode.
#[must_use]
pub fn setup(caps: &crate::caps::Caps) -> String {
    let mut out = String::with_capacity(64);
    if caps.alt_screen {
        out.push_str(ALT_SCREEN_ENTER);
    }
    if caps.bracketed_paste {
        out.push_str(PASTE_ON);
    }
    if caps.sgr_mouse {
        out.push_str(MOUSE_ON);
    }
    if caps.focus_events {
        out.push_str(FOCUS_ON);
    }
    out.push_str(CURSOR_HIDE);
    out
}

/// builds the sequence that restores the terminal.
#[must_use]
pub fn teardown(caps: &crate::caps::Caps) -> String {
    let mut out = String::with_capacity(64);
    out.push_str(RESET);
    out.push_str(CURSOR_SHOW);
    if caps.focus_events {
        out.push_str(FOCUS_OFF);
    }
    if caps.sgr_mouse {
        out.push_str(MOUSE_OFF);
    }
    if caps.bracketed_paste {
        out.push_str(PASTE_OFF);
    }
    if caps.alt_screen {
        out.push_str(ALT_SCREEN_LEAVE);
    }
    out
}

/// appends the SGR sequence for a style at `depth`.
pub fn push_style(out: &mut String, style: Style, depth: ColorDepth) {
    out.push_str("\x1b[0");
    if style.attrs.contains(Attrs::BOLD) {
        out.push_str(";1");
    }
    if style.attrs.contains(Attrs::DIM) {
        out.push_str(";2");
    }
    if style.attrs.contains(Attrs::ITALIC) {
        out.push_str(";3");
    }
    if style.attrs.contains(Attrs::UNDERLINE) {
        out.push_str(";4");
    }
    if style.attrs.contains(Attrs::REVERSE) {
        out.push_str(";7");
    }
    if style.attrs.contains(Attrs::STRIKE) {
        out.push_str(";9");
    }
    push_colour(out, style.fg, false, depth);
    push_colour(out, style.bg, true, depth);
    out.push('m');
}

/// appends the SGR sequence for a cell at `depth`.
pub fn push_cell(out: &mut String, cell: &Cell, depth: ColorDepth) {
    push_style(
        out,
        Style {
            fg: cell.fg,
            bg: cell.bg,
            attrs: cell.attrs,
        },
        depth,
    );
}

fn push_colour(out: &mut String, colour: Color, background: bool, depth: ColorDepth) {
    if depth == ColorDepth::Mono || colour == Color::Default {
        return;
    }
    match colour.degrade(depth) {
        Color::Default => {}
        Color::Rgb(rgb) => {
            let _ = write!(
                out,
                ";{};2;{};{};{}",
                if background { 48 } else { 38 },
                rgb.r,
                rgb.g,
                rgb.b
            );
        }
        Color::Ansi256(index) => {
            let _ = write!(out, ";{};5;{index}", if background { 48 } else { 38 });
        }
        Color::Ansi16(index) => {
            let index = index.min(15);
            let code = if index < 8 {
                if background { 40 + index } else { 30 + index }
            } else if background {
                100 + (index - 8)
            } else {
                90 + (index - 8)
            };
            let _ = write!(out, ";{code}");
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{RESET, push_cell, push_cursor, push_style};
    use crate::cell::{Attrs, Cell, Style};
    use crate::color::{Color, ColorDepth, Rgb};

    #[test]
    fn cursor_positions_are_one_based() {
        let mut out = String::new();
        push_cursor(&mut out, 0, 0);
        assert_eq!(out, "\x1b[1;1H");
        out.clear();
        push_cursor(&mut out, 79, 23);
        assert_eq!(out, "\x1b[24;80H");
    }

    #[test]
    fn truecolor_uses_38_2() {
        let mut out = String::new();
        push_style(
            &mut out,
            Style::colours(Color::Rgb(Rgb::new(1, 2, 3)), Color::Default),
            ColorDepth::Truecolor,
        );
        assert_eq!(out, "\x1b[0;38;2;1;2;3m");
    }

    #[test]
    fn ansi256_uses_38_5() {
        let mut out = String::new();
        push_style(
            &mut out,
            Style::colours(Color::Ansi256(196), Color::Default),
            ColorDepth::Ansi256,
        );
        assert_eq!(out, "\x1b[0;38;5;196m");
    }

    #[test]
    fn ansi16_maps_both_halves() {
        let mut out = String::new();
        push_style(
            &mut out,
            Style::colours(Color::Ansi16(1), Color::Ansi16(12)),
            ColorDepth::Ansi16,
        );
        assert_eq!(out, "\x1b[0;31;104m");
    }

    #[test]
    fn mono_emits_attributes_only() {
        let mut out = String::new();
        let style = Style::new(
            Color::Rgb(Rgb::new(255, 0, 0)),
            Color::Rgb(Rgb::new(0, 0, 0)),
            Attrs::BOLD | Attrs::UNDERLINE,
        );
        push_style(&mut out, style, ColorDepth::Mono);
        assert_eq!(out, "\x1b[0;1;4m");
    }

    #[test]
    fn default_colours_add_no_params() {
        let mut out = String::new();
        push_style(&mut out, Style::default(), ColorDepth::Truecolor);
        assert_eq!(out, "\x1b[0m");
    }

    #[test]
    fn cells_emit_their_style() {
        let mut out = String::new();
        let cell = Cell::styled('x', Style::colours(Color::Ansi16(2), Color::Default));
        push_cell(&mut out, &cell, ColorDepth::Ansi16);
        assert!(out.ends_with('m'));
        assert!(out.starts_with(RESET.trim_end_matches('m')));
    }

    #[test]
    fn reverse_and_strike_are_supported() {
        let mut out = String::new();
        push_style(
            &mut out,
            Style::default().with_attrs(Attrs::REVERSE | Attrs::STRIKE),
            ColorDepth::Mono,
        );
        assert_eq!(out, "\x1b[0;7;9m");
    }

    #[test]
    fn setup_follows_the_capability_matrix() {
        let full = super::setup(&crate::caps::Caps::full());
        assert!(full.starts_with(super::ALT_SCREEN_ENTER));
        assert!(full.contains(super::PASTE_ON));
        assert!(full.contains(super::MOUSE_ON));
        assert!(full.contains(super::FOCUS_ON));
        assert!(full.ends_with(super::CURSOR_HIDE));

        let plain = super::setup(&crate::caps::Caps::plain());
        assert_eq!(plain, super::CURSOR_HIDE);
    }

    #[test]
    fn teardown_reverses_every_enabled_feature() {
        let full = super::teardown(&crate::caps::Caps::full());
        assert!(full.starts_with(super::RESET));
        assert!(full.contains(super::CURSOR_SHOW));
        assert!(full.contains(super::MOUSE_OFF));
        assert!(full.contains(super::PASTE_OFF));
        assert!(full.ends_with(super::ALT_SCREEN_LEAVE));
        let plain = super::teardown(&crate::caps::Caps::plain());
        assert_eq!(plain, format!("{}{}", super::RESET, super::CURSOR_SHOW));
    }
}
