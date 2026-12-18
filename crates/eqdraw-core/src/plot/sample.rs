//! adaptive sampling with bounded work near discontinuities

use crate::ast::Ast;
use crate::eval::{Frame, eval};
use crate::plot::raster::DotBuffer;
use crate::plot::viewport::Projection;

/// extra samples per dot column. Two samples reach the Nyquist limit for the
/// braille grid while doubling worst-case cost.
pub const OVERSAMPLE: u32 = 2;

/// counters returned by a sampling pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SampleStats {
    /// number of function evaluations, including midpoint probes.
    pub evaluations: usize,
    /// number of segments actually stroked.
    pub segments: usize,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    x: f64,
    dot_x: f64,
    dot_y: f64,
}

const FLAT_SPAN_DOTS: f64 = 2.0;
const CHORD_ERROR_DOTS: f64 = 0.75;
const MAX_DEPTH: u8 = 12;
const MAX_PROBES_PER_SPAN: u8 = 32;

struct Sampler<'a> {
    ast: &'a Ast,
    frame: &'a mut Frame,
    x_slot: u16,
    projection: &'a Projection,
    series: u8,
    dots: &'a mut DotBuffer,
    stats: SampleStats,
}

impl Sampler<'_> {
    fn point(&mut self, x: f64) -> Point {
        self.frame.set(self.x_slot, x);
        let y = eval(self.ast, self.frame);
        self.stats.evaluations += 1;
        let (dot_x, dot_y) = self.projection.to_dot_f(x, y);
        Point { x, dot_x, dot_y }
    }

    fn stroke(&mut self, a: Point, b: Point) {
        self.dots
            .line(a.dot_x, a.dot_y, b.dot_x, b.dot_y, self.series);
        self.stats.segments += 1;
    }

    fn span(&mut self, a: Point, b: Point, depth: u8, probes: &mut u8) {
        let (a_finite, b_finite) = (a.dot_y.is_finite(), b.dot_y.is_finite());
        if !a_finite && !b_finite {
            return;
        }
        if a_finite && b_finite && (a.dot_y - b.dot_y).abs() <= FLAT_SPAN_DOTS {
            self.stroke(a, b);
            return;
        }
        let x = a.x.midpoint(b.x);
        if *probes == 0 || depth == 0 || x <= a.x || x >= b.x {
            // leave gaps instead of joining across a possible pole
            return;
        }
        *probes -= 1;
        let middle = self.point(x);
        if a_finite && b_finite && middle.dot_y.is_finite() {
            let bottom = f64::from(self.projection.dots_h - 1);
            if [a.dot_y, middle.dot_y, b.dot_y].iter().all(|&y| y < 0.0)
                || [a.dot_y, middle.dot_y, b.dot_y].iter().all(|&y| y > bottom)
            {
                return;
            }
            let error = (middle.dot_y - a.dot_y.midpoint(b.dot_y)).abs();
            let left = middle.dot_y - a.dot_y;
            let right = b.dot_y - middle.dot_y;
            let smooth = left.is_sign_positive() == right.is_sign_positive()
                && left.abs().min(right.abs()) >= 0.125 * left.abs().max(right.abs());
            if error <= CHORD_ERROR_DOTS || smooth {
                self.stroke(a, b);
                return;
            }
        }
        self.span(a, middle, depth - 1, probes);
        self.span(middle, b, depth - 1, probes);
    }
}

/// samples `y = f(x)` across the projected x range.
///
/// `ast` must already be bound to frame slots; `x_slot` receives each sample
/// value. The result is drawn into `dots` using `series`.
#[must_use]
pub fn sample_explicit(
    ast: &Ast,
    frame: &mut Frame,
    x_slot: u16,
    projection: &Projection,
    series: u8,
    dots: &mut DotBuffer,
) -> SampleStats {
    let steps = projection.dots_w.saturating_mul(OVERSAMPLE * 2);
    if steps < 2 || dots.width() != projection.dots_w || dots.height() != projection.dots_h {
        return SampleStats::default();
    }
    let mut sampler = Sampler {
        ast,
        frame,
        x_slot,
        projection,
        series,
        dots,
        stats: SampleStats::default(),
    };
    let (start, end) =
        ast.input_domain(x_slot)
            .map_or((projection.vp.x_min, projection.vp.x_max), |domain| {
                (
                    projection.vp.x_min.max(domain.min),
                    projection.vp.x_max.min(domain.max),
                )
            });
    if start >= end {
        return sampler.stats;
    }
    let span = end - start;
    let denominator = f64::from(steps - 1);
    let mut previous = sampler.point(start);
    for index in 1..steps {
        let x = if index == steps - 1 {
            end
        } else {
            start + span * (f64::from(index) / denominator)
        };
        let current = sampler.point(x);
        let mut probes = MAX_PROBES_PER_SPAN;
        sampler.span(previous, current, MAX_DEPTH, &mut probes);
        previous = current;
    }
    sampler.stats
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{SampleStats, sample_explicit};
    use crate::ast::Ast;
    use crate::eval::Frame;
    use crate::parser::parse;
    use crate::plot::raster::{DotBuffer, EMPTY};
    use crate::plot::viewport::{Projection, Viewport};

    fn bound(source: &str) -> Ast {
        let mut parsed = parse(source).expect("parses");
        let slots: Vec<(u32, u16)> = parsed.ast().vars().iter().map(|sym| (*sym, 0)).collect();
        parsed.ast_mut().bind(&slots);
        parsed.ast
    }

    fn projection(cols: u32, rows: u32) -> Projection {
        let vp = Viewport::new(-1.0, 1.0, -1.0, 1.0).expect("viewport");
        Projection::from_cells(vp, cols, rows).expect("projection")
    }

    #[test]
    fn samples_every_column_and_strokes_the_function() {
        let ast = bound("x");
        let mut frame = Frame::new(1);
        let projection = projection(8, 4);
        let mut dots = DotBuffer::from_cells(8, 4).expect("dots");
        let stats = sample_explicit(&ast, &mut frame, 0, &projection, 1, &mut dots);
        assert_eq!(
            stats.evaluations,
            2 * usize::try_from(projection.dots_w).expect("width")
                * usize::try_from(super::OVERSAMPLE).expect("oversample")
        );
        assert!(stats.segments > 0);
        let (dx, dy) = projection.to_dot(0.5, 0.5);
        assert_eq!(dots.get(dx, dy), 1);
    }

    #[test]
    fn restricted_function_strokes_only_the_segment_including_its_endpoints() {
        let compiled = crate::model::Expression::new(1, "h(p)=p[2,5]")
            .compiled
            .expect("function");
        let vp = Viewport::new(0.0, 8.0, 0.0, 8.0).expect("viewport");
        let projection = Projection::new(vp, 80, 80).expect("grid");
        let mut dots = DotBuffer::new(80, 80).expect("dots");
        let stats = sample_explicit(
            &compiled.ast,
            &mut compiled.frame(),
            0,
            &projection,
            1,
            &mut dots,
        );
        assert!(stats.segments > 0);
        assert_eq!(dots.get(20, 60), 1);
        assert_eq!(dots.get(50, 30), 1);
        for x in (0..20).chain(51..80) {
            assert!((0..80).all(|y| dots.get(x, y) == EMPTY));
        }
    }

    #[test]
    fn domain_gaps_stay_empty() {
        let ast = bound("sqrt(x)");
        let mut frame = Frame::new(1);
        let projection = projection(16, 8);
        let mut dots = DotBuffer::from_cells(16, 8).expect("dots");
        let _ = sample_explicit(&ast, &mut frame, 0, &projection, 1, &mut dots);
        for y in 0..i32::try_from(projection.dots_h).expect("height") {
            assert_eq!(dots.get(0, y), EMPTY, "row {y} should be empty");
        }
        assert!(
            (0..i32::try_from(projection.dots_h).expect("height")).any(|y| dots
                .get(i32::try_from(projection.dots_w).expect("width") / 2, y)
                != EMPTY)
        );
    }

    #[test]
    fn poles_do_not_draw_a_vertical_line() {
        let ast = bound("1/x");
        let mut frame = Frame::new(1);
        let projection = projection(32, 16);
        let mut dots = DotBuffer::from_cells(32, 16).expect("dots");
        let _ = sample_explicit(&ast, &mut frame, 0, &projection, 1, &mut dots);
        let (dx, _) = projection.to_dot(0.0, 0.0);
        for y in 0..i32::try_from(projection.dots_h).expect("height") {
            assert_eq!(dots.get(dx, y), EMPTY, "pole column at row {y}");
        }
    }

    #[test]
    fn tangent_branches_reach_both_edges_without_crossing_a_pole() {
        let ast = bound("tan(x)");
        let mut frame = Frame::new(1);
        for (radius, height, shift) in [
            (15.625, 40.015, 0.0),
            (30.0, 80.0, 0.173),
            (60.0, 160.0, -0.1),
        ] {
            let vp =
                Viewport::new(shift - radius, shift + radius, -height, height).expect("viewport");
            let p = Projection::from_cells(vp, 64, 82).expect("projection");
            let mut dots = DotBuffer::from_cells(64, 82).expect("dots");
            let stats = sample_explicit(&ast, &mut frame, 0, &p, 1, &mut dots);
            assert!(stats.evaluations <= 128 * 4 * (1 + usize::from(super::MAX_PROBES_PER_SPAN)));
            for k in -19..19 {
                let pole = (f64::from(k) + 0.5) * core::f64::consts::PI;
                let (col, centre) = p.to_dot(pole, 0.0);
                if !(1..126).contains(&col) {
                    continue;
                }
                for row in [0, 327] {
                    assert!(
                        (col - 1..=col + 1).any(|x| dots.get(x, row) == 1),
                        "truncated branch at pole {pole}, row {row}, radius {radius}"
                    );
                }
                if radius <= 30.0 {
                    for x in col..=col + 1 {
                        assert_eq!(dots.get(x, centre), EMPTY, "false bridge at {pole}");
                    }
                }
            }
        }
    }

    #[test]
    fn steep_continuous_lines_still_cross_the_viewport() {
        let ast = bound("10000*x");
        let p = projection(32, 16);
        let mut dots = DotBuffer::from_cells(32, 16).expect("dots");
        let _ = sample_explicit(&ast, &mut Frame::new(1), 0, &p, 1, &mut dots);
        for y in 0..64 {
            assert_eq!(dots.get(32, y), 1, "missing row {y}");
        }
    }

    #[test]
    fn undefined_functions_produce_no_segments() {
        let ast = bound("sqrt(-1)");
        let mut frame = Frame::new(1);
        let projection = projection(8, 4);
        let mut dots = DotBuffer::from_cells(8, 4).expect("dots");
        let stats = sample_explicit(&ast, &mut frame, 0, &projection, 1, &mut dots);
        assert_eq!(stats.segments, 0);
        assert_eq!(stats.evaluations, 2 * 16 * 2);
    }

    #[test]
    fn mismatched_buffers_are_ignored() {
        let ast = bound("x");
        let mut frame = Frame::new(1);
        let projection = projection(8, 4);
        let mut dots = DotBuffer::from_cells(4, 2).expect("dots");
        assert_eq!(
            sample_explicit(&ast, &mut frame, 0, &projection, 1, &mut dots),
            SampleStats::default()
        );
    }
}
