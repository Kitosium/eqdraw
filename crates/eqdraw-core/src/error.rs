//! parse and evaluation diagnostics

use core::fmt;

use crate::span::Span;

/// what went wrong while lexing or parsing an expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// the token stream ended where a construct was still open.
    UnexpectedEnd {
        /// human-readable description of what was expected.
        expected: &'static str,
    },
    /// a token was found where another was required.
    UnexpectedToken {
        /// human-readable description of what was expected.
        expected: &'static str,
        /// the offending token text.
        found: String,
    },
    /// a numeric literal could not be represented as `f64`.
    NumberOutOfRange,
    /// the expression nests deeper than the configured limit.
    TooDeep,
    /// the expression has more nodes than the configured limit.
    TooManyNodes,
    /// the source contained no tokens.
    Empty,
    /// a function name was not found in the builtin registry.
    UnknownFunction(String),
    /// a builtin was called with the wrong number of arguments.
    WrongArity {
        /// the function name.
        name: String,
        /// expected argument count.
        expected: u8,
        /// received argument count.
        found: u8,
    },
    /// a character is not valid in an expression.
    BadCharacter(char),
    /// a definition target was malformed, for example `f(1)=`.
    BadDefinition(String),
}

/// a parse failure with the byte span that caused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// location in the original source.
    pub span: Span,
    /// classification and message payload.
    pub kind: ParseErrorKind,
}

impl ParseError {
    /// creates a new parse error.
    #[must_use]
    pub const fn new(span: Span, kind: ParseErrorKind) -> Self {
        Self { span, kind }
    }

    /// short recovery hint for the expression editor.
    #[must_use]
    pub fn hint(&self) -> &'static str {
        match &self.kind {
            ParseErrorKind::UnexpectedEnd { expected: "')'" } => "close the parenthesis",
            ParseErrorKind::UnexpectedEnd { expected: "']'" } => "close the range with ]",
            ParseErrorKind::UnknownFunction(_) => "check spelling or define f(x)",
            ParseErrorKind::WrongArity { .. } => "separate arguments with ,",
            ParseErrorKind::BadDefinition(reason)
                if reason.contains("bound")
                    || reason.contains("step")
                    || reason.contains("min") =>
            {
                "try a=0, [0; 2*pi]"
            }
            ParseErrorKind::BadDefinition(reason) if reason.contains("unknown point") => {
                "define A(x; y) first"
            }
            ParseErrorKind::TooDeep | ParseErrorKind::TooManyNodes => {
                "split into smaller expressions"
            }
            ParseErrorKind::NumberOutOfRange => "use a smaller number",
            ParseErrorKind::Empty | ParseErrorKind::UnexpectedEnd { .. } => {
                "add a value or expression"
            }
            _ => "press enter to edit",
        }
    }

    /// message, source and caret under the offending characters.
    #[must_use]
    pub fn render(&self, source: &str) -> String {
        let mut out = String::with_capacity(source.len() + 64);
        out.push_str(&self.to_string());
        out.push('\n');
        out.push_str(source);
        out.push('\n');
        let mut width = 0;
        for (index, ch) in source.char_indices() {
            if index < self.span.start {
                out.push(if ch == '\t' { '\t' } else { ' ' });
            } else if index < self.span.end {
                width += 1;
            } else {
                break;
            }
        }
        let width = width.max(1);
        for _ in 0..width {
            out.push('^');
        }
        out
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ParseErrorKind::UnexpectedEnd { expected } => {
                write!(f, "expected {expected} at end")
            }
            ParseErrorKind::UnexpectedToken { expected, found } => {
                write!(f, "expected {expected}, found `{found}`")
            }
            ParseErrorKind::NumberOutOfRange => f.write_str("number out of range"),
            ParseErrorKind::TooDeep => f.write_str("expression nests too deeply"),
            ParseErrorKind::TooManyNodes => f.write_str("expression is too large"),
            ParseErrorKind::Empty => f.write_str("expression is empty"),
            ParseErrorKind::UnknownFunction(name) => write!(f, "unknown function `{name}`"),
            ParseErrorKind::WrongArity {
                name,
                expected,
                found,
            } => {
                write!(f, "`{name}` takes {expected} argument(s), got {found}")
            }
            ParseErrorKind::BadCharacter(ch) => write!(f, "unexpected character `{ch}`"),
            ParseErrorKind::BadDefinition(msg) => f.write_str(msg),
        }
    }
}

impl core::error::Error for ParseError {}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{ParseError, ParseErrorKind};
    use crate::span::Span;

    #[test]
    fn renders_caret_under_the_offending_span() {
        let err = ParseError::new(
            Span::new(4, 5),
            ParseErrorKind::UnexpectedEnd { expected: "')'" },
        );
        let rendered = err.render("y=sin(x");
        let mut lines = rendered.lines();
        assert_eq!(lines.next(), Some("expected ')' at end"));
        assert!(err.render("π +π").ends_with("   ^"));
        assert_eq!(lines.next(), Some("y=sin(x"));
        assert_eq!(lines.next(), Some("    ^"));
    }

    #[test]
    fn error_messages_start_lowercase() {
        let err = ParseError::new(Span::empty(0), ParseErrorKind::Empty);
        let msg = err.to_string();
        assert!(msg.starts_with(char::is_lowercase), "{msg}");
        assert!(!msg.ends_with('.'), "{msg}");
    }
}
