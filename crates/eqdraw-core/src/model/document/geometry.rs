use super::{Compiled, Expression, ExpressionKind, bind_curve, explicit_rhs, is_identifier};
use crate::ast::Ast;
use crate::error::{ParseError, ParseErrorKind};
use crate::eval::{Frame, eval_node};
use crate::parser::{Function, parse_into};
use crate::span::Span;

fn split_pair(text: &str, allow_comma: bool) -> Option<[&str; 2]> {
    let mut depth = 0_usize;
    for (i, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ';' | ',' if depth == 0 && (allow_comma || ch == ';') => {
                return Some([text[..i].trim(), text[i + 1..].trim()]);
            }
            _ => {}
        }
    }
    None
}

fn parenthesized(text: &str) -> Option<[&str; 2]> {
    split_pair(text.strip_prefix('(')?.strip_suffix(')')?, true)
}

fn point(text: &str) -> Option<(&str, [&str; 2])> {
    let (name, rest) = text.trim().split_once('(')?;
    let name = name.trim();
    if !name.is_empty() && !is_identifier(name) {
        return None;
    }
    let body = rest.strip_suffix(')')?;
    let coords = split_pair(body, name.is_empty())?;
    Some((name, coords))
}

pub(super) fn is_point(text: &str) -> bool {
    point(text).is_some()
}

pub(super) fn is_segment(rhs: &str) -> bool {
    rhs.starts_with('[') || parenthesized(rhs).is_some()
}

impl Expression {
    /// name shown next to a point marker, if present.
    #[must_use]
    pub fn point_name(&self) -> Option<&str> {
        if self.kind != ExpressionKind::Point {
            return None;
        }
        point(&self.source)
            .map(|(name, _)| name)
            .filter(|name| !name.is_empty())
    }
}

impl Compiled {
    /// evaluate a point (index 0) or segment endpoint (index 0 or 1).
    #[must_use]
    pub fn coordinate(&self, frame: &Frame, index: usize) -> Option<(f64, f64)> {
        let [x, y] = self
            .coordinates
            .get(index)?
            .map(|id| eval_node(&self.ast, id, frame));
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }
}

pub(super) fn compile(
    expr: &Expression,
    functions: &[Function<'_>],
    document: &[Expression],
) -> Result<Compiled, ParseError> {
    let error = |message: String| {
        ParseError::new(
            Span::new(0, expr.source.len()),
            ParseErrorKind::BadDefinition(message),
        )
    };
    let invalid = || error("expected A(x; y), AB=[(x1; y1), (x2; y2)] or AB=(A, B)".into());
    let mut ast = Ast::new();
    let mut coordinates = Vec::new();
    let mut append = |[x, y]: [&str; 2]| -> Result<(), ParseError> {
        ast = parse_into(core::mem::take(&mut ast), x, functions)?;
        let first = ast.root();
        ast = parse_into(core::mem::take(&mut ast), y, functions)?;
        coordinates.push([first, ast.root()]);
        Ok(())
    };
    if expr.kind == ExpressionKind::Point {
        append(point(&expr.source).ok_or_else(invalid)?.1)?;
    } else {
        let rhs = explicit_rhs(&expr.source);
        if let Some(list) = rhs.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            for endpoint in split_pair(list, true).ok_or_else(invalid)? {
                append(parenthesized(endpoint).ok_or_else(invalid)?)?;
            }
        } else {
            for name in parenthesized(rhs).ok_or_else(invalid)? {
                if !is_identifier(name) {
                    return Err(invalid());
                }
                let (_, coords) = document
                    .iter()
                    .rev()
                    .filter(|e| e.kind == ExpressionKind::Point)
                    .filter_map(|e| point(&e.source))
                    .find(|(label, _)| *label == name)
                    .ok_or_else(|| error(format!("unknown point `{name}`")))?;
                append(coords)?;
            }
        }
    }
    let mut compiled = bind_curve(ast, "", false);
    compiled.constant = None;
    compiled.coordinates = coordinates;
    Ok(compiled)
}
