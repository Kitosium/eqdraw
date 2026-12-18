//! semantic palette with contrast adjustments for light backgrounds

use eqdraw_core::model::settings::Flavour;
use eqdraw_term::color::{Color, ColorDepth, Rgb};

/// a semantic slot. Not a colour: screens ask for meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Token {
    /// page and plot background.
    BgBase,
    /// cards, tool blocks and the status bar.
    BgPanel,
    /// toast body and diagnostic block.
    BgWell,
    /// focused card, inline editor and slider track.
    BgElevated,
    /// rules and rails, never a box outline.
    Border,
    /// modal edge and focus ring.
    BorderStrong,
    /// body text, math and values.
    Fg,
    /// metadata, hints and labels.
    FgMuted,
    /// secondary metadata and inactive labels.
    FgDim,
    /// decorative glyphs and rules only.
    FgFaint,
    /// author rail and document marker.
    AccentAuthor,
    /// confirmation rail and saved state.
    AccentSuccess,
    /// links, selection and the active tab.
    AccentInfo,
    /// focus ring and command palette.
    AccentHighlight,
    /// valid expression and inline code.
    AccentOk,
    /// warnings and range clipping.
    Warn,
    /// parse errors and invalid input.
    Error,
}

impl Token {
    /// number of tokens. A unit test keeps this in sync with [`Token::ALL`].
    pub const COUNT: usize = 17;

    /// every token, in discriminant order.
    pub const ALL: [Self; Self::COUNT] = [
        Self::BgBase,
        Self::BgPanel,
        Self::BgWell,
        Self::BgElevated,
        Self::Border,
        Self::BorderStrong,
        Self::Fg,
        Self::FgMuted,
        Self::FgDim,
        Self::FgFaint,
        Self::AccentAuthor,
        Self::AccentSuccess,
        Self::AccentInfo,
        Self::AccentHighlight,
        Self::AccentOk,
        Self::Warn,
        Self::Error,
    ];

    /// index into a palette table.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// returns `true` when this token may carry essential text.
    #[must_use]
    pub fn allows_text(self, flavour: Flavour) -> bool {
        if matches!(
            self,
            Self::BgBase
                | Self::BgPanel
                | Self::BgWell
                | Self::BgElevated
                | Self::Border
                | Self::BorderStrong
                | Self::FgFaint
        ) {
            return false;
        }
        let palette = tokens(flavour);
        contrast_ratio(palette[self.index()], palette[Token::BgBase.index()]) >= 4.5
    }
}

/// relative luminance of an sRGB colour, per WCAG 2.x.
#[must_use]
pub fn luminance(colour: Rgb) -> f64 {
    fn channel(value: u8) -> f64 {
        let value = f64::from(value) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(colour.r) + 0.7152 * channel(colour.g) + 0.0722 * channel(colour.b)
}

/// WCAG contrast ratio between two colours, from 1.0 to 21.0.
#[must_use]
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let first = luminance(a);
    let second = luminance(b);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

const MOCHA: [Rgb; Token::COUNT] = [
    Rgb::new(0x1e, 0x1e, 0x2e),
    Rgb::new(0x18, 0x18, 0x25),
    Rgb::new(0x11, 0x11, 0x1b),
    Rgb::new(0x31, 0x32, 0x44),
    Rgb::new(0x45, 0x47, 0x5a),
    Rgb::new(0x58, 0x5b, 0x70),
    Rgb::new(0xcd, 0xd6, 0xf4),
    Rgb::new(0xa6, 0xad, 0xc8),
    Rgb::new(0x93, 0x99, 0xb2),
    Rgb::new(0x6c, 0x70, 0x86),
    Rgb::new(0xf5, 0xc2, 0xe7),
    Rgb::new(0x94, 0xe2, 0xd5),
    Rgb::new(0x89, 0xb4, 0xfa),
    Rgb::new(0xcb, 0xa6, 0xf7),
    Rgb::new(0xa6, 0xe3, 0xa1),
    Rgb::new(0xfa, 0xb3, 0x87),
    Rgb::new(0xf3, 0x8b, 0xa8),
];

const MACCHIATO: [Rgb; Token::COUNT] = [
    Rgb::new(0x24, 0x27, 0x3a),
    Rgb::new(0x1e, 0x20, 0x30),
    Rgb::new(0x18, 0x19, 0x26),
    Rgb::new(0x36, 0x3a, 0x4f),
    Rgb::new(0x49, 0x4d, 0x64),
    Rgb::new(0x5b, 0x60, 0x78),
    Rgb::new(0xca, 0xd3, 0xf5),
    Rgb::new(0xa5, 0xad, 0xcb),
    Rgb::new(0x93, 0x9a, 0xb7),
    Rgb::new(0x6e, 0x73, 0x8d),
    Rgb::new(0xf5, 0xbd, 0xe6),
    Rgb::new(0x8b, 0xd5, 0xca),
    Rgb::new(0x8a, 0xad, 0xf4),
    Rgb::new(0xc6, 0xa0, 0xf6),
    Rgb::new(0xa6, 0xda, 0x95),
    Rgb::new(0xf5, 0xa9, 0x7f),
    Rgb::new(0xed, 0x87, 0x96),
];

const FRAPPE: [Rgb; Token::COUNT] = [
    Rgb::new(0x30, 0x34, 0x46),
    Rgb::new(0x29, 0x2c, 0x3c),
    Rgb::new(0x23, 0x26, 0x34),
    Rgb::new(0x41, 0x45, 0x59),
    Rgb::new(0x51, 0x57, 0x6d),
    Rgb::new(0x62, 0x68, 0x80),
    Rgb::new(0xc6, 0xd0, 0xf5),
    Rgb::new(0xa5, 0xad, 0xce),
    Rgb::new(0x94, 0x9c, 0xbb),
    Rgb::new(0x73, 0x79, 0x94),
    Rgb::new(0xf4, 0xb8, 0xe4),
    Rgb::new(0x81, 0xc8, 0xbe),
    Rgb::new(0x8c, 0xaa, 0xee),
    Rgb::new(0xca, 0x9e, 0xe6),
    Rgb::new(0xa6, 0xd1, 0x89),
    Rgb::new(0xef, 0x9f, 0x76),
    Rgb::new(0xe7, 0x82, 0x84),
];

const LATTE: [Rgb; Token::COUNT] = [
    Rgb::new(0xef, 0xf1, 0xf5),
    Rgb::new(0xe6, 0xe9, 0xef),
    Rgb::new(0xdc, 0xe0, 0xe8),
    Rgb::new(0xcc, 0xd0, 0xda),
    Rgb::new(0xbc, 0xc0, 0xcc),
    Rgb::new(0xac, 0xb0, 0xbe),
    Rgb::new(0x4c, 0x4f, 0x69),
    Rgb::new(0x5c, 0x5f, 0x77),
    Rgb::new(0x66, 0x69, 0x79),
    Rgb::new(0x9c, 0xa0, 0xb0),
    Rgb::new(0xc5, 0x63, 0xab),
    Rgb::new(0x17, 0x92, 0x99),
    Rgb::new(0x1e, 0x66, 0xf5),
    Rgb::new(0x88, 0x39, 0xef),
    Rgb::new(0x3d, 0x99, 0x29),
    Rgb::new(0xe5, 0x5a, 0x0a),
    Rgb::new(0xd2, 0x0f, 0x39),
];

const MOCHA_SERIES: [Rgb; 8] = [
    Rgb::new(0x89, 0xb4, 0xfa),
    Rgb::new(0xa6, 0xe3, 0xa1),
    Rgb::new(0xfa, 0xb3, 0x87),
    Rgb::new(0xcb, 0xa6, 0xf7),
    Rgb::new(0x94, 0xe2, 0xd5),
    Rgb::new(0xf9, 0xe2, 0xaf),
    Rgb::new(0xf5, 0xc2, 0xe7),
    Rgb::new(0xf3, 0x8b, 0xa8),
];

const MACCHIATO_SERIES: [Rgb; 8] = [
    Rgb::new(0x8a, 0xad, 0xf4),
    Rgb::new(0xa6, 0xda, 0x95),
    Rgb::new(0xf5, 0xa9, 0x7f),
    Rgb::new(0xc6, 0xa0, 0xf6),
    Rgb::new(0x8b, 0xd5, 0xca),
    Rgb::new(0xee, 0xd4, 0x9f),
    Rgb::new(0xf5, 0xbd, 0xe6),
    Rgb::new(0xed, 0x87, 0x96),
];

const FRAPPE_SERIES: [Rgb; 8] = [
    Rgb::new(0x8c, 0xaa, 0xee),
    Rgb::new(0xa6, 0xd1, 0x89),
    Rgb::new(0xef, 0x9f, 0x76),
    Rgb::new(0xca, 0x9e, 0xe6),
    Rgb::new(0x81, 0xc8, 0xbe),
    Rgb::new(0xe5, 0xc8, 0x90),
    Rgb::new(0xf4, 0xb8, 0xe4),
    Rgb::new(0xe7, 0x82, 0x84),
];

const LATTE_SERIES: [Rgb; 8] = [
    Rgb::new(0x1e, 0x66, 0xf5),
    Rgb::new(0x3d, 0x99, 0x29),
    Rgb::new(0xe5, 0x5a, 0x0a),
    Rgb::new(0x88, 0x39, 0xef),
    Rgb::new(0x17, 0x92, 0x99),
    Rgb::new(0xbb, 0x77, 0x18),
    Rgb::new(0xc5, 0x63, 0xab),
    Rgb::new(0xd2, 0x0f, 0x39),
];

const DARK_ANSI: [u8; Token::COUNT] = [0, 0, 0, 8, 8, 8, 15, 7, 8, 8, 13, 14, 12, 13, 10, 11, 9];
const LIGHT_ANSI: [u8; Token::COUNT] = [15, 15, 15, 7, 7, 8, 0, 8, 8, 7, 5, 6, 12, 5, 2, 3, 1];
const DARK_SERIES_ANSI: [u8; 8] = [12, 10, 11, 13, 14, 11, 13, 9];
const LIGHT_SERIES_ANSI: [u8; 8] = [12, 2, 3, 5, 6, 3, 5, 1];

/// marker glyphs for the 16-colour and mono ladders, where hue alone cannot
/// distinguish series.
pub const SERIES_MARKERS: [char; 8] = ['●', '■', '▲', '◆', '✚', '✕', '□', '○'];
/// ASCII fallbacks for [`SERIES_MARKERS`].
pub const SERIES_MARKERS_ASCII: [char; 8] = ['1', '2', '3', '4', '5', '6', '7', '8'];

/// the palette resolved for one flavour and colour depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    flavour: Flavour,
    depth: ColorDepth,
    tokens: [Rgb; Token::COUNT],
    ansi16: [u8; Token::COUNT],
    series: [Rgb; 8],
    series_ansi: [u8; 8],
}

impl Theme {
    /// builds a theme. Pure: no I/O, no allocation.
    #[must_use]
    pub fn new(flavour: Flavour, depth: ColorDepth) -> Self {
        Self {
            flavour,
            depth,
            tokens: tokens(flavour),
            ansi16: if flavour.is_light() {
                LIGHT_ANSI
            } else {
                DARK_ANSI
            },
            series: series(flavour),
            series_ansi: if flavour.is_light() {
                LIGHT_SERIES_ANSI
            } else {
                DARK_SERIES_ANSI
            },
        }
    }

    /// the active flavour.
    #[must_use]
    pub const fn flavour(self) -> Flavour {
        self.flavour
    }

    /// the active colour depth.
    #[must_use]
    pub const fn depth(self) -> ColorDepth {
        self.depth
    }

    /// returns the same palette at another depth.
    #[must_use]
    pub fn with_depth(self, depth: ColorDepth) -> Self {
        Self::new(self.flavour, depth)
    }

    /// returns the same palette in another flavour.
    #[must_use]
    pub fn with_flavour(self, flavour: Flavour) -> Self {
        Self::new(flavour, self.depth)
    }

    /// resolves a token for the current depth.
    #[must_use]
    pub fn get(&self, token: Token) -> Color {
        match self.depth {
            ColorDepth::Mono => Color::Default,
            ColorDepth::Ansi16 => {
                if self.flavour.is_light()
                    && matches!(token, Token::BgBase | Token::BgPanel | Token::BgWell)
                {
                    Color::Default
                } else {
                    Color::Ansi16(self.ansi16[token.index()])
                }
            }
            ColorDepth::Ansi256 => Color::Ansi256(self.tokens[token.index()].to_ansi256()),
            ColorDepth::Truecolor => Color::Rgb(self.tokens[token.index()]),
        }
    }

    /// the raw RGB value of a token, regardless of depth.
    #[must_use]
    pub const fn rgb(&self, token: Token) -> Rgb {
        self.tokens[token.index()]
    }

    /// resolves a series slot. Slot values outside `1..=8` cycle.
    #[must_use]
    pub fn series(&self, slot: u8) -> Color {
        let index = series_index(slot);
        match self.depth {
            ColorDepth::Mono => Color::Default,
            ColorDepth::Ansi16 => Color::Ansi16(self.series_ansi[index]),
            ColorDepth::Ansi256 => Color::Ansi256(self.series[index].to_ansi256()),
            ColorDepth::Truecolor => Color::Rgb(self.series[index]),
        }
    }

    /// the raw RGB value of a series slot.
    #[must_use]
    pub const fn series_rgb(&self, slot: u8) -> Rgb {
        self.series[series_index(slot)]
    }

    /// marker glyph for a series slot.
    #[must_use]
    pub fn series_marker(&self, slot: u8, ascii: bool) -> char {
        let index = series_index(slot);
        if ascii {
            SERIES_MARKERS_ASCII[index]
        } else {
            SERIES_MARKERS[index]
        }
    }

    /// returns `true` when this theme needs markers because hue is not enough.
    #[must_use]
    pub const fn needs_markers(self) -> bool {
        matches!(self.depth, ColorDepth::Ansi16 | ColorDepth::Mono)
    }
}

pub(crate) fn colour_owner<'a>(
    document: &'a eqdraw_core::model::Document,
    expression: &'a eqdraw_core::model::Expression,
) -> &'a eqdraw_core::model::Expression {
    let eqdraw_core::model::ExpressionKind::Slider { name, .. } = &expression.kind else {
        return expression;
    };
    let mut hidden = None;
    for curve in &document.expressions {
        if let Some(compiled) = &curve.compiled
            && compiled
                .variables
                .iter()
                .any(|(variable, _)| variable == name)
        {
            if curve.visible {
                return curve;
            }
            hidden.get_or_insert(curve);
        }
    }
    hidden.unwrap_or(expression)
}

/// maps `1..=8` onto a table index, cycling on either side.
#[must_use]
pub const fn series_index(slot: u8) -> usize {
    let zero_based = if slot == 0 { 0 } else { slot - 1 };
    (zero_based % 8) as usize
}

fn tokens(flavour: Flavour) -> [Rgb; Token::COUNT] {
    match flavour {
        Flavour::Mocha => MOCHA,
        Flavour::Macchiato => MACCHIATO,
        Flavour::Frappe => FRAPPE,
        Flavour::Latte => LATTE,
    }
}

fn series(flavour: Flavour) -> [Rgb; 8] {
    match flavour {
        Flavour::Mocha => MOCHA_SERIES,
        Flavour::Macchiato => MACCHIATO_SERIES,
        Flavour::Frappe => FRAPPE_SERIES,
        Flavour::Latte => LATTE_SERIES,
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{SERIES_MARKERS, Theme, Token, contrast_ratio, series_index};
    use eqdraw_core::model::settings::Flavour;
    use eqdraw_term::color::{Color, ColorDepth};

    const FLAVOURS: [Flavour; 4] = [
        Flavour::Mocha,
        Flavour::Macchiato,
        Flavour::Frappe,
        Flavour::Latte,
    ];

    #[test]
    fn token_count_matches_the_enum() {
        assert_eq!(Token::ALL.len(), Token::COUNT);
        for (index, token) in Token::ALL.into_iter().enumerate() {
            assert_eq!(token.index(), index);
        }
    }

    #[test]
    fn every_flavour_has_a_distinct_base() {
        let bases: Vec<_> = FLAVOURS
            .iter()
            .map(|f| Theme::new(*f, ColorDepth::Truecolor).rgb(Token::BgBase))
            .collect();
        for (index, left) in bases.iter().enumerate() {
            for right in bases.iter().skip(index + 1) {
                assert_ne!(left, right);
            }
        }
    }

    #[test]
    fn body_text_meets_wcag_aa_on_every_flavour() {
        for flavour in FLAVOURS {
            let theme = Theme::new(flavour, ColorDepth::Truecolor);
            let base = theme.rgb(Token::BgBase);
            for token in [Token::Fg, Token::FgMuted, Token::FgDim, Token::Error] {
                let ratio = contrast_ratio(theme.rgb(token), base);
                assert!(ratio >= 4.5, "{flavour:?} {token:?} is only {ratio:.2}:1");
            }
        }
    }

    #[test]
    fn the_documented_mocha_ratios_are_reproduced() {
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        let base = theme.rgb(Token::BgBase);
        let fg = contrast_ratio(theme.rgb(Token::Fg), base);
        assert!((fg - 11.3).abs() < 0.15, "fg ratio is {fg:.2}");
        let muted = contrast_ratio(theme.rgb(Token::FgMuted), base);
        assert!((muted - 7.4).abs() < 0.15, "muted ratio is {muted:.2}");
        let border = contrast_ratio(theme.rgb(Token::Border), base);
        assert!((border - 1.8).abs() < 0.1, "border ratio is {border:.2}");
    }

    #[test]
    fn every_series_reaches_three_to_one() {
        for flavour in FLAVOURS {
            let theme = Theme::new(flavour, ColorDepth::Truecolor);
            let base = theme.rgb(Token::BgBase);
            for slot in 1..=8 {
                let ratio = contrast_ratio(theme.series_rgb(slot), base);
                assert!(ratio >= 3.0, "{flavour:?} slot {slot} is only {ratio:.2}:1");
            }
        }
    }

    #[test]
    fn latte_accents_are_marked_graphical_only() {
        assert!(!Token::AccentInfo.allows_text(Flavour::Latte));
        assert!(!Token::AccentAuthor.allows_text(Flavour::Latte));
        assert!(!Token::AccentOk.allows_text(Flavour::Latte));
        assert!(!Token::Warn.allows_text(Flavour::Latte));
        assert!(Token::Error.allows_text(Flavour::Latte));
        assert!(Token::Fg.allows_text(Flavour::Latte));
        assert!(Token::AccentInfo.allows_text(Flavour::Mocha));
    }

    #[test]
    fn structural_tokens_never_carry_text() {
        for flavour in FLAVOURS {
            for token in [
                Token::BgBase,
                Token::BgPanel,
                Token::BgWell,
                Token::BgElevated,
                Token::Border,
                Token::BorderStrong,
                Token::FgFaint,
            ] {
                assert!(!token.allows_text(flavour), "{flavour:?} {token:?}");
            }
        }
    }

    #[test]
    fn depth_controls_the_colour_representation() {
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        assert!(matches!(theme.get(Token::Fg), Color::Rgb(_)));
        assert!(matches!(
            theme.with_depth(ColorDepth::Ansi256).get(Token::Fg),
            Color::Ansi256(_)
        ));
        assert!(matches!(
            theme.with_depth(ColorDepth::Ansi16).get(Token::Fg),
            Color::Ansi16(15)
        ));
        assert_eq!(
            theme.with_depth(ColorDepth::Mono).get(Token::Fg),
            Color::Default
        );
    }

    #[test]
    fn latte_leaves_the_background_to_the_terminal_at_16_colours() {
        let theme = Theme::new(Flavour::Latte, ColorDepth::Ansi16);
        assert_eq!(theme.get(Token::BgBase), Color::Default);
        assert_eq!(theme.get(Token::Fg), Color::Ansi16(0));
    }

    #[test]
    fn series_slots_cycle_and_never_panic() {
        assert_eq!(series_index(0), 0);
        assert_eq!(series_index(1), 0);
        assert_eq!(series_index(8), 7);
        assert_eq!(series_index(9), 0);
        assert_eq!(series_index(255), 6);
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Truecolor);
        assert_eq!(theme.series(1), theme.series(9));
        assert_eq!(theme.series(1), Color::Rgb(theme.series_rgb(1)));
    }

    #[test]
    fn markers_are_distinct() {
        let unique: std::collections::BTreeSet<char> = SERIES_MARKERS.into_iter().collect();
        assert_eq!(unique.len(), 8);
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Ansi16);
        assert!(theme.needs_markers());
        assert_ne!(theme.series_marker(1, true), theme.series_marker(2, true));
    }

    #[test]
    fn flavour_switches_keep_the_depth() {
        let theme = Theme::new(Flavour::Mocha, ColorDepth::Ansi256);
        let switched = theme.with_flavour(Flavour::Latte);
        assert_eq!(switched.flavour(), Flavour::Latte);
        assert_eq!(switched.depth(), ColorDepth::Ansi256);
        assert_ne!(switched.series(1), theme.series(1));
    }
}
