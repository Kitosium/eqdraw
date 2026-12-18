//! tick spacing and tick label formatting

/// maximum number of ticks produced for one axis.
pub const MAX_TICKS: usize = 4096;

/// choose a 1-2-5 step for `span` with `min_gap` cells between labels
/// return `None` for an empty or degenerate axis
#[must_use]
pub fn nice_step(span: f64, cells: u32, min_gap: f64) -> Option<f64> {
    if !(span.is_finite() && span > 0.0) || cells == 0 {
        return None;
    }
    let min_gap = if min_gap.is_finite() && min_gap > 0.0 {
        min_gap
    } else {
        8.0
    };
    let slots = f64::from(cells) / min_gap;
    let raw = span / slots;
    if !(raw.is_finite() && raw > 0.0) {
        return None;
    }
    let magnitude = 10.0_f64.powf(raw.log10().floor());
    if !(magnitude.is_finite() && magnitude > 0.0) {
        return None;
    }
    for multiple in [1.0, 2.0, 5.0, 10.0] {
        let step = multiple * magnitude;
        if step >= raw {
            return Some(step);
        }
    }
    Some(10.0 * magnitude)
}

/// iterator over the multiples of `step` inside `[min, max]`.
#[derive(Clone, Debug)]
pub struct Ticks {
    step: f64,
    index: f64,
    max: f64,
    remaining: usize,
}

impl Iterator for Ticks {
    type Item = f64;

    fn next(&mut self) -> Option<f64> {
        if self.remaining == 0 {
            return None;
        }
        let value = self.index * self.step;
        self.index += 1.0;
        self.remaining -= 1;
        if value > self.max + self.step * 1e-9 {
            return None;
        }
        Some(value)
    }
}

/// returns every multiple of `step` in `[min, max]`, zero included.
#[must_use]
pub fn ticks(min: f64, max: f64, step: f64) -> Ticks {
    if !(step.is_finite() && step > 0.0) || !(min.is_finite() && max.is_finite()) || min > max {
        return Ticks {
            step: 1.0,
            index: 0.0,
            max: -1.0,
            remaining: 0,
        };
    }
    let first = (min / step).ceil();
    Ticks {
        step,
        index: first,
        max,
        remaining: MAX_TICKS,
    }
}

/// formats a tick value for an axis label.
#[must_use]
pub fn format_tick(value: f64) -> String {
    if !value.is_finite() {
        return String::from("NaN");
    }
    if value == 0.0 {
        return String::from("0");
    }
    let magnitude = value.abs();
    if (1e-4..1e5).contains(&magnitude) {
        let precision = (14.0 - magnitude.log10().floor()) as usize;
        let mut out = format!("{value:.precision$}");
        let end = out.trim_end_matches('0').trim_end_matches('.').len();
        out.truncate(end);
        out
    } else {
        format!("{value:.3e}")
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{format_tick, nice_step, ticks};

    #[test]
    fn nice_step_uses_one_two_five() {
        let cases = [
            (20.0, 80, 2.0),
            (9.0, 80, 1.0),
            (1.0, 80, 0.1),
            (3.0, 80, 0.5),
        ];
        for (span, cells, expected) in cases {
            let step = nice_step(span, cells, 8.0).expect("step");
            assert!((step - expected).abs() < 1e-12, "span={span} got {step}");
        }
    }

    #[test]
    fn nice_step_rejects_degenerate_input() {
        assert!(nice_step(0.0, 80, 8.0).is_none());
        assert!(nice_step(f64::NAN, 80, 8.0).is_none());
        assert!(nice_step(1.0, 0, 8.0).is_none());
    }

    #[test]
    fn ticks_are_multiples_inside_the_range() {
        let values: Vec<f64> = ticks(-2.0, 2.0, 1.0).collect();
        assert_eq!(values, vec![-2.0, -1.0, 0.0, 1.0, 2.0]);
    }

    #[test]
    fn ticks_handle_fractional_steps() {
        let values: Vec<f64> = ticks(0.0, 1.0, 0.25).collect();
        assert_eq!(values, vec![0.0, 0.25, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn ticks_are_bounded() {
        assert_eq!(ticks(0.0, 1.0, 1e-12).count(), super::MAX_TICKS);
    }

    #[test]
    fn negative_zero_renders_as_zero() {
        assert_eq!(format_tick(-0.0), "0");
    }

    #[test]
    fn short_numbers_use_plain_decimal() {
        assert_eq!(format_tick(2.5), "2.5");
        assert_eq!(format_tick(-12.0), "-12");
    }

    #[test]
    fn fractional_tick_labels_hide_rounding_noise() {
        let labels: Vec<_> = ticks(-0.7, 0.7, 0.2).map(format_tick).collect();
        assert_eq!(labels, ["-0.6", "-0.4", "-0.2", "0", "0.2", "0.4", "0.6"]);
        assert_eq!(format_tick(0.1 + 0.2), "0.3");
        assert_eq!(format_tick(120.0), "120");
        assert_eq!(format_tick(0.000123456789), "0.000123456789");
    }

    #[test]
    fn huge_and_tiny_numbers_use_exponent_notation() {
        assert_eq!(format_tick(1.5e6), "1.500e6");
        assert_eq!(format_tick(1.0e-6), "1.000e-6");
    }
}
