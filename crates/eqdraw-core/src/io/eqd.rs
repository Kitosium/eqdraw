//! versioned `.eqd` format with percent-escaped sources and one card per line

use core::fmt::{self, Write as _};
use std::fs;
use std::io;
use std::path::Path;

use crate::ast::CmpOp;
use crate::model::SliderRange;
use crate::model::document::{
    DocId, Document, Expression, ExpressionKind, MAX_EXPRESSIONS, MAX_SOURCE_LEN, Rgb,
};
use crate::model::settings::{AngleMode, ColorDepth, Flavour, LineWidth, Settings};
use crate::plot::viewport::Viewport;

use super::atomic::write_atomic;

/// format version written by this build.
pub const SCHEMA_VERSION: u32 = 1;

/// failure while reading or writing a document.
#[derive(Debug)]
pub enum EqdError {
    /// underlying file-system error.
    Io(io::Error),
    /// the file does not start with the expected magic.
    BadMagic(String),
    /// the file was written by a newer build.
    UnsupportedVersion(u32),
    /// a specific line is malformed.
    Format {
        /// one-based line number.
        line: usize,
        /// human-readable reason.
        message: String,
    },
}

impl fmt::Display for EqdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::BadMagic(header) => write!(f, "not an eqdraw document: `{header}`"),
            Self::UnsupportedVersion(version) => write!(
                f,
                "document version {version} is newer than this build (reads version {SCHEMA_VERSION})"
            ),
            Self::Format { line, message } => write!(f, "line {line}: {message}"),
        }
    }
}

impl core::error::Error for EqdError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for EqdError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// a parsed document plus non-fatal diagnostics.
#[derive(Clone, Debug)]
pub struct Loaded {
    /// the document, already recompiled.
    pub document: Document,
    /// ignored keys, clamped values and other recoverable issues.
    pub warnings: Vec<String>,
}

/// reads and parses a document.
pub fn load(path: &Path) -> Result<Loaded, EqdError> {
    let text = fs::read_to_string(path)?;
    parse(&text)
}

/// renders and atomically saves a document.
pub fn save(document: &Document, path: &Path) -> Result<(), EqdError> {
    write_atomic(path, render(document).as_bytes())?;
    Ok(())
}

/// renders a document to the `.eqd` text format.
#[must_use]
pub fn render(document: &Document) -> String {
    let mut out = String::with_capacity(256 + document.expressions.len() * 64);
    let _ = writeln!(out, "eqdraw-doc {SCHEMA_VERSION}");
    let _ = writeln!(out, "title: {}", escape(&document.title));
    let _ = writeln!(
        out,
        "viewport: {} {} {} {}",
        number(document.viewport.x_min),
        number(document.viewport.x_max),
        number(document.viewport.y_min),
        number(document.viewport.y_max)
    );
    let settings = &document.settings;
    let _ = writeln!(
        out,
        "settings: {} grid={} minor={} axes={} labels={} trace={} theme={} color={} theme_auto={} line={}",
        settings.angle.as_str(),
        on_off(settings.grid),
        on_off(settings.minor_grid),
        on_off(settings.axes),
        on_off(settings.labels),
        on_off(settings.trace),
        settings.theme.as_str(),
        settings.color_depth.as_str(),
        u8::from(settings.theme_auto),
        settings.line_width.as_str()
    );
    for expression in &document.expressions {
        render_expression(&mut out, expression);
    }
    out
}

/// parses the `.eqd` text format.
pub fn parse(text: &str) -> Result<Loaded, EqdError> {
    let mut lines = text.lines().enumerate();
    let Some((_, header)) = lines.next() else {
        return Err(EqdError::Format {
            line: 1,
            message: String::from("empty document"),
        });
    };
    let header = header.trim();
    let mut words = header.split_whitespace();
    if words.next() != Some("eqdraw-doc") {
        return Err(EqdError::BadMagic(header.to_owned()));
    }
    let version = words
        .next()
        .and_then(|word| word.parse::<u32>().ok())
        .ok_or_else(|| EqdError::Format {
            line: 1,
            message: String::from("missing or invalid version"),
        })?;
    if version > SCHEMA_VERSION {
        return Err(EqdError::UnsupportedVersion(version));
    }
    if version == 0 {
        return Err(EqdError::Format {
            line: 1,
            message: String::from("invalid version 0"),
        });
    }

    let mut document = Document::new("Untitled graph");
    let mut warnings = Vec::new();
    for (index, raw) in lines {
        let line_number = index + 1;
        let line = raw.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(value) = line.strip_prefix("title:") {
            match unescape(value.trim_start()) {
                Some(title) => document.title = title,
                None => warnings.push(format!("line {line_number}: invalid escape in title")),
            }
        } else if let Some(value) = line.strip_prefix("viewport:") {
            let values: Vec<f64> = value.split_whitespace().filter_map(parse_number).collect();
            let [x_min, x_max, y_min, y_max] = values.as_slice() else {
                return Err(EqdError::Format {
                    line: line_number,
                    message: String::from("viewport needs four numbers"),
                });
            };
            let Some(viewport) = Viewport::new(*x_min, *x_max, *y_min, *y_max) else {
                return Err(EqdError::Format {
                    line: line_number,
                    message: String::from("viewport is degenerate or non-finite"),
                });
            };
            document.viewport = viewport;
        } else if let Some(value) = line.strip_prefix("settings:") {
            parse_settings(value, &mut document.settings, line_number, &mut warnings);
        } else if let Some(value) = line.strip_prefix("expr ") {
            parse_expression(value, line_number, &mut document, &mut warnings)?;
        } else {
            warnings.push(format!("line {line_number}: ignored unknown directive"));
        }
    }

    document.expressions.shrink_to_fit();
    document.link_functions();
    // reclassification would discard saved slider bounds
    document.next_slot = document.next_free_slot();
    document.id = DocId::default();
    Ok(Loaded { document, warnings })
}

fn render_expression(out: &mut String, expression: &Expression) {
    let _ = write!(
        out,
        "expr {} kind={} slot={} visible={}",
        expression.id,
        expression.kind.as_str(),
        expression.slot,
        u8::from(expression.visible)
    );
    if let Some(colour) = expression.color_override {
        let _ = write!(out, " color={colour}");
    }
    match &expression.kind {
        ExpressionKind::Slider {
            name,
            min,
            max,
            step,
        } => {
            if !name.is_empty() {
                let _ = write!(out, " name={}", escape(name));
            }
            let _ = write!(out, " bounds={},{}", number(*min), number(*max));
            if let Some(step) = step {
                let _ = write!(out, ",{}", number(*step));
            }
        }
        ExpressionKind::Definition { name, params } => {
            if !name.is_empty() {
                let _ = write!(out, " name={}", escape(name));
            }
            if !params.is_empty() {
                let joined = params
                    .iter()
                    .map(|param| escape(param))
                    .collect::<Vec<_>>()
                    .join(",");
                let _ = write!(out, " params={joined}");
            }
        }
        ExpressionKind::Inequality { strict, boundary } => {
            let _ = write!(
                out,
                " boundary={} strict={}",
                cmp_name(*boundary),
                u8::from(*strict)
            );
        }
        ExpressionKind::Parametric { t_min, t_max } => {
            let _ = write!(out, " t={},{}", number(*t_min), number(*t_max));
        }
        ExpressionKind::Polar {
            theta_min,
            theta_max,
        } => {
            let _ = write!(out, " theta={},{}", number(*theta_min), number(*theta_max));
        }
        _ => {}
    }
    out.push_str(" src=");
    out.push_str(&escape(&expression.source));
    out.push('\n');
}

fn parse_settings(raw: &str, settings: &mut Settings, line: usize, warnings: &mut Vec<String>) {
    let mut words = raw.split_whitespace();
    let Some(angle) = words.next() else {
        warnings.push(format!("line {line}: settings line is empty"));
        return;
    };
    match AngleMode::parse(angle) {
        Some(mode) => settings.angle = mode,
        None => warnings.push(format!("line {line}: unknown angle mode `{angle}`")),
    }
    for item in words {
        let Some((key, value)) = item.split_once('=') else {
            warnings.push(format!("line {line}: ignored setting `{item}`"));
            continue;
        };
        match key {
            "grid" => set_bool(value, &mut settings.grid, key, line, warnings),
            "minor" => set_bool(value, &mut settings.minor_grid, key, line, warnings),
            "axes" => set_bool(value, &mut settings.axes, key, line, warnings),
            "labels" => set_bool(value, &mut settings.labels, key, line, warnings),
            "trace" => set_bool(value, &mut settings.trace, key, line, warnings),
            "theme_auto" => set_bool(value, &mut settings.theme_auto, key, line, warnings),
            "theme" => match Flavour::parse(value) {
                Some(flavour) => settings.theme = flavour,
                None => warnings.push(format!("line {line}: unknown theme `{value}`")),
            },
            "color" => match ColorDepth::parse(value) {
                Some(depth) => settings.color_depth = depth,
                None => warnings.push(format!("line {line}: unknown colour depth `{value}`")),
            },
            "line" => match LineWidth::parse(value) {
                Some(width) => settings.line_width = width,
                None => warnings.push(format!("line {line}: unknown line width `{value}`")),
            },
            other => warnings.push(format!("line {line}: ignored setting `{other}`")),
        }
    }
}

fn parse_expression(
    raw: &str,
    line: usize,
    document: &mut Document,
    warnings: &mut Vec<String>,
) -> Result<(), EqdError> {
    let Some((keys, source)) = raw.split_once(" src=") else {
        return Err(EqdError::Format {
            line,
            message: String::from("expression is missing `src=`"),
        });
    };
    let Some(source) = unescape(source) else {
        return Err(EqdError::Format {
            line,
            message: String::from("invalid escape in source"),
        });
    };
    if source.trim().is_empty() {
        warnings.push(format!("line {line}: ignored blank expression"));
        return Ok(());
    }
    if source.len() > MAX_SOURCE_LEN {
        return Err(EqdError::Format {
            line,
            message: format!("source exceeds {MAX_SOURCE_LEN} bytes"),
        });
    }
    if document.expressions.len() >= MAX_EXPRESSIONS {
        warnings.push(format!("line {line}: too many expressions, card ignored"));
        return Ok(());
    }
    let mut words = keys.split_whitespace();
    let id = words
        .next()
        .and_then(|word| word.parse::<u32>().ok())
        .ok_or_else(|| EqdError::Format {
            line,
            message: String::from("expression is missing a numeric id"),
        })?;
    if document
        .expressions
        .iter()
        .any(|expression| expression.id == id)
    {
        let replacement = document
            .expressions
            .iter()
            .map(|expression| expression.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        warnings.push(format!(
            "line {line}: duplicate id {id}, using {replacement}"
        ));
    }
    let id = if document
        .expressions
        .iter()
        .any(|expression| expression.id == id)
    {
        document
            .expressions
            .iter()
            .map(|expression| expression.id)
            .max()
            .unwrap_or(0)
            + 1
    } else {
        id
    };

    let mut expression = Expression::new(id, source);
    let mut stored_kind: Option<ExpressionKind> = None;
    let mut name = String::new();
    let mut params: Vec<String> = Vec::new();
    let mut bounds: Option<(f64, f64, Option<f64>)> = None;
    let mut interval: Option<(f64, f64)> = None;
    let mut boundary: Option<CmpOp> = None;
    let mut strict = true;

    for item in words {
        let Some((key, value)) = item.split_once('=') else {
            warnings.push(format!("line {line}: ignored expression key `{item}`"));
            continue;
        };
        match key {
            "kind" => match ExpressionKind::from_name(value) {
                Some(kind) => stored_kind = Some(kind),
                None => warnings.push(format!("line {line}: unknown kind `{value}`")),
            },
            "slot" => match value.parse::<u8>() {
                Ok(slot) if slot <= 8 => expression.slot = slot,
                _ => warnings.push(format!("line {line}: invalid slot `{value}`")),
            },
            "visible" => match parse_bool(value) {
                Some(visible) => expression.visible = visible,
                None => warnings.push(format!("line {line}: invalid visible `{value}`")),
            },
            "color" => match Rgb::parse_hex(value) {
                Some(colour) => expression.color_override = Some(colour),
                None => warnings.push(format!("line {line}: invalid colour `{value}`")),
            },
            "name" => match unescape(value) {
                Some(decoded) => name = decoded,
                None => warnings.push(format!("line {line}: invalid escape in name")),
            },
            "params" => {
                params = value
                    .split(',')
                    .filter(|part| !part.is_empty())
                    .filter_map(unescape)
                    .collect();
            }
            "bounds" => match SliderRange::parse(value) {
                Some(parsed) => bounds = Some(parsed.parts()),
                None => warnings.push(format!("line {line}: invalid bounds `{value}`")),
            },
            "t" | "theta" => match parse_pair(value) {
                Some(parsed) => interval = Some(parsed),
                None => warnings.push(format!("line {line}: invalid interval `{value}`")),
            },
            "boundary" => match cmp_parse(value) {
                Some(op) => boundary = Some(op),
                None => warnings.push(format!("line {line}: invalid boundary `{value}`")),
            },
            "strict" => match parse_bool(value) {
                Some(parsed) => strict = parsed,
                None => warnings.push(format!("line {line}: invalid strict `{value}`")),
            },
            other => warnings.push(format!("line {line}: ignored expression key `{other}`")),
        }
    }

    if let Some(kind) = stored_kind
        && kind.as_str() != expression.kind.as_str()
    {
        expression.kind = kind;
    }
    match &mut expression.kind {
        ExpressionKind::Slider {
            name: slider_name,
            min,
            max,
            step,
        } => {
            if !name.is_empty() {
                *slider_name = name;
            }
            if let Some((low, high, stride)) = bounds {
                *min = low;
                *max = high;
                *step = stride;
            }
        }
        ExpressionKind::Definition {
            name: definition_name,
            params: definition_params,
        } => {
            if !name.is_empty() {
                *definition_name = name;
            }
            if !params.is_empty() {
                *definition_params = params;
            }
        }
        ExpressionKind::Inequality {
            strict: stored_strict,
            boundary: op,
        } => {
            *stored_strict = strict;
            if let Some(stored_op) = boundary {
                *op = stored_op;
            }
        }
        ExpressionKind::Parametric { t_min, t_max } => {
            if let Some((low, high)) = interval {
                *t_min = low;
                *t_max = high;
            }
        }
        ExpressionKind::Polar {
            theta_min,
            theta_max,
        } => {
            if let Some((low, high)) = interval {
                *theta_min = low;
                *theta_max = high;
            }
        }
        _ => {}
    }
    expression.recompile_current_kind();
    document.expressions.push(expression);
    Ok(())
}

fn set_bool(value: &str, target: &mut bool, key: &str, line: usize, warnings: &mut Vec<String>) {
    match parse_bool(value) {
        Some(parsed) => *target = parsed,
        None => warnings.push(format!("line {line}: invalid {key} value `{value}`")),
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value {
        "1" | "true" | "on" => Some(true),
        "0" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn on_off(value: bool) -> &'static str {
    if value { "on" } else { "off" }
}

fn parse_number(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

fn parse_pair(value: &str) -> Option<(f64, f64)> {
    let (low, high) = value.split_once(',')?;
    let low = parse_number(low.trim())?;
    let high = parse_number(high.trim())?;
    (low < high).then_some((low, high))
}

fn cmp_name(op: CmpOp) -> &'static str {
    match op {
        CmpOp::Eq => "eq",
        CmpOp::Ne => "ne",
        CmpOp::Lt => "lt",
        CmpOp::Le => "le",
        CmpOp::Gt => "gt",
        CmpOp::Ge => "ge",
    }
}

fn cmp_parse(text: &str) -> Option<CmpOp> {
    match text {
        "eq" => Some(CmpOp::Eq),
        "ne" => Some(CmpOp::Ne),
        "lt" => Some(CmpOp::Lt),
        "le" => Some(CmpOp::Le),
        "gt" => Some(CmpOp::Gt),
        "ge" => Some(CmpOp::Ge),
        _ => None,
    }
}

fn number(value: f64) -> String {
    if value.is_finite() {
        format!("{value}")
    } else {
        String::from("0")
    }
}

/// percent-escapes `%`, backslash, newlines and non-printable bytes.
#[must_use]
pub fn escape(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = Vec::with_capacity(text.len());
    for &byte in text.as_bytes() {
        match byte {
            b'%' => out.extend_from_slice(b"%25"),
            b'\\' => out.extend_from_slice(b"%5C"),
            b'\n' => out.extend_from_slice(b"%0A"),
            b'\r' => out.extend_from_slice(b"%0D"),
            0x00..=0x1F | 0x7F => {
                out.extend_from_slice(b"%");
                out.push(HEX[usize::from(byte >> 4)]);
                out.push(HEX[usize::from(byte & 0x0F)]);
            }
            _ => out.push(byte),
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// reverses [`escape`], returning `None` for malformed escapes or invalid
/// UTF-8.
#[must_use]
pub fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes.get(index).copied()?;
        if byte == b'%' {
            let high = hex_value(*bytes.get(index + 1)?)?;
            let low = hex_value(*bytes.get(index + 2)?)?;
            out.push(high << 4 | low);
            index += 3;
        } else {
            out.push(byte);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{SCHEMA_VERSION, escape, parse, render, unescape};
    use crate::ast::CmpOp;
    use crate::model::document::{Document, ExpressionKind, Rgb};
    use crate::model::settings::{ColorDepth, Flavour};
    use crate::plot::viewport::Viewport;

    fn sample() -> Document {
        let mut document = Document::new("Trig & more");
        document.viewport = Viewport::new(-8.0, 8.0, -5.0, 5.0).expect("viewport");
        document.settings.theme = Flavour::Latte;
        document.settings.color_depth = ColorDepth::Truecolor;
        document.add("y=sin(x)").expect("expr");
        document.add("a=1.5").expect("slider");
        document.add("\"a note\"").expect("note");
        document.expressions[0].color_override = Some(Rgb::new(0x89, 0xb4, 0xfa));
        document
    }

    #[test]
    fn round_trips_every_field() {
        let document = sample();
        let text = render(&document);
        assert!(text.starts_with("eqdraw-doc 1\n"));
        let loaded = parse(&text).expect("parses");
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(loaded.document.title, "Trig & more");
        assert_eq!(loaded.document.viewport, document.viewport);
        assert_eq!(loaded.document.settings, document.settings);
        assert_eq!(loaded.document.expressions.len(), 3);
        assert_eq!(loaded.document.expressions[0].source, "y=sin(x)");
        assert_eq!(loaded.document.expressions[0].slot, 1);
        assert_eq!(
            loaded.document.expressions[0].color_override,
            Some(Rgb::new(0x89, 0xb4, 0xfa))
        );
        assert!(loaded.document.expressions[0].compiled.is_some());
        assert!(matches!(
            loaded.document.expressions[1].kind,
            ExpressionKind::Slider { ref name, .. } if name == "a"
        ));
        assert_eq!(loaded.document.expressions[2].kind, ExpressionKind::Note);
    }

    #[test]
    fn loading_links_functions_and_preserves_custom_slider_syntax() {
        let mut doc = Document::default();
        doc.add("y=g(2)");
        doc.add("g(x)=2x*ln(x)");
        doc.add("t_1=1, [10, 20]");
        doc.add("x^2+y^2=t_1");
        doc.add("AB=(A, B)");
        doc.add("a=0, [0; 2*pi]");
        doc.add("A(t_1; g(2))");
        doc.add("B(-1; max(2, 3))");
        let loaded = parse(&render(&doc)).expect("reload");
        assert!(loaded.warnings.is_empty());
        assert_eq!(loaded.document.expressions, doc.expressions);
        assert!(
            loaded
                .document
                .expressions
                .iter()
                .all(|expr| expr.is_valid())
        );
    }

    #[test]
    fn custom_ranges_and_initial_values_survive_saving_and_editing() {
        let mut document = Document::new("slider");
        let id = document.add("a=-2 [-3, 3, 0.25]").expect("added");
        let loaded = parse(&render(&document)).expect("load");
        assert!(loaded.warnings.is_empty());
        let mut document = loaded.document;
        let (range, initial) = document.get(id).expect("card").slider().expect("slider");
        assert_eq!(range.parts(), (-3.0, 3.0, Some(0.25)));
        assert_eq!(initial, -2.0);
        assert!(document.set_source(id, "a=1"));
        assert_eq!(document.get(id).expect("card").slider(), Some((range, 1.0)));
        assert!(document.set_source(id, "a=1 [2,1]"));
        assert!(!document.get(id).expect("card").is_valid());
    }

    #[test]
    fn every_expression_kind_round_trips() {
        let mut document = Document::new("kinds");
        let kinds = [
            ExpressionKind::Explicit,
            ExpressionKind::Implicit,
            ExpressionKind::Inequality {
                strict: true,
                boundary: CmpOp::Ge,
            },
            ExpressionKind::Parametric {
                t_min: 0.0,
                t_max: 6.0,
            },
            ExpressionKind::Polar {
                theta_min: 0.0,
                theta_max: 3.0,
            },
            ExpressionKind::Point,
            ExpressionKind::Segment,
            ExpressionKind::Definition {
                name: String::from("f"),
                params: vec![String::from("x")],
            },
            ExpressionKind::Slider {
                name: String::from("b"),
                min: -2.0,
                max: 4.0,
                step: Some(0.5),
            },
            ExpressionKind::Table,
            ExpressionKind::Note,
        ];
        for (index, kind) in kinds.into_iter().enumerate() {
            let source = match &kind {
                ExpressionKind::Explicit => String::from("y=x"),
                ExpressionKind::Implicit => String::from("x^2+y^2=1"),
                ExpressionKind::Inequality { .. } => String::from("y>=x"),
                ExpressionKind::Parametric { .. } => String::from("(cos(t),sin(t))"),
                ExpressionKind::Polar { .. } => String::from("r=cos(theta)"),
                ExpressionKind::Point => String::from("(1,2)"),
                ExpressionKind::Segment => String::from("AB=[(0;1),(2;3)]"),
                ExpressionKind::Definition { .. } => String::from("f(x)=x^2"),
                ExpressionKind::Slider { .. } => String::from("b=1"),
                ExpressionKind::Table => String::from("table"),
                ExpressionKind::Note => String::from("\"note\""),
                ExpressionKind::Error => String::from("invalid"),
            };
            document
                .expressions
                .push(crate::model::document::Expression::new(
                    u32::try_from(index).expect("id") + 1,
                    source,
                ));
            let last = document.expressions.last_mut().expect("expr");
            last.kind = kind;
            last.slot = u8::try_from(index).expect("slot") % 8 + 1;
        }
        let text = render(&document);
        let loaded = parse(&text).expect("parses");
        assert_eq!(
            loaded.document.expressions.len(),
            document.expressions.len()
        );
        for (left, right) in document
            .expressions
            .iter()
            .zip(&loaded.document.expressions)
        {
            assert_eq!(left.kind, right.kind, "source {}", left.source);
            assert_eq!(left.slot, right.slot);
        }
    }

    #[test]
    fn escapes_newlines_backslashes_and_percent() {
        let source = "y=sin(x)\n# 100% \\ ok";
        let escaped = escape(source);
        assert!(!escaped.contains('\n'));
        assert_eq!(unescape(&escaped).as_deref(), Some(source));
    }

    #[test]
    fn rejects_newer_versions() {
        let error = parse("eqdraw-doc 99\ntitle: future\n").expect_err("must fail");
        assert!(matches!(error, super::EqdError::UnsupportedVersion(99)));
    }

    #[test]
    fn rejects_foreign_files() {
        let error = parse("{\"json\":true}\n").expect_err("must fail");
        assert!(matches!(error, super::EqdError::BadMagic(_)));
    }

    #[test]
    fn unknown_keys_warn_but_load() {
        let text = format!(
            "eqdraw-doc {SCHEMA_VERSION}\ntitle: x\nunknown: 1\nexpr 1 kind=explicit slot=1 visible=1 future=2 src=y=x\n"
        );
        let loaded = parse(&text).expect("parses");
        assert_eq!(loaded.document.expressions.len(), 1);
        assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    }

    #[test]
    fn missing_keys_take_defaults() {
        let text = format!("eqdraw-doc {SCHEMA_VERSION}\nexpr 1 kind=explicit src=y=x\n");
        let loaded = parse(&text).expect("parses");
        assert_eq!(loaded.document.title, "Untitled graph");
        assert_eq!(loaded.document.settings.theme, Flavour::Mocha);
        assert_eq!(loaded.document.settings.color_depth, ColorDepth::Auto);
        assert!(loaded.document.expressions[0].visible);
    }

    #[test]
    fn malformed_viewport_is_fatal() {
        let text = format!("eqdraw-doc {SCHEMA_VERSION}\nviewport: 1 2 3\n");
        assert!(matches!(
            parse(&text),
            Err(super::EqdError::Format { line: 2, .. })
        ));
        let text = format!("eqdraw-doc {SCHEMA_VERSION}\nviewport: 0 0 0 0\n");
        assert!(parse(&text).is_err());
    }

    #[test]
    fn repeated_round_trips_are_stable() {
        let first = render(&sample());
        let second = render(&parse(&first).expect("parses").document);
        assert_eq!(first, second);
    }

    #[test]
    fn expressions_survive_a_newline_in_the_source() {
        let mut document = Document::new("multiline");
        document
            .expressions
            .push(crate::model::document::Expression::new(1, "y=x\n+1"));
        let loaded = parse(&render(&document)).expect("parses");
        assert_eq!(loaded.document.expressions[0].source, "y=x\n+1");
    }
}
