use crate::span::Span;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TokenKind {
    Number(f64),
    Ident,
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Bar,
    Comma,
    Equals,
    Lt,
    Le,
    Gt,
    Ge,
    Ne,
    Bang,
    Eof,
}

impl TokenKind {
    #[must_use]
    pub const fn ends_primary(self) -> bool {
        matches!(
            self,
            Self::Number(_) | Self::Ident | Self::RParen | Self::Bar
        )
    }

    #[must_use]
    pub const fn starts_implicit(self) -> bool {
        matches!(self, Self::Ident | Self::LParen | Self::Bar)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: TokenKind,
    pub text: &'a str,
    pub span: Span,
}

impl Token<'_> {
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
