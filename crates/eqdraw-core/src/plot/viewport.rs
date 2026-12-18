//! braille coordinates: 2×4 dots per cell, y increasing downwards

/// a rectangular window into the math plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// left edge.
    pub x_min: f64,
    /// right edge.
    pub x_max: f64,
    /// bottom edge.
    pub y_min: f64,
    /// top edge.
    pub y_max: f64,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            x_min: -10.0,
            x_max: 10.0,
            y_min: -6.0,
            y_max: 6.0,
        }
    }
}

impl Viewport {
    /// creates a viewport, rejecting degenerate or non-finite ranges.
    #[must_use]
    pub fn new(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Option<Self> {
        let finite =
            x_min.is_finite() && x_max.is_finite() && y_min.is_finite() && y_max.is_finite();
        if finite && x_min < x_max && y_min < y_max {
            Some(Self {
                x_min,
                x_max,
                y_min,
                y_max,
            })
        } else {
            None
        }
    }

    /// width in math units.
    #[must_use]
    pub fn width(self) -> f64 {
        self.x_max - self.x_min
    }

    /// height in math units.
    #[must_use]
    pub fn height(self) -> f64 {
        self.y_max - self.y_min
    }

    /// horizontal centre.
    #[must_use]
    pub fn x_center(self) -> f64 {
        (self.x_min + self.x_max) / 2.0
    }

    /// vertical centre.
    #[must_use]
    pub fn y_center(self) -> f64 {
        (self.y_min + self.y_max) / 2.0
    }

    /// returns `true` when the point lies inside or on the boundary.
    #[must_use]
    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x_min && x <= self.x_max && y >= self.y_min && y <= self.y_max
    }

    /// translates the window by a math-unit offset.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        self.x_min += dx;
        self.x_max += dx;
        self.y_min += dy;
        self.y_max += dy;
    }

    /// translates the window by a fraction of its size.
    pub fn pan_frac(&mut self, dx: f64, dy: f64) {
        self.pan(dx * self.width(), dy * self.height());
    }

    /// scales the window around `(cx, cy)`; `factor > 1` zooms in.
    ///
    /// returns `false` when the factor is invalid or the result would be
    /// degenerate, leaving the viewport untouched.
    pub fn zoom(&mut self, factor: f64, cx: f64, cy: f64) -> bool {
        if !(factor.is_finite() && factor > 0.0) || !(cx.is_finite() && cy.is_finite()) {
            return false;
        }
        let x_min = cx + (self.x_min - cx) / factor;
        let x_max = cx + (self.x_max - cx) / factor;
        let y_min = cy + (self.y_min - cy) / factor;
        let y_max = cy + (self.y_max - cy) / factor;
        match Self::new(x_min, x_max, y_min, y_max) {
            Some(next) => {
                *self = next;
                true
            }
            None => false,
        }
    }
}

/// a viewport projected onto a dot grid of known size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    /// the visible math window.
    pub vp: Viewport,
    /// dot grid width (`2 * graph columns`).
    pub dots_w: u32,
    /// dot grid height (`4 * graph rows`).
    pub dots_h: u32,
    /// math x units per dot.
    pub x_per_dot: f64,
    /// math y units per dot.
    pub y_per_dot: f64,
}

impl Projection {
    /// builds a projection for a non-empty dot grid.
    #[must_use]
    pub fn new(vp: Viewport, dots_w: u32, dots_h: u32) -> Option<Self> {
        if dots_w == 0 || dots_h == 0 {
            return None;
        }
        let x_per_dot = vp.width() / f64::from(dots_w);
        let y_per_dot = vp.height() / f64::from(dots_h);
        if x_per_dot.is_finite() && y_per_dot.is_finite() && x_per_dot > 0.0 && y_per_dot > 0.0 {
            Some(Self {
                vp,
                dots_w,
                dots_h,
                x_per_dot,
                y_per_dot,
            })
        } else {
            None
        }
    }

    /// builds a projection from graph cells (braille cells, not dots).
    #[must_use]
    pub fn from_cells(vp: Viewport, cols: u32, rows: u32) -> Option<Self> {
        Self::new(vp, cols.checked_mul(2)?, rows.checked_mul(4)?)
    }

    /// number of braille columns.
    #[must_use]
    pub const fn cols(self) -> u32 {
        self.dots_w / 2
    }

    /// number of text rows.
    #[must_use]
    pub const fn rows(self) -> u32 {
        self.dots_h / 4
    }

    /// continuous dot position, with `y` pointing down.
    #[must_use]
    pub fn to_dot_f(self, x: f64, y: f64) -> (f64, f64) {
        (
            (x - self.vp.x_min) / self.x_per_dot,
            (self.vp.y_max - y) / self.y_per_dot,
        )
    }

    /// nearest dot at or left/above the point.
    #[must_use]
    pub fn to_dot(self, x: f64, y: f64) -> (i32, i32) {
        let (dx, dy) = self.to_dot_f(x, y);
        (floor_to_i32(dx), floor_to_i32(dy))
    }

    /// braille cell containing the point.
    #[must_use]
    pub fn to_cell(self, x: f64, y: f64) -> (i32, i32) {
        let (dx, dy) = self.to_dot(x, y);
        (dx.div_euclid(2), dy.div_euclid(4))
    }

    /// centre of a dot in math coordinates.
    #[must_use]
    pub fn to_math(self, dx: i32, dy: i32) -> (f64, f64) {
        (
            self.vp.x_min + (f64::from(dx) + 0.5) * self.x_per_dot,
            self.vp.y_max - (f64::from(dy) + 0.5) * self.y_per_dot,
        )
    }

    /// returns the cell column of math `x`, or `None` when off-screen.
    #[must_use]
    pub fn cell_col(self, x: f64) -> Option<i32> {
        let col = self.to_cell(x, 0.0).0;
        (col >= 0 && col < i32::try_from(self.cols()).unwrap_or(i32::MAX)).then_some(col)
    }

    /// returns the cell row of math `y`, or `None` when off-screen.
    #[must_use]
    pub fn cell_row(self, y: f64) -> Option<i32> {
        let row = self.to_cell(0.0, y).1;
        (row >= 0 && row < i32::try_from(self.rows()).unwrap_or(i32::MAX)).then_some(row)
    }

    /// fit the y span using `y_per_dot = x_per_dot * cell_aspect / 2`
    /// return `false` for invalid ratios
    pub fn fit_aspect(&mut self, cell_aspect: f64) -> bool {
        if !(cell_aspect.is_finite() && cell_aspect > 0.0) {
            return false;
        }
        let target = self.x_per_dot * cell_aspect / 2.0;
        if !(target.is_finite() && target > 0.0) {
            return false;
        }
        let height = target * f64::from(self.dots_h);
        let center = self.vp.y_center();
        let Some(vp) = Viewport::new(
            self.vp.x_min,
            self.vp.x_max,
            center - height / 2.0,
            center + height / 2.0,
        ) else {
            return false;
        };
        self.vp = vp;
        self.y_per_dot = target;
        true
    }

    /// zooms around the math point `(cx, cy)` and rebuilds the rates.
    pub fn zoom(&mut self, factor: f64, cx: f64, cy: f64) -> bool {
        if !self.vp.zoom(factor, cx, cy) {
            return false;
        }
        self.x_per_dot = self.vp.width() / f64::from(self.dots_w);
        self.y_per_dot = self.vp.height() / f64::from(self.dots_h);
        true
    }
}

fn floor_to_i32(value: f64) -> i32 {
    if !value.is_finite() {
        return if value.is_sign_negative() {
            i32::MIN
        } else {
            i32::MAX
        };
    }
    let floored = value.floor();
    if floored <= f64::from(i32::MIN) {
        i32::MIN
    } else if floored >= f64::from(i32::MAX) {
        i32::MAX
    } else {
        #[allow(clippy::cast_possible_truncation)]
        let out = floored as i32;
        out
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Projection, Viewport};

    #[test]
    fn rejects_degenerate_viewports() {
        assert!(Viewport::new(0.0, 0.0, -1.0, 1.0).is_none());
        assert!(Viewport::new(0.0, f64::NAN, -1.0, 1.0).is_none());
        assert!(Viewport::new(-1.0, 1.0, 1.0, -1.0).is_none());
    }

    #[test]
    fn dot_and_math_transforms_round_trip() {
        let vp = Viewport::new(-10.0, 10.0, -5.0, 5.0).expect("valid");
        let p = Projection::new(vp, 80, 80).expect("valid");
        for (x, y) in [(-9.7, 4.2), (0.0, 0.0), (3.25, -1.5)] {
            let (dx, dy) = p.to_dot(x, y);
            let (rx, ry) = p.to_math(dx, dy);
            assert!((rx - x).abs() <= p.x_per_dot);
            assert!((ry - y).abs() <= p.y_per_dot);
        }
    }

    #[test]
    fn y_axis_points_up() {
        let vp = Viewport::new(-1.0, 1.0, -1.0, 1.0).expect("valid");
        let p = Projection::new(vp, 40, 40).expect("valid");
        let (_, top) = p.to_dot(0.0, 1.0);
        let (_, bottom) = p.to_dot(0.0, -1.0);
        assert!(top < bottom);
    }

    #[test]
    fn square_dots_at_default_cell_aspect() {
        let vp = Viewport::new(-10.0, 10.0, -10.0, 10.0).expect("valid");
        let mut p = Projection::new(vp, 80, 80).expect("valid");
        assert!(p.fit_aspect(2.0));
        assert!((p.x_per_dot - p.y_per_dot).abs() < 1e-12);
    }

    #[test]
    fn zoom_keeps_the_anchor_fixed() {
        let mut vp = Viewport::new(-10.0, 10.0, -5.0, 5.0).expect("valid");
        assert!(vp.zoom(2.0, 2.0, 1.0));
        assert!((vp.x_min - (-4.0)).abs() < 1e-12);
        assert!((vp.x_max - 6.0).abs() < 1e-12);
        assert!((vp.y_min - (-2.0)).abs() < 1e-12);
        assert!((vp.y_max - 3.0).abs() < 1e-12);
    }

    #[test]
    fn zoom_ignores_invalid_input() {
        let mut vp = Viewport::new(-1.0, 1.0, -1.0, 1.0).expect("valid");
        let before = vp;
        assert!(!vp.zoom(0.0, 0.0, 0.0));
        assert!(!vp.zoom(f64::NAN, 0.0, 0.0));
        assert_eq!(vp, before);
    }
}
