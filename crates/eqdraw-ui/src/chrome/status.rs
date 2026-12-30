use eqdraw_core::model::{AngleMode, Coordinates, Settings};
use eqdraw_core::plot::{Scene, Viewport};
use eqdraw_term::Attrs;

use crate::layout::Rect;
use crate::theme::Token;
use crate::widgets::{Align, Painter};

#[must_use]
pub fn angle_label(angle: AngleMode) -> &'static str {
    match angle {
        AngleMode::Radians => "RAD",
        AngleMode::Degrees => "DEG",
    }
}

pub(crate) fn help_button(area: Rect) -> Option<Rect> {
    let width = if area.width >= 28 { 8 } else { 3 };
    (area.width >= 16 && !area.is_empty())
        .then(|| Rect::new(area.right() - width - 1, area.y, width, 1))
}

pub fn hint(painter: &mut Painter<'_>, area: Rect, document: &eqdraw_core::Document, graph: Rect) {
    let viewport = Scene::projection_with_aspect(
        document.viewport,
        graph.width,
        graph.height,
        painter.cell_aspect,
    )
    .map_or(document.viewport, |projection| projection.vp);
    draw(painter, area, &document.settings, viewport);
}

pub(super) fn draw(painter: &mut Painter<'_>, area: Rect, settings: &Settings, viewport: Viewport) {
    if area.is_empty() {
        return;
    }
    painter.fill(area, Token::BgPanel);
    let end = if let Some(help) = help_button(area) {
        painter.line(
            help,
            if help.width == 8 { "? help" } else { "?" },
            painter.styled(Token::AccentInfo, Token::BgPanel, Attrs::BOLD),
            Align::Centre,
        );
        help.x.saturating_sub(2)
    } else {
        area.right().saturating_sub(1)
    };
    let mut x = area.x + 1;
    let label = match settings.coordinates {
        Coordinates::Cartesian => {
            if end.saturating_sub(x) >= 18 {
                "Cartesian"
            } else {
                "Oxy"
            }
        }
        Coordinates::Polar => "Polar",
    };
    let common = painter.styled(Token::Fg, Token::BgPanel, Attrs::BOLD);
    let angle = painter.style(Token::AccentInfo, Token::BgPanel);
    if let Some(next) = group(painter, area.y, x, end, label, common) {
        x = next;
    }
    if let Some(next) = group(painter, area.y, x, end, angle_label(settings.angle), angle) {
        x = next;
    }

    let exact = bounds(viewport, false);
    let available = usize::from(end.saturating_sub(x));
    let compact;
    let (xs, ys) = if exact.0.len() + exact.1.len() + 6 <= available {
        (&exact.0, &exact.1)
    } else {
        compact = bounds(viewport, true);
        (&compact.0, &compact.1)
    };
    if xs.len() + ys.len() + 6 > available {
        return;
    }
    let value = painter.style(Token::FgMuted, Token::BgPanel);
    for (axis, range) in [('x', xs), ('y', ys)] {
        painter.put(i32::from(x), i32::from(area.y), axis, common);
        let start = x + 2;
        x = group(painter, area.y, start, end, range, value).unwrap_or(end);
    }
}

fn group(
    painter: &mut Painter<'_>,
    y: u16,
    x: u16,
    end: u16,
    text: &str,
    style: eqdraw_term::Style,
) -> Option<u16> {
    let width = u16::try_from(text.len()).ok()?;
    (width <= end.saturating_sub(x)).then_some(())?;
    painter.line(Rect::new(x, y, width, 1), text, style, Align::Left);
    Some(x.saturating_add(width).saturating_add(2))
}

fn bounds(viewport: Viewport, compact: bool) -> (String, String) {
    let range = |low: f64, high: f64| {
        let span = high - low;
        let decimals =
            (1.0 - span.log10().floor()).clamp(if compact { 1.0 } else { 2.0 }, 7.0) as usize;
        let left = number(low, decimals);
        let right = number(high, decimals);
        let (left, right) = if left == right && low < high {
            (format!("{low:e}"), format!("{high:e}"))
        } else {
            (left, right)
        };
        let gap = if compact { "" } else { " " };
        format!("[{left},{gap}{right}]")
    };
    (
        range(viewport.x_min, viewport.x_max),
        range(viewport.y_min, viewport.y_max),
    )
}

fn number(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return "?".into();
    }
    if value != 0.0 && (value.abs() >= 1e6 || value.abs() < 1e-6) {
        return format!("{value:.2e}");
    }
    let mut text = format!("{value:.decimals$}");
    text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    if text == "-0" { "0".into() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn very_large_and_small_values_do_not_fill_the_status_bar() {
        assert_eq!(number(1e120, 2), "1.00e120");
        assert_eq!(number(-1e-80, 2), "-1.00e-80");
        assert_eq!(number(-0.0, 2), "0");
    }
}
