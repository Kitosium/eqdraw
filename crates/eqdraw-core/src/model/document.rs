//! document model: expressions, classification and compilation

mod geometry;

use core::fmt;

use crate::ast::{Ast, CmpOp, ExprKind};
use crate::builtin;
use crate::error::{ParseError, ParseErrorKind};
use crate::eval::{Frame, eval};
use crate::parser::{Function, canonical_name, constant, parse_curve, parse_with};
use crate::plot::viewport::Viewport;
use crate::span::Span;

use super::settings::Settings;
use super::slider::SliderRange;

/// identifier of an expression inside a document.
pub type ExprId = u32;

/// identifier of a document.
pub type DocId = u32;

/// maximum expressions kept in one document.
pub const MAX_EXPRESSIONS: usize = 100;

/// maximum bytes of a single expression source.
pub const MAX_SOURCE_LEN: usize = 4096;

/// default slider range, matching the Desmos-style `-10..10` control.
pub const DEFAULT_SLIDER_MIN: f64 = -10.0;
/// default slider range upper bound.
pub const DEFAULT_SLIDER_MAX: f64 = 10.0;
/// default slider increment.
pub const DEFAULT_SLIDER_STEP: f64 = 0.1;

/// an RGB colour stored with a document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// red channel.
    pub r: u8,
    /// green channel.
    pub g: u8,
    /// blue channel.
    pub b: u8,
}

impl Rgb {
    /// creates an RGB colour.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// parses `#rrggbb` or `rrggbb`.
    #[must_use]
    pub fn parse_hex(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
        let g = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
        let b = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
        Some(Self { r, g, b })
    }

    /// formats as `#rrggbb`.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// how an expression should be drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
    /// `y = f(x)`, or a bare `f(x)`.
    Explicit,
    /// a relation in `x` and `y` such as `x^2 + y^2 = 1`.
    Implicit,
    /// `y < f(x)` and friends.
    Inequality {
        /// `true` for `<`, `>` and `!=`.
        strict: bool,
        /// the comparison operator itself.
        boundary: CmpOp,
    },
    /// `(x(t), y(t))` over `t_min..=t_max`.
    Parametric {
        /// lower parameter bound.
        t_min: f64,
        /// upper parameter bound.
        t_max: f64,
    },
    /// `r = f(theta)` over `theta_min..=theta_max`.
    Polar {
        /// lower angle bound.
        theta_min: f64,
        /// upper angle bound.
        theta_max: f64,
    },
    /// a single point.
    Point,
    /// a finite segment between two coordinates or named points.
    Segment,
    /// a named function, plotted directly when it has one parameter.
    Definition {
        /// defined name.
        name: String,
        /// parameter names, empty for a value.
        params: Vec<String>,
    },
    /// a variable with an interactive range.
    Slider {
        /// variable name.
        name: String,
        /// minimum value.
        min: f64,
        /// maximum value.
        max: f64,
        /// increment, if any.
        step: Option<f64>,
    },
    /// a data table.
    Table,
    /// free text, never compiled.
    Note,
    /// classification failed.
    Error,
}

impl ExpressionKind {
    /// stable name used by the `.eqd` format.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Explicit => "explicit",
            Self::Implicit => "implicit",
            Self::Inequality { .. } => "inequality",
            Self::Parametric { .. } => "parametric",
            Self::Polar { .. } => "polar",
            Self::Point => "point",
            Self::Segment => "segment",
            Self::Definition { .. } => "definition",
            Self::Slider { .. } => "slider",
            Self::Table => "table",
            Self::Note => "note",
            Self::Error => "error",
        }
    }

    /// parses a stable name, filling payload fields with defaults.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "explicit" => Some(Self::Explicit),
            "implicit" => Some(Self::Implicit),
            "inequality" => Some(Self::Inequality {
                strict: false,
                boundary: CmpOp::Lt,
            }),
            "parametric" => Some(Self::Parametric {
                t_min: 0.0,
                t_max: core::f64::consts::TAU,
            }),
            "polar" => Some(Self::Polar {
                theta_min: 0.0,
                theta_max: core::f64::consts::TAU,
            }),
            "point" => Some(Self::Point),
            "segment" => Some(Self::Segment),
            "definition" => Some(Self::Definition {
                name: String::new(),
                params: Vec::new(),
            }),
            "slider" => Some(Self::Slider {
                name: String::new(),
                min: DEFAULT_SLIDER_MIN,
                max: DEFAULT_SLIDER_MAX,
                step: Some(DEFAULT_SLIDER_STEP),
            }),
            "table" => Some(Self::Table),
            "note" => Some(Self::Note),
            "error" => Some(Self::Error),
            _ => None,
        }
    }

    /// returns `true` when the kind produces a curve.
    #[must_use]
    pub fn is_plottable(&self) -> bool {
        matches!(
            self,
            Self::Explicit
                | Self::Implicit
                | Self::Inequality { .. }
                | Self::Parametric { .. }
                | Self::Polar { .. }
                | Self::Point
                | Self::Segment
        ) || matches!(self, Self::Definition { params, .. } if params.len() == 1)
    }

    /// returns `true` when the kind consumes a series-palette slot.
    #[must_use]
    pub fn takes_slot(&self) -> bool {
        self.is_plottable() || matches!(self, Self::Slider { .. })
    }
}

/// a curve expression bound to frame slots. Implicit curves store `lhs - rhs`.
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    /// bound arena.
    pub ast: Ast,
    /// slot receiving the independent variable.
    pub x_slot: u16,
    /// slot for the vertical coordinate of an implicit equation.
    pub y_slot: Option<u16>,
    /// finite value of a constant curve such as `y=g(2)`.
    pub constant: Option<f64>,
    /// total number of frame slots.
    pub slots: u16,
    /// slider variables, excluding the independent coordinate(s).
    pub variables: Vec<(String, u16)>,
    coordinates: Vec<[crate::ast::NodeId; 2]>,
}

impl Compiled {
    /// creates a frame sized for this expression.
    #[must_use]
    pub fn frame(&self) -> Frame {
        Frame::new(usize::from(self.slots))
    }

    /// evaluates at `x` using a caller-owned frame.
    pub fn eval_at(&self, frame: &mut Frame, x: f64) -> f64 {
        frame.set(self.x_slot, x);
        eval(&self.ast, frame)
    }
}

/// one expression card.
#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    /// stable identity inside the document.
    pub id: ExprId,
    /// exactly what the user typed.
    pub source: String,
    /// classified shape.
    pub kind: ExpressionKind,
    /// compiled body, when the kind is graphable and parsing succeeded.
    pub compiled: Option<Compiled>,
    /// initial slider value (before any interactive preview).
    pub slider_value: Option<f64>,
    /// series slot (`1..=8`), or `0` for cards without a colour.
    pub slot: u8,
    /// explicit colour, overriding the theme slot.
    pub color_override: Option<Rgb>,
    /// whether the curve is drawn.
    pub visible: bool,
    /// parse diagnostic, when compilation failed.
    pub error: Option<ParseError>,
}

impl Expression {
    /// creates an expression and compiles it.
    #[must_use]
    pub fn new(id: ExprId, source: impl Into<String>) -> Self {
        let mut expression = Self {
            id,
            source: source.into(),
            kind: ExpressionKind::Error,
            compiled: None,
            slider_value: None,
            slot: 0,
            color_override: None,
            visible: true,
            error: None,
        };
        expression.recompile();
        expression
    }

    /// reclassifies and recompiles the current source.
    pub fn recompile(&mut self) {
        let (kind, problem) = {
            let classified = classify(&self.source);
            (classified.kind, classified.problem)
        };
        let previous = core::mem::replace(&mut self.kind, kind);
        if let (
            ExpressionKind::Slider {
                name: old_name,
                min: old_min,
                max: old_max,
                step: old_step,
            },
            ExpressionKind::Slider {
                name,
                min,
                max,
                step,
            },
        ) = (previous, &mut self.kind)
            && old_name == *name
            && !explicit_rhs(&self.source).contains('[')
        {
            (*min, *max, *step) = (old_min, old_max, old_step);
        }
        if let Some(problem) = problem {
            self.compiled = None;
            self.slider_value = None;
            self.error = Some(ParseError::new(Span::new(0, self.source.len()), problem));
            return;
        }
        self.recompile_current_kind();
    }

    /// recompiles without reclassifying, for a kind loaded from a file.
    pub fn recompile_current_kind(&mut self) {
        self.compiled = None;
        self.slider_value = None;
        self.error = None;
        let rhs = explicit_rhs(&self.source);
        match self.kind {
            ExpressionKind::Explicit
            | ExpressionKind::Implicit
            | ExpressionKind::Inequality { .. }
            | ExpressionKind::Definition { .. } => self.set_compilation(self.compile_curve(&[])),
            ExpressionKind::Point | ExpressionKind::Segment => {
                self.set_compilation(geometry::compile(self, &[], &[]))
            }
            ExpressionKind::Slider { .. } => match slider_initial(rhs) {
                Ok(value) => self.slider_value = Some(value),
                Err(error) => self.error = Some(self.source_error(error)),
            },
            _ => {}
        }
    }

    fn requires_linking(&self) -> bool {
        matches!(
            self.kind,
            ExpressionKind::Definition { .. } | ExpressionKind::Point | ExpressionKind::Segment
        )
    }

    fn compile_curve(&self, functions: &[Function<'_>]) -> Result<Compiled, ParseError> {
        let implicit = matches!(self.kind, ExpressionKind::Implicit);
        let source = if implicit {
            self.source.trim()
        } else {
            explicit_rhs(&self.source)
        };
        let independent = match &self.kind {
            ExpressionKind::Definition { params, .. } if params.len() == 1 => {
                canonical_name(&params[0])
            }
            _ => "x",
        };
        let mut ast = if implicit
            || matches!(&self.kind, ExpressionKind::Definition { params, .. } if params.len() != 1)
        {
            parse_with(source, functions)?.ast
        } else {
            parse_curve(source, independent, functions)?
        };
        if implicit {
            let root = ast.root();
            let Some(node) = ast.node_mut(root) else {
                return Err(ParseError::new(Span::empty(0), ParseErrorKind::Empty));
            };
            let ExprKind::Cmp(_, left, right) = node.kind else {
                return Err(ParseError::new(
                    node.span,
                    ParseErrorKind::BadDefinition("expected a relation".into()),
                ));
            };
            node.kind = ExprKind::Sub(left, right);
        }
        Ok(bind_curve(ast, independent, implicit))
    }

    fn source_error(&self, mut error: ParseError) -> ParseError {
        let offset = match self.kind {
            ExpressionKind::Point | ExpressionKind::Segment => 0,
            ExpressionKind::Implicit => self.source.len() - self.source.trim_start().len(),
            _ => self.source.trim_end().len() - explicit_rhs(&self.source).len(),
        };
        error.span.start += offset;
        error.span.end += offset;
        error
    }

    fn set_compilation(&mut self, result: Result<Compiled, ParseError>) {
        match result {
            Ok(compiled) => {
                self.compiled = self.kind.is_plottable().then_some(compiled);
                self.error = None;
            }
            Err(error) => {
                self.compiled = None;
                self.error = Some(self.source_error(error));
            }
        }
    }

    /// original bound expressions for display without decimal approximation.
    #[must_use]
    pub fn bound_labels(&self) -> Option<(&str, &str)> {
        let (_, suffix) = self.source.split_once('[')?;
        let mut parts = crate::parser::range_parts(suffix.trim().strip_suffix(']')?);
        Some((parts.next()?, parts.next()?))
    }

    /// returns the validated controls for a slider with a finite initial value.
    #[must_use]
    pub fn slider(&self) -> Option<(SliderRange, f64)> {
        let ExpressionKind::Slider { min, max, step, .. } = self.kind else {
            return None;
        };
        Some((SliderRange::new(min, max, step)?, self.slider_value?))
    }

    /// returns `true` when the expression parsed cleanly.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if self.error.is_some() {
            return false;
        }
        match self.kind {
            ExpressionKind::Explicit | ExpressionKind::Inequality { .. } => self.compiled.is_some(),
            _ => true,
        }
    }

    /// estimated heap footprint, used by undo size limits.
    #[must_use]
    pub fn size_estimate(&self) -> usize {
        let mut size = core::mem::size_of::<Self>() + self.source.capacity();
        if let Some(compiled) = &self.compiled {
            size += compiled.ast.len() * core::mem::size_of::<crate::ast::Node>();
            size +=
                compiled.coordinates.capacity() * core::mem::size_of::<[crate::ast::NodeId; 2]>();
            size += compiled
                .variables
                .iter()
                .map(|(name, _)| name.capacity())
                .sum::<usize>();
        }
        if let Some(error) = &self.error {
            size += error.to_string().len();
        }
        size
    }
}

/// a named module of expressions with one viewport and one set of settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// identity, assigned by the application.
    pub id: DocId,
    /// human-readable title.
    pub title: String,
    /// expression cards, in display order.
    pub expressions: Vec<Expression>,
    /// visible math window.
    pub viewport: Viewport,
    /// persisted settings.
    pub settings: Settings,
    /// next free series-palette slot (`1..=8`).
    pub next_slot: u8,
}

impl Default for Document {
    fn default() -> Self {
        Self::new("Untitled graph")
    }
}

impl Document {
    /// creates an empty document.
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: 0,
            title: title.into(),
            expressions: Vec::new(),
            viewport: Viewport::default(),
            settings: Settings::default(),
            next_slot: 1,
        }
    }

    /// appends an expression, or returns `None` at the document limits.
    pub fn add(&mut self, source: impl Into<String>) -> Option<ExprId> {
        let source = source.into();
        if self.expressions.len() >= MAX_EXPRESSIONS || source.len() > MAX_SOURCE_LEN {
            return None;
        }
        let id = self.next_id();
        let mut expression = Expression::new(id, source);
        expression.slot = if expression.kind.takes_slot() {
            self.next_slot
        } else {
            0
        };
        if expression.slot != 0 {
            self.next_slot = if expression.slot >= 8 {
                1
            } else {
                expression.slot + 1
            };
        }
        let definition = expression.requires_linking();
        let unresolved = expression
            .error
            .as_ref()
            .is_some_and(|err| matches!(err.kind, ParseErrorKind::UnknownFunction(_)));
        self.expressions.push(expression);
        if definition || unresolved {
            self.link_functions();
        }
        Some(id)
    }

    /// add controls for unassigned parameters, returning the first new card index.
    pub fn add_missing_sliders(&mut self, id: ExprId) -> Option<usize> {
        let compiled = self.get(id)?.compiled.as_ref()?;
        let missing: Vec<_> = compiled
            .variables
            .iter()
            .filter_map(|(name, _)| {
                if matches!(name.as_str(), "x" | "y" | "r")
                    || self.expressions.iter().any(|expr| {
                        matches!(&expr.kind, ExpressionKind::Slider { name: existing, .. }
                    | ExpressionKind::Definition { name: existing, .. } if existing == name)
                    })
                {
                    return None;
                }
                Some(format!("{name}=1"))
            })
            .collect();
        let first = self.expressions.len();
        for source in missing {
            if self.add(source).is_none() {
                break;
            }
        }
        (self.expressions.len() > first).then_some(first)
    }

    /// removes an expression.
    pub fn remove(&mut self, id: ExprId) -> bool {
        let definition = self.get(id).is_some_and(Expression::requires_linking);
        let before = self.expressions.len();
        self.expressions.retain(|expression| expression.id != id);
        let removed = self.expressions.len() != before;
        if removed {
            if definition {
                self.link_functions();
            }
            self.next_slot = self.next_free_slot();
        }
        removed
    }

    /// returns an expression by id.
    #[must_use]
    pub fn get(&self, id: ExprId) -> Option<&Expression> {
        self.expressions
            .iter()
            .find(|expression| expression.id == id)
    }

    /// returns a mutable expression by id.
    pub fn get_mut(&mut self, id: ExprId) -> Option<&mut Expression> {
        self.expressions
            .iter_mut()
            .find(|expression| expression.id == id)
    }

    /// replaces the source of an expression and recompiles it.
    pub fn set_source(&mut self, id: ExprId, source: impl Into<String>) -> bool {
        let source = source.into();
        if source.len() > MAX_SOURCE_LEN {
            return false;
        }
        let next_slot = self.next_slot;
        let Some(expression) = self.get_mut(id) else {
            return false;
        };
        let was_definition = expression.requires_linking();
        expression.source = source;
        expression.recompile();
        let relink = was_definition
            || expression.requires_linking()
            || expression
                .error
                .as_ref()
                .is_some_and(|err| matches!(err.kind, ParseErrorKind::UnknownFunction(_)));
        if expression.kind.takes_slot() && expression.slot == 0 {
            expression.slot = next_slot;
            self.next_slot = self.next_free_slot();
        }
        if relink {
            self.link_functions();
        }
        true
    }

    /// recompiles every expression.
    pub fn recompile_all(&mut self) {
        for expression in &mut self.expressions {
            expression.recompile();
        }
        self.link_functions();
        self.next_slot = self.next_free_slot();
    }

    pub(crate) fn link_functions(&mut self) {
        let functions: Vec<_> = self
            .expressions
            .iter()
            .filter_map(|expression| {
                let ExpressionKind::Definition { name, params } = &expression.kind else {
                    return None;
                };
                Some(Function {
                    name,
                    params,
                    body: explicit_rhs(&expression.source),
                })
            })
            .collect();
        let results: Vec<_> = self
            .expressions
            .iter()
            .enumerate()
            .filter(|(_, expression)| {
                expression.source.contains('(')
                    && matches!(
                        expression.kind,
                        ExpressionKind::Explicit
                            | ExpressionKind::Inequality { .. }
                            | ExpressionKind::Implicit
                            | ExpressionKind::Definition { .. }
                            | ExpressionKind::Point
                            | ExpressionKind::Segment
                    )
            })
            .map(|(index, expression)| {
                let result = match expression.kind {
                    ExpressionKind::Point | ExpressionKind::Segment => {
                        geometry::compile(expression, &functions, &self.expressions)
                    }
                    _ => expression.compile_curve(&functions),
                };
                (index, result)
            })
            .collect();
        for (index, result) in results {
            self.expressions[index].set_compilation(result);
        }
    }

    /// first palette slot not in use, wrapping to `1` when all eight are busy.
    #[must_use]
    pub fn next_free_slot(&self) -> u8 {
        for slot in 1..=8 {
            if !self
                .expressions
                .iter()
                .any(|expression| expression.slot == slot)
            {
                return slot;
            }
        }
        1
    }

    /// estimated heap footprint.
    #[must_use]
    pub fn size_estimate(&self) -> usize {
        core::mem::size_of::<Self>()
            + self.title.capacity()
            + self
                .expressions
                .iter()
                .map(Expression::size_estimate)
                .sum::<usize>()
    }

    fn next_id(&self) -> ExprId {
        self.expressions
            .iter()
            .map(|expression| expression.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }
}

/// returns the right-hand side of the first top-level relation, or the whole
/// trimmed source when there is none.
#[must_use]
pub fn explicit_rhs(source: &str) -> &str {
    let text = source.trim();
    match split_top_level(text) {
        Some(split) => split.right.trim(),
        None => text,
    }
}

/// compile the right side with x in slot 0 and parameters in first-use order
pub fn compile_explicit(rhs: &str) -> Result<Compiled, ParseError> {
    Ok(bind_curve(parse_curve(rhs, "x", &[])?, "x", false))
}

fn bind_curve(mut ast: Ast, independent: &str, implicit: bool) -> Compiled {
    let mut bindings = Vec::with_capacity(ast.vars().len());
    let mut variables = Vec::new();
    let mut slots: u16 = if implicit { 2 } else { 1 };
    for &symbol in ast.vars() {
        let Some(name) = ast.symbol_name(symbol) else {
            continue;
        };
        let slot = if name == independent || (name == "x" && !independent.is_empty()) {
            0
        } else if implicit && name == "y" {
            1
        } else {
            let slot = slots;
            slots += 1;
            variables.push((name.to_owned(), slot));
            slot
        };
        bindings.push((symbol, slot));
    }
    ast.bind(&bindings);
    let constant = (!implicit && ast.vars().is_empty())
        .then(|| eval(&ast, &Frame::new(0)))
        .filter(|v| v.is_finite());
    Compiled {
        ast,
        x_slot: 0,
        y_slot: implicit.then_some(1),
        constant,
        slots,
        variables,
        coordinates: Vec::new(),
    }
}

struct Classified {
    kind: ExpressionKind,
    problem: Option<ParseErrorKind>,
}

#[derive(Clone, Copy, Debug)]
enum Relation {
    Assign,
    Compare(CmpOp),
}

struct Split<'a> {
    left: &'a str,
    right: &'a str,
    op: Relation,
}

fn slider_rhs(rhs: &str) -> Result<(&str, Option<SliderRange>), ParseError> {
    let Some((value, suffix)) = rhs.split_once('[') else {
        return Ok((rhs, None));
    };
    let content = suffix.trim().strip_suffix(']').ok_or_else(|| {
        ParseError::new(
            Span::empty(rhs.len()),
            ParseErrorKind::UnexpectedEnd { expected: "']'" },
        )
    })?;
    let range = SliderRange::checked(content).map_err(|reason| {
        ParseError::new(
            Span::new(value.len(), rhs.len()),
            ParseErrorKind::BadDefinition(reason.into()),
        )
    })?;
    let value = value.trim_end();
    let initial = value.strip_suffix(',').unwrap_or(value).trim();
    Ok((initial, Some(range)))
}

fn slider_initial(rhs: &str) -> Result<f64, ParseError> {
    let (value, _) = slider_rhs(rhs)?;
    constant(value)
}

fn classify(source: &str) -> Classified {
    let text = source.trim();
    if text.is_empty() {
        return Classified {
            kind: ExpressionKind::Error,
            problem: Some(ParseErrorKind::Empty),
        };
    }
    if text.starts_with('"') || text.starts_with("//") {
        return Classified {
            kind: ExpressionKind::Note,
            problem: None,
        };
    }
    let Some(split) = split_top_level(text) else {
        return Classified {
            kind: if geometry::is_point(text) {
                ExpressionKind::Point
            } else {
                ExpressionKind::Explicit
            },
            problem: None,
        };
    };
    let lhs = split.left.trim();
    let rhs = split.right.trim();
    if rhs.is_empty() {
        return Classified {
            kind: ExpressionKind::Error,
            problem: Some(ParseErrorKind::BadDefinition(String::from(
                "missing right-hand side",
            ))),
        };
    }
    match split.op {
        Relation::Assign => {
            if lhs == "y" {
                Classified {
                    kind: ExpressionKind::Explicit,
                    problem: None,
                }
            } else if lhs == "x" {
                Classified {
                    kind: ExpressionKind::Implicit,
                    problem: None,
                }
            } else if lhs == "r" {
                Classified {
                    kind: ExpressionKind::Polar {
                        theta_min: 0.0,
                        theta_max: core::f64::consts::TAU,
                    },
                    problem: None,
                }
            } else if let Some((name, params)) = parse_signature(lhs) {
                if (name != "e" && builtin::lookup(&name).is_some())
                    || crate::lexer::compact_x_product(&name)
                    || params.iter().enumerate().any(|(i, param)| {
                        params[..i].contains(param)
                            || builtin::lookup(param).is_some()
                            || crate::lexer::compact_x_product(param)
                    })
                {
                    return Classified {
                        kind: ExpressionKind::Error,
                        problem: Some(ParseErrorKind::BadDefinition(
                            "reserved name or duplicate parameter".into(),
                        )),
                    };
                }
                Classified {
                    kind: ExpressionKind::Definition { name, params },
                    problem: None,
                }
            } else if is_identifier(lhs) && geometry::is_segment(rhs) {
                Classified {
                    kind: ExpressionKind::Segment,
                    problem: None,
                }
            } else if is_identifier(lhs) {
                let name = canonical_name(lhs);
                if builtin::lookup(name).is_some()
                    || matches!(name, "and" | "or")
                    || crate::lexer::compact_x_product(name)
                {
                    Classified {
                        kind: ExpressionKind::Error,
                        problem: Some(ParseErrorKind::BadDefinition(format!(
                            "`{lhs}` is reserved"
                        ))),
                    }
                } else {
                    let range = slider_rhs(rhs).ok().and_then(|(_, range)| range);
                    let (min, max, step) = range.map_or(
                        (
                            DEFAULT_SLIDER_MIN,
                            DEFAULT_SLIDER_MAX,
                            Some(DEFAULT_SLIDER_STEP),
                        ),
                        SliderRange::parts,
                    );
                    Classified {
                        kind: ExpressionKind::Slider {
                            name: name.to_owned(),
                            min,
                            max,
                            step,
                        },
                        problem: None,
                    }
                }
            } else if mentions_axis(lhs) || mentions_axis(rhs) {
                Classified {
                    kind: ExpressionKind::Implicit,
                    problem: None,
                }
            } else {
                Classified {
                    kind: ExpressionKind::Error,
                    problem: Some(ParseErrorKind::BadDefinition(format!(
                        "invalid left-hand side `{lhs}`"
                    ))),
                }
            }
        }
        Relation::Compare(boundary) => {
            if lhs == "y" {
                Classified {
                    kind: ExpressionKind::Inequality {
                        strict: matches!(boundary, CmpOp::Lt | CmpOp::Gt | CmpOp::Ne),
                        boundary,
                    },
                    problem: None,
                }
            } else {
                Classified {
                    kind: ExpressionKind::Implicit,
                    problem: None,
                }
            }
        }
    }
}

fn split_top_level(source: &str) -> Option<Split<'_>> {
    let bytes = source.as_bytes();
    let mut depth = 0_i32;
    let mut in_bars = false;
    let mut previous: Option<char> = None;
    for (index, ch) in source.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            '|' if depth == 0 => in_bars = !in_bars,
            _ => {}
        }
        let token = depth == 0 && !in_bars;
        if token {
            let next = bytes.get(index + 1).copied();
            match ch {
                '=' => {
                    let chained = matches!(previous, Some('<' | '>' | '!' | '='));
                    if !chained {
                        if next == Some(b'=') {
                            return Some(Split {
                                left: source.get(..index)?,
                                right: source.get(index + 2..)?,
                                op: Relation::Compare(CmpOp::Eq),
                            });
                        }
                        return Some(Split {
                            left: source.get(..index)?,
                            right: source.get(index + 1..)?,
                            op: Relation::Assign,
                        });
                    }
                }
                '<' => {
                    return Some(Split {
                        left: source.get(..index)?,
                        right: source.get(index + if next == Some(b'=') { 2 } else { 1 }..)?,
                        op: Relation::Compare(if next == Some(b'=') {
                            CmpOp::Le
                        } else {
                            CmpOp::Lt
                        }),
                    });
                }
                '>' => {
                    return Some(Split {
                        left: source.get(..index)?,
                        right: source.get(index + if next == Some(b'=') { 2 } else { 1 }..)?,
                        op: Relation::Compare(if next == Some(b'=') {
                            CmpOp::Ge
                        } else {
                            CmpOp::Gt
                        }),
                    });
                }
                '!' if next == Some(b'=') => {
                    return Some(Split {
                        left: source.get(..index)?,
                        right: source.get(index + 2..)?,
                        op: Relation::Compare(CmpOp::Ne),
                    });
                }
                _ => {}
            }
        }
        previous = Some(ch);
    }
    None
}

fn parse_signature(lhs: &str) -> Option<(String, Vec<String>)> {
    let open = lhs.find('(')?;
    let name = lhs.get(..open)?.trim();
    if !is_identifier(name) {
        return None;
    }
    let rest = lhs.get(open + 1..)?.trim_end();
    let inner = rest.strip_suffix(')')?;
    let mut params = Vec::new();
    if !inner.trim().is_empty() {
        for part in inner.split(',') {
            let param = part.trim();
            if !is_identifier(param) {
                return None;
            }
            params.push(canonical_name(param).to_owned());
        }
    }
    Some((canonical_name(name).to_owned(), params))
}

fn mentions_axis(text: &str) -> bool {
    text.split(|ch: char| !(ch.is_alphabetic() || ch == '_'))
        .any(|word| word == "x" || word == "y")
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_alphabetic() || ch.is_ascii_digit() || ch == '_')
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        Document, Expression, ExpressionKind, MAX_EXPRESSIONS, MAX_SOURCE_LEN, Rgb,
        compile_explicit,
    };
    use crate::ast::CmpOp;

    #[test]
    fn classifies_explicit_forms() {
        for source in ["y=sin(x)", "sin(x)", "y = 2x + 1"] {
            let expression = Expression::new(1, source);
            assert_eq!(expression.kind, ExpressionKind::Explicit, "{source}");
            assert!(expression.compiled.is_some(), "{source}");
            assert!(expression.error.is_none(), "{source}");
        }
    }

    #[test]
    fn classifies_sliders_definitions_notes_and_relations() {
        assert!(matches!(
            Expression::new(1, "a=1.5").kind,
            ExpressionKind::Slider { ref name, .. } if name == "a"
        ));
        assert!(matches!(
            Expression::new(1, "f(x)=x^2").kind,
            ExpressionKind::Definition { ref name, ref params } if name == "f" && params == &["x"]
        ));
        assert_eq!(Expression::new(1, "\"a note\"").kind, ExpressionKind::Note);
        let note = Expression::new(1, "  // Note: y=ax");
        assert_eq!(note.kind, ExpressionKind::Note);
        assert!(note.is_valid() && note.compiled.is_none() && !note.kind.takes_slot());
        assert!(matches!(
            Expression::new(1, "y<sin(x)").kind,
            ExpressionKind::Inequality {
                strict: true,
                boundary: CmpOp::Lt
            }
        ));
        assert_eq!(
            Expression::new(1, "x^2+y^2=1").kind,
            ExpressionKind::Implicit
        );
    }

    #[test]
    fn named_functions_plot_and_relink_forward_calls() {
        let mut doc = Document::default();
        let line = doc.add("y=g(2)").expect("line");
        assert!(!doc.get(line).expect("line").is_valid());
        let function = doc.add("g(x)=2x*ln(x)").expect("definition");
        let body = doc
            .get(function)
            .expect("function")
            .compiled
            .as_ref()
            .expect("compiled");
        let mut frame = body.frame();
        assert!((body.eval_at(&mut frame, 2.0) - 4.0 * 2.0_f64.ln()).abs() < 1e-12);
        assert!(body.eval_at(&mut frame, -1.0).is_nan());
        let value = |doc: &Document| {
            doc.get(line)
                .expect("line")
                .compiled
                .as_ref()
                .expect("compiled")
                .constant
                .expect("constant")
        };
        assert!((value(&doc) - 4.0 * 2.0_f64.ln()).abs() < 1e-12);
        assert!(doc.set_source(function, "g(t)=t^2"));
        assert_eq!(value(&doc), 4.0);
        assert!(doc.remove(function));
        assert!(!doc.get(line).expect("line").is_valid());
    }

    #[test]
    fn named_segments_relink_on_edit_removal_and_recreation() {
        let mut doc = Document::default();
        let segment = doc.add("AB=(A, B)").expect("segment");
        let a = doc.add("A(-2; max(3,4))").expect("point");
        assert!(!doc.get(segment).expect("card").is_valid());
        doc.add("B(1; 2)");
        let start = |doc: &Document| {
            let c = doc.get(segment)?.compiled.as_ref()?;
            c.coordinate(&c.frame(), 0)
        };
        assert_eq!(start(&doc), Some((-2.0, 4.0)));
        assert!(doc.set_source(a, "A(3; 0)"));
        assert_eq!(start(&doc), Some((3.0, 0.0)));
        assert!(doc.remove(a));
        assert_eq!(start(&doc), None);
        doc.add("A(1; 1)");
        assert_eq!(start(&doc), Some((1.0, 1.0)));
        for source in ["A(1;)", "AB=[(1;2)]", "AB=[(1;2),(3;4),(5;6)]", "AB=(A,)"] {
            assert!(!Expression::new(1, source).is_valid(), "{source}");
        }
    }

    #[test]
    fn x_aliases_the_unary_argument_in_plots_and_calls() {
        let mut doc = Document::default();
        doc.add("g(t)=t_1*x");
        doc.add("y=g(3)");
        doc.add("y=g(x+1)");
        for (expr, expected) in doc.expressions.iter().zip([8.0, 6.0, 10.0]) {
            let curve = expr.compiled.as_ref().expect("compiled");
            assert_eq!(curve.variables, [("t_1".into(), 1)]);
            let mut frame = curve.frame();
            frame.set(1, 2.0);
            assert_eq!(curve.eval_at(&mut frame, 4.0), expected);
        }
    }

    #[test]
    fn nested_functions_keep_scope_parentheses_and_slider_bindings() {
        let mut doc = Document::default();
        doc.add("g(t)=t^2+a");
        doc.add("h(x)=g(1+x)");
        let line = doc.add("y=h(x*2)").expect("line");
        let body = doc
            .get(line)
            .expect("line")
            .compiled
            .as_ref()
            .expect("compiled");
        assert_eq!(body.variables, [("a".into(), 1)]);
        let mut frame = body.frame();
        frame.set(1, 2.0);
        assert_eq!(body.eval_at(&mut frame, 3.0), 51.0);
    }

    #[test]
    fn arbitrary_unary_functions_bind_the_declared_argument_and_keep_euler_constant() {
        let mut doc = Document::default();
        for source in ["a(t)=t", "b(x)=x", "c(y)=y", "d(z)=z", "e(p)=p"] {
            let id = doc.add(source).expect("definition");
            let compiled = doc.get(id).expect("card").compiled.as_ref().expect("curve");
            assert!(compiled.variables.is_empty(), "{source}");
            assert_eq!(compiled.eval_at(&mut compiled.frame(), 1.75), 1.75);
        }
        let id = doc.add("y=a(b(c(d(e(2)))))+e").expect("line");
        let compiled = doc.get(id).expect("card").compiled.as_ref().expect("curve");
        assert_eq!(compiled.constant, Some(2.0 + core::f64::consts::E));
    }

    #[test]
    fn function_domains_are_closed_and_follow_the_argument_in_nested_calls() {
        for source in ["h(p)=p[2,5]", "h(p)=p [2; 5]", "h(p)=p, [2, 5]"] {
            let mut doc = Document::default();
            let h = doc.add(source).expect("definition");
            let shifted = doc.add("y=h(x+1)").expect("shifted");
            for (id, offset) in [(h, 0.0), (shifted, 1.0)] {
                let compiled = doc.get(id).expect("card").compiled.as_ref().expect("curve");
                let mut frame = compiled.frame();
                for x in [2.0, 3.5, 5.0] {
                    assert_eq!(compiled.eval_at(&mut frame, x - offset), x);
                }
                for x in [1.99, 5.01] {
                    assert!(compiled.eval_at(&mut frame, x - offset).is_nan());
                }
            }
            let at = doc.add("y=h(3)").expect("line");
            assert_eq!(
                doc.get(at)
                    .expect("card")
                    .compiled
                    .as_ref()
                    .expect("compiled")
                    .constant,
                Some(3.0)
            );
        }
    }

    #[test]
    fn a_restricted_constant_is_not_a_full_width_line() {
        let compiled = compile_explicit("1 [-3; 2]").expect("constant segment");
        assert!(compiled.constant.is_none());
        let mut frame = compiled.frame();
        assert_eq!(compiled.eval_at(&mut frame, -3.0), 1.0);
        assert!(compiled.eval_at(&mut frame, 3.0).is_nan());
        for source in [
            "h(p)=p[5,2]",
            "h(p)=p[2,]",
            "h(p)=p[0,1,2]",
            "h(p)=p[0,inf]",
        ] {
            assert!(!Expression::new(1, source).is_valid(), "{source}");
        }
    }

    #[test]
    fn recursive_wrong_arity_and_excessively_expanded_calls_are_rejected() {
        let mut doc = Document::default();
        doc.add("f(x)=g(x)");
        doc.add("g(t)=f(t)");
        assert!(doc.expressions.iter().all(|expr| expr.error.is_some()));
        let mut doc = Document::default();
        doc.add("g(x)=x+x");
        let bad = doc.add("y=g(1,2)").expect("line");
        assert!(matches!(
            doc.get(bad).expect("line").error.as_ref().map(|e| &e.kind),
            Some(crate::ParseErrorKind::WrongArity { .. })
        ));
        let huge = doc
            .add(format!("y={}x{}", "g(".repeat(14), ")".repeat(14)))
            .expect("line");
        assert!(!doc.get(huge).expect("line").is_valid());
    }

    #[test]
    fn symbolic_bounds_and_diagnostics_use_the_full_source() {
        let a = Expression::new(1, "a=0, [0; 2*pi]");
        assert_eq!(
            a.slider().expect("slider").0.parts(),
            (0.0, core::f64::consts::TAU, None)
        );
        for (source, token) in [
            ("a = 0, [2; 1]", "["),
            ("h(t) = 1+fnn(t)", "fnn"),
            ("y=π + @", "@"),
            ("a=1 [0; pi", ""),
        ] {
            let error = Expression::new(1, source).error.expect("error");
            assert_eq!(
                error.span.start,
                if token.is_empty() {
                    source.len()
                } else {
                    source.find(token).expect("token")
                },
                "{source}"
            );
        }
    }

    #[test]
    fn custom_subscripted_sliders_accept_optional_commas_and_steps() {
        for source in ["t_1=1, [10, 20]", "t_1=1 [10,20]", "t_1 = 1,[10, 20, 0.25]"] {
            let slider = Expression::new(1, source);
            let (range, initial) = slider.slider().expect("slider");
            assert_eq!(initial, 1.0);
            assert_eq!(
                range.parts(),
                (10.0, 20.0, source.contains("0.25").then_some(0.25))
            );
        }
        for source in ["t_1=1,, [10,20]", "t_1=1, [20,10]", "t_1=1, [10,20,0]"] {
            assert!(!Expression::new(1, source).is_valid(), "{source}");
        }
        let compiled = compile_explicit("t_1x+2").expect("compiled");
        assert_eq!(compiled.variables, [("t_1".into(), 1)]);
    }

    #[test]
    fn reports_classification_problems_without_losing_the_source() {
        let expression = Expression::new(1, "1+2=3");
        assert!(matches!(expression.kind, ExpressionKind::Error));
        assert!(expression.error.is_some());
        assert_eq!(expression.source, "1+2=3");
    }

    #[test]
    fn compile_binds_x_and_reports_parameters() {
        let compiled = compile_explicit("a*x").expect("compiles");
        assert_eq!(compiled.x_slot, 0);
        let names: Vec<&str> = compiled.variables.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"a"));
        assert!(!names.contains(&"x"));
        let mut frame = compiled.frame();
        frame.set(compiled.variables[0].1, 3.0);
        assert!((compiled.eval_at(&mut frame, 2.0) - 6.0).abs() < 1e-12);
    }

    #[test]
    fn explicit_compilation_evaluates() {
        let compiled = compile_explicit("sin(x)").expect("compiles");
        let mut frame = compiled.frame();
        assert!((compiled.eval_at(&mut frame, core::f64::consts::FRAC_PI_2) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn parse_errors_are_recorded() {
        let expression = Expression::new(1, "y=sin(");
        assert!(expression.error.is_some());
        assert!(expression.compiled.is_none());
    }

    #[test]
    fn slots_cycle_through_the_palette() {
        let mut document = Document::new("test");
        for index in 0..10 {
            document.add(format!("y=x+{index}")).expect("added");
        }
        let slots: Vec<u8> = document.expressions.iter().map(|e| e.slot).collect();
        assert_eq!(slots, vec![1, 2, 3, 4, 5, 6, 7, 8, 1, 2]);
    }

    #[test]
    fn removing_an_expression_frees_its_slot() {
        let mut document = Document::new("test");
        let first = document.add("y=x").expect("added");
        document.add("y=2x").expect("added");
        assert!(document.remove(first));
        assert_eq!(document.next_slot, 1);
    }

    #[test]
    fn non_plottable_cards_do_not_take_a_slot() {
        let mut document = Document::new("test");
        document.add("\"a note\"").expect("added");
        assert_eq!(document.expressions[0].slot, 0);
        assert_eq!(document.next_slot, 1);
    }

    #[test]
    fn document_limits_are_enforced() {
        let mut document = Document::new("test");
        for index in 0..MAX_EXPRESSIONS {
            assert!(document.add(format!("y=x+{index}")).is_some());
        }
        assert!(document.add("y=x").is_none());
        assert!(
            Document::new("test")
                .add("x".repeat(MAX_SOURCE_LEN + 1))
                .is_none()
        );
    }

    #[test]
    fn rgb_hex_round_trip() {
        let colour = Rgb::parse_hex("#1e1e2e").expect("valid");
        assert_eq!(colour, Rgb::new(0x1e, 0x1e, 0x2e));
        assert_eq!(colour.to_hex(), "#1e1e2e");
        assert!(Rgb::parse_hex("#fff").is_none());
        assert!(Rgb::parse_hex("#gggggg").is_none());
    }

    #[test]
    fn ids_are_unique_after_removal() {
        let mut document = Document::new("test");
        let first = document.add("y=x").expect("added");
        document.add("y=2x").expect("added");
        document.remove(first);
        let next = document.add("y=3x").expect("added");
        assert_eq!(next, 3);
    }
}
