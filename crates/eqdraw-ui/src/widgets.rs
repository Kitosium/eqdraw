use eqdraw_core::model::Expression;
use eqdraw_core::plot::scene::Ink;
use eqdraw_term::cell::{Attrs, Cell, Style, Surface};
use eqdraw_term::color::{Color, ColorDepth, Rgb, xterm_palette};
use eqdraw_term::width::CONTINUATION as WIDE_CONTINUATION;
use eqdraw_term::width::{WidthMode, char_width, str_width};

use crate::theme::{Theme, Token};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Debug)]
pub struct Painter<'a> {
    surface: &'a mut Surface,
    theme: Theme,
    mode: WidthMode,
    ascii: bool,
    pub(crate) cell_aspect: f64,
}

impl<'a> Painter<'a> {
    #[must_use]
    pub fn new(surface: &'a mut Surface, theme: Theme, mode: WidthMode, ascii: bool) -> Self {
        Self {
            surface,
            theme,
            mode,
            ascii,
            cell_aspect: 2.0,
        }
    }

    #[must_use]
    pub fn with_cell_aspect(mut self, aspect: f64) -> Self {
        if aspect.is_finite() && aspect > 0.0 {
            self.cell_aspect = aspect;
        }
        self
    }

    #[must_use]
    pub const fn theme(&self) -> Theme {
        self.theme
    }

    #[must_use]
    pub const fn ascii(&self) -> bool {
        self.ascii
    }

    #[must_use]
    pub const fn mode(&self) -> WidthMode {
        self.mode
    }

    #[must_use]
    pub const fn surface(&self) -> &Surface {
        self.surface
    }

    pub const fn surface_mut(&mut self) -> &mut Surface {
        self.surface
    }

    #[must_use]
    pub fn style(&self, fg: Token, bg: Token) -> Style {
        Style::colours(self.theme.get(fg), self.theme.get(bg))
    }

    #[must_use]
    pub fn styled(&self, fg: Token, bg: Token, attrs: Attrs) -> Style {
        self.style(fg, bg).with_attrs(attrs)
    }

    #[must_use]
    pub fn fg(&self, token: Token) -> Style {
        Style::colours(self.theme.get(token), Color::Default)
    }

    #[must_use]
    pub fn series(&self, slot: u8, bg: Token) -> Style {
        Style::colours(self.theme.series(slot), self.theme.get(bg))
    }

    pub(crate) fn dim_backdrop(&mut self) {
        let half = |rgb: Rgb| Rgb::new(rgb.r / 2, rgb.g / 2, rgb.b / 2);
        let mut palette = [None; 256];
        let mut shade = |color| match color {
            Color::Rgb(rgb) => Color::Rgb(half(rgb)),
            Color::Ansi256(index) => *palette[usize::from(index)]
                .get_or_insert_with(|| Color::Ansi256(half(xterm_palette(index)).to_ansi256())),
            other => other,
        };
        let depth = self.theme.depth();
        for cell in self.surface.cells_mut() {
            match depth {
                ColorDepth::Truecolor | ColorDepth::Ansi256 => {
                    cell.fg = shade(cell.fg);
                    cell.bg = shade(cell.bg);
                }
                ColorDepth::Ansi16 | ColorDepth::Mono => {
                    cell.attrs = Attrs::DIM;
                    if depth == ColorDepth::Ansi16 {
                        cell.bg = Color::Ansi16(if self.theme.flavour().is_light() {
                            8
                        } else {
                            0
                        });
                    }
                }
            }
        }
    }

    pub(crate) fn expression_style(&self, expression: &Expression, bg: Token) -> Style {
        let Some(rgb) = expression.color_override else {
            return self.series(expression.slot, bg);
        };
        let foreground = Color::Rgb(Rgb::new(rgb.r, rgb.g, rgb.b)).degrade(self.theme.depth());
        Style::colours(foreground, self.theme.get(bg))
    }

    #[must_use]
    pub fn ink_style(&self, ink: Ink, bg: Token) -> Style {
        let background = self.theme.get(bg);
        match ink {
            Ink::Empty => Style::colours(self.theme.get(Token::Fg), background),
            Ink::GridDot | Ink::GridMajor => {
                let token = if ink == Ink::GridMajor {
                    Token::BorderStrong
                } else {
                    Token::FgDim
                };
                let style = Style::colours(self.theme.get(token), background);
                if self.theme.depth() <= ColorDepth::Ansi16 {
                    style.with_attrs(Attrs::DIM)
                } else {
                    style
                }
            }
            Ink::Axis => Style::colours(self.theme.get(Token::FgMuted), background),
            Ink::Label => Style::colours(self.theme.get(Token::FgMuted), background),
            Ink::Series(slot) => Style::colours(self.theme.series(slot), background),
        }
    }

    #[must_use]
    pub fn translate(&self, ch: char) -> char {
        if !self.ascii {
            let symbol = matches!(
                ch,
                '─' | '│'
                    | '┼'
                    | '↑'
                    | '↓'
                    | '←'
                    | '→'
                    | '×'
                    | '●'
                    | '•'
                    | '‖'
                    | '▍'
                    | '┃'
                    | '▸'
                    | '▏'
                    | '‹'
                    | '›'
                    | '↵'
            );
            if !symbol || self.mode != WidthMode::Wide || char_width(ch, self.mode) == 1 {
                return ch;
            }
        }
        match ch {
            '─' | '━' => '-',
            '│' | '┃' => '|',
            '╭' | '╮' | '╰' | '╯' | '┌' | '┐' | '└' | '┘' | '├' | '┤' | '┬' | '┴' | '┼' => {
                '+'
            }
            '╸' => '=',
            '←' | '‹' => '<',
            '→' | '▸' | '›' => '>',
            '↑' => '^',
            '↓' | '▾' => 'v',
            '▮' | '‖' | '▏' => '|',
            '↵' => '>',
            '▍' => '#',
            '·' => '.',
            '•' | '●' | '○' | '◌' | '◇' => 'o',
            '■' | '□' => '#',
            '▲' => '^',
            '◆' => '*',
            '✚' => '+',
            '✕' | '×' => 'x',
            '…' => '.',
            '≈' => '~',
            '≤' => '<',
            '≥' => '>',
            '∈' => '=',
            '∞' => '8',
            'π' => 'p',
            'θ' => 't',
            '∫' => 'S',
            '√' => 'v',
            '░' => '.',
            '▒' => '+',
            '▓' | '█' => '#',
            '\u{2800}'..='\u{28FF}' => braille_fallback(ch),
            _ => ch,
        }
    }

    pub fn put(&mut self, x: i32, y: i32, ch: char, style: Style) {
        let ch = self.translate(ch);
        self.surface.put(x, y, Cell::styled(ch, style));
    }

    pub fn fill(&mut self, rect: crate::layout::Rect, token: Token) {
        self.fill_style(rect, Style::colours(Color::Default, self.theme.get(token)));
    }

    pub fn fill_style(&mut self, rect: crate::layout::Rect, style: Style) {
        if rect.is_empty() {
            return;
        }
        let cell = Cell::styled(' ', style);
        self.surface.fill_rect(
            i32::from(rect.x),
            i32::from(rect.y),
            i32::from(rect.width),
            i32::from(rect.height),
            cell,
        );
    }

    pub fn text(&mut self, x: i32, y: i32, text: &str, style: Style, width: i32) -> i32 {
        let end = x.saturating_add(width.max(0));
        let mut cursor = x;
        for ch in text.chars() {
            let ch = self.translate(ch);
            let cells = char_width(ch, self.mode);
            if cells == 0 {
                continue;
            }
            if cursor + i32::try_from(cells).unwrap_or(1) > end {
                break;
            }
            self.surface.put(cursor, y, Cell::styled(ch, style));
            if cells == 2 {
                self.surface
                    .put(cursor + 1, y, Cell::styled(WIDE_CONTINUATION, style));
            }
            cursor += i32::try_from(cells).unwrap_or(1);
        }
        cursor
    }

    pub fn line(&mut self, rect: crate::layout::Rect, text: &str, style: Style, align: Align) {
        if rect.is_empty() {
            return;
        }
        let width = i32::from(rect.width);
        let text_width = if self.mode == WidthMode::Wide {
            text.chars()
                .map(|ch| char_width(self.translate(ch), self.mode))
                .sum()
        } else {
            str_width(text, self.mode)
        };
        let text_width = i32::try_from(text_width).unwrap_or(width);
        let x = match align {
            Align::Left => i32::from(rect.x),
            Align::Centre => i32::from(rect.x) + (width - text_width).max(0) / 2,
            Align::Right => i32::from(rect.x) + (width - text_width).max(0),
        };
        self.text(
            x,
            i32::from(rect.y),
            text,
            style,
            width - (x - i32::from(rect.x)),
        );
    }

    pub fn rail(&mut self, rect: crate::layout::Rect, style: Style) {
        self.edge_with(rect, style, '▍');
    }

    pub fn edge(&mut self, rect: crate::layout::Rect, style: Style) {
        self.edge_with(rect, style, '┃');
    }

    fn edge_with(&mut self, rect: crate::layout::Rect, style: Style, glyph: char) {
        if rect.is_empty() {
            return;
        }
        let glyph = self.translate(glyph);
        for offset in 0..rect.height {
            self.surface.put(
                i32::from(rect.x),
                i32::from(rect.y + offset),
                Cell::styled(glyph, style),
            );
        }
    }
}

#[must_use]
pub fn clip(text: &str, width: u16, mode: WidthMode, ascii: bool) -> String {
    let limit = usize::from(width);
    if str_width(text, mode) <= limit {
        return text.to_owned();
    }
    let ellipsis = if ascii { "~" } else { "…" };
    let mut out = String::with_capacity(text.len());
    let mut used = 0;
    for ch in text.chars() {
        let cells = char_width(ch, mode);
        if used + cells + 1 > limit {
            break;
        }
        out.push(ch);
        used += cells;
    }
    out.push_str(ellipsis);
    out
}

#[must_use]
pub fn braille_fallback(ch: char) -> char {
    let code = u32::from(ch);
    let bits = code.wrapping_sub(0x2800);
    if bits == 0 {
        return ' ';
    }
    if bits.count_ones() <= 1 { '.' } else { 'o' }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Align, Painter, braille_fallback, clip};
    use crate::layout::Rect;
    use crate::theme::{Theme, Token};
    use eqdraw_core::model::settings::Flavour;
    use eqdraw_term::cell::{Attrs, Surface};
    use eqdraw_term::color::ColorDepth;
    use eqdraw_term::width::WidthMode;

    fn surface(width: u16, height: u16) -> Surface {
        Surface::new(width, height).expect("surface")
    }

    fn theme() -> Theme {
        Theme::new(Flavour::Mocha, ColorDepth::Truecolor)
    }

    #[test]
    fn text_is_clipped_to_the_given_width() {
        let mut surface = surface(10, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.fg(Token::Fg);
        painter.text(0, 0, "abcdef", style, 3);
        assert_eq!(surface.row_text(0), "abc       ");
    }

    #[test]
    fn writing_stops_before_a_wide_glyph_that_would_overflow() {
        let mut surface = surface(3, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.fg(Token::Fg);
        painter.text(0, 0, "a漢", style, 2);
        assert_eq!(surface.row_text(0), "a  ");
    }

    #[test]
    fn alignment_places_text_at_the_edges() {
        let mut surface = surface(10, 3);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.fg(Token::Fg);
        painter.line(Rect::new(0, 0, 10, 1), "ab", style, Align::Left);
        painter.line(Rect::new(0, 1, 10, 1), "ab", style, Align::Centre);
        painter.line(Rect::new(0, 2, 10, 1), "ab", style, Align::Right);
        assert_eq!(surface.row_text(0), "ab        ");
        assert_eq!(surface.row_text(1), "    ab    ");
        assert_eq!(surface.row_text(2), "        ab");
    }

    #[test]
    fn ascii_mode_translates_blocks_and_braille() {
        let mut surface = surface(4, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, true);
        let style = painter.fg(Token::Fg);
        painter.text(0, 0, "▍╭⣿", style, 4);
        let row = surface.row_text(0);
        assert!(row.starts_with('#'));
        assert!(row.contains('+'));
        assert!(row.contains('o'));
        assert!(!row.chars().any(|ch| ch as u32 > 0x7F));
    }

    #[test]
    fn ascii_mode_leaves_ordinary_text_alone() {
        let mut surface = surface(8, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, true);
        let style = painter.fg(Token::Fg);
        painter.text(0, 0, "sin(x)", style, 8);
        assert_eq!(surface.row_text(0), "sin(x)  ");
    }

    #[test]
    fn the_rail_marks_the_first_column_only() {
        let mut surface = surface(4, 2);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.series(3, Token::BgBase);
        painter.rail(Rect::new(0, 0, 4, 2), style);
        assert_eq!(surface.row_text(0).chars().next(), Some('▍'));
        assert_eq!(surface.row_text(1).chars().next(), Some('▍'));
        assert_eq!(surface.row_text(0).chars().nth(1), Some(' '));
    }

    #[test]
    fn the_edge_is_the_heavy_rail() {
        let mut surface = surface(4, 2);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.series(3, Token::BgBase);
        painter.edge(Rect::new(1, 0, 3, 2), style);
        assert_eq!(surface.row_text(0), " ┃  ");
        assert_eq!(surface.row_text(1), " ┃  ");
    }

    #[test]
    fn the_edge_starts_at_the_left_column() {
        let mut surface = surface(4, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.series(3, Token::BgBase);
        painter.edge(Rect::new(0, 0, 4, 1), style);
        assert_eq!(surface.row_text(0), "┃   ");
    }

    #[test]
    fn the_edge_falls_back_to_ascii() {
        let mut surface = surface(4, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, true);
        let style = painter.series(3, Token::BgBase);
        painter.edge(Rect::new(0, 0, 4, 1), style);
        assert_eq!(surface.row_text(0), "|   ");
    }

    #[test]
    fn compact_controls_and_grid_stay_one_cell_wide() {
        for (mode, ascii) in [
            (WidthMode::Auto, false),
            (WidthMode::Wide, false),
            (WidthMode::Auto, true),
        ] {
            let mut surface = surface(12, 1);
            let painter = Painter::new(&mut surface, theme(), mode, ascii);
            let symbols: String = "×↑↓←→─│┼".chars().map(|ch| painter.translate(ch)).collect();
            assert_eq!(eqdraw_term::width::str_width(&symbols, mode), 8);
            if ascii {
                assert_eq!(symbols, "x^v<>-|+");
            } else {
                assert_eq!(painter.translate('θ'), 'θ');
            }
        }
    }

    #[test]
    fn ink_maps_to_semantic_tokens() {
        let mut surface = surface(2, 1);
        let painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let series = painter.ink_style(eqdraw_core::plot::scene::Ink::Series(2), Token::BgBase);
        assert_eq!(series.fg, theme().series(2));
        let grid = painter.ink_style(eqdraw_core::plot::scene::Ink::GridMajor, Token::BgBase);
        assert_eq!(grid.fg, theme().get(Token::BorderStrong));
    }

    #[test]
    fn clips_append_an_ellipsis_only_when_needed() {
        assert_eq!(clip("abc", 5, WidthMode::Auto, false), "abc");
        assert_eq!(clip("abcdef", 4, WidthMode::Auto, false), "abc…");
        assert_eq!(clip("abcdef", 4, WidthMode::Auto, true), "abc~");
    }

    #[test]
    fn braille_fallback_stays_dotted() {
        assert_eq!(braille_fallback('\u{2800}'), ' ');
        assert_eq!(braille_fallback('\u{2801}'), '.');
        assert_eq!(braille_fallback('\u{2812}'), 'o');
        assert_eq!(braille_fallback('\u{2803}'), 'o');
        assert_eq!(braille_fallback('\u{2811}'), 'o');
        assert_eq!(braille_fallback('\u{280A}'), 'o');
        for code in 0x2801..=0x28FF {
            let ch = char::from_u32(code).expect("braille");
            assert!(
                !matches!(braille_fallback(ch), '-' | '|' | '/' | '\\' | '+'),
                "stroke glyph for {code:#x}"
            );
        }
    }

    #[test]
    fn styled_text_carries_attributes() {
        let mut surface = surface(3, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        let style = painter.styled(Token::Error, Token::BgBase, Attrs::UNDERLINE);
        painter.text(0, 0, "err", style, 3);
        let cell = surface.get(0, 0).expect("cell");
        assert!(cell.attrs.contains(Attrs::UNDERLINE));
    }
}
