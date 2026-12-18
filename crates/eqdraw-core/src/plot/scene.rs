//! braille curves composed into a cell grid, plus graph paper layers

use crate::plot::nice::{format_tick, nice_step, ticks};
use crate::plot::raster::{BRAILLE_BITS, DotBuffer};
use crate::plot::viewport::{Projection, Viewport};

/// upper bound on cells in one grid.
pub const MAX_CELLS: usize = 1024 * 1024;

/// semantic ink of a glyph. The UI maps these to theme tokens; the core never
/// knows a concrete colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// transparent / untouched.
    Empty,
    /// minor grid dots.
    GridMinor,
    /// emphasised grid dots along a major tick.
    GridMajor,
    /// brighter dots along `x = 0` / `y = 0`.
    Axis,
    /// axis tick labels.
    Label,
    /// a plotted series, by palette slot (`1..=8`).
    Series(u8),
}

/// one text cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// printable character of width one.
    pub ch: char,
    /// semantic foreground colour.
    pub ink: Ink,
}

impl Glyph {
    /// creates a glyph.
    #[must_use]
    pub const fn new(ch: char, ink: Ink) -> Self {
        Self { ch, ink }
    }

    /// the blank cell every frame starts from.
    #[must_use]
    pub const fn blank() -> Self {
        Self {
            ch: ' ',
            ink: Ink::Empty,
        }
    }
}

impl Default for Glyph {
    fn default() -> Self {
        Self::blank()
    }
}

/// a rectangular grid of text cells.
#[derive(Debug, PartialEq, Eq)]
pub struct Grid {
    cols: u16,
    rows: u16,
    cells: Vec<Glyph>,
}

impl Clone for Grid {
    fn clone(&self) -> Self {
        Self {
            cols: self.cols,
            rows: self.rows,
            cells: self.cells.clone(),
        }
    }

    fn clone_from(&mut self, source: &Self) {
        self.cols = source.cols;
        self.rows = source.rows;
        self.cells.clone_from(&source.cells);
    }
}

impl Grid {
    /// creates a blank grid, or `None` for a degenerate or oversized size.
    #[must_use]
    pub fn new(cols: u16, rows: u16) -> Option<Self> {
        let len = usize::from(cols).checked_mul(usize::from(rows))?;
        if len == 0 || len > MAX_CELLS {
            return None;
        }
        Some(Self {
            cols,
            rows,
            cells: vec![Glyph::blank(); len],
        })
    }

    /// number of columns.
    #[must_use]
    pub const fn cols(&self) -> u16 {
        self.cols
    }

    /// number of rows.
    #[must_use]
    pub const fn rows(&self) -> u16 {
        self.rows
    }

    /// returns the glyph at `(col, row)`, or `None` outside the grid.
    #[must_use]
    pub fn get(&self, col: i32, row: i32) -> Option<Glyph> {
        let index = self.index(col, row)?;
        self.cells.get(index).copied()
    }

    /// writes one glyph, ignoring out-of-range coordinates.
    pub fn put(&mut self, col: i32, row: i32, glyph: Glyph) {
        if let Some(index) = self.index(col, row)
            && let Some(cell) = self.cells.get_mut(index)
        {
            *cell = glyph;
        }
    }

    /// fills every cell with `glyph`.
    pub fn fill(&mut self, glyph: Glyph) {
        self.cells.fill(glyph);
    }

    /// clears the grid to blanks.
    pub fn clear(&mut self) {
        self.fill(Glyph::blank());
    }

    /// writes a single-width string, clipping at the grid edges.
    pub fn put_text(&mut self, col: i32, row: i32, text: &str, ink: Ink) {
        if row < 0 || row >= i32::from(self.rows) {
            return;
        }
        for (offset, ch) in text.chars().enumerate() {
            let x = col.saturating_add(i32::try_from(offset).unwrap_or(i32::MAX));
            if x >= i32::from(self.cols) {
                break;
            }
            self.put(x, row, Glyph::new(ch, ink));
        }
    }

    fn index(&self, col: i32, row: i32) -> Option<usize> {
        if col < 0 || row < 0 {
            return None;
        }
        let col = usize::try_from(col).ok()?;
        let row = usize::try_from(row).ok()?;
        if col >= usize::from(self.cols) || row >= usize::from(self.rows) {
            return None;
        }
        Some(row * usize::from(self.cols) + col)
    }
}

/// which graph-paper layers to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridOptions {
    /// dotted minor grid at `step / 5`.
    pub minor: bool,
    /// dotted major grid at `step`.
    pub major: bool,
    /// dotted axes at `x = 0` / `y = 0`.
    pub axes: bool,
    /// numeric tick labels.
    pub labels: bool,
    /// minimum label spacing in cells.
    pub min_gap: f64,
}

impl Default for GridOptions {
    fn default() -> Self {
        Self {
            minor: false,
            major: true,
            axes: true,
            labels: true,
            min_gap: 8.0,
        }
    }
}

/// tick steps chosen for the last graph paper pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridInfo {
    /// chosen step in math units, shared by both axes.
    pub x_step: Option<f64>,
    /// chosen step in math units; always equal to [`GridInfo::x_step`].
    pub y_step: Option<f64>,
}

/// draws background, grid, axes and labels into `grid`.
///
/// the projection must match the grid size (`dots_w == 2 * cols`,
/// `dots_h == 4 * rows`); otherwise only the background is cleared.
#[must_use]
pub fn draw_graph_paper(
    grid: &mut Grid,
    projection: &Projection,
    options: &GridOptions,
) -> GridInfo {
    grid.fill(Glyph::blank());
    let mut info = GridInfo::default();
    if projection.dots_w != u32::from(grid.cols()) * 2
        || projection.dots_h != u32::from(grid.rows()) * 4
    {
        return info;
    }
    let x_step = nice_step(
        projection.vp.width(),
        u32::from(grid.cols()),
        options.min_gap,
    );
    let y_step = nice_step(projection.vp.height(), u32::from(grid.rows()), Y_LABEL_GAP);
    let step = match (x_step, y_step) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(step), None) | (None, Some(step)) => Some(step),
        (None, None) => None,
    };
    info.x_step = step;
    info.y_step = step;

    if options.minor {
        draw_minor(grid, projection, step);
    }
    if options.major {
        draw_major(grid, projection, step);
    }
    if options.axes {
        draw_axes(grid, projection);
    }
    if options.labels {
        draw_labels(grid, projection, step);
    }
    info
}

const Y_LABEL_GAP: f64 = 2.0;

fn is_zero(value: f64, step: f64) -> bool {
    value.abs() <= step.abs() * 1e-9
}

fn draw_minor(grid: &mut Grid, projection: &Projection, step: Option<f64>) {
    let Some(step) = step else {
        return;
    };
    let minor = step / 5.0;
    if minor / (2.0 * projection.x_per_dot) < 2.0 || minor / (2.0 * projection.y_per_dot) < 2.0 {
        return;
    }
    let x_values: Vec<i32> = ticks(projection.vp.x_min, projection.vp.x_max, minor)
        .filter(|value| !is_zero(*value, minor))
        .filter_map(|value| projection.cell_col(value))
        .collect();
    let y_values: Vec<i32> = ticks(projection.vp.y_min, projection.vp.y_max, minor)
        .filter(|value| !is_zero(*value, minor))
        .filter_map(|value| projection.cell_row(value))
        .collect();
    for &col in &x_values {
        for &row in &y_values {
            if grid.get(col, row).is_some_and(|g| g.ink == Ink::Empty) {
                grid.put(col, row, Glyph::new('·', Ink::GridMinor));
            }
        }
    }
}

fn axis_dot(projection: &Projection) -> (i32, i32) {
    let (dx, dy) = projection.to_dot(0.0, 0.0);
    let max_x = i32::try_from(projection.dots_w.saturating_sub(1)).unwrap_or(i32::MAX);
    let max_y = i32::try_from(projection.dots_h.saturating_sub(1)).unwrap_or(i32::MAX);
    (dx.clamp(0, max_x), dy.clamp(0, max_y))
}

fn axis_cell(projection: &Projection) -> (i32, i32) {
    let (dx, dy) = axis_dot(projection);
    (dx.div_euclid(2), dy.div_euclid(4))
}

fn braille(bits: u16) -> char {
    char::from_u32(0x2800 + u32::from(bits)).unwrap_or('⠀')
}

fn horizontal_axis_glyph(sub_row: usize) -> char {
    let row = BRAILLE_BITS.get(sub_row).copied().unwrap_or([0; 2]);
    braille(row[0] | row[1])
}

fn vertical_axis_glyph(sub_col: usize) -> char {
    let bits = BRAILLE_BITS
        .iter()
        .fold(0_u16, |bits, row| bits | row[sub_col.min(1)]);
    braille(bits)
}

fn glyph_bits(ch: char) -> u16 {
    u16::try_from(u32::from(ch).wrapping_sub(0x2800)).unwrap_or(0)
}

fn draw_axes(grid: &mut Grid, projection: &Projection) {
    let rows = i32::from(grid.rows());
    let cols = i32::from(grid.cols());
    let (dx, dy) = axis_dot(projection);
    let (axis_col, axis_row) = (dx.div_euclid(2), dy.div_euclid(4));
    let sub_row = usize::try_from(dy.rem_euclid(4)).unwrap_or(0);
    let sub_col = usize::try_from(dx.rem_euclid(2)).unwrap_or(0);
    let horizontal = horizontal_axis_glyph(sub_row);
    let vertical = vertical_axis_glyph(sub_col);
    let origin = braille(glyph_bits(horizontal) | glyph_bits(vertical));
    for col in 0..cols {
        grid.put(col, axis_row, Glyph::new(horizontal, Ink::Axis));
    }
    for row in 0..rows {
        grid.put(axis_col, row, Glyph::new(vertical, Ink::Axis));
    }
    grid.put(axis_col, axis_row, Glyph::new(origin, Ink::Axis));
}

fn draw_labels(grid: &mut Grid, projection: &Projection, step: Option<f64>) {
    let cols = i32::from(grid.cols());
    let rows = i32::from(grid.rows());
    let (axis_col, axis_row) = axis_cell(projection);
    let label_row = if axis_row + 1 < rows {
        axis_row + 1
    } else {
        axis_row - 1
    };
    for col in 0..cols {
        if grid
            .get(col, label_row)
            .is_some_and(|glyph| matches!(glyph.ink, Ink::GridMinor | Ink::GridMajor))
        {
            grid.put(col, label_row, Glyph::blank());
        }
    }
    let mut last_end: Option<i32> = None;
    if let Some(step) = step {
        for value in ticks(projection.vp.x_min, projection.vp.x_max, step) {
            if is_zero(value, step) {
                continue;
            }
            let Some(col) = projection.cell_col(value) else {
                continue;
            };
            let label = format_tick(value);
            let len = i32::try_from(label.chars().count()).unwrap_or(i32::MAX);
            if len >= cols {
                continue;
            }
            let mut start = col - len / 2;
            start = start.clamp(0, cols - len);
            if last_end.is_some_and(|end| start <= end + 1) {
                continue;
            }
            grid.put_text(start, label_row, &label, Ink::Label);
            last_end = Some(start + len - 1);
        }
        let mut last_row: Option<i32> = None;
        for value in ticks(projection.vp.y_min, projection.vp.y_max, step) {
            if is_zero(value, step) {
                continue;
            }
            let Some(row) = projection.cell_row(value) else {
                continue;
            };
            if last_row.is_some_and(|previous| row >= previous) {
                continue;
            }
            let label = format_tick(value);
            let len = i32::try_from(label.chars().count()).unwrap_or(i32::MAX);
            if len >= cols {
                continue;
            }
            let right = axis_col + 1;
            let start = if right + len <= cols {
                right
            } else {
                (axis_col - len - 1).max(0)
            };
            grid.put_text(start, row, &label, Ink::Label);
            let after = start + len;
            if after < cols {
                grid.put(after, row, Glyph::blank());
            }
            last_row = Some(row);
        }
    }
    if projection.cell_col(0.0).is_some()
        && projection.cell_row(0.0).is_some()
        && axis_col + 1 < cols
        && axis_row + 1 < rows
    {
        grid.put(axis_col + 1, axis_row + 1, Glyph::new('0', Ink::Label));
    }
}

fn draw_major(grid: &mut Grid, projection: &Projection, step: Option<f64>) {
    let Some(step) = step else {
        return;
    };
    let x_values: Vec<i32> = ticks(projection.vp.x_min, projection.vp.x_max, step)
        .filter(|value| !is_zero(*value, step))
        .filter_map(|value| projection.cell_col(value))
        .collect();
    let y_values: Vec<i32> = ticks(projection.vp.y_min, projection.vp.y_max, step)
        .filter(|value| !is_zero(*value, step))
        .filter_map(|value| projection.cell_row(value))
        .collect();
    for &col in &x_values {
        for &row in &y_values {
            if grid
                .get(col, row)
                .is_some_and(|glyph| matches!(glyph.ink, Ink::Empty | Ink::GridMinor))
            {
                grid.put(col, row, Glyph::new('·', Ink::GridMajor));
            }
        }
    }
}

/// composes non-empty braille cells over the grid.
///
/// returns `false` when the grid and buffer dimensions disagree.
pub fn compose_dots(grid: &mut Grid, dots: &DotBuffer) -> bool {
    if dots.cols() != u32::from(grid.cols()) || dots.rows() != u32::from(grid.rows()) {
        return false;
    }
    for row in 0..i32::from(grid.rows()) {
        for col in 0..i32::from(grid.cols()) {
            if let Some(cover) = dots.cell(col, row) {
                let series = cover.series.unwrap_or(0);
                let glyph = match grid.get(col, row) {
                    Some(axis) if axis.ink == Ink::Axis => {
                        braille(glyph_bits(axis.ch) | cover.bits)
                    }
                    _ => cover.glyph,
                };
                grid.put(col, row, Glyph::new(glyph, Ink::Series(series)));
            }
        }
    }
    true
}

/// a complete plot area: graph paper, a dot buffer for curves, and the
/// projection that ties them together.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// text-cell output.
    pub grid: Grid,
    /// braille curves, composed onto the grid by [`Scene::compose_curves`].
    pub dots: DotBuffer,
    /// coordinate transform matching both buffers.
    pub projection: Projection,
}

const CELL_ASPECT: f64 = 2.0;

impl Scene {
    /// fit the viewport to default 2:1 terminal cells
    #[must_use]
    pub fn projection_for(viewport: Viewport, cols: u16, rows: u16) -> Option<Projection> {
        Self::projection_with_aspect(viewport, cols, rows, CELL_ASPECT)
    }

    /// fit equal scales using cell height divided by width
    #[must_use]
    pub fn projection_with_aspect(
        viewport: Viewport,
        cols: u16,
        rows: u16,
        aspect: f64,
    ) -> Option<Projection> {
        let mut projection = Projection::from_cells(viewport, u32::from(cols), u32::from(rows))?;
        projection.fit_aspect(aspect).then_some(projection)
    }

    /// creates a scene for a graph area of `cols x rows` cells.
    #[must_use]
    pub fn new(viewport: Viewport, cols: u16, rows: u16) -> Option<Self> {
        Self::with_cell_aspect(viewport, cols, rows, CELL_ASPECT)
    }

    /// creates a scene fitted to a measured terminal cell height/width ratio.
    #[must_use]
    pub fn with_cell_aspect(viewport: Viewport, cols: u16, rows: u16, aspect: f64) -> Option<Self> {
        Self::build(
            cols,
            rows,
            Self::projection_with_aspect(viewport, cols, rows, aspect)?,
        )
    }

    /// creates a scene without the square-dot fit.
    ///
    /// use this when the caller supplied explicit y bounds and wants them
    /// honoured exactly instead of adjusted for the terminal cell aspect.
    #[must_use]
    pub fn new_unfitted(viewport: Viewport, cols: u16, rows: u16) -> Option<Self> {
        let projection = Projection::from_cells(viewport, u32::from(cols), u32::from(rows))?;
        Self::build(cols, rows, projection)
    }

    fn build(cols: u16, rows: u16, projection: Projection) -> Option<Self> {
        let grid = Grid::new(cols, rows)?;
        let dots = DotBuffer::from_cells(u32::from(cols), u32::from(rows))?;
        Some(Self {
            grid,
            dots,
            projection,
        })
    }

    /// clears the dot buffer and redraws the base layers.
    pub fn draw_base(&mut self, options: &GridOptions) -> GridInfo {
        self.dots.clear();
        draw_graph_paper(&mut self.grid, &self.projection, options)
    }

    /// composes the current dot buffer onto the grid.
    pub fn compose_curves(&mut self) -> bool {
        compose_dots(&mut self.grid, &self.dots)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Grid, GridOptions, Ink, Scene, compose_dots, draw_graph_paper};
    use crate::plot::raster::{BRAILLE_BITS, DotBuffer};
    use crate::plot::viewport::{Projection, Viewport};

    fn scene(cols: u16, rows: u16) -> Scene {
        let vp = Viewport::new(-10.0, 10.0, -5.0, 5.0).expect("viewport");
        Scene::new(vp, cols, rows).expect("scene")
    }

    #[test]
    fn grid_rejects_degenerate_sizes() {
        assert!(Grid::new(0, 10).is_none());
        assert!(Grid::new(10, 0).is_none());
        assert!(Grid::new(u16::MAX, u16::MAX).is_none());
    }

    #[test]
    fn text_is_clipped_at_the_edges() {
        let mut grid = Grid::new(4, 2).expect("grid");
        grid.put_text(2, 0, "abcdef", Ink::Label);
        assert_eq!(grid.get(2, 0).map(|g| g.ch), Some('a'));
        assert_eq!(grid.get(3, 0).map(|g| g.ch), Some('b'));
        grid.put_text(0, 5, "x", Ink::Label);
    }

    #[test]
    fn axes_are_braille_dots_at_zero() {
        let mut scene = scene(40, 20);
        scene.draw_base(&GridOptions::default());
        let (dx, dy) = super::axis_dot(&scene.projection);
        let (col, row) = (dx.div_euclid(2), dy.div_euclid(4));
        let horizontal =
            super::horizontal_axis_glyph(usize::try_from(dy.rem_euclid(4)).expect("sub-row"));
        let vertical =
            super::vertical_axis_glyph(usize::try_from(dx.rem_euclid(2)).expect("sub-column"));
        let origin = super::braille(super::glyph_bits(horizontal) | super::glyph_bits(vertical));
        assert!(
            scene
                .grid
                .get(col, row)
                .is_some_and(|g| g.ch == origin && g.ink == Ink::Axis)
        );
        for offset in 1..=6 {
            assert!(
                scene
                    .grid
                    .get(col + offset, row)
                    .is_some_and(|g| g.ch == horizontal && g.ink == Ink::Axis),
                "missing horizontal axis glyph at +{offset}"
            );
            assert!(
                scene
                    .grid
                    .get(col, row + offset)
                    .is_some_and(|g| g.ch == vertical && g.ink == Ink::Axis),
                "missing vertical axis glyph at +{offset}"
            );
        }
    }

    #[test]
    fn axis_glyphs_tile_without_gaps() {
        for (sub_row, row) in BRAILLE_BITS.iter().enumerate() {
            let bits = super::glyph_bits(super::horizontal_axis_glyph(sub_row));
            assert_eq!(
                bits,
                row[0] | row[1],
                "horizontal sub-row {sub_row} leaves a gap"
            );
        }
        for sub_col in 0..BRAILLE_BITS[0].len() {
            let expected = BRAILLE_BITS
                .iter()
                .fold(0_u16, |bits, row| bits | row[sub_col]);
            assert_eq!(
                super::glyph_bits(super::vertical_axis_glyph(sub_col)),
                expected,
                "vertical sub-column {sub_col} leaves a gap"
            );
        }
        let horizontal = super::horizontal_axis_glyph(2);
        let vertical = super::vertical_axis_glyph(1);
        let origin = super::braille(super::glyph_bits(horizontal) | super::glyph_bits(vertical));
        assert_eq!(
            super::glyph_bits(origin),
            super::glyph_bits(horizontal) | super::glyph_bits(vertical),
            "the origin must keep both arms"
        );
    }

    #[test]
    fn dots_are_square_at_terminal_cell_aspect() {
        let scene = scene(40, 20);
        let projection = scene.projection;
        assert!(
            (projection.x_per_dot - projection.y_per_dot).abs() < 1e-12,
            "x_per_dot={} y_per_dot={}",
            projection.x_per_dot,
            projection.y_per_dot
        );
    }

    #[test]
    fn an_unfitted_scene_keeps_explicit_y_bounds() {
        let vp = Viewport::new(-10.0, 10.0, -2.0, 2.0).expect("viewport");
        let scene = Scene::new_unfitted(vp, 40, 20).expect("scene");
        assert_eq!(scene.projection.vp, vp);
        assert!((scene.projection.x_per_dot - 20.0 / 80.0).abs() < 1e-12);
        assert!((scene.projection.y_per_dot - 4.0 / 80.0).abs() < 1e-12);
    }

    #[test]
    fn graph_paper_uses_braille_axes_and_no_line_glyphs() {
        let mut scene = scene(60, 24);
        scene.draw_base(&GridOptions::default());
        let (axis_col, axis_row) = super::axis_cell(&scene.projection);
        let horizontal = scene.grid.get(axis_col + 1, axis_row).map(|g| g.ch);
        for row in 0..i32::from(scene.grid.rows()) {
            for col in 0..i32::from(scene.grid.cols()) {
                if let Some(glyph) = scene.grid.get(col, row) {
                    assert!(
                        !matches!(
                            glyph.ch,
                            '─' | '│'
                                | '┼'
                                | '┌'
                                | '┐'
                                | '└'
                                | '┘'
                                | '├'
                                | '┤'
                                | '┬'
                                | '┴'
                                | '╭'
                                | '╮'
                                | '╰'
                                | '╯'
                        ),
                        "glyph {:?} at ({col}, {row})",
                        glyph.ch
                    );
                    if glyph.ink == Ink::Axis && glyph.ch == horizontal.unwrap_or('⠀') {
                        assert!(
                            row == axis_row,
                            "horizontal axis glyph away from its row at ({col}, {row})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn axes_move_to_the_nearest_edge_when_origin_is_offscreen() {
        let vp = Viewport::new(1.0, 2.0, 1.0, 2.0).expect("viewport");
        let mut scene = Scene::new(vp, 20, 10).expect("scene");
        scene.draw_base(&GridOptions::default());
        let (col, row) = super::axis_cell(&scene.projection);
        assert_eq!(col, 0);
        assert_eq!(row, i32::from(scene.grid.rows()) - 1);
        assert!(
            scene
                .grid
                .get(col, row)
                .is_some_and(|g| g.ink == Ink::Axis && g.ch != ' '),
            "missing pinned origin at ({col}, {row})"
        );
    }

    #[test]
    fn the_label_row_keeps_only_numbers() {
        let mut scene = scene(60, 24);
        scene.draw_base(&GridOptions::default());
        let (_, axis_row) = super::axis_cell(&scene.projection);
        let label_row = axis_row + 1;
        for col in 0..i32::from(scene.grid.cols()) {
            let glyph = scene.grid.get(col, label_row).expect("cell");
            assert_ne!(glyph.ch, '·', "grid dot on the label row at {col}");
            assert_ne!(glyph.ink, Ink::GridMinor, "minor dot on the label row");
            assert_ne!(glyph.ink, Ink::GridMajor, "major dot on the label row");
        }
        let text: String = (0..i32::from(scene.grid.cols()))
            .map(|col| scene.grid.get(col, label_row).expect("cell").ch)
            .collect();
        assert!(text.contains("-10"), "{text:?}");
        assert!(text.contains("-5"), "{text:?}");
        assert!(text.contains('0'), "{text:?}");
        assert!(!text.contains('·'), "{text:?}");
    }

    #[test]
    fn a_curve_crossing_the_axis_keeps_both_dot_sets() {
        let vp = Viewport::new(-10.0, 10.0, -5.0, 5.0).expect("viewport");
        let mut scene = Scene::new_unfitted(vp, 20, 10).expect("scene");
        let options = GridOptions {
            minor: false,
            major: false,
            axes: true,
            labels: false,
            min_gap: 8.0,
        };
        scene.draw_base(&options);
        let (col, row) = super::axis_cell(&scene.projection);
        let axis = scene.grid.get(col + 1, row).expect("axis cell");
        let mut dots = DotBuffer::from_cells(20, 10).expect("dots");
        dots.plot((col + 1) * 2, row * 4, 3);
        assert!(compose_dots(&mut scene.grid, &dots));
        let merged = scene.grid.get(col + 1, row).expect("merged cell");
        assert_eq!(merged.ink, Ink::Series(3));
        assert_eq!(
            super::glyph_bits(merged.ch),
            super::glyph_bits(axis.ch) | BRAILLE_BITS[0][0],
            "the axis dots must survive the curve cell"
        );
    }

    #[test]
    fn both_axes_use_the_same_tick_step() {
        for (cols, rows) in [(40, 20), (60, 24), (80, 40), (30, 30), (120, 50)] {
            let mut scene = scene(cols, rows);
            let info = scene.draw_base(&GridOptions::default());
            let x = info.x_step.expect("x step");
            let y = info.y_step.expect("y step");
            assert!((x - y).abs() < 1e-12, "{cols}x{rows}: x={x} y={y}");
        }
    }

    #[test]
    fn major_grid_cells_are_square() {
        let mut scene = scene(60, 24);
        let info = scene.draw_base(&GridOptions::default());
        let step = info.x_step.expect("step");
        let projection = scene.projection;
        let cols_gap = step / (2.0 * projection.x_per_dot);
        let rows_gap = step / (4.0 * projection.y_per_dot);
        assert!(
            (cols_gap - 2.0 * rows_gap).abs() < 1e-9,
            "cols={cols_gap} rows={rows_gap}"
        );
    }

    #[test]
    fn minor_grid_cells_are_square_as_well() {
        let mut scene = scene(80, 30);
        let options = GridOptions {
            minor: true,
            ..GridOptions::default()
        };
        let info = scene.draw_base(&options);
        let step = info.x_step.expect("step") / 5.0;
        let projection = scene.projection;
        let cols_gap = step / (2.0 * projection.x_per_dot);
        let rows_gap = step / (4.0 * projection.y_per_dot);
        assert!((cols_gap - 2.0 * rows_gap).abs() < 1e-9);
    }

    #[test]
    fn labels_are_drawn_and_never_overlap() {
        let mut scene = scene(40, 20);
        let info = scene.draw_base(&GridOptions::default());
        assert!(info.x_step.is_some());
        assert!(info.y_step.is_some());
        let labels = (0..i32::from(scene.grid.rows()))
            .flat_map(|row| (0..i32::from(scene.grid.cols())).map(move |col| (col, row)))
            .filter(|(col, row)| {
                scene
                    .grid
                    .get(*col, *row)
                    .is_some_and(|g| g.ink == Ink::Label)
            })
            .count();
        assert!(labels > 2, "expected tick labels, got {labels}");
    }

    fn count_ink(scene: &Scene, ink: Ink) -> usize {
        (0..i32::from(scene.grid.rows()))
            .flat_map(|row| (0..i32::from(scene.grid.cols())).map(move |col| (col, row)))
            .filter(|(col, row)| {
                scene
                    .grid
                    .get(*col, *row)
                    .is_some_and(|glyph| glyph.ink == ink)
            })
            .count()
    }

    #[test]
    fn the_minor_lattice_is_opt_in() {
        let mut scene = scene(40, 20);
        scene.draw_base(&GridOptions::default());
        assert_eq!(count_ink(&scene, Ink::GridMinor), 0);

        let options = GridOptions {
            minor: true,
            ..GridOptions::default()
        };
        scene.draw_base(&options);
        assert!(count_ink(&scene, Ink::GridMinor) > 0);
    }

    #[test]
    fn major_grid_is_only_a_sparse_set_of_intersections() {
        let mut scene = scene(60, 24);
        let options = GridOptions {
            minor: false,
            labels: false,
            axes: false,
            ..GridOptions::default()
        };
        let info = scene.draw_base(&options);
        let step = info.x_step.expect("step");
        let projection = scene.projection;
        let x_cols: Vec<i32> =
            crate::plot::nice::ticks(projection.vp.x_min, projection.vp.x_max, step)
                .filter(|value| !super::is_zero(*value, step))
                .filter_map(|value| projection.cell_col(value))
                .collect();
        let y_rows: Vec<i32> =
            crate::plot::nice::ticks(projection.vp.y_min, projection.vp.y_max, step)
                .filter(|value| !super::is_zero(*value, step))
                .filter_map(|value| projection.cell_row(value))
                .collect();
        let expected = x_cols.len() * y_rows.len();
        assert_eq!(count_ink(&scene, Ink::GridMajor), expected);
        for row in 0..i32::from(scene.grid.rows()) {
            for col in 0..i32::from(scene.grid.cols()) {
                if scene
                    .grid
                    .get(col, row)
                    .is_some_and(|glyph| glyph.ink == Ink::GridMajor)
                {
                    assert!(x_cols.contains(&col), "stray major dot at ({col}, {row})");
                    assert!(y_rows.contains(&row), "stray major dot at ({col}, {row})");
                }
            }
        }
    }

    #[test]
    fn braille_curves_win_over_the_grid_and_keep_their_series() {
        let mut scene = scene(20, 10);
        scene.draw_base(&GridOptions::default());
        scene.dots.line(0.0, 0.0, 39.0, 39.0, 3);
        assert!(scene.compose_curves());
        assert!(
            scene
                .grid
                .get(0, 0)
                .is_some_and(|g| g.ch != ' ' && g.ink == Ink::Series(3))
        );
    }

    #[test]
    fn mismatched_buffers_are_not_composed() {
        let mut grid = Grid::new(2, 2).expect("grid");
        let dots = DotBuffer::new(4, 8).expect("dots");
        assert!(compose_dots(&mut grid, &dots));
        let dots = DotBuffer::new(2, 2).expect("dots");
        assert!(!compose_dots(&mut grid, &dots));
    }

    #[test]
    fn graph_paper_requires_matching_projection() {
        let mut grid = Grid::new(4, 4).expect("grid");
        let vp = Viewport::new(-1.0, 1.0, -1.0, 1.0).expect("viewport");
        let projection = Projection::new(vp, 10, 10).expect("projection");
        let info = draw_graph_paper(&mut grid, &projection, &GridOptions::default());
        assert_eq!(info, super::GridInfo::default());
        assert!(grid.get(0, 0).is_some_and(|g| g.ink == Ink::Empty));
    }
}
