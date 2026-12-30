use crate::layout::Rect;
use crate::theme::{Token, contrast_ratio};
use crate::widgets::{Align, Painter};
use eqdraw_term::color::xterm_palette;
use eqdraw_term::{Attrs, Color, ColorDepth, Rgb, Style};

#[derive(Clone, Copy)]
pub(crate) struct Dialog {
    pub area: Rect,
    pub close: Rect,
    pub primary: Rect,
    pub secondary: Rect,
    pad: u16,
}

impl Dialog {
    pub(crate) fn new(screen: Rect, height: u16) -> Self {
        let width = screen
            .width
            .saturating_sub(4)
            .clamp(20, 54)
            .min(screen.width);
        let height = height.min(screen.height);
        let area = Rect::new(
            screen.x + (screen.width - width) / 2,
            screen.y + (screen.height - height) / 2,
            width,
            height,
        );
        let pad = if width >= 26 { 2 } else { 1 };
        let close_width = 5;
        let close = Rect::new(
            area.right().saturating_sub(close_width + pad),
            area.y.saturating_add(1),
            close_width,
            1,
        );
        let y = area.bottom().saturating_sub(2);
        let inner_width = width.saturating_sub(2 * pad + 1);
        let button = (inner_width / 2).min(12);
        let primary = Rect::new(area.right().saturating_sub(pad + button), y, button, 1);
        let secondary_width = inner_width.saturating_sub(button).min(9);
        let secondary = Rect::new(
            primary.x.saturating_sub(secondary_width + 1),
            y,
            secondary_width,
            1,
        );
        Self {
            area,
            close,
            primary,
            secondary,
            pad,
        }
    }

    pub(crate) fn row(self, y: u16) -> Rect {
        Rect::new(
            self.area.x + self.pad,
            y,
            self.area.width.saturating_sub(2 * self.pad),
            1,
        )
    }

    pub(crate) fn body_y(self) -> u16 {
        self.close.y.saturating_add(2)
    }

    pub(crate) fn panel(self, painter: &mut Painter<'_>, title: &str) {
        painter.fill(self.area, Token::BgPanel);
        let bg = Token::BgPanel;
        painter.line(
            self.row(self.close.y),
            title,
            accent(painter, Token::AccentInfo, bg, Attrs::BOLD),
            Align::Left,
        );
        self.close_label(painter);
    }

    pub(crate) fn close_label(self, painter: &mut Painter<'_>) {
        painter.line(
            self.close,
            "esc ×",
            painter.style(Token::FgMuted, Token::BgPanel),
            Align::Right,
        );
    }

    pub(crate) fn actions(self, painter: &mut Painter<'_>, primary: &str, tone: Token) {
        let plain = painter.style(Token::Fg, Token::BgPanel);
        painter.line(self.secondary, "cancel", plain, Align::Centre);
        self.primary_action(painter, primary, tone);
    }

    pub(crate) fn primary_action(self, painter: &mut Painter<'_>, primary: &str, tone: Token) {
        let plain = painter.style(Token::Fg, Token::BgPanel);
        let bg = painter.theme().get(tone);
        let emphasized = if let Some(fill) = rgb(bg) {
            let black = Rgb::new(0, 0, 0);
            let white = Rgb::new(255, 255, 255);
            let dark_text = contrast_ratio(black, fill) >= contrast_ratio(white, fill);
            let foreground = if dark_text { black } else { white };
            let fg = if painter.theme().depth() == ColorDepth::Ansi16 {
                Color::Ansi16(if dark_text { 0 } else { 15 })
            } else {
                Color::Rgb(foreground).degrade(painter.theme().depth())
            };
            Style::new(fg, bg, Attrs::BOLD)
        } else {
            plain.with_attrs(Attrs::BOLD | Attrs::REVERSE)
        };
        painter.fill_style(self.primary, emphasized);
        painter.line(self.primary, primary, emphasized, Align::Centre);
    }
}

pub(crate) fn accent(painter: &Painter<'_>, fg: Token, bg: Token, attrs: Attrs) -> Style {
    let theme = painter.theme();
    let foreground = rgb(theme.get(fg));
    let background = rgb(theme.get(bg)).or_else(|| {
        (theme.depth() == ColorDepth::Ansi16 && theme.flavour().is_light()).then(|| theme.rgb(bg))
    });
    let visible = foreground
        .zip(background)
        .is_some_and(|(fg, bg)| contrast_ratio(fg, bg) >= 4.5);
    painter.styled(if visible { fg } else { Token::Fg }, bg, attrs)
}

fn rgb(color: Color) -> Option<Rgb> {
    match color {
        Color::Default => None,
        Color::Rgb(rgb) => Some(rgb),
        Color::Ansi16(color) | Color::Ansi256(color) => Some(xterm_palette(color)),
    }
}
