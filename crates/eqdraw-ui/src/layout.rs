//! responsive terminal layout in cells

/// a rectangle in terminal cells, with the origin in the top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// left column.
    pub x: u16,
    /// top row.
    pub y: u16,
    /// width in cells.
    pub width: u16,
    /// height in cells.
    pub height: u16,
}

impl Rect {
    /// creates a rectangle.
    #[must_use]
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// a rectangle with no area.
    pub const EMPTY: Self = Self::new(0, 0, 0, 0);

    /// column just past the right edge.
    #[must_use]
    pub const fn right(self) -> u16 {
        self.x.saturating_add(self.width)
    }

    /// row just past the bottom edge.
    #[must_use]
    pub const fn bottom(self) -> u16 {
        self.y.saturating_add(self.height)
    }

    /// returns `true` when the rectangle has no cells.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// returns `true` when a cell is inside the rectangle.
    #[must_use]
    pub const fn contains(self, x: u16, y: u16) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// shrinks the rectangle by `n` cells on every side.
    #[must_use]
    pub const fn inset(self, n: u16) -> Self {
        if self.width <= n.saturating_mul(2) || self.height <= n.saturating_mul(2) {
            return Self::EMPTY;
        }
        Self::new(
            self.x.saturating_add(n),
            self.y.saturating_add(n),
            self.width - n * 2,
            self.height - n * 2,
        )
    }

    /// moves the top edge down by `n`, shrinking the height.
    #[must_use]
    pub const fn shift_down(self, n: u16) -> Self {
        if n >= self.height {
            return Self::EMPTY;
        }
        Self::new(
            self.x,
            self.y.saturating_add(n),
            self.width,
            self.height - n,
        )
    }

    /// keeps at most `height` rows from the top.
    #[must_use]
    pub const fn take_rows(self, height: u16) -> Self {
        Self::new(
            self.x,
            self.y,
            self.width,
            if height < self.height {
                height
            } else {
                self.height
            },
        )
    }

    /// keeps at most `width` columns from the left.
    #[must_use]
    pub const fn take_cols(self, width: u16) -> Self {
        Self::new(
            self.x,
            self.y,
            if width < self.width {
                width
            } else {
                self.width
            },
            self.height,
        )
    }
}

/// how the window is arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    /// wide side-by-side panes.
    Wide,
    /// narrow side-by-side panes.
    Narrow,
    /// canvas and a single card, without tab strip or hint row.
    Minimal,
}

impl Breakpoint {
    /// chooses the breakpoint for a window size.
    #[must_use]
    pub const fn for_size(cols: u16, rows: u16) -> Self {
        if cols >= WIDE_MIN_COLS && rows >= WIDE_MIN_ROWS {
            Self::Wide
        } else if cols >= NARROW_MIN_COLS && rows >= NARROW_MIN_ROWS {
            Self::Narrow
        } else {
            Self::Minimal
        }
    }

    /// returns `true` for the minimal breakpoint.
    #[must_use]
    pub const fn is_minimal(self) -> bool {
        matches!(self, Self::Minimal)
    }

    /// returns `true` when the panes sit next to each other.
    #[must_use]
    pub const fn is_side_by_side(self) -> bool {
        !self.is_minimal()
    }
}

/// minimum columns for the wide layout.
pub const WIDE_MIN_COLS: u16 = 100;
/// minimum rows for the wide layout.
pub const WIDE_MIN_ROWS: u16 = 24;
/// minimum columns for the narrow layout.
pub const NARROW_MIN_COLS: u16 = 60;
/// minimum rows for the narrow layout.
pub const NARROW_MIN_ROWS: u16 = 16;

/// narrowest the expression list may become.
pub const LIST_MIN_WIDTH: u16 = 32;
/// widest the expression list may become.
pub const LIST_MAX_WIDTH: u16 = 56;
const LIST_PERCENT: u32 = 38;
const GUTTER: u16 = 1;
const GRAPH_MIN_WIDTH: u16 = 20;
const HINT_HEIGHT: u16 = 1;
const TABS_HEIGHT: u16 = 1;
const BOTTOM_PAD: u16 = 1;
const TOP_PAD: u16 = 1;

/// the regions of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// which breakpoint produced this layout.
    pub kind: Breakpoint,
    /// whole terminal rectangle.
    pub screen: Rect,
    /// tab strip, `None` on the minimal breakpoint.
    pub tabs: Option<Rect>,
    /// expression cards, including the inline editor slot at the end.
    pub list: Rect,
    /// plot area.
    pub graph: Rect,
    /// mode and viewport hint line, pinned to the last row.
    pub hint: Option<Rect>,
}

impl Layout {
    /// computes the layout for a terminal size.
    #[must_use]
    pub fn for_size(cols: u16, rows: u16) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let kind = Breakpoint::for_size(cols, rows);

        let hint_height = if kind.is_minimal() {
            0
        } else {
            HINT_HEIGHT.min(rows)
        };
        let cursor = rows - hint_height;
        let hint = (hint_height > 0).then(|| Rect::new(0, cursor, cols, hint_height));

        let (tabs, content_top) = if kind.is_minimal() {
            (None, 0)
        } else {
            let height = TABS_HEIGHT.min(cursor);
            let tabs = (height >= 1).then(|| Rect::new(0, 0, cols, 1));
            let content_top = height.saturating_add(TOP_PAD).min(cursor);
            (tabs, content_top)
        };

        let middle = Rect::new(0, content_top, cols, cursor.saturating_sub(content_top));
        let pad = if kind.is_minimal() { 0 } else { BOTTOM_PAD };
        let middle = Rect::new(
            middle.x,
            middle.y,
            middle.width,
            middle.height.saturating_sub(pad),
        );
        let (list, graph) = match kind {
            Breakpoint::Wide | Breakpoint::Narrow => split_side_by_side(middle),
            Breakpoint::Minimal => split_stacked(middle),
        };

        Self {
            kind,
            screen: Rect::new(0, 0, cols, rows),
            tabs,
            list,
            graph,
            hint,
        }
    }

    /// the area a toast may occupy: bottom-right, above the hint line (or the
    /// bottom edge on the minimal breakpoint).
    #[must_use]
    pub fn toast_area(&self) -> Rect {
        let width_limit = self.screen.width;
        if width_limit < 12 {
            return Rect::EMPTY;
        }
        let ceiling = self.hint.map_or(self.screen.bottom(), |hint| hint.y);
        if ceiling < 4 {
            return Rect::EMPTY;
        }
        let width = 42.min(width_limit.saturating_sub(2));
        let height = 3;
        Rect::new(
            width_limit.saturating_sub(width).saturating_sub(1),
            ceiling - height - 1,
            width,
            height,
        )
    }

    /// width the list pane would take for a given window width.
    #[must_use]
    pub fn list_width(cols: u16) -> u16 {
        let proportional = u16::try_from(u32::from(cols) * LIST_PERCENT / 100).unwrap_or(u16::MAX);
        proportional.clamp(LIST_MIN_WIDTH, LIST_MAX_WIDTH)
    }
}

fn split_side_by_side(middle: Rect) -> (Rect, Rect) {
    if middle.is_empty() {
        return (Rect::EMPTY, Rect::EMPTY);
    }
    let limit = middle.width.saturating_sub(GUTTER + GRAPH_MIN_WIDTH);
    let panel = Layout::list_width(middle.width).min(limit);
    if panel == 0 {
        return (Rect::EMPTY, middle);
    }
    let list = Rect::new(middle.x, middle.y, panel, middle.height);
    let graph = Rect::new(
        middle.x + panel + GUTTER,
        middle.y,
        middle.width - panel - GUTTER,
        middle.height,
    );
    (list, graph)
}

fn split_stacked(middle: Rect) -> (Rect, Rect) {
    split_stacked_body(middle)
}

fn split_stacked_body(middle: Rect) -> (Rect, Rect) {
    let list_height = if middle.height >= 8 {
        5
    } else if middle.height >= 6 {
        4
    } else if middle.height >= 4 {
        3
    } else if middle.height >= 2 {
        1
    } else {
        0
    };
    if list_height == 0 {
        return (Rect::EMPTY, middle);
    }
    let graph_height = middle.height.saturating_sub(list_height + 1);
    if graph_height == 0 {
        return (middle.take_rows(list_height), Rect::EMPTY);
    }
    let graph = Rect::new(middle.x, middle.y, middle.width, graph_height);
    let list = Rect::new(
        middle.x,
        middle.y + graph_height + 1,
        middle.width,
        list_height,
    );
    (list, graph)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Breakpoint, LIST_MAX_WIDTH, LIST_MIN_WIDTH, Layout, Rect};

    fn inside(rect: Rect, cols: u16, rows: u16) -> bool {
        rect.is_empty() || (rect.right() <= cols && rect.bottom() <= rows)
    }

    fn assert_inside(layout: Layout, cols: u16, rows: u16) {
        for rect in [
            layout.screen,
            layout.list,
            layout.graph,
            layout.tabs.unwrap_or(Rect::EMPTY),
            layout.hint.unwrap_or(Rect::EMPTY),
        ] {
            assert!(
                inside(rect, cols, rows),
                "{rect:?} escapes {cols}x{rows} in {layout:?}"
            );
        }
    }

    #[test]
    fn breakpoints_match_the_specification() {
        assert_eq!(Breakpoint::for_size(100, 24), Breakpoint::Wide);
        assert_eq!(Breakpoint::for_size(99, 40), Breakpoint::Narrow);
        assert_eq!(Breakpoint::for_size(120, 23), Breakpoint::Narrow);
        assert_eq!(Breakpoint::for_size(60, 16), Breakpoint::Narrow);
        assert_eq!(Breakpoint::for_size(59, 40), Breakpoint::Minimal);
        assert_eq!(Breakpoint::for_size(200, 15), Breakpoint::Minimal);
        assert_eq!(Breakpoint::for_size(1, 1), Breakpoint::Minimal);
        assert!(Breakpoint::Wide.is_side_by_side());
        assert!(Breakpoint::Narrow.is_side_by_side());
        assert!(!Breakpoint::Minimal.is_side_by_side());
    }

    #[test]
    fn wide_is_side_by_side() {
        let layout = Layout::for_size(120, 40);
        assert_eq!(layout.kind, Breakpoint::Wide);
        assert_eq!(layout.list.width, Layout::list_width(120));
        assert_eq!(layout.list.x, 0);
        assert_eq!(layout.graph.x, layout.list.width + 1);
        assert_eq!(layout.graph.right(), 120);
        assert!(layout.tabs.is_some());
        assert_eq!(layout.tabs.expect("tabs").y, 0);
        assert_eq!(layout.list.y, 2);
        assert_eq!(layout.graph.y, 2);
        assert_eq!(layout.list.height, layout.graph.height);
        assert_eq!(layout.list.bottom() + 1, layout.hint.expect("hint").y);
        assert!(layout.hint.is_some());
        assert_inside(layout, 120, 40);
    }

    #[test]
    fn one_blank_row_sits_under_the_tab_and_above_the_hint() {
        for (cols, rows) in [(120, 40), (100, 24), (80, 30), (60, 16)] {
            let layout = Layout::for_size(cols, rows);
            let tabs = layout.tabs.expect("tabs");
            let hint = layout.hint.expect("hint");
            assert_eq!(layout.list.y, tabs.bottom() + 1, "{cols}x{rows}");
            assert_eq!(layout.graph.y, tabs.bottom() + 1, "{cols}x{rows}");
            assert_eq!(layout.list.bottom() + 1, hint.y, "{cols}x{rows}");
            assert_eq!(layout.graph.bottom() + 1, hint.y, "{cols}x{rows}");
        }
    }

    #[test]
    fn the_list_fills_the_formula_pane() {
        for (cols, rows) in [(120, 40), (100, 24), (80, 30), (60, 24)] {
            let layout = Layout::for_size(cols, rows);
            assert_eq!(layout.list.right(), layout.graph.x - 1, "{cols}x{rows}");
            assert_eq!(
                layout.list.bottom() + 1,
                layout.hint.expect("hint").y,
                "{cols}x{rows}"
            );
            assert_eq!(layout.list.height, layout.graph.height, "{cols}x{rows}");
        }
    }

    #[test]
    fn the_list_width_is_clamped() {
        assert_eq!(Layout::list_width(100), 38);
        assert_eq!(Layout::list_width(200), LIST_MAX_WIDTH);
        assert_eq!(Layout::list_width(40), LIST_MIN_WIDTH);
        for cols in 20..400 {
            let width = Layout::list_width(cols);
            assert!((LIST_MIN_WIDTH..=LIST_MAX_WIDTH).contains(&width));
        }
    }

    #[test]
    fn narrow_keeps_the_formulas_left_of_the_canvas() {
        let layout = Layout::for_size(80, 30);
        assert_eq!(layout.kind, Breakpoint::Narrow);
        assert_eq!(layout.graph.y, layout.list.y);
        assert_eq!(layout.graph.x, layout.list.right() + 1);
        assert_eq!(layout.graph.right(), 80);
        assert_eq!(
            layout.graph.width,
            80 - layout.list.width - 1,
            "the gutter is the only gap"
        );
        assert_eq!(layout.list.height, layout.graph.height);
        assert_inside(layout, 80, 30);
    }

    #[test]
    fn minimal_stacks_the_canvas_above_one_card() {
        for size in [(50, 30), (80, 12), (30, 20)] {
            let layout = Layout::for_size(size.0, size.1);
            assert_eq!(layout.kind, Breakpoint::Minimal, "{size:?}");
            assert!(layout.tabs.is_none());
            assert!(layout.hint.is_none());
            assert!(!layout.list.is_empty());
            assert!(layout.graph.y < layout.list.y, "{size:?}");
            assert_eq!(layout.list.y, layout.graph.bottom() + 1);
            assert_eq!(layout.list.bottom(), size.1);
            assert_inside(layout, size.0, size.1);
        }
    }

    #[test]
    fn the_panes_never_overlap() {
        for (cols, rows) in [(120, 40), (100, 24), (80, 30), (60, 16)] {
            let layout = Layout::for_size(cols, rows);
            assert!(
                layout.list.right() < layout.graph.x,
                "panes touch at {cols}x{rows}: {layout:?}"
            );
            assert_eq!(layout.graph.x - layout.list.right(), 1);
        }
    }

    #[test]
    fn the_bottom_rows_are_pinned() {
        for (cols, rows) in [(120, 40), (80, 30), (50, 12), (100, 24)] {
            let layout = Layout::for_size(cols, rows);
            assert_eq!(layout.screen, Rect::new(0, 0, cols, rows));
            if let Some(hint) = layout.hint {
                assert_eq!(hint.height, 1);
                assert_eq!(hint.bottom(), rows);
                assert_eq!(layout.list.bottom() + 1, hint.y);
            } else {
                assert_eq!(layout.list.bottom(), rows);
            }
        }
    }

    #[test]
    fn no_size_panics_and_nothing_escapes() {
        for cols in 1..=220 {
            for rows in 1..=70 {
                let layout = Layout::for_size(cols, rows);
                assert_inside(layout, cols, rows);
                assert_eq!(layout.screen.bottom(), rows);
                if rows >= 4 {
                    assert!(!layout.list.is_empty());
                }
            }
        }
    }

    #[test]
    fn the_graph_never_disappears_on_a_usable_window() {
        for cols in 20..=200 {
            for rows in 8..=60 {
                let layout = Layout::for_size(cols, rows);
                assert!(
                    !layout.graph.is_empty(),
                    "no graph at {cols}x{rows}: {layout:?}"
                );
            }
        }
    }

    #[test]
    fn a_toast_hangs_above_the_hint_line() {
        let layout = Layout::for_size(120, 40);
        let toast = layout.toast_area();
        assert_eq!(toast.height, 3);
        assert!(toast.width <= 42);
        assert_eq!(toast.bottom() + 1, layout.hint.expect("hint").y);
        assert!(toast.right() < 120);
        let minimal = Layout::for_size(50, 30).toast_area();
        assert_eq!(minimal.bottom() + 1, 30);
        assert!(Layout::for_size(10, 10).toast_area().is_empty());
    }
}
