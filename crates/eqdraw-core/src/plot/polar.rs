use std::ops::RangeInclusive;

use super::raster::BRAILLE_BITS;
use super::{DotBuffer, Glyph, Grid, Ink, Projection};
use crate::Frame;
use crate::model::{AngleMode, Compiled};

pub(super) fn draw_grid(grid: &mut Grid, p: &Projection, step: f64) {
    let sin60 = core::f64::consts::FRAC_PI_3.sin();
    let tolerance = 0.55 * p.x_per_dot.max(p.y_per_dot);
    for row in 0..i32::from(grid.rows()) {
        for col in 0..i32::from(grid.cols()) {
            let mut bits = 0;
            for (dy, line) in (0..4).zip(BRAILLE_BITS) {
                for (dx, bit) in (0..2).zip(line) {
                    let (x, y) = p.to_math(2 * col + dx, 4 * row + dy);
                    let (x, y) = (x.abs(), y.abs());
                    let r = x.hypot(y);
                    let ring = (r - (r / step).round() * step).abs();
                    let spoke = (sin60 * x - 0.5 * y).abs().min((sin60 * y - 0.5 * x).abs());
                    if ring <= tolerance || spoke <= tolerance {
                        bits |= bit;
                    }
                }
            }
            if bits != 0
                && let Some(ch) = char::from_u32(0x2800 + u32::from(bits))
            {
                grid.put(col, row, Glyph::new(ch, Ink::GridMajor));
            }
        }
    }
}

/// sample a radial curve over a radian interval
pub fn sample_polar(
    curve: &Compiled,
    frame: &mut Frame,
    domain: RangeInclusive<f64>,
    p: &Projection,
    series: u8,
    dots: &mut DotBuffer,
) -> bool {
    let steps = p.dots_w.max(p.dots_h).saturating_mul(4).clamp(512, 32768);
    let mut previous: Option<(f64, f64)> = None;
    let mut drawn = false;
    for i in 0..=steps {
        let theta =
            domain.start() + (domain.end() - domain.start()) * f64::from(i) / f64::from(steps);
        let arg = match frame.angle {
            AngleMode::Degrees => theta.to_degrees(),
            AngleMode::Radians => theta,
        };
        let r = curve.eval_at(frame, arg);
        let (sin, cos) = theta.sin_cos();
        let (x, y) = p.to_dot_f(r * cos, r * sin);
        if !x.is_finite() || !y.is_finite() {
            previous = None;
            continue;
        }
        if let Some((u, v)) = previous
            && (x - u).abs().max((y - v).abs()) < 16.0
        {
            dots.line(u, v, x, y, series);
            drawn = true;
        }
        previous = Some((x, y));
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;
    use crate::plot::Viewport;

    #[test]
    fn polar_angle_unit_keeps_the_same_circle() {
        assert_eq!(check_circle(), Some(()));
    }

    fn check_circle() -> Option<()> {
        let mut doc = Document::default();
        doc.add("r=2*sin(theta)")?;
        let curve = doc.expressions.first()?.compiled.as_ref()?;
        let mut frame = curve.frame();
        let p = Projection::from_cells(Viewport::new(-3.0, 3.0, -3.0, 3.0)?, 60, 30)?;
        for angle in [AngleMode::Radians, AngleMode::Degrees] {
            frame.angle = angle;
            let mut dots = DotBuffer::from_cells(60, 30)?;
            assert!(sample_polar(
                curve,
                &mut frame,
                0.0..=core::f64::consts::TAU,
                &p,
                1,
                &mut dots
            ));
            for (x, y) in [(0., 0.), (0., 2.), (1., 1.), (-1., 1.)] {
                let (u, v) = p.to_dot(x, y);
                assert!((-1..=1).any(|dx| (-1..=1).any(|dy| dots.get(u + dx, v + dy) == 1)));
            }
        }
        Some(())
    }
}
