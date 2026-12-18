//! byte spans into the original expression source

use core::fmt;

/// a half-open byte range `[start, end)` into the expression source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// first byte offset.
    pub start: usize,
    /// one past the last byte offset.
    pub end: usize,
}

impl Span {
    /// creates a span from a start and end byte offset.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// creates an empty span at `offset`.
    #[must_use]
    pub const fn empty(offset: usize) -> Self {
        Self {
            start: offset,
            end: offset,
        }
    }

    /// returns the smallest span covering both inputs.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    /// returns the number of bytes covered.
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// returns `true` when the span contains no bytes.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::Span;

    #[test]
    fn union_covers_both_operands() {
        let a = Span::new(3, 5);
        let b = Span::new(1, 4);
        assert_eq!(a.union(b), Span::new(1, 5));
    }

    #[test]
    fn empty_span_has_zero_len() {
        assert!(Span::empty(7).is_empty());
        assert_eq!(Span::new(2, 9).len(), 7);
    }
}
