//! token definitions produced by the lexer

use crate::span::Span;

/// lexical category of a token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TokenKind {
    /// numeric literal, already parsed.
    Number(f64),
    /// identifier, keyword or constant name. The text lives in [`Token::text`].
    Ident,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `^`
    Caret,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `|`
    Bar,
    /// `,`
    Comma,
    /// `=` or `==`
    Equals,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `!=`
    Ne,
    /// `!` postfix factorial
    Bang,
    /// end of input.
    Eof,
}

impl TokenKind {
    /// returns `true` when the token can end a primary expression.
    #[must_use]
    pub const fn ends_primary(self) -> bool {
        matches!(
            self,
            Self::Number(_) | Self::Ident | Self::RParen | Self::Bar
        )
    }

    /// returns `true` when the token can begin an implicit multiplication.
    #[must_use]
    pub const fn starts_implicit(self) -> bool {
        matches!(self, Self::Ident | Self::LParen | Self::Bar)
    }
}

/// a token together with its source text and byte span.
#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    /// lexical category.
    pub kind: TokenKind,
    /// exact source slice the token was produced from.
    pub text: &'a str,
    /// byte range in the original source.
    pub span: Span,
}

impl Token<'_> {
    /// returns the token text, or a static placeholder for synthetic tokens.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self.kind {
            TokenKind::Number(_) => "number",
            TokenKind::Ident => "identifier",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Caret => "^",
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::Bar => "|",
            TokenKind::Comma => ",",
            TokenKind::Equals => "=",
            TokenKind::Lt => "<",
            TokenKind::Le => "<=",
            TokenKind::Gt => ">",
            TokenKind::Ge => ">=",
            TokenKind::Ne => "!=",
            TokenKind::Bang => "!",
            TokenKind::Eof => "end of input",
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::TokenKind;

    #[test]
    fn closing_parenthesis_ends_a_primary() {
        assert!(TokenKind::RParen.ends_primary());
        assert!(!TokenKind::Plus.ends_primary());
    }

    #[test]
    fn identifiers_and_parens_start_implicit_multiplication() {
        assert!(TokenKind::Ident.starts_implicit());
        assert!(TokenKind::LParen.starts_implicit());
        assert!(!TokenKind::Number(2.0).starts_implicit());
    }
}
