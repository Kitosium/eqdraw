//! cells, styles and the in-memory surface

use crate::color::Color;
use crate::width::{CONTINUATION, WidthMode, char_width};

/// upper bound on cells in one surface.
pub const MAX_CELLS: usize = 1024 * 1024;

/// text attributes, stored as a bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Attrs(u16);

impl Attrs {
    /// no attributes.
    pub const NONE: Self = Self(0);
    /// bold / increased intensity.
    pub const BOLD: Self = Self(1 << 0);
    /// dim / decreased intensity.
    pub const DIM: Self = Self(1 << 1);
    /// italic.
    pub const ITALIC: Self = Self(1 << 2);
    /// underline.
    pub const UNDERLINE: Self = Self(1 << 3);
    /// reverse video.
    pub const REVERSE: Self = Self(1 << 4);
    /// strikethrough.
    pub const STRIKE: Self = Self(1 << 5);

    /// returns the raw bits.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// rebuilds attributes from raw bits.
    #[must_use]
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// returns `true` when every bit of `other` is set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// returns the union of two attribute sets.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// returns `true` when no bits are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl core::ops::BitOr for Attrs {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        self.with(rhs)
    }
}

/// foreground, background and attributes for one cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    /// foreground colour.
    pub fg: Color,
    /// background colour.
    pub bg: Color,
    /// text attributes.
    pub attrs: Attrs,
}

impl Style {
    /// creates a style.
    #[must_use]
    pub const fn new(fg: Color, bg: Color, attrs: Attrs) -> Self {
        Self { fg, bg, attrs }
    }

    /// a style with colours only.
    #[must_use]
    pub const fn colours(fg: Color, bg: Color) -> Self {
        Self {
            fg,
            bg,
            attrs: Attrs::NONE,
        }
    }

    /// adds attributes.
    #[must_use]
    pub const fn with_attrs(self, attrs: Attrs) -> Self {
        Self {
            attrs: self.attrs.with(attrs),
            ..self
        }
    }
}

/// one terminal cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    /// a printable character of width one, or [`CONTINUATION`] for the second
    /// half of a wide character.
    pub ch: char,
    /// foreground colour.
    pub fg: Color,
    /// background colour.
    pub bg: Color,
    /// text attributes.
    pub attrs: Attrs,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank()
    }
}

impl Cell {
    /// a space with default colours.
    #[must_use]
    pub const fn blank() -> Self {
        Self {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            attrs: Attrs::NONE,
        }
    }

    /// a cell holding `ch` with default colours.
    #[must_use]
    pub const fn new(ch: char) -> Self {
        Self {
            ch,
            ..Self::blank()
        }
    }

    /// a cell holding `ch` in `style`.
    #[must_use]
    pub const fn styled(ch: char, style: Style) -> Self {
        Self {
            ch,
            fg: style.fg,
            bg: style.bg,
            attrs: style.attrs,
        }
    }

    /// returns `true` when both cells render identically.
    #[must_use]
    pub fn same_style(self, other: Self) -> bool {
        self.fg == other.fg && self.bg == other.bg && self.attrs == other.attrs
    }

    /// returns `true` for the hidden half of a wide glyph.
    #[must_use]
    pub const fn is_continuation(self) -> bool {
        self.ch == CONTINUATION
    }
}

/// a rectangular grid of cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surface {
    cols: u16,
    rows: u16,
    cells: Vec<Cell>,
}

impl Surface {
    /// creates a blank surface, or `None` for a degenerate or oversized size.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> Option<Self> {
        let len = usize::from(cols).checked_mul(usize::from(rows))?;
        if len == 0 || len > MAX_CELLS {
            return None;
        }
        Some(Self {
            cols,
            rows,
            cells: vec![Cell::blank(); len],
        })
    }

    /// width in cells.
    #[must_use]
    pub const fn cols(&self) -> u16 {
        self.cols
    }

    /// height in cells.
    #[must_use]
    pub const fn rows(&self) -> u16 {
        self.rows
    }

    pub(crate) fn row_cells(&self, y: u16) -> &[Cell] {
        let width = usize::from(self.cols);
        let start = usize::from(y) * width;
        &self.cells[start..start + width]
    }

    /// returns a cell, or `None` outside the surface.
    #[must_use]
    pub fn get(&self, x: i32, y: i32) -> Option<&Cell> {
        self.cells.get(self.index(x, y)?)
    }

    /// writes a cell, ignoring out-of-range coordinates.
    pub fn put(&mut self, x: i32, y: i32, cell: Cell) {
        if let Some(index) = self.index(x, y)
            && let Some(target) = self.cells.get_mut(index)
        {
            *target = cell;
        }
    }

    /// fills the whole surface.
    pub fn fill(&mut self, cell: Cell) {
        self.cells.fill(cell);
    }

    /// clears to blanks.
    pub fn clear(&mut self) {
        self.fill(Cell::blank());
    }

    /// fills a rectangle, clipped to the surface.
    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, cell: Cell) {
        if width <= 0 || height <= 0 {
            return;
        }
        for row in y..y.saturating_add(height) {
            for col in x..x.saturating_add(width) {
                self.put(col, row, cell);
            }
        }
    }

    /// draws a horizontal line, inclusive of both endpoints.
    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, cell: Cell) {
        if x0 > x1 {
            return;
        }
        for x in x0..=x1 {
            self.put(x, y, cell);
        }
    }

    /// draws a vertical line, inclusive of both endpoints.
    pub fn vline(&mut self, x: i32, y0: i32, y1: i32, cell: Cell) {
        if y0 > y1 {
            return;
        }
        for y in y0..=y1 {
            self.put(x, y, cell);
        }
    }

    /// clip by display width and return the next column.
    /// wide glyphs reserve a [`CONTINUATION`] cell.
    pub fn put_str(&mut self, x: i32, y: i32, text: &str, style: Style, mode: WidthMode) -> i32 {
        let mut cursor = x;
        if y < 0 || y >= i32::from(self.rows) {
            return cursor;
        }
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            if ch == CONTINUATION {
                continue;
            }
            if ch.is_control() {
                if cursor >= i32::from(self.cols) {
                    break;
                }
                self.put(cursor, y, Cell::styled(' ', style));
                cursor += 1;
                continue;
            }
            match char_width(ch, mode) {
                0 => {}
                2 => {
                    if cursor + 1 >= i32::from(self.cols) {
                        break;
                    }
                    self.put(cursor, y, Cell::styled(ch, style));
                    self.put(cursor + 1, y, Cell::styled(CONTINUATION, style));
                    cursor += 2;
                }
                _ => {
                    if cursor >= i32::from(self.cols) {
                        break;
                    }
                    self.put(cursor, y, Cell::styled(ch, style));
                    cursor += 1;
                }
            }
        }
        cursor
    }

    /// returns the row as a string with continuation markers removed.
    #[must_use]
    pub fn row_text(&self, y: u16) -> String {
        let mut out = String::with_capacity(usize::from(self.cols));
        if y >= self.rows {
            return out;
        }
        for x in 0..self.cols {
            if let Some(cell) = self.get(i32::from(x), i32::from(y))
                && !cell.is_continuation()
            {
                out.push(cell.ch);
            }
        }
        out
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= i32::from(self.cols) || y >= i32::from(self.rows) {
            return None;
        }
        let x = usize::try_from(x).ok()?;
        let y = usize::try_from(y).ok()?;
        Some(y * usize::from(self.cols) + x)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Attrs, Cell, Style, Surface};
    use crate::color::Color;
    use crate::width::{CONTINUATION, WidthMode};

    #[test]
    fn attributes_compose() {
        let attrs = Attrs::BOLD | Attrs::ITALIC;
        assert!(attrs.contains(Attrs::BOLD));
        assert!(attrs.contains(Attrs::ITALIC));
        assert!(!attrs.contains(Attrs::UNDERLINE));
        assert!(Attrs::NONE.is_empty());
        assert_eq!(Attrs::from_bits(attrs.bits()), attrs);
    }

    #[test]
    fn out_of_bounds_writes_are_ignored() {
        let mut surface = Surface::new(4, 2).expect("surface");
        surface.put(-1, 0, Cell::new('x'));
        surface.put(0, -1, Cell::new('x'));
        surface.put(4, 0, Cell::new('x'));
        surface.put(0, 2, Cell::new('x'));
        assert!(surface.get(-1, 0).is_none());
        assert_eq!(surface.row_text(0), "    ");
    }

    #[test]
    fn text_is_clipped_at_the_right_edge() {
        let mut surface = Surface::new(3, 1).expect("surface");
        let end = surface.put_str(1, 0, "abcd", Style::default(), WidthMode::Auto);
        assert_eq!(end, 3);
        assert_eq!(surface.row_text(0), " ab");
    }

    #[test]
    fn wide_characters_reserve_two_cells() {
        let mut surface = Surface::new(4, 1).expect("surface");
        let end = surface.put_str(0, 0, "漢x", Style::default(), WidthMode::Auto);
        assert_eq!(end, 3);
        assert_eq!(surface.get(0, 0).map(|cell| cell.ch), Some('漢'));
        assert_eq!(surface.get(1, 0).map(|cell| cell.ch), Some(CONTINUATION));
        assert_eq!(surface.get(2, 0).map(|cell| cell.ch), Some('x'));
        assert_eq!(surface.row_text(0), "漢x ");
    }

    #[test]
    fn a_wide_character_that_does_not_fit_is_dropped() {
        let mut surface = Surface::new(2, 1).expect("surface");
        surface.put_str(1, 0, "漢", Style::default(), WidthMode::Auto);
        assert_eq!(surface.row_text(0), "  ");
    }

    #[test]
    fn control_characters_become_spaces() {
        let mut surface = Surface::new(3, 1).expect("surface");
        surface.put_str(0, 0, "a\tb", Style::default(), WidthMode::Auto);
        assert_eq!(surface.row_text(0), "a b");
    }

    #[test]
    fn rectangles_are_clipped() {
        let mut surface = Surface::new(4, 4).expect("surface");
        surface.fill_rect(2, 2, 10, 10, Cell::new('#'));
        assert_eq!(surface.row_text(1), "    ");
        assert_eq!(surface.row_text(2), "  ##");
        assert_eq!(surface.row_text(3), "  ##");
    }

    #[test]
    fn styles_compare_by_attributes() {
        let red = Style::colours(Color::Ansi16(1), Color::Default);
        let blue = Style::colours(Color::Ansi16(4), Color::Default);
        let a = Cell::styled('x', red);
        assert!(a.same_style(Cell::styled('y', red)));
        assert!(!a.same_style(Cell::styled('x', blue)));
    }
}
