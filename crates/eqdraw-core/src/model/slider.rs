//! slider bounds and step arithmetic

/// the finite range of a slider, with an optional discrete increment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderRange {
    min: f64,
    max: f64,
    step: Option<f64>,
}

impl SliderRange {
    /// validates bounds and an optional positive step.
    #[must_use]
    pub fn new(min: f64, max: f64, step: Option<f64>) -> Option<Self> {
        (min.is_finite()
            && max.is_finite()
            && min < max
            && (max - min).is_finite()
            && step.is_none_or(|step| step.is_finite() && step > 0.0))
        .then_some(Self { min, max, step })
    }

    /// parse finite constant expressions separated by commas or semicolons.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::checked(text).ok()
    }

    pub(super) fn checked(text: &str) -> Result<Self, &'static str> {
        use crate::parser::{constant, range_parts};
        let mut parts = range_parts(text);
        let min = constant(parts.next().unwrap_or_default()).map_err(|_| "invalid lower bound")?;
        let max = constant(parts.next().ok_or("missing upper bound")?)
            .map_err(|_| "invalid upper bound")?;
        let step = parts
            .next()
            .map(constant)
            .transpose()
            .map_err(|_| "invalid slider step")?;
        if parts.next().is_some() {
            return Err("expected [min; max; step]");
        }
        if step.is_some_and(|v| v <= 0.0) {
            return Err("step must be positive");
        }
        if min >= max {
            return Err("min must be less than max");
        }
        Self::new(min, max, step).ok_or("range is too large")
    }

    /// returns the lower bound, upper bound and optional step.
    #[must_use]
    pub const fn parts(self) -> (f64, f64, Option<f64>) {
        (self.min, self.max, self.step)
    }

    /// returns the position of a value, clamped between 0 and 1.
    #[must_use]
    pub fn fraction(self, value: f64) -> f64 {
        (value.clamp(self.min, self.max) - self.min) / (self.max - self.min)
    }

    /// maps a position to the nearest allowed value, including both endpoints.
    #[must_use]
    pub fn at(self, fraction: f64) -> f64 {
        if fraction <= 0.0 {
            return self.min;
        }
        if fraction >= 1.0 {
            return self.max;
        }
        let span = self.max - self.min;
        let offset = fraction * span;
        let offset = self.effective_step().map_or(offset, |step| {
            let snapped = ((offset / step).round() * step).min(span);
            if span - offset < (snapped - offset).abs() {
                span
            } else {
                snapped
            }
        });
        (self.min + offset).clamp(self.min, self.max)
    }

    /// moves to the next/previous step, or by 1% for a continuous slider.
    #[must_use]
    pub fn nudge(self, value: f64, forward: bool) -> f64 {
        let fraction = self.fraction(value);
        let span = self.max - self.min;
        let Some(step) = self.effective_step() else {
            return self.at(fraction + if forward { 0.01 } else { -0.01 });
        };
        let index = fraction * span / step;
        let nearest = index.round();
        let index = if (index - nearest).abs() <= (index.abs() * 1e-14).min(1e-5) {
            nearest
        } else {
            index
        };
        let next = if forward {
            index.floor() + 1.0
        } else {
            index.ceil() - 1.0
        };
        self.at((next * step) / span)
    }

    fn effective_step(self) -> Option<f64> {
        let span = self.max - self.min;
        self.step.filter(|&step| step >= span * f64::EPSILON)
    }
}

#[cfg(test)]
mod tests {
    use super::SliderRange;

    #[test]
    fn accepts_constant_expressions_but_not_free_variables() {
        use core::f64::consts::{PI, SQRT_2, TAU};
        assert_eq!(
            SliderRange::parse("0; 2*pi"),
            SliderRange::new(0.0, TAU, None)
        );
        assert_eq!(
            SliderRange::parse("-sqrt(2); max(π, 1); pi/4"),
            SliderRange::new(-SQRT_2, PI, Some(PI / 4.0))
        );
        for text in ["0; x", "1; 1/0", "0; sqrt(-1)", "1; 2; -pi"] {
            assert!(SliderRange::parse(text).is_none());
        }
    }

    #[test]
    fn reaches_both_endpoints_even_when_step_does_not_divide_the_span() {
        let Some(range) = SliderRange::parse("-2, 3, 2") else {
            panic!("invalid test range");
        };
        assert_eq!(range.at(0.0), -2.0);
        assert_eq!(range.at(1.0), 3.0);
        assert_eq!(range.at(0.92), 3.0);
        assert_eq!(range.nudge(3.0, false), 2.0);
        assert_eq!(range.nudge(2.0, true), 3.0);
    }

    #[test]
    fn rejects_invalid_ranges() {
        for text in [
            "1,0",
            "1,1",
            "1,Inf",
            "-1e308,1e308",
            "0,1,0",
            "0,1,-1",
            "0,1,,",
        ] {
            assert!(SliderRange::parse(text).is_none(), "{text}");
        }
    }
}
