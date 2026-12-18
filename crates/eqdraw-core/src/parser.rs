//! recursive-descent parser with a hard depth and node budget.

use crate::ast::{Ast, CmpOp, Domain, ExprKind, NodeId};
use crate::builtin;
use crate::error::{ParseError, ParseErrorKind};
use crate::lexer::Lexer;
use crate::span::Span;
use crate::token::{Token, TokenKind};

/// maximum nesting depth accepted by the parser.
pub const MAX_DEPTH: u16 = 256;
/// maximum number of AST nodes in a single expression.
pub const MAX_NODES: usize = 4096;

/// a parsed expression plus its symbol table.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    /// the arena.
    pub ast: Ast,
}

impl Parsed {
    /// returns the arena.
    #[must_use]
    pub const fn ast(&self) -> &Ast {
        &self.ast
    }

    /// returns a mutable arena, used by the binder.
    pub const fn ast_mut(&mut self) -> &mut Ast {
        &mut self.ast
    }
}

/// parses a complete expression.
pub fn parse(source: &str) -> Result<Parsed, ParseError> {
    parse_with(source, &[])
}

pub(crate) fn constant(text: &str) -> Result<f64, ParseError> {
    let ast = parse(text)?.ast;
    let value = crate::eval(&ast, &crate::Frame::new(0));
    if ast.vars().is_empty() && value.is_finite() {
        return Ok(value);
    }
    Err(ParseError::new(
        Span::new(0, text.len()),
        ParseErrorKind::BadDefinition("expected a finite constant".into()),
    ))
}

pub(crate) fn range_parts(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0_usize;
    text.split(move |ch| match ch {
        '(' => {
            depth += 1;
            false
        }
        ')' => {
            depth = depth.saturating_sub(1);
            false
        }
        ',' | ';' => depth == 0,
        _ => false,
    })
    .map(str::trim)
}

fn split_domain(source: &str) -> Result<(&str, Option<Domain>), ParseError> {
    let Some((body, suffix)) = source.split_once('[') else {
        return Ok((source, None));
    };
    let invalid = || {
        ParseError::new(
            Span::new(body.len(), source.len()),
            ParseErrorKind::BadDefinition("expected [min; max] with min < max".into()),
        )
    };
    let mut parts = range_parts(suffix.trim().strip_suffix(']').ok_or_else(invalid)?);
    let min = constant(parts.next().ok_or_else(invalid)?).map_err(|_| invalid())?;
    let max = constant(parts.next().ok_or_else(invalid)?).map_err(|_| invalid())?;
    if parts.next().is_some() || min >= max {
        return Err(invalid());
    }
    let body = body.trim_end();
    Ok((
        body.strip_suffix(',').unwrap_or(body).trim_end(),
        Some(Domain { min, max }),
    ))
}

pub(crate) fn parse_curve(
    source: &str,
    independent: &str,
    functions: &[Function<'_>],
) -> Result<Ast, ParseError> {
    let (body, domain) = split_domain(source)?;
    let mut ast = parse_with(body, functions)?.ast;
    if let Some(domain) = domain {
        let span = Span::new(0, source.len());
        let too_large = || ParseError::new(span, ParseErrorKind::TooManyNodes);
        let sym = ast.intern(independent);
        let input = ast
            .push(
                ExprKind::Var {
                    sym,
                    slot: crate::ast::UNBOUND,
                },
                span,
                MAX_NODES,
            )
            .ok_or_else(too_large)?;
        let root = ast
            .push(
                ExprKind::Restricted {
                    input,
                    body: ast.root(),
                    domain,
                },
                span,
                MAX_NODES,
            )
            .ok_or_else(too_large)?;
        ast.set_root(root);
    }
    Ok(ast)
}

#[derive(Clone, Copy)]
pub(crate) struct Function<'a> {
    pub name: &'a str,
    pub params: &'a [String],
    pub body: &'a str,
}

pub(crate) fn parse_with<'a>(
    source: &'a str,
    functions: &'a [Function<'a>],
) -> Result<Parsed, ParseError> {
    Ok(Parsed {
        ast: parse_into(Ast::new(), source, functions)?,
    })
}

pub(crate) fn parse_into<'a>(
    ast: Ast,
    source: &'a str,
    functions: &'a [Function<'a>],
) -> Result<Ast, ParseError> {
    let tokens = Lexer::new(source).tokenize()?;
    if tokens.len() <= 1 {
        return Err(ParseError::new(Span::empty(0), ParseErrorKind::Empty));
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        ast,
        depth: 0,
        bar_depth: 0,
        functions,
        params: &[],
        arguments: Vec::new(),
        active: Vec::new(),
        expansion_budget: MAX_NODES * 4,
    };
    let root = parser.expr()?;
    parser.ast.set_root(root);
    let eof = parser.peek();
    if eof.kind != TokenKind::Eof {
        return Err(parser.unexpected("end of input"));
    }
    if parser.expansion_budget < MAX_NODES * 4 {
        parser.ast.check_expansion(MAX_NODES, MAX_DEPTH)?;
    }
    Ok(parser.ast)
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    pos: usize,
    ast: Ast,
    depth: u16,
    bar_depth: usize,
    functions: &'a [Function<'a>],
    params: &'a [String],
    arguments: Vec<NodeId>,
    active: Vec<&'a str>,
    expansion_budget: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Token<'a> {
        self.tokens.get(self.pos).copied().unwrap_or(Token {
            kind: TokenKind::Eof,
            text: "",
            span: Span::empty(0),
        })
    }

    fn bump(&mut self) -> Token<'a> {
        let token = self.peek();
        self.pos += 1;
        token
    }

    fn unexpected(&self, expected: &'static str) -> ParseError {
        let token = self.peek();
        let kind = if token.kind == TokenKind::Eof {
            ParseErrorKind::UnexpectedEnd { expected }
        } else {
            ParseErrorKind::UnexpectedToken {
                expected,
                found: token.text.to_owned(),
            }
        };
        ParseError::new(token.span, kind)
    }

    fn expect(&mut self, kind: TokenKind, expected: &'static str) -> Result<Token<'a>, ParseError> {
        if self.peek().kind == kind {
            Ok(self.bump())
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn push(&mut self, kind: ExprKind, span: Span) -> Result<NodeId, ParseError> {
        self.ast
            .push(kind, span, MAX_NODES)
            .ok_or_else(|| ParseError::new(span, ParseErrorKind::TooManyNodes))
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > MAX_DEPTH {
            return Err(ParseError::new(self.peek().span, ParseErrorKind::TooDeep));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn expr(&mut self) -> Result<NodeId, ParseError> {
        self.enter()?;
        let result = self.or();
        self.leave();
        result
    }

    fn or(&mut self) -> Result<NodeId, ParseError> {
        let mut lhs = self.and()?;
        while self.is_keyword("or") {
            self.bump();
            let rhs = self.and()?;
            let span = self.span_of(lhs).union(self.span_of(rhs));
            lhs = self.push(ExprKind::Or(lhs, rhs), span)?;
        }
        Ok(lhs)
    }

    fn and(&mut self) -> Result<NodeId, ParseError> {
        let mut lhs = self.cmp()?;
        while self.is_keyword("and") {
            self.bump();
            let rhs = self.cmp()?;
            let span = self.span_of(lhs).union(self.span_of(rhs));
            lhs = self.push(ExprKind::And(lhs, rhs), span)?;
        }
        Ok(lhs)
    }

    fn cmp(&mut self) -> Result<NodeId, ParseError> {
        let lhs = self.sum()?;
        let op = match self.peek().kind {
            TokenKind::Equals => CmpOp::Eq,
            TokenKind::Ne => CmpOp::Ne,
            TokenKind::Lt => CmpOp::Lt,
            TokenKind::Le => CmpOp::Le,
            TokenKind::Gt => CmpOp::Gt,
            TokenKind::Ge => CmpOp::Ge,
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.sum()?;
        let span = self.span_of(lhs).union(self.span_of(rhs));
        self.push(ExprKind::Cmp(op, lhs, rhs), span)
    }

    fn sum(&mut self) -> Result<NodeId, ParseError> {
        let mut lhs = self.term()?;
        loop {
            let kind = match self.peek().kind {
                TokenKind::Plus => ExprKind::Add,
                TokenKind::Minus => ExprKind::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.term()?;
            let span = self.span_of(lhs).union(self.span_of(rhs));
            lhs = self.push(kind(lhs, rhs), span)?;
        }
        Ok(lhs)
    }

    fn term(&mut self) -> Result<NodeId, ParseError> {
        let mut lhs = self.unary()?;
        loop {
            let explicit: Option<fn(NodeId, NodeId) -> ExprKind> = match self.peek().kind {
                TokenKind::Star => Some(ExprKind::Mul),
                TokenKind::Slash => Some(ExprKind::Div),
                _ => None,
            };
            if let Some(kind) = explicit {
                self.bump();
                let rhs = self.unary()?;
                let span = self.span_of(lhs).union(self.span_of(rhs));
                lhs = self.push(kind(lhs, rhs), span)?;
                continue;
            }
            if self.starts_implicit() {
                let rhs = self.unary()?;
                let span = self.span_of(lhs).union(self.span_of(rhs));
                lhs = self.push(ExprKind::Mul(lhs, rhs), span)?;
                continue;
            }
            break;
        }
        Ok(lhs)
    }

    fn starts_implicit(&self) -> bool {
        let token = self.peek();
        if !token.kind.starts_implicit() {
            return false;
        }
        if token.kind == TokenKind::Bar {
            return self.bar_depth == 0;
        }
        !(self.is_keyword("and") || self.is_keyword("or"))
    }

    fn unary(&mut self) -> Result<NodeId, ParseError> {
        self.enter()?;
        let result = (|| match self.peek().kind {
            TokenKind::Minus => {
                let minus = self.bump();
                let operand = self.unary()?;
                let span = minus.span.union(self.span_of(operand));
                self.push(ExprKind::Neg(operand), span)
            }
            TokenKind::Plus => {
                self.bump();
                self.unary()
            }
            _ => self.power(),
        })();
        self.leave();
        result
    }

    fn power(&mut self) -> Result<NodeId, ParseError> {
        let base = self.postfix()?;
        if self.peek().kind == TokenKind::Caret {
            self.bump();
            let exponent = self.unary()?;
            let span = self.span_of(base).union(self.span_of(exponent));
            return self.push(ExprKind::Pow(base, exponent), span);
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<NodeId, ParseError> {
        let mut node = self.primary()?;
        while self.peek().kind == TokenKind::Bang {
            let bang = self.bump();
            let (id, arity) = builtin::lookup("fact").ok_or_else(|| {
                ParseError::new(
                    bang.span,
                    ParseErrorKind::UnknownFunction("fact".to_owned()),
                )
            })?;
            debug_assert_eq!(arity, 1);
            let span = self.span_of(node).union(bang.span);
            node = self.push(
                ExprKind::Call {
                    id,
                    args: vec![node].into_boxed_slice(),
                },
                span,
            )?;
        }
        Ok(node)
    }

    fn primary(&mut self) -> Result<NodeId, ParseError> {
        self.enter()?;
        let result = self.primary_inner();
        self.leave();
        result
    }

    fn primary_inner(&mut self) -> Result<NodeId, ParseError> {
        let token = self.peek();
        match token.kind {
            TokenKind::Number(value) => {
                self.bump();
                self.push(ExprKind::Num(value), token.span)
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.expr()?;
                let close = self.expect(TokenKind::RParen, "')'")?;
                let span = token.span.union(close.span);
                if let Some(node) = self.ast.node_mut(inner) {
                    node.span = span;
                }
                Ok(inner)
            }
            TokenKind::Bar => {
                self.bump();
                self.bar_depth += 1;
                let inner = self.expr();
                self.bar_depth -= 1;
                let inner = inner?;
                let close = self.expect(TokenKind::Bar, "'|'")?;
                let (id, _) = builtin::lookup("abs").ok_or_else(|| {
                    ParseError::new(
                        token.span,
                        ParseErrorKind::UnknownFunction("abs".to_owned()),
                    )
                })?;
                let span = token.span.union(close.span);
                self.push(
                    ExprKind::Call {
                        id,
                        args: vec![inner].into_boxed_slice(),
                    },
                    span,
                )
            }
            TokenKind::Ident => {
                self.bump();
                self.ident(token)
            }
            _ => Err(self.unexpected("a number, a name, or '('")),
        }
    }

    fn ident(&mut self, token: Token<'a>) -> Result<NodeId, ParseError> {
        let name = canonical_name(token.text);
        if name == "sqrt" && self.peek().kind != TokenKind::LParen {
            let operand = self.unary()?;
            let (id, _) = builtin::lookup("sqrt").ok_or_else(|| {
                ParseError::new(
                    token.span,
                    ParseErrorKind::UnknownFunction("sqrt".to_owned()),
                )
            })?;
            let span = token.span.union(self.span_of(operand));
            return self.push(
                ExprKind::Call {
                    id,
                    args: vec![operand].into_boxed_slice(),
                },
                span,
            );
        }
        if self.peek().kind == TokenKind::LParen {
            self.bump();
            let mut args = Vec::new();
            if self.peek().kind != TokenKind::RParen {
                loop {
                    args.push(self.expr()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.bump();
                        continue;
                    }
                    break;
                }
            }
            let close = self.expect(TokenKind::RParen, "')'")?;
            if name == "e" && !args.is_empty() {
                return self.user_call(name, args, token.span);
            }
            let Some((id, arity)) = builtin::lookup(name) else {
                return self.user_call(name, args, token.span);
            };
            let found = u8::try_from(args.len()).unwrap_or(u8::MAX);
            if found != arity {
                return Err(ParseError::new(
                    token.span,
                    ParseErrorKind::WrongArity {
                        name: name.to_owned(),
                        expected: arity,
                        found,
                    },
                ));
            }
            let span = token.span.union(close.span);
            return self.push(
                ExprKind::Call {
                    id,
                    args: args.into_boxed_slice(),
                },
                span,
            );
        }
        if name == "x" && self.params.len() == 1 {
            return Ok(self.arguments[0]);
        }
        if let Some(index) = self
            .params
            .iter()
            .position(|param| canonical_name(param) == name)
        {
            return Ok(self.arguments[index]);
        }
        if let Some((id, arity)) = builtin::lookup(name) {
            if arity == 0 {
                return self.push(
                    ExprKind::Call {
                        id,
                        args: Box::default(),
                    },
                    token.span,
                );
            }
            return Err(ParseError::new(
                token.span,
                ParseErrorKind::WrongArity {
                    name: name.to_owned(),
                    expected: arity,
                    found: 0,
                },
            ));
        }
        let sym = self.ast.intern(name);
        self.push(
            ExprKind::Var {
                sym,
                slot: crate::ast::UNBOUND,
            },
            token.span,
        )
    }

    fn user_call(
        &mut self,
        name: &str,
        args: Vec<NodeId>,
        span: Span,
    ) -> Result<NodeId, ParseError> {
        let Some(function) = self
            .functions
            .iter()
            .rev()
            .find(|f| f.name == name)
            .copied()
        else {
            return Err(ParseError::new(
                span,
                ParseErrorKind::UnknownFunction(name.to_owned()),
            ));
        };
        if function.params.len() != args.len() {
            return Err(ParseError::new(
                span,
                ParseErrorKind::WrongArity {
                    name: name.to_owned(),
                    expected: u8::try_from(function.params.len()).unwrap_or(u8::MAX),
                    found: u8::try_from(args.len()).unwrap_or(u8::MAX),
                },
            ));
        }
        if self.active.contains(&function.name) {
            return Err(ParseError::new(
                span,
                ParseErrorKind::BadDefinition(format!("recursive call to `{name}`")),
            ));
        }
        let (source, domain) =
            split_domain(function.body).map_err(|error| ParseError::new(span, error.kind))?;
        if domain.is_some() && args.len() != 1 {
            return Err(ParseError::new(
                span,
                ParseErrorKind::BadDefinition("a domain requires one parameter".into()),
            ));
        }
        let body = Lexer::new(source)
            .tokenize()
            .map_err(|error| ParseError::new(span, error.kind))?;
        self.expansion_budget = self
            .expansion_budget
            .checked_sub(body.len())
            .ok_or_else(|| ParseError::new(span, ParseErrorKind::TooManyNodes))?;
        self.active.push(function.name);
        let tokens = core::mem::replace(&mut self.tokens, body);
        let pos = core::mem::take(&mut self.pos);
        let bars = core::mem::take(&mut self.bar_depth);
        let params = core::mem::replace(&mut self.params, function.params);
        let arguments = core::mem::replace(&mut self.arguments, args);
        let result = self.expr().and_then(|root| {
            if self.peek().kind != TokenKind::Eof {
                return Err(self.unexpected("end of input"));
            }
            if let Some(domain) = domain {
                return self.push(
                    ExprKind::Restricted {
                        input: self.arguments[0],
                        body: root,
                        domain,
                    },
                    span,
                );
            }
            Ok(root)
        });
        self.tokens = tokens;
        self.pos = pos;
        self.bar_depth = bars;
        self.params = params;
        self.arguments = arguments;
        self.active.pop();
        result.map_err(|error| ParseError::new(span, error.kind))
    }

    fn span_of(&self, id: NodeId) -> Span {
        self.ast.node(id).map_or_else(|| Span::empty(0), |n| n.span)
    }

    fn is_keyword(&self, word: &str) -> bool {
        let token = self.peek();
        token.kind == TokenKind::Ident && token.text == word
    }
}

/// maps Unicode aliases to their ASCII names.
#[must_use]
pub fn canonical_name(name: &str) -> &str {
    match name {
        "\u{03c0}" => "pi",
        "\u{03b8}" => "theta",
        "\u{03c4}" => "tau",
        "\u{03c6}" => "phi",
        "\u{221a}" => "sqrt",
        "\u{221e}" => "inf",
        other => other,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{MAX_DEPTH, parse};
    use crate::ast::ExprKind;
    use crate::error::ParseErrorKind;
    use crate::eval::{Frame, eval_with};
    use crate::span::Span;

    fn ast(src: &str) -> crate::ast::Ast {
        parse(src).expect("parses").ast
    }

    #[test]
    fn unary_minus_binds_looser_than_power() {
        let mut frame = Frame::new(1);
        frame.set(0, 2.0);
        let value = eval_with(ast("-x^2"), &[(0, 0)], &frame);
        assert!((value + 4.0).abs() < 1e-12);
    }

    #[test]
    fn power_is_right_associative() {
        let mut frame = Frame::new(1);
        frame.set(0, 2.0);
        let value = eval_with(ast("2^2^2"), &[], &frame);
        assert!((value - 16.0).abs() < 1e-12);
    }

    #[test]
    fn implicit_multiplication_handles_number_then_name_and_paren() {
        let mut frame = Frame::new(1);
        frame.set(0, 3.0);
        assert!((eval_with(ast("2x"), &[(0, 0)], &frame) - 6.0).abs() < 1e-12);
        assert!((eval_with(ast("2(x+1)"), &[(0, 0)], &frame) - 8.0).abs() < 1e-12);
    }

    #[test]
    fn two_numbers_without_an_operator_are_rejected() {
        let err = parse("2 3").expect_err("must fail");
        assert!(matches!(err.kind, ParseErrorKind::UnexpectedToken { .. }));
    }

    #[test]
    fn deep_exponent_chain_reports_too_deep_instead_of_overflowing() {
        let source = format!("2{}", "^2".repeat(usize::from(MAX_DEPTH) + 8));
        let err = parse(&source).expect_err("must fail");
        assert!(matches!(err.kind, ParseErrorKind::TooDeep), "{err:?}");
    }

    #[test]
    fn unknown_functions_are_reported_with_their_span() {
        let err = parse("nope(1)").expect_err("must fail");
        assert!(matches!(err.kind, ParseErrorKind::UnknownFunction(ref n) if n == "nope"));
        assert_eq!(err.span, Span::new(0, 4));
    }

    #[test]
    fn wrong_arity_is_reported() {
        let err = parse("sin(1,2)").expect_err("must fail");
        assert!(matches!(
            err.kind,
            ParseErrorKind::WrongArity {
                expected: 1,
                found: 2,
                ..
            }
        ));
    }

    #[test]
    fn absolute_value_bars_become_abs_calls() {
        let mut frame = Frame::new(1);
        frame.set(0, -3.0);
        assert!((eval_with(ast("|x|"), &[(0, 0)], &frame) - 3.0).abs() < 1e-12);
    }

    #[test]
    fn unicode_aliases_resolve_to_builtins() {
        let mut frame = Frame::new(1);
        frame.set(0, 4.0);
        assert!((eval_with(ast("\u{221a}x"), &[(0, 0)], &frame) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn factorial_is_postfix() {
        let node = ast("5!");
        assert!(matches!(
            node.node(node.root()).map(|n| &n.kind),
            Some(ExprKind::Call { .. })
        ));
    }

    #[test]
    fn spans_cover_the_whole_expression() {
        let parsed = ast("sin(x)+1");
        let root = parsed.root();
        assert_eq!(parsed.node(root).map(|n| n.span.end), Some(8));
    }
}
