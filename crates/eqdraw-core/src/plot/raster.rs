//! braille dot buffer and dot -> cell rasterisation

/// marker for a dot no series has drawn on.
pub const EMPTY: u8 = u8::MAX;

/// upper bound on dots in one buffer, to keep a hostile resize from
/// exhausting memory.
pub const MAX_DOTS: usize = 16 * 1024 * 1024;

/// braille bit mask for a dot offset inside a cell, indexed `[row][column]`.
///
/// the order is the Unicode braille pattern order, not raster order:
/// left column top-to-bottom is bits 0, 1, 2, 6 and the right column is
/// bits 3, 4, 5, 7.
pub const BRAILLE_BITS: [[u16; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// a dot grid holding one series index per dot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DotBuffer {
    width: u32,
    height: u32,
    dots: Vec<u8>,
    touched: Option<Vec<usize>>,
}

/// sparse coverage recorded for one series in a dot buffer.
#[derive(Debug, Default)]
pub struct DotLayer {
    width: u32,
    height: u32,
    indices: Vec<usize>,
}

impl DotBuffer {
    /// creates an empty buffer, or `None` for a degenerate or oversized grid.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let len = usize::try_from(width)
            .ok()?
            .checked_mul(usize::try_from(height).ok()?)?;
        if len == 0 || len > MAX_DOTS {
            return None;
        }
        Some(Self {
            width,
            height,
            dots: vec![EMPTY; len],
            touched: None,
        })
    }

    /// creates a buffer sized from braille cells.
    #[must_use]
    pub fn from_cells(cols: u32, rows: u32) -> Option<Self> {
        Self::new(cols.checked_mul(2)?, rows.checked_mul(4)?)
    }

    /// creates a scratch buffer that records which dots have been written.
    #[must_use]
    pub fn recording(cols: u32, rows: u32) -> Option<Self> {
        let mut buffer = Self::from_cells(cols, rows)?;
        buffer.touched = Some(Vec::new());
        Some(buffer)
    }

    /// move coverage to a reusable layer and clear the scratch buffer
    pub fn take_layer(&mut self, layer: &mut DotLayer) {
        let Some(touched) = &mut self.touched else {
            return;
        };
        for &index in touched.iter() {
            self.dots[index] = EMPTY;
        }
        layer.width = self.width;
        layer.height = self.height;
        layer.indices.clear();
        core::mem::swap(touched, &mut layer.indices);
    }

    /// stamps cached coverage of the same dimensions into a compositing buffer.
    pub fn overlay(&mut self, layer: &DotLayer, series: u8) {
        if layer.width == self.width && layer.height == self.height && self.touched.is_none() {
            for &index in &layer.indices {
                self.dots[index] = series;
            }
        }
    }

    /// buffer width in dots.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// buffer height in dots.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// number of braille columns this buffer covers.
    #[must_use]
    pub const fn cols(&self) -> u32 {
        self.width / 2
    }

    /// number of text rows this buffer covers.
    #[must_use]
    pub const fn rows(&self) -> u32 {
        self.height / 4
    }

    /// clears every dot.
    pub fn clear(&mut self) {
        self.dots.fill(EMPTY);
        if let Some(touched) = &mut self.touched {
            touched.clear();
        }
    }

    /// returns the series at a dot, or [`EMPTY`].
    #[must_use]
    pub fn get(&self, x: i32, y: i32) -> u8 {
        let (Some(x), Some(y)) = (usize::try_from(x).ok(), usize::try_from(y).ok()) else {
            return EMPTY;
        };
        if x >= usize::try_from(self.width).unwrap_or(usize::MAX)
            || y >= usize::try_from(self.height).unwrap_or(usize::MAX)
        {
            return EMPTY;
        }
        let index = y * usize::try_from(self.width).unwrap_or(0) + x;
        self.dots.get(index).copied().unwrap_or(EMPTY)
    }

    /// writes a series into a dot; out-of-range coordinates are ignored.
    pub fn set(&mut self, x: i32, y: i32, series: u8) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let width = usize::try_from(self.width).unwrap_or(0);
        if x >= width || y >= usize::try_from(self.height).unwrap_or(0) {
            return;
        }
        let index = y * width + x;
        if let Some(cell) = self.dots.get_mut(index) {
            if *cell == EMPTY
                && series != EMPTY
                && let Some(touched) = &mut self.touched
            {
                touched.push(index);
            }
            if series != EMPTY || self.touched.is_none() {
                *cell = series;
            }
        }
    }

    /// draws one dot.
    pub fn plot(&mut self, x: i32, y: i32, series: u8) {
        self.set(x, y, series);
    }

    /// draws a clipped line in continuous dot coordinates.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, series: u8) {
        let max_x = f64::from(self.width.saturating_sub(1));
        let max_y = f64::from(self.height.saturating_sub(1));
        let Some((x0, y0, x1, y1)) = clip_line(x0, y0, x1, y1, max_x, max_y) else {
            return;
        };
        let x0 = round_to_i32(x0);
        let y0 = round_to_i32(y0);
        let x1 = round_to_i32(x1);
        let y1 = round_to_i32(y1);

        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let step_x = if x0 < x1 { 1 } else { -1 };
        let step_y = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        let (mut x, mut y) = (x0, y0);
        loop {
            self.set(x, y, series);
            if x == x1 && y == y1 {
                break;
            }
            let doubled = 2 * error;
            if doubled >= dy {
                error += dy;
                x += step_x;
            }
            if doubled <= dx {
                error += dx;
                y += step_y;
            }
        }
    }

    /// rasterises one braille cell.
    ///
    /// the foreground series is the one closest to the cell centre; ties are
    /// broken by the lowest series index, which keeps output deterministic.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn cell(&self, col: i32, row: i32) -> Option<CellCover> {
        let base_x = col.checked_mul(2)?;
        let base_y = row.checked_mul(4)?;
        if base_x < 0 || base_y < 0 {
            return None;
        }
        if u32::try_from(base_x).ok()? >= self.width || u32::try_from(base_y).ok()? >= self.height {
            return None;
        }
        let mut bits = 0_u16;
        let mut best = (u8::MAX, EMPTY);
        for (dy, table_row) in BRAILLE_BITS.iter().enumerate() {
            for (dx, mask) in table_row.iter().enumerate() {
                let x = base_x + i32::try_from(dx).unwrap_or(0);
                let y = base_y + i32::try_from(dy).unwrap_or(0);
                let series = self.get(x, y);
                if series == EMPTY {
                    continue;
                }
                bits |= *mask;
                best = best.min((u8::from(dy == 0 || dy == 3), series));
            }
        }
        if bits == 0 {
            return None;
        }
        let glyph = char::from_u32(0x2800 + u32::from(bits)).expect("braille block is valid");
        Some(CellCover {
            glyph,
            series: Some(best.1),
            bits,
        })
    }
}

/// the glyph and series chosen for one rasterised braille cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellCover {
    /// braille glyph for the covered dots.
    pub glyph: char,
    /// winning series, always `Some` for a non-empty cell.
    pub series: Option<u8>,
    /// raw bit mask, before the braille offset.
    pub bits: u16,
}

/// clips a segment to `[0, max_x] x [0, max_y]` with Liang-Barsky.
///
/// returns `None` when the segment is degenerate, non-finite or entirely
/// outside the rectangle.
#[must_use]
pub fn clip_line(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    max_x: f64,
    max_y: f64,
) -> Option<(f64, f64, f64, f64)> {
    if !(x0.is_finite()
        && y0.is_finite()
        && x1.is_finite()
        && y1.is_finite()
        && max_x.is_finite()
        && max_y.is_finite())
    {
        return None;
    }
    if max_x < 0.0 || max_y < 0.0 {
        return None;
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    if !(dx.is_finite() && dy.is_finite()) {
        return None;
    }
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    let p = [-dx, dx, -dy, dy];
    let q = [x0, max_x - x0, y0, max_y - y0];
    let mut entry = 0.0_f64;
    let mut exit = 1.0_f64;
    for (&p, &q) in p.iter().zip(q.iter()) {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > exit {
                    return None;
                }
                if r > entry {
                    entry = r;
                }
            } else {
                if r < entry {
                    return None;
                }
                if r < exit {
                    exit = r;
                }
            }
        }
    }
    Some((
        x0 + entry * dx,
        y0 + entry * dy,
        x0 + exit * dx,
        y0 + exit * dy,
    ))
}

fn round_to_i32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round();
    if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        #[allow(clippy::cast_possible_truncation)]
        let out = rounded as i32;
        out
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{BRAILLE_BITS, DotBuffer, EMPTY, clip_line};

    #[test]
    fn every_braille_bit_has_the_unicode_position() {
        let expected = [
            (0, 0, 0x01),
            (0, 1, 0x02),
            (0, 2, 0x04),
            (1, 0, 0x08),
            (1, 1, 0x10),
            (1, 2, 0x20),
            (0, 3, 0x40),
            (1, 3, 0x80),
        ];
        for (dx, dy, mask) in expected {
            assert_eq!(BRAILLE_BITS[dy][dx], mask, "dot ({dx},{dy})");
        }
    }

    #[test]
    fn single_dots_map_to_the_documented_glyph() {
        for (dx, dy, mask) in [
            (0, 0, 0x01_u32),
            (1, 0, 0x08),
            (0, 1, 0x02),
            (1, 1, 0x10),
            (0, 2, 0x04),
            (1, 2, 0x20),
            (0, 3, 0x40),
            (1, 3, 0x80),
        ] {
            let mut buffer = DotBuffer::new(2, 4).expect("buffer");
            buffer.set(dx, dy, 1);
            let cell = buffer.cell(0, 0).expect("cell");
            assert_eq!(cell.glyph, char::from_u32(0x2800 + mask).expect("glyph"));
            assert_eq!(cell.bits as u32, mask);
        }
    }

    #[test]
    fn empty_cells_are_absent() {
        let buffer = DotBuffer::new(4, 8).expect("buffer");
        assert!(buffer.cell(0, 0).is_none());
        assert_eq!(buffer.get(0, 0), EMPTY);
    }

    #[test]
    fn nearest_to_centre_wins_and_ties_pick_the_lowest_series() {
        let mut buffer = DotBuffer::new(2, 4).expect("buffer");
        buffer.set(0, 1, 7);
        buffer.set(1, 1, 3);
        assert_eq!(buffer.cell(0, 0).and_then(|c| c.series), Some(3));

        let mut buffer = DotBuffer::new(2, 4).expect("buffer");
        buffer.set(0, 0, 2);
        assert_eq!(buffer.cell(0, 0).and_then(|c| c.series), Some(2));
    }

    #[test]
    fn lines_are_clipped_to_the_buffer() {
        let mut buffer = DotBuffer::new(8, 8).expect("buffer");
        buffer.line(-100.0, -100.0, 100.0, 100.0, 1);
        assert_eq!(buffer.get(0, 0), 1);
        assert_eq!(buffer.get(7, 7), 1);
    }

    #[test]
    fn degenerate_and_non_finite_lines_are_ignored() {
        let mut buffer = DotBuffer::new(4, 4).expect("buffer");
        buffer.line(f64::NAN, 0.0, 1.0, 1.0, 1);
        buffer.line(1.0, 1.0, 1.0, 1.0, 1);
        assert!(buffer.dots.iter().all(|dot| *dot == EMPTY));
    }

    #[test]
    fn clipping_keeps_inside_segments_unchanged() {
        let clipped = clip_line(1.0, 2.0, 3.0, 4.0, 10.0, 10.0).expect("clipped");
        assert_eq!(clipped, (1.0, 2.0, 3.0, 4.0));
    }

    #[test]
    fn completely_outside_segments_are_rejected() {
        assert!(clip_line(-5.0, -5.0, -1.0, -2.0, 10.0, 10.0).is_none());
    }

    #[test]
    fn oversized_buffers_are_rejected() {
        assert!(DotBuffer::new(0, 4).is_none());
        assert!(DotBuffer::new(u32::MAX, u32::MAX).is_none());
    }
}
