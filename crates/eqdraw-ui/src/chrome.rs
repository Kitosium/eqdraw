mod dialog;
mod status;
pub(crate) use dialog::{Dialog, accent};
pub(crate) use status::help_button;
pub use status::{angle_label, hint};

use eqdraw_core::model::{Document, ExprId, Expression, ExpressionKind, Flavour, LineWidth};
use eqdraw_core::plot::{Viewport, format_tick};
use eqdraw_term::cell::{Attrs, Style};
use eqdraw_term::color::ColorDepth;
use eqdraw_term::width::str_width;

use crate::animation::Sliders;
use crate::layout::Rect;
use crate::theme::Token;
use crate::widgets::{Align, Painter};

#[derive(Clone, Copy, Debug)]
pub struct InputView<'a> {
    pub text: &'a str,
    /// caret position as a byte offset into `text`.
    pub caret: usize,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Warning,
    Error,
}

impl ToastKind {
    fn token(self) -> Token {
        match self {
            Self::Success => Token::AccentSuccess,
            Self::Warning => Token::Warn,
            Self::Error => Token::Error,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TabLabel<'a> {
    pub title: &'a str,
    pub dirty: bool,
}

pub fn tabs(painter: &mut Painter<'_>, layout: &crate::layout::Layout, document: &Document) {
    toolbar(
        painter,
        layout,
        &[TabLabel {
            title: &document.title,
            dirty: false,
        }],
        0,
    );
}

pub(crate) fn file_tab_slots(
    area: Rect,
    count: usize,
    active: usize,
) -> impl Iterator<Item = (usize, Rect)> {
    let end = settings_button(area)
        .or_else(|| save_button(area))
        .or_else(|| new_button(area))
        .map_or(area.right(), |button| button.x.saturating_sub(2));
    let available = end.saturating_sub(area.x.saturating_add(1));
    let shown = count.min(usize::from(available / 11).max(1));
    let shown_width = u16::try_from(shown).unwrap_or(u16::MAX);
    let slot = available.checked_div(shown_width).unwrap_or(0).clamp(1, 24);
    let start = active.saturating_add(1).saturating_sub(shown);
    (start..start + shown)
        .zip(0..shown_width)
        .map(move |(index, i)| {
            let x = area
                .x
                .saturating_add(1)
                .saturating_add(i.saturating_mul(slot));
            (index, Rect::new(x, area.y, slot.saturating_sub(1), 1))
        })
}

pub(crate) fn toolbar(
    painter: &mut Painter<'_>,
    layout: &crate::layout::Layout,
    tabs: &[TabLabel<'_>],
    active: usize,
) {
    let Some(area) = layout.tabs else { return };
    painter.fill(area, Token::BgBase);
    let Some(add) = new_button(area) else { return };
    let dirty = tabs.get(active).is_some_and(|tab| tab.dirty);
    for (rect, label, color) in [
        (Some(add), "+ tab", Token::AccentInfo),
        (
            save_button(area),
            "save",
            if dirty {
                Token::AccentInfo
            } else {
                Token::FgMuted
            },
        ),
        (settings_button(area), "settings", Token::FgMuted),
    ] {
        if let Some(rect) = rect {
            painter.fill(rect, Token::BgPanel);
            painter.line(
                rect,
                label,
                painter.style(color, Token::BgPanel),
                Align::Centre,
            );
        }
    }
    for (index, rect) in file_tab_slots(area, tabs.len(), active) {
        let Some(tab) = tabs.get(index) else {
            continue;
        };
        let marker = u16::from(tab.dirty);
        let limit = rect.width.saturating_sub(2 + marker);
        if limit == 0 {
            continue;
        }
        let alternate;
        let title = if tabs.len() > 1 && tab.title == "Untitled graph" {
            alternate = format!("New {}", index + 1);
            &alternate
        } else {
            tab.title
        };
        let title = crate::widgets::clip(
            title,
            limit,
            painter.mode(),
            painter.ascii() || painter.mode() == eqdraw_term::width::WidthMode::Wide,
        );
        let (fg, bg, attrs) = if active == index {
            (Token::Fg, Token::BgElevated, Attrs::BOLD)
        } else {
            (Token::FgMuted, Token::BgPanel, Attrs::NONE)
        };
        painter.fill(rect, bg);
        let end = painter.text(
            i32::from(rect.x + 1),
            i32::from(rect.y),
            &title,
            painter.styled(fg, bg, attrs),
            i32::from(limit),
        );
        if tab.dirty {
            painter.put(
                end,
                i32::from(rect.y),
                '*',
                accent(painter, Token::Warn, bg, Attrs::BOLD),
            );
        }
    }
}

pub fn list(
    painter: &mut Painter<'_>,
    area: Rect,
    document: &Document,
    selected: usize,
    editing: Option<ExprId>,
    view: &InputView<'_>,
) {
    list_with_sliders(
        painter,
        area,
        document,
        selected,
        (editing, false),
        view,
        &Sliders::default(),
    );
}

pub(crate) fn list_with_sliders(
    painter: &mut Painter<'_>,
    area: Rect,
    document: &Document,
    selected: usize,
    editor: (Option<ExprId>, bool),
    view: &InputView<'_>,
    sliders: &Sliders,
) {
    if area.is_empty() {
        return;
    }
    painter.fill(area, Token::BgBase);
    let (editing, blank_draft) = editor;
    let draft = editing.is_none() && (blank_draft || !view.text.trim().is_empty());
    walk_cards(area, document, selected, draft, |index, card| {
        if let Some(expression) = document.expressions.get(index) {
            let inline = (editing == Some(expression.id)).then_some(view);
            let focused = index == selected && !(view.focused && editing.is_none());
            draw_card(
                painter, card, expression, document, focused, inline, sliders,
            );
        } else if draft && index == document.expressions.len() {
            draw_input_card(painter, card, view);
        } else {
            let style = painter.style(Token::FgDim, Token::BgBase);
            painter.line(
                card.take_rows(1),
                if document.settings.coordinates == eqdraw_core::model::Coordinates::Polar {
                    "  + r = f(theta)"
                } else {
                    "  + type an expression"
                },
                style,
                Align::Left,
            );
        }
        true
    });
}

const CARD_GAP: u16 = 1;
const PADDING: u16 = 2;
const BODY_ROWS: u16 = 2;
const DIAGNOSTIC_ROWS: u16 = 3;
const CARD_ROWS: u16 = PADDING + BODY_ROWS;

pub(crate) fn card_column(area: Rect) -> Rect {
    if area.width < 4 {
        return area;
    }
    Rect::new(area.x + 1, area.y, area.width - 2, area.height)
}

fn compact(expression: &Expression) -> bool {
    expression.error.is_none()
        && matches!(
            expression.kind,
            ExpressionKind::Explicit
                | ExpressionKind::Implicit
                | ExpressionKind::Polar { .. }
                | ExpressionKind::Definition { .. }
                | ExpressionKind::Point
                | ExpressionKind::Segment
                | ExpressionKind::Note
        )
}

fn card_rows(expression: &Expression, selected: bool) -> u16 {
    if compact(expression) {
        return 1 + PADDING;
    }
    CARD_ROWS
        + if selected && expression.error.is_some() {
            DIAGNOSTIC_ROWS
        } else {
            0
        }
}

fn content_rect(card: Rect, single_line: bool) -> Rect {
    let rows = if single_line { 1 } else { BODY_ROWS };
    if card.height >= rows + PADDING {
        Rect::new(card.x, card.y + 1, card.width, card.height - PADDING)
    } else {
        card
    }
}

fn card_body(
    painter: &mut Painter<'_>,
    card: Rect,
    background: Token,
    rail: Style,
    single_line: bool,
) -> Rect {
    painter.fill(card, background);
    painter.edge(card, rail);
    content_rect(card, single_line)
}

fn walk_cards(
    area: Rect,
    document: &Document,
    selected: usize,
    draft: bool,
    mut visit: impl FnMut(usize, Rect) -> bool,
) {
    let area = card_column(area);
    if area.is_empty() {
        return;
    }
    let mut y = area.y;
    let bottom = area.bottom();
    let prompt = if area.height >= 3 { 1 + CARD_GAP } else { 0 };
    let reserve = prompt + if draft { 1 + CARD_GAP } else { 0 };
    let mut first = selected.min(document.expressions.len().saturating_sub(1));
    if let Some(current) = document.expressions.get(first) {
        let mut space = area
            .height
            .saturating_sub(reserve + card_rows(current, true));
        while first > 0 {
            let previous = card_rows(&document.expressions[first - 1], false) + CARD_GAP;
            if previous > space {
                break;
            }
            first -= 1;
            space -= previous;
        }
    }
    for (index, expression) in document.expressions.iter().enumerate().skip(first) {
        let available = bottom.saturating_sub(y);
        if available <= reserve {
            break;
        }
        let wanted = card_rows(expression, index == selected);
        let height = wanted.min(available - reserve);
        let card = Rect::new(area.x, y, area.width, height);
        if !visit(index, card) {
            return;
        }
        y = y.saturating_add(height + CARD_GAP);
    }
    let mut index = document.expressions.len();
    if draft {
        let height = bottom
            .saturating_sub(y)
            .saturating_sub(prompt)
            .min(CARD_ROWS);
        if height > 0 && !visit(index, Rect::new(area.x, y, area.width, height)) {
            return;
        }
        y = y.saturating_add(height + CARD_GAP);
        index += 1;
    }
    if y < bottom {
        let _ = visit(index, Rect::new(area.x, y, area.width, bottom - y));
    }
}

#[must_use]
pub fn card_at(area: Rect, document: &Document, selected: usize, row: u16) -> Option<usize> {
    card_at_with_draft(area, document, selected, row, false)
}

pub(crate) fn card_at_with_draft(
    area: Rect,
    document: &Document,
    selected: usize,
    row: u16,
    draft: bool,
) -> Option<usize> {
    let mut hit = None;
    walk_cards(area, document, selected, draft, |index, card| {
        if row >= card.y && row < card.bottom() {
            hit = Some(index);
            false
        } else {
            true
        }
    });
    hit
}

fn draw_card(
    painter: &mut Painter<'_>,
    card: Rect,
    expression: &Expression,
    document: &Document,
    focused: bool,
    inline: Option<&InputView<'_>>,
    sliders: &Sliders,
) {
    let background = if focused {
        Token::BgElevated
    } else {
        Token::BgPanel
    };
    let owner = crate::theme::colour_owner(document, expression);
    let mismatch = expression.coordinate_error(document.settings.coordinates);
    let rail = match expression.error {
        None if mismatch.is_some() => painter.style(Token::Warn, background),
        Some(_) => painter.style(Token::Error, background),
        None if !owner.kind.takes_slot() => painter.style(Token::FgDim, background),
        None => painter.expression_style(owner, background),
    };
    let single_line = compact(expression);
    let card = card_body(painter, card, background, rail, single_line);
    if card.is_empty() {
        return;
    }

    if card.height >= 5
        && inline.is_none()
        && let Some(error) = &expression.error
    {
        diagnostic(painter, card, background, &expression.source, error);
        return;
    }
    if inline.is_none() && expression.slider().is_some() {
        draw_slider(painter, card, expression, background, sliders, rail);
        return;
    }
    let indent = if expression.kind == ExpressionKind::Note {
        2
    } else {
        3
    };
    let source_x = i32::from(card.x) + i32::from(indent);
    if let Some(view) = inline {
        let glyph_style = painter.style(Token::FgMuted, background);
        if !single_line {
            painter.put(
                i32::from(card.x) + 1,
                i32::from(card.y),
                kind_glyph(&expression.kind),
                glyph_style,
            );
        }
        draw_editable_line(
            painter,
            source_x,
            i32::from(card.y),
            i32::from(card.right()) - 1,
            view,
            background,
            None,
            rail,
        );
        let style = painter.styled(Token::AccentHighlight, background, Attrs::BOLD);
        painter.line(
            Rect::new(card.right().saturating_sub(6), card.y, 5, 1),
            "edit",
            style,
            Align::Right,
        );
    } else {
        let source_style = if !expression.visible || mismatch.is_some() {
            painter.styled(Token::FgDim, background, Attrs::NONE)
        } else if expression.error.is_some() {
            painter.styled(Token::Fg, background, Attrs::UNDERLINE)
        } else if expression.kind.takes_slot() {
            rail
        } else {
            painter.style(Token::Fg, background)
        };
        let glyph_style = painter.style(Token::FgMuted, background);
        if !single_line {
            painter.put(
                i32::from(card.x) + 1,
                i32::from(card.y),
                kind_glyph(&expression.kind),
                glyph_style,
            );
        }
        if mismatch.is_some() {
            painter.put(i32::from(card.x) + 1, i32::from(card.y), '!', rail);
        }
        let source = display_source(expression);
        painter.text(
            source_x,
            i32::from(card.y),
            &source,
            source_style,
            i32::from(card.width.saturating_sub(indent + 1)),
        );
    }

    if card.height >= 2 && !single_line && expression.slider().is_none() {
        let indent = i32::from(card.x) + 2;
        let (label, value, token) = analysis(expression);
        let arrow = painter.style(Token::FgDim, background);
        painter.put(indent, i32::from(card.y) + 1, '▸', arrow);
        let label_style = painter.style(Token::FgMuted, background);
        let end = painter.text(
            indent + 2,
            i32::from(card.y) + 1,
            &label,
            label_style,
            i32::from(card.width.saturating_sub(4)),
        );
        let value_style = painter.style(token, background);
        let value_width = i32::try_from(str_width(&value, painter.mode())).unwrap_or(0);
        let right = i32::from(card.right()) - 1;
        let value_x = (end + 2).max(right - value_width);
        if value_x < right {
            painter.text(
                value_x,
                i32::from(card.y) + 1,
                &value,
                value_style,
                right - value_x,
            );
        }
    }
}

fn diagnostic(
    painter: &mut Painter<'_>,
    card: Rect,
    background: Token,
    source: &str,
    error: &eqdraw_core::ParseError,
) {
    let width = usize::from(card.width.saturating_sub(3));
    if width == 0 {
        return;
    }
    let left = i32::from(card.x) + 2;
    let top = i32::from(card.y);
    let mode = painter.mode();
    let normal = painter.style(Token::Fg, background);
    let warning = painter.style(Token::Error, background);
    let muted = painter.style(Token::FgMuted, background);
    let mut start = error.span.start.min(source.len());
    while !source.is_char_boundary(start) {
        start -= 1;
    }
    let column = source[..start].chars().count() + 1;
    let mut offset = start;
    let mut caret = 0;
    for (index, ch) in source[..start].char_indices().rev() {
        let cells = eqdraw_term::width::char_width(ch, mode);
        if caret + cells >= width.saturating_sub(2) {
            break;
        }
        caret += cells;
        offset = index;
    }
    let limit = i32::from(card.width.saturating_sub(3));
    painter.text(left, top, &source[offset..], normal, limit);
    painter.put(
        left + i32::try_from(caret).unwrap_or(0),
        top + 1,
        '^',
        warning,
    );
    painter.text(left, top + 2, &format!("! column {column}"), warning, limit);
    painter.text(left, top + 3, &error.to_string(), normal, limit);
    painter.text(left, top + 4, error.hint(), muted, limit);
}

fn display_source(expression: &Expression) -> std::borrow::Cow<'_, str> {
    if let Some((body, _)) = expression.source.split_once('[')
        && let Some(compiled) = &expression.compiled
        && compiled.ast.input_domain(compiled.x_slot).is_some()
        && let Some((lo, hi)) = expression.bound_labels()
    {
        let body = body.trim_end().trim_end_matches(',').trim_end();
        return format!("{body} [{lo}; {hi}]").into();
    }
    expression.source.as_str().into()
}

fn track(card: Rect) -> Option<Rect> {
    if card.height < 2 || card.width < 12 {
        return None;
    }
    let start = 5;
    Some(Rect::new(
        card.x + start,
        card.y + 1,
        card.width - start - 2,
        1,
    ))
}

pub(crate) fn slider_track(
    area: Rect,
    document: &Document,
    selected: usize,
    index: usize,
    draft: bool,
) -> Option<Rect> {
    let mut result = None;
    walk_cards(area, document, selected, draft, |i, card| {
        if i != index {
            return true;
        }
        result = track(content_rect(card, false));
        false
    });
    result
}

fn slider_number(value: f64) -> String {
    if value != 0.0 && !(1e-4..1e5).contains(&value.abs()) {
        return format_tick(value);
    }
    let text = format!("{value:.6}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn draw_slider(
    painter: &mut Painter<'_>,
    card: Rect,
    expression: &Expression,
    background: Token,
    sliders: &Sliders,
    active: Style,
) {
    let ExpressionKind::Slider { name, min, max, .. } = &expression.kind else {
        return;
    };
    let Some((range, initial)) = expression.slider() else {
        return;
    };
    let value = sliders
        .preview
        .get(&expression.id)
        .copied()
        .unwrap_or(initial);
    let state = if sliders.playing(expression.id) {
        "‖"
    } else {
        "▸"
    };
    let left = i32::from(card.x) + 2;
    let top = i32::from(card.y);
    let right = i32::from(card.right()) - 1;
    let muted = painter.style(Token::FgMuted, background);
    let assignment = format!("{name}={}", slider_number(value));
    let end = painter.text(left + 1, top, &assignment, active, right - left - 1);
    let bounds = expression.bound_labels().map_or_else(
        || format!("[{}; {}]", slider_number(*min), slider_number(*max)),
        |(lo, hi)| format!("[{lo}; {hi}]"),
    );
    if i32::try_from(bounds.len()).is_ok_and(|width| width < right - end) {
        painter.text(end + 1, top, &bounds, muted, right - end - 1);
    }
    let Some(bar) = track(card) else {
        return;
    };
    let inactive = painter.style(Token::FgDim, background);
    painter.line(
        Rect::new(card.x + 2, bar.y, 2, 1),
        state,
        active,
        Align::Right,
    );
    let position = (range.fraction(value) * f64::from(bar.width - 1)).round();
    for i in 0..bar.width {
        let style = if f64::from(i) <= position {
            active
        } else {
            inactive
        };
        let ch = if f64::from(i) == position {
            '•'
        } else {
            '·'
        };
        painter.put(i32::from(bar.x + i), i32::from(bar.y), ch, style);
    }
}

#[must_use]
pub fn kind_glyph(kind: &ExpressionKind) -> char {
    match kind {
        ExpressionKind::Explicit => 'y',
        ExpressionKind::Implicit => 'x',
        ExpressionKind::Inequality { .. } => '<',
        ExpressionKind::Parametric { .. } => 't',
        ExpressionKind::Polar { .. } => 'r',
        ExpressionKind::Point => '•',
        ExpressionKind::Segment => '─',
        ExpressionKind::Definition { .. } => '{',
        ExpressionKind::Slider { .. } => ' ',
        ExpressionKind::Table => 'T',
        ExpressionKind::Note => '"',
        ExpressionKind::Error => '!',
    }
}

fn analysis(expression: &Expression) -> (String, String, Token) {
    if let Some(error) = &expression.error {
        return (String::from("error"), error.to_string(), Token::Error);
    }
    match &expression.kind {
        ExpressionKind::Explicit
        | ExpressionKind::Definition { .. }
        | ExpressionKind::Implicit
        | ExpressionKind::Point
        | ExpressionKind::Segment
        | ExpressionKind::Note
        | ExpressionKind::Polar { .. }
        | ExpressionKind::Slider { .. } => (String::new(), String::new(), Token::Fg),
        ExpressionKind::Inequality { strict, .. } => (
            String::from("region"),
            String::from(if *strict { "strict" } else { "inclusive" }),
            Token::Fg,
        ),
        ExpressionKind::Parametric { .. } => (
            String::from("curve"),
            String::from("not plotted yet"),
            Token::Warn,
        ),
        ExpressionKind::Table => (
            String::from("table"),
            String::from("not editable yet"),
            Token::Warn,
        ),
        ExpressionKind::Error => (
            String::from("error"),
            String::from("could not classify"),
            Token::Error,
        ),
    }
}

fn draw_input_card(painter: &mut Painter<'_>, card: Rect, view: &InputView<'_>) {
    if card.is_empty() {
        return;
    }
    let background = if view.focused {
        Token::BgElevated
    } else {
        Token::BgPanel
    };
    let rail = painter.style(
        if view.focused {
            Token::AccentAuthor
        } else {
            Token::FgDim
        },
        background,
    );
    let card = card_body(painter, card, background, rail, false);
    if card.is_empty() {
        return;
    }

    let left = i32::from(card.x) + 2;
    let right = i32::from(card.right()) - 1;
    draw_editable_line(
        painter,
        left,
        i32::from(card.y),
        right,
        view,
        background,
        Some("> "),
        painter.style(Token::Fg, background),
    );
    if card.height >= 2 {
        let style = painter.style(Token::FgDim, background);
        painter.text(
            left,
            i32::from(card.y) + 1,
            "enter to add",
            style,
            right - left,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_editable_line(
    painter: &mut Painter<'_>,
    left: i32,
    y: i32,
    right: i32,
    view: &InputView<'_>,
    background: Token,
    prompt: Option<&str>,
    text_style: Style,
) {
    if right <= left {
        return;
    }
    let mut cursor = left;
    if let Some(prompt) = prompt {
        let style = painter.style(Token::AccentAuthor, background);
        cursor = painter.text(cursor, y, prompt, style, right - cursor);
    }
    let available = right - cursor;
    if available <= 0 {
        return;
    }
    let caret_chars = char_count(view.text, view.caret);
    let keep = usize::try_from((available * 7 / 10).max(1)).unwrap_or(1);
    let scroll = caret_chars.saturating_sub(keep);
    let visible: String = view.text.chars().skip(scroll).collect();
    painter.text(cursor, y, &visible, text_style, available);

    if view.focused {
        let caret = caret_style(painter, background);
        let before: String = view
            .text
            .chars()
            .skip(scroll)
            .take(caret_chars.saturating_sub(scroll))
            .collect();
        let offset = i32::try_from(str_width(&before, painter.mode())).unwrap_or(0);
        let x = cursor + offset;
        if x < right {
            let ch = view
                .text
                .chars()
                .nth(caret_chars)
                .filter(|ch| !ch.is_control())
                .unwrap_or(' ');
            painter.put(x, y, ch, caret);
        }
    }
}

fn caret_style(painter: &Painter<'_>, background: Token) -> Style {
    if painter.theme().depth() == ColorDepth::Mono {
        Style::colours(
            painter.theme().get(Token::Fg),
            painter.theme().get(background),
        )
        .with_attrs(Attrs::REVERSE)
    } else {
        Style::colours(
            painter.theme().get(background),
            painter.theme().get(Token::AccentInfo),
        )
    }
}

fn char_count(text: &str, byte_offset: usize) -> usize {
    let offset = byte_offset.min(text.len());
    let mut count = 0;
    for (index, _) in text.char_indices() {
        if index >= offset {
            break;
        }
        count += 1;
    }
    count
}

pub fn toast(painter: &mut Painter<'_>, area: Rect, text: &str, kind: ToastKind) {
    if area.is_empty() {
        return;
    }
    painter.fill(area, Token::BgWell);
    let rail = painter.style(kind.token(), Token::BgWell);
    painter.rail(area, rail);
    let style = painter.style(Token::Fg, Token::BgWell);
    painter.text(
        i32::from(area.x) + 2,
        i32::from(area.y) + 1,
        text,
        style,
        i32::from(area.width.saturating_sub(4)),
    );
    let close = painter.style(Token::FgMuted, Token::BgWell);
    painter.put(
        i32::from(area.right()) - 2,
        i32::from(area.y) + 1,
        '×',
        close,
    );
}

pub(crate) fn new_button(tabs: Rect) -> Option<Rect> {
    let width = 7;
    (tabs.width >= 10 && !tabs.is_empty())
        .then(|| Rect::new(tabs.right() - 1 - width, tabs.y, width, 1))
}

pub(crate) fn save_button(tabs: Rect) -> Option<Rect> {
    let add = new_button(tabs)?;
    (tabs.width >= 28).then(|| Rect::new(add.x - 7, tabs.y, 6, 1))
}

pub(crate) fn settings_button(tabs: Rect) -> Option<Rect> {
    let save = save_button(tabs)?;
    (tabs.width >= 40).then(|| Rect::new(save.x - 11, tabs.y, 10, 1))
}

pub(crate) fn save_layout(screen: Rect, has_message: bool) -> Dialog {
    Dialog::new(screen, 8 + u16::from(has_message))
}

pub(crate) fn save_dialog(
    painter: &mut Painter<'_>,
    screen: Rect,
    view: &InputView<'_>,
    message: Option<&str>,
    overwrite: bool,
) {
    if screen.width < 20 || screen.height < 8 {
        return;
    }
    let dialog = save_layout(screen, message.is_some());
    let top = dialog.body_y();
    dialog.panel(
        painter,
        if overwrite {
            "confirm overwrite"
        } else {
            "save as"
        },
    );
    let field = dialog.row(top + 1);
    painter.line(
        dialog.row(top),
        "File name or path",
        painter.styled(Token::Fg, Token::BgPanel, Attrs::BOLD),
        Align::Left,
    );
    painter.fill(field, Token::BgWell);
    draw_editable_line(
        painter,
        i32::from(field.x) + 1,
        i32::from(field.y),
        i32::from(field.right()) - 1,
        view,
        Token::BgWell,
        None,
        painter.style(Token::Fg, Token::BgWell),
    );
    if let Some(message) = message {
        painter.line(
            dialog.row(field.y + 1),
            message,
            accent(painter, Token::Warn, Token::BgPanel, Attrs::BOLD),
            Align::Left,
        );
    }
    let primary = if !overwrite {
        "save"
    } else if dialog.primary.width < 9 {
        "replace"
    } else {
        "overwrite"
    };
    dialog.actions(
        painter,
        primary,
        if overwrite {
            Token::Warn
        } else {
            Token::AccentInfo
        },
    );
}

const SHORTCUTS: &[(&str, &str, &str, &str)] = &[
    ("", "graph, list and editor", "", "editor"),
    ("tab / shift+tab", "cycle focus", "tab", "focus"),
    ("↑ ↓", "select expression", "↑ ↓", "select"),
    ("enter", "edit selected, or add", "enter", "edit/add"),
    ("space", "hide curve / play slider", "space", "hide/play"),
    ("c / C", "next / previous colour", "c / C", "colour"),
    ("← →", "step slider", "← →", "slider"),
    ("[ / ]", "slower / faster", "[ / ]", "speed"),
    ("m", "playback mode", "m", "play mode"),
    ("", "view", "", "view"),
    ("f3 / ctrl+p", "settings", "f3", "settings"),
    ("ctrl + / -", "zoom in / out", "^+ / ^-", "zoom"),
    ("ctrl + ←↑↓→", "pan", "^←↑↓→", "pan"),
    ("ctrl+0", "reset view", "ctrl+0", "reset"),
    ("", "document", "", "document"),
    ("ctrl+z / ctrl+y", "undo / redo", "^z / ^y", "undo/redo"),
    ("ctrl+c / ctrl+x", "copy / cut", "^c / ^x", "copy/cut"),
    ("ctrl+v", "paste", "ctrl+v", "paste"),
    ("ctrl+s / f2", "save / save as", "^s / f2", "save/as"),
    (
        "ctrl+t / ctrl+w",
        "new / close tab",
        "^t / ^w",
        "new/close tab",
    ),
    (
        "ctrl+b / ctrl+f",
        "previous / next tab",
        "^b / ^f",
        "switch tab",
    ),
    ("ctrl+q", "quit", "ctrl+q", "quit"),
];

pub(crate) fn help_layout(screen: Rect) -> (Dialog, usize) {
    let full_height = SHORTCUTS.len() as u16 + 6;
    let dialog = Dialog::new(screen, full_height);
    let max = if dialog.area.height == full_height {
        0
    } else {
        SHORTCUTS
            .len()
            .saturating_sub(usize::from(dialog.area.height.saturating_sub(5)))
    };
    (dialog, max)
}

pub fn help(painter: &mut Painter<'_>, screen: Rect) {
    help_at(painter, screen, 0);
}

pub(crate) fn help_at(painter: &mut Painter<'_>, screen: Rect, offset: usize) {
    let (dialog, max) = help_layout(screen);
    let area = dialog.area;
    if area.width < 20 || area.height < 4 {
        return;
    }
    dialog.panel(painter, "help");
    let offset = offset.min(max);
    let keys = painter.styled(Token::Fg, Token::BgPanel, Attrs::BOLD);
    let text = painter.style(Token::Fg, Token::BgPanel);
    let quiet = painter.style(Token::FgMuted, Token::BgPanel);
    let heading = accent(painter, Token::AccentInfo, Token::BgPanel, Attrs::BOLD);
    let footer = dialog.primary.y + u16::from(max == 0);
    let start = dialog.body_y();
    let mut y = start;
    for &(key, description, short_key, short_description) in &SHORTCUTS[offset..] {
        if max == 0 && key.is_empty() && y > start {
            y += 1;
        }
        if y >= footer {
            break;
        }
        let row = dialog.row(y);
        y += 1;
        let (key, description, width) = match row.width {
            43.. => (key, description, 19),
            40.. => (key, description, 16),
            26.. => (key, short_description, 16),
            _ => (short_key, short_description, 8),
        };
        if key.is_empty() {
            painter.line(row, description, heading, Align::Left);
        } else {
            painter.line(row.take_cols(width - 1), key, keys, Align::Left);
            painter.line(
                Rect::new(row.x + width, row.y, row.width - width, 1),
                description,
                text,
                Align::Left,
            );
        }
    }
    if max > 0 {
        let row = dialog.row(dialog.primary.y);
        let hint = format!("↑↓ scroll  {}/{}", offset + 1, max + 1);
        painter.line(row, &hint, quiet, Align::Right);
        if row.width >= 28 {
            painter.line(row, "Esc close", quiet, Align::Left);
        }
    }
}

#[must_use]
pub fn settings_line(flavour: Flavour, width: LineWidth, viewport: Viewport) -> String {
    format!(
        "{} · {} · {:.2}×",
        flavour.as_str(),
        width.as_str(),
        20.0 / viewport.width()
    )
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{InputView, ToastKind, angle_label, card_at, hint, kind_glyph, list, tabs, toast};
    use crate::layout::Layout;
    use crate::theme::{Theme, Token};
    use crate::widgets::Painter;
    use eqdraw_core::model::settings::Flavour;
    use eqdraw_core::model::{AngleMode, Document, ExpressionKind};
    use eqdraw_term::cell::Surface;
    use eqdraw_term::color::ColorDepth;
    use eqdraw_term::width::WidthMode;

    fn surface(width: u16, height: u16) -> Surface {
        Surface::new(width, height).expect("surface")
    }

    fn theme() -> Theme {
        Theme::new(Flavour::Mocha, ColorDepth::Truecolor)
    }

    fn document() -> Document {
        document_with(&["y=sin(x)", "a = 1.0"])
    }

    fn document_with(sources: &[&str]) -> Document {
        let mut document = Document::new("New graph");
        for source in sources {
            document.add(*source);
        }
        document
    }

    fn text(surface: &Surface) -> String {
        let mut out = String::new();
        for row in 0..surface.rows() {
            out.push_str(&surface.row_text(row));
            out.push('\n');
        }
        out
    }

    #[test]
    fn the_tab_strip_names_the_document() {
        let layout = Layout::for_size(100, 30);
        let mut surface = surface(100, 30);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        tabs(&mut painter, &layout, &document());
        let text = text(&surface);
        assert!(text.contains("New graph"));
        assert!(text.contains('+'));
        assert!(!text.contains('▍'));
    }

    fn view(text: &str, caret: usize, focused: bool) -> InputView<'_> {
        InputView {
            text,
            caret,
            focused,
        }
    }

    #[test]
    fn cards_have_solid_padding_and_one_blank_row_between_them() {
        let document = document_with(&["y=sin(x)", "y=x"]);
        let area = crate::layout::Rect::new(0, 0, 40, 12);
        let mut surface = surface(40, 12);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(&mut painter, area, &document, 0, None, &view("", 0, false));
        let pad = surface.get(2, 0).expect("top padding");
        assert_eq!(pad.ch, ' ');
        assert_eq!(pad.bg, theme().get(Token::BgElevated));
        let pad_edge = surface.get(1, 0).expect("padding edge");
        assert_eq!(pad_edge.ch, '┃');
        assert_eq!(pad_edge.fg, theme().series(1));
        assert_eq!(pad_edge.bg, theme().get(Token::BgElevated));
        let body_edge = surface.get(1, 1).expect("body edge");
        assert_eq!(body_edge.ch, '┃');
        assert_eq!(body_edge.fg, theme().series(1));
        assert_eq!(body_edge.bg, theme().get(Token::BgElevated));
        for x in 1..39 {
            assert_eq!(surface.get(x, 0), surface.get(x, 2));
            assert_eq!(surface.get(x, 4), surface.get(x, 6));
            for row in [3, 7] {
                let gap = surface.get(x, row).expect("gap");
                assert_eq!(gap.ch, ' ');
                assert_eq!(gap.bg, theme().get(Token::BgBase));
            }
        }
        let second = surface.get(1, 6).expect("bottom edge");
        assert_eq!(second.ch, '┃');
        assert_eq!(second.fg, theme().series(2));
        assert_eq!(second.bg, theme().get(Token::BgPanel));
    }

    #[test]
    fn ascii_cards_have_the_same_solid_bottom_row() {
        let document = document_with(&["y=x"]);
        let area = crate::layout::Rect::new(0, 0, 40, 6);
        let mut surface = surface(40, 6);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, true);
        list(&mut painter, area, &document, 0, None, &view("", 0, false));
        let row = surface.row_text(2);
        assert!(!row.chars().any(|ch| ch as u32 > 0x7F), "{row:?}");
        assert_eq!(row, surface.row_text(0));
        assert!(surface.row_text(3).trim().is_empty());
        assert!(surface.row_text(4).contains("+ type an expression"));
    }

    #[test]
    fn slash_note_has_one_source_row_and_a_plain_right_edge() {
        let mut surface = surface(40, 10);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            crate::layout::Rect::new(0, 0, 40, 10),
            &document_with(&["// Note", "y=x"]),
            0,
            None,
            &view("", 0, false),
        );
        assert!(surface.row_text(1).starts_with(" ┃ // Note"));
        for y in 0..3 {
            let edge = surface.get(38, y).expect("right margin");
            assert_eq!(edge.ch, ' ');
            assert_eq!(edge.bg, theme().get(Token::BgElevated));
        }
        assert!(surface.row_text(3).trim().is_empty());
        assert!(surface.row_text(5).contains("y=x"));
        assert!(!text(&surface).contains("never evaluated"));
    }

    #[test]
    fn cards_show_the_source_without_redundant_labels() {
        let area = crate::layout::Rect::new(0, 0, 40, 10);
        let mut surface = surface(40, 10);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document(),
            0,
            None,
            &view("", 0, false),
        );
        let text = text(&surface);
        assert!(text.contains("y=sin(x)"));
        assert!(!text.contains("curve"));
        assert!(!text.contains("slider"));
        assert!(text.contains('▸'));
        assert!(text.contains('┃'));
    }

    #[test]
    fn slider_and_curve_share_the_same_colours_without_series_badges() {
        let document = document_with(&["p=2", "y=px+1", "y<3"]);
        let mut surface = surface(50, 16);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            crate::layout::Rect::new(0, 0, 50, 16),
            &document,
            0,
            None,
            &view("", 0, false),
        );
        let body = text(&surface);
        assert!(!body.contains("series"), "{body}");
        assert!(body.contains("p=2") && !body.contains("slider") && !body.contains("curve"));
        for (x, y) in [(1, 0), (4, 1), (5, 1), (6, 1), (12, 2), (1, 5), (4, 6)] {
            assert_eq!(
                surface.get(x, y).expect("colour").fg,
                theme().series(2),
                "at {x},{y}"
            );
        }
        assert!(surface.row_text(2).contains(" ┃  ▸ ·"));
        assert!(!surface.row_text(7).contains('▸'));
    }

    #[test]
    fn a_selected_invalid_card_shows_a_diagnostic() {
        let mut document = Document::new("test");
        document.add("y=sin(");
        let area = crate::layout::Rect::new(0, 0, 50, 12);
        let mut surface = surface(50, 12);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(&mut painter, area, &document, 0, None, &view("", 0, false));
        let text = text(&surface);
        assert!(
            text.contains("! column 7"),
            "diagnostic block missing:\n{text}"
        );
        assert!(text.contains('^'), "caret missing:\n{text}");
        for y in 0..7 {
            for x in 1..49 {
                assert_eq!(
                    surface.get(x, y).expect("card").bg,
                    theme().get(Token::BgElevated),
                    "at {x},{y}"
                );
            }
        }
    }

    #[test]
    fn the_editor_lives_in_the_empty_slot() {
        let area = crate::layout::Rect::new(0, 0, 40, 5);
        let mut surface = surface(40, 5);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document_with(&[]),
            0,
            None,
            &view("y=cos(x)", 8, true),
        );
        let body = text(&surface);
        assert!(body.contains("> y=cos(x)"), "{body}");
        assert!(body.contains("enter to add"), "{body}");
        assert_eq!(
            surface.get(1, 1).expect("editor cell").bg,
            theme().get(Token::BgElevated),
            "the focused editor should be a filled card"
        );
        assert!(
            !body
                .chars()
                .any(|ch| matches!(ch, '╭' | '╮' | '╰' | '╯' | '─' | '│')),
            "the editor must not draw a border:\n{body}"
        );
    }

    #[test]
    fn a_focused_empty_input_keeps_the_placeholder_intact() {
        let area = crate::layout::Rect::new(0, 0, 50, 5);
        let mut surface = surface(50, 5);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document_with(&[]),
            0,
            None,
            &view("", 0, true),
        );
        let body = text(&surface);
        assert!(body.contains("type an expression"), "{body}");
        assert!(!body.contains('┃'));
        assert!(!body.contains("enter to add"));
        assert_eq!(
            surface.get(1, 0).expect("page").bg,
            theme().get(Token::BgBase)
        );
    }

    #[test]
    fn the_caret_is_reverse_video() {
        let area = crate::layout::Rect::new(0, 0, 30, 5);
        let mut surface = surface(30, 5);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document_with(&[]),
            0,
            None,
            &view("ab", 1, true),
        );
        let caret = surface.get(6, 0).expect("caret cell");
        assert_eq!(caret.ch, 'b');
        assert_eq!(caret.bg, theme().get(Token::AccentInfo));
    }

    #[test]
    fn editing_a_card_replaces_its_source_in_place() {
        let document = document_with(&["y=sin(x)"]);
        let id = document.expressions[0].id;
        let area = crate::layout::Rect::new(0, 0, 40, 8);
        let mut surface = surface(40, 8);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document,
            0,
            Some(id),
            &view("y=cos(x)", 8, true),
        );
        let body = text(&surface);
        assert!(body.contains("y=cos(x)"), "{body}");
        assert!(!body.contains("y=sin(x)"), "stale source kept: {body}");
        assert!(body.contains("edit"), "edit badge missing: {body}");
    }

    #[test]
    fn long_input_scrolls_to_keep_the_caret_visible() {
        let area = crate::layout::Rect::new(0, 0, 30, 5);
        let mut surface = surface(30, 5);
        let text_input = "y=".to_owned() + &"x+".repeat(40) + "1";
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document_with(&[]),
            0,
            None,
            &view(&text_input, text_input.len(), true),
        );
        let row = surface.row_text(0);
        assert!(row.contains('1'), "caret end is missing: {row:?}");
        assert!(!row.contains("y="), "the start should have scrolled away");
    }

    #[test]
    fn the_hint_line_summarises_the_view() {
        let area = crate::layout::Rect::new(0, 0, 100, 1);
        let mut surface = surface(100, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        hint(
            &mut painter,
            area,
            &document(),
            crate::layout::Rect::new(0, 0, 60, 20),
        );
        let row = surface.row_text(0);
        assert!(row.contains("RAD"));
        assert!(row.contains("Cartesian"));
        assert!(!row.contains("mocha"));
        assert!(row.contains("help"));
        assert!(row.contains("y [-6.67, 6.67]"), "{row:?}");
    }

    #[test]
    fn compact_status_keeps_whole_ranges_or_hides_them_together() {
        for width in [20, 35, 60, 100] {
            let mut surface = surface(width, 1);
            let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, true);
            let mut doc = document();
            doc.settings.coordinates = eqdraw_core::model::Coordinates::Polar;
            doc.settings.angle = AngleMode::Degrees;
            let area = crate::layout::Rect::new(0, 0, width, 1);
            hint(
                &mut painter,
                area,
                &doc,
                crate::layout::Rect::new(0, 0, 60, 20),
            );
            let row = surface.row_text(0);
            assert!(
                row.contains("Polar") && row.contains("DEG") && row.contains('?'),
                "{row}"
            );
            assert_eq!(row.contains("x ["), row.contains("y ["), "{row}");
            assert_eq!(row.matches('[').count(), row.matches(']').count(), "{row}");
        }
    }

    #[test]
    fn cards_are_hit_tested_on_their_own_rows() {
        let document = document_with(&["y=sin(x)", "y=x"]);
        let area = crate::layout::Rect::new(0, 0, 40, 14);
        assert_eq!(card_at(area, &document, 0, 0), Some(0));
        assert_eq!(card_at(area, &document, 0, 2), Some(0));
        assert_eq!(card_at(area, &document, 0, 3), None);
        assert_eq!(card_at(area, &document, 0, 4), Some(1));
        assert_eq!(card_at(area, &document, 0, 6), Some(1));
        assert_eq!(card_at(area, &document, 0, 7), None);
        assert_eq!(card_at(area, &document, 0, 8), Some(2));
        assert_eq!(card_at(area, &document, 0, 13), Some(2));
        assert_eq!(card_at(area, &document, 0, 14), None);
    }

    #[test]
    fn the_selected_card_grows_and_shifts_the_rest() {
        let document = document_with(&["y=sin(", "y=x"]);
        assert!(document.expressions[0].error.is_some());
        let area = crate::layout::Rect::new(0, 0, 40, 14);
        assert_eq!(card_at(area, &document, 0, 6), Some(0));
        assert_eq!(card_at(area, &document, 0, 7), None);
        assert_eq!(card_at(area, &document, 0, 8), Some(1));
        assert_eq!(card_at(area, &document, 1, 0), Some(0));
        assert_eq!(card_at(area, &document, 1, 3), Some(0));
        assert_eq!(card_at(area, &document, 1, 4), None);
        assert_eq!(card_at(area, &document, 1, 7), Some(1));
        assert_eq!(card_at(area, &document, 0, 13), Some(2));
        assert_eq!(card_at(area, &document, 1, 10), Some(2));
    }

    #[test]
    fn a_blank_draft_never_draws_a_trailing_frame() {
        let document = document_with(&["y=x"]);
        let area = crate::layout::Rect::new(0, 0, 40, 12);
        let mut surface = surface(40, 12);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        for input in [view("", 0, false), view("  ", 2, true), view("", 0, true)] {
            list(&mut painter, area, &document, 0, None, &input);
            assert!(
                painter
                    .surface()
                    .row_text(4)
                    .contains("+ type an expression")
            );
            for y in 4..12 {
                assert!(!painter.surface().row_text(y).contains('┃'));
                assert_eq!(
                    painter.surface().get(1, i32::from(y)).expect("page").bg,
                    theme().get(Token::BgBase)
                );
            }
        }
        assert_eq!(card_at(area, &document, 0, 5), Some(1));
    }

    #[test]
    fn a_tight_list_keeps_the_prompt_below_the_active_card() {
        let document = document_with(&["y=x"]);
        let area = crate::layout::Rect::new(0, 0, 40, 3);
        let mut surface = surface(40, 3);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(&mut painter, area, &document, 0, None, &view("", 0, false));
        assert_eq!(card_at(area, &document, 0, 2), Some(1));
        assert!(
            painter
                .surface()
                .row_text(2)
                .contains("+ type an expression")
        );
        list(
            &mut painter,
            area,
            &document,
            0,
            None,
            &view("y=1", 3, true),
        );
        assert!(surface.row_text(1).trim().is_empty());
        assert!(surface.row_text(0).contains("y=1"));
        assert!(surface.row_text(2).contains("+ type an expression"));
        assert_eq!(
            super::card_at_with_draft(area, &document, 0, 2, true),
            Some(2)
        );
    }

    #[test]
    fn a_toast_keeps_its_rail_colour() {
        let area = crate::layout::Rect::new(0, 0, 30, 3);
        let mut surface = surface(30, 3);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        toast(&mut painter, area, "saved", ToastKind::Success);
        let rail = surface.get(0, 1).expect("rail");
        assert_eq!(rail.fg, theme().get(Token::AccentSuccess));
        assert!(text(&surface).contains("saved"));
        let close = surface.get(28, 1).expect("close");
        assert_eq!(close.ch, '×');
        assert_eq!(close.bg, theme().get(Token::BgWell));
    }

    #[test]
    fn no_duplicate_analysis_row_for_constant_curves() {
        let area = crate::layout::Rect::new(0, 0, 40, 10);
        let mut surface = surface(40, 10);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        list(
            &mut painter,
            area,
            &document_with(&["y=1"]),
            0,
            None,
            &view("", 0, false),
        );
        let body = text(&surface);
        assert_eq!(body.matches("y=1").count(), 1);
        assert!(!body.contains('▸'));
        assert!(!body.contains("curve"));
        assert!(body.contains("+ type an expression"));
    }

    #[test]
    fn hint_text_keeps_its_block_background() {
        let mut surface = surface(100, 1);
        let mut painter = Painter::new(&mut surface, theme(), WidthMode::Auto, false);
        hint(
            &mut painter,
            crate::layout::Rect::new(0, 0, 100, 1),
            &document(),
            crate::layout::Rect::new(0, 0, 60, 20),
        );
        let hint_cell = surface.get(0, 0).expect("hint cell");
        assert_eq!(hint_cell.bg, theme().get(Token::BgPanel));
    }

    #[test]
    fn kind_glyphs_are_unique_per_family() {
        assert_eq!(kind_glyph(&ExpressionKind::Explicit), 'y');
        assert_eq!(
            kind_glyph(&ExpressionKind::Polar {
                theta_min: 0.0,
                theta_max: 1.0
            }),
            'r'
        );
        assert_eq!(
            kind_glyph(&ExpressionKind::Slider {
                name: String::from("a"),
                min: 0.0,
                max: 1.0,
                step: None
            }),
            ' '
        );
        assert_eq!(angle_label(AngleMode::Degrees), "DEG");
    }
}
