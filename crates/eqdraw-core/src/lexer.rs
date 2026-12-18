//! borrowed tokens with byte spans

use crate::error::{ParseError, ParseErrorKind};
use crate::span::Span;
use crate::token::{Token, TokenKind};

pub(crate) fn compact_x_product(name: &str) -> bool {
    match name.as_bytes() {
        [b'a'..=b'z', b'x'] => true,
        [b'a'..=b'z', b'_', digits @ .., b'x'] => {
            !digits.is_empty() && digits.iter().all(u8::is_ascii_digit)
        }
        _ => false,
    }
}

/// streaming lexer.
#[derive(Clone, Debug)]
pub struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    pending: Option<Token<'a>>,
}

impl<'a> Lexer<'a> {
    /// creates a lexer over `src`.
    #[must_use]
    pub const fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            pending: None,
        }
    }

    /// returns the remaining, not yet lexed source.
    #[must_use]
    pub fn remainder(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or_default()
    }

    fn peek_char(&self) -> Option<(usize, char)> {
        self.src
            .get(self.pos..)?
            .char_indices()
            .next()
            .map(|(i, c)| (self.pos + i, c))
    }

    fn bump(&mut self, ch: char) {
        self.pos += ch.len_utf8();
    }

    fn skip_trivia(&mut self) {
        loop {
            let Some((_, ch)) = self.peek_char() else {
                return;
            };
            if ch.is_whitespace() {
                self.bump(ch);
                continue;
            }
            if ch == '#' {
                while let Some((_, c)) = self.peek_char() {
                    if c == '\n' {
                        break;
                    }
                    self.bump(c);
                }
                continue;
            }
            return;
        }
    }

    fn number(&mut self) -> Result<Token<'a>, ParseError> {
        let start = self.pos;
        let mut seen_dot = false;
        while let Some((_, ch)) = self.peek_char() {
            if ch.is_ascii_digit() {
                self.bump(ch);
            } else if ch == '.' && !seen_dot {
                seen_dot = true;
                self.bump(ch);
            } else {
                break;
            }
        }
        if let Some((idx, ch)) = self.peek_char()
            && (ch == 'e' || ch == 'E')
        {
            let save = self.pos;
            self.bump(ch);
            if let Some((_, sign)) = self.peek_char()
                && (sign == '+' || sign == '-')
            {
                self.bump(sign);
            }
            let digits_start = self.pos;
            while let Some((_, d)) = self.peek_char()
                && d.is_ascii_digit()
            {
                self.bump(d);
            }
            if self.pos == digits_start {
                self.pos = save;
                let _ = idx;
            }
        }
        let text = self.src.get(start..self.pos).unwrap_or_default();
        let span = Span::new(start, self.pos);
        let value: f64 = text
            .parse()
            .map_err(|_| ParseError::new(span, ParseErrorKind::NumberOutOfRange))?;
        Ok(Token {
            kind: TokenKind::Number(value),
            text,
            span,
        })
    }

    fn ident(&mut self) -> Token<'a> {
        let start = self.pos;
        while let Some((_, ch)) = self.peek_char() {
            if ch.is_alphabetic() || ch.is_ascii_digit() || ch == '_' {
                self.bump(ch);
            } else {
                break;
            }
        }
        let text = self.src.get(start..self.pos).unwrap_or_default();
        Token {
            kind: TokenKind::Ident,
            text,
            span: Span::new(start, self.pos),
        }
    }

    fn two_char(&mut self, second: char, kind: TokenKind) -> Option<Token<'a>> {
        let start = self.pos;
        let mut chars = self.src.get(start..)?.char_indices();
        chars.next()?;
        if let Some((i, c)) = chars.next()
            && c == second
        {
            self.pos = start + i + c.len_utf8();
            let text = self.src.get(start..self.pos).unwrap_or_default();
            return Some(Token {
                kind,
                text,
                span: Span::new(start, self.pos),
            });
        }
        None
    }

    fn single(&mut self, ch: char, kind: TokenKind) -> Token<'a> {
        let start = self.pos;
        self.bump(ch);
        Token {
            kind,
            text: self.src.get(start..self.pos).unwrap_or_default(),
            span: Span::new(start, self.pos),
        }
    }

    /// produces the next token, or `None` at end of input.
    pub fn next_token(&mut self) -> Option<Result<Token<'a>, ParseError>> {
        if let Some(token) = self.pending.take() {
            return Some(Ok(token));
        }
        self.skip_trivia();
        let (start, ch) = self.peek_char()?;
        match ch {
            '0'..='9' | '.' => Some(self.number()),
            c if c.is_alphabetic() || c == '_' => {
                let token = self.ident();
                if compact_x_product(token.text) {
                    self.pos -= 1;
                    return Some(Ok(Token {
                        text: &self.src[start..self.pos],
                        span: Span::new(start, self.pos),
                        ..token
                    }));
                }
                Some(Ok(token))
            }
            '+' => Some(Ok(self.single(ch, TokenKind::Plus))),
            '-' | '\u{2212}' | '\u{2013}' => Some(Ok(self.single(ch, TokenKind::Minus))),
            '*' | '\u{00d7}' | '\u{00b7}' => Some(Ok(self.single(ch, TokenKind::Star))),
            '/' | '\u{00f7}' => Some(Ok(self.single(ch, TokenKind::Slash))),
            '^' => Some(Ok(self.single(ch, TokenKind::Caret))),
            '(' => Some(Ok(self.single(ch, TokenKind::LParen))),
            ')' => Some(Ok(self.single(ch, TokenKind::RParen))),
            '|' => Some(Ok(self.single(ch, TokenKind::Bar))),
            ',' => Some(Ok(self.single(ch, TokenKind::Comma))),
            '=' => Some(Ok(self
                .two_char('=', TokenKind::Equals)
                .unwrap_or_else(|| self.single(ch, TokenKind::Equals)))),
            '<' => Some(Ok(self
                .two_char('=', TokenKind::Le)
                .unwrap_or_else(|| self.single(ch, TokenKind::Lt)))),
            '>' => Some(Ok(self
                .two_char('=', TokenKind::Ge)
                .unwrap_or_else(|| self.single(ch, TokenKind::Gt)))),
            '!' => Some(Ok(self
                .two_char('=', TokenKind::Ne)
                .unwrap_or_else(|| self.single(ch, TokenKind::Bang)))),
            '\u{2264}' => Some(Ok(self.single(ch, TokenKind::Le))),
            '\u{2265}' => Some(Ok(self.single(ch, TokenKind::Ge))),
            '\u{2260}' => Some(Ok(self.single(ch, TokenKind::Ne))),
            '\u{00b2}' => {
                let span = Span::new(start, start + ch.len_utf8());
                self.bump(ch);
                let caret = Token {
                    kind: TokenKind::Caret,
                    text: "^",
                    span,
                };
                self.pending = Some(Token {
                    kind: TokenKind::Number(2.0),
                    text: "2",
                    span,
                });
                Some(Ok(caret))
            }
            '\u{00b3}' => {
                let span = Span::new(start, start + ch.len_utf8());
                self.bump(ch);
                let caret = Token {
                    kind: TokenKind::Caret,
                    text: "^",
                    span,
                };
                self.pending = Some(Token {
                    kind: TokenKind::Number(3.0),
                    text: "3",
                    span,
                });
                Some(Ok(caret))
            }
            '\u{221a}' => Some(Ok(self.single(ch, TokenKind::Ident))),
            other => Some(Err(ParseError::new(
                Span::new(start, start + other.len_utf8()),
                ParseErrorKind::BadCharacter(other),
            ))),
        }
    }

    /// collects every token, ending with [`TokenKind::Eof`].
    pub fn tokenize(mut self) -> Result<Vec<Token<'a>>, ParseError> {
        let mut out = Vec::with_capacity(16);
        while let Some(token) = self.next_token() {
            out.push(token?);
        }
        let end = self.src.len();
        out.push(Token {
            kind: TokenKind::Eof,
            text: "",
            span: Span::new(end, end),
        });
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::Lexer;
    use crate::token::TokenKind;

    fn kinds(src: &str) -> Vec<TokenKind> {
        Lexer::new(src)
            .tokenize()
            .expect("lexes")
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn lexes_numbers_with_exponents() {
        assert_eq!(
            kinds("1.5e-3"),
            vec![TokenKind::Number(0.0015), TokenKind::Eof]
        );
    }

    #[test]
    fn a_trailing_e_is_the_constant_e() {
        let tokens = kinds("2e");
        assert_eq!(
            tokens,
            vec![TokenKind::Number(2.0), TokenKind::Ident, TokenKind::Eof]
        );
    }

    #[test]
    fn lexes_operators_and_comparisons() {
        assert_eq!(
            kinds("<= >= != ="),
            vec![
                TokenKind::Le,
                TokenKind::Ge,
                TokenKind::Ne,
                TokenKind::Equals,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn superscript_two_expands_to_caret_two() {
        assert_eq!(
            kinds("x\u{00b2}"),
            vec![
                TokenKind::Ident,
                TokenKind::Caret,
                TokenKind::Number(2.0),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn rejects_unknown_characters() {
        let err = Lexer::new("1 @ 2").tokenize().expect_err("must fail");
        assert_eq!(err.span, crate::span::Span::new(2, 3));
    }

    #[test]
    fn identifiers_keep_their_source_slice() {
        let tokens = Lexer::new("sin(theta)").tokenize().expect("lexes");
        assert_eq!(tokens[0].text, "sin");
        assert_eq!(tokens[2].text, "theta");
    }
}
