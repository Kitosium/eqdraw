//! colours, palette quantisation and colour-depth degradation

use core::fmt;

/// an sRGB colour.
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
    /// creates a colour.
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
        Some(Self {
            r: u8::from_str_radix(hex.get(0..2)?, 16).ok()?,
            g: u8::from_str_radix(hex.get(2..4)?, 16).ok()?,
            b: u8::from_str_radix(hex.get(4..6)?, 16).ok()?,
        })
    }

    /// returns the nearest xterm-256 palette index.
    #[must_use]
    pub fn to_ansi256(self) -> u8 {
        let mut best = 0_u8;
        let mut best_distance = u32::MAX;
        for index in 0..=255_u8 {
            let candidate = xterm_palette(index);
            let distance = self.distance_squared(candidate);
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
            if distance == 0 {
                break;
            }
        }
        best
    }

    /// returns the nearest of the 16 base ANSI colours.
    #[must_use]
    pub fn to_ansi16(self) -> u8 {
        let mut best = 0_u8;
        let mut best_distance = u32::MAX;
        for index in 0..16_u8 {
            let candidate = xterm_palette(index);
            let distance = self.distance_squared(candidate);
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
        }
        best
    }

    fn distance_squared(self, other: Self) -> u32 {
        let dr = i32::from(self.r) - i32::from(other.r);
        let dg = i32::from(self.g) - i32::from(other.g);
        let db = i32::from(self.b) - i32::from(other.b);
        u32::try_from(dr * dr + dg * dg + db * db).unwrap_or(u32::MAX)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// returns the standard xterm palette colour for an index.
#[must_use]
pub fn xterm_palette(index: u8) -> Rgb {
    const BASE: [Rgb; 16] = [
        Rgb::new(0x00, 0x00, 0x00),
        Rgb::new(0x80, 0x00, 0x00),
        Rgb::new(0x00, 0x80, 0x00),
        Rgb::new(0x80, 0x80, 0x00),
        Rgb::new(0x00, 0x00, 0x80),
        Rgb::new(0x80, 0x00, 0x80),
        Rgb::new(0x00, 0x80, 0x80),
        Rgb::new(0xc0, 0xc0, 0xc0),
        Rgb::new(0x80, 0x80, 0x80),
        Rgb::new(0xff, 0x00, 0x00),
        Rgb::new(0x00, 0xff, 0x00),
        Rgb::new(0xff, 0xff, 0x00),
        Rgb::new(0x00, 0x00, 0xff),
        Rgb::new(0xff, 0x00, 0xff),
        Rgb::new(0x00, 0xff, 0xff),
        Rgb::new(0xff, 0xff, 0xff),
    ];
    if let Some(colour) = BASE.get(usize::from(index)) {
        return *colour;
    }
    if index < 232 {
        let steps = [0_u8, 95, 135, 175, 215, 255];
        let value = index - 16;
        let r = steps[usize::from(value / 36) % 6];
        let g = steps[usize::from(value / 6) % 6];
        let b = steps[usize::from(value) % 6];
        return Rgb::new(r, g, b);
    }
    let level = 8 + (index - 232) * 10;
    Rgb::new(level, level, level)
}

/// a terminal colour at some colour depth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    /// the terminal's default foreground or background.
    #[default]
    Default,
    /// 24-bit colour.
    Rgb(Rgb),
    /// xterm-256 palette index.
    Ansi256(u8),
    /// base ANSI colour index (`0..=15`).
    Ansi16(u8),
}

impl Color {
    /// degrades a colour to the best representation at `depth`.
    #[must_use]
    pub fn degrade(self, depth: ColorDepth) -> Self {
        if depth == ColorDepth::Mono {
            return Self::Default;
        }
        let rgb = match self {
            Self::Default => return Self::Default,
            Self::Rgb(rgb) => rgb,
            Self::Ansi256(index) if depth >= ColorDepth::Ansi256 => {
                return Self::Ansi256(index);
            }
            Self::Ansi16(index) if depth >= ColorDepth::Ansi16 => return Self::Ansi16(index),
            Self::Ansi256(index) => xterm_palette(index),
            Self::Ansi16(index) => xterm_palette(index),
        };
        match depth {
            ColorDepth::Truecolor => Self::Rgb(rgb),
            ColorDepth::Ansi256 => Self::Ansi256(rgb.to_ansi256()),
            ColorDepth::Ansi16 | ColorDepth::Mono => Self::Ansi16(rgb.to_ansi16()),
        }
    }
}

/// colour capability used by the renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ColorDepth {
    /// attributes only; no SGR colour.
    #[default]
    Mono,
    /// the 16 base SGR colours.
    Ansi16,
    /// xterm-256.
    Ansi256,
    /// 24-bit SGR.
    Truecolor,
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{Color, ColorDepth, Rgb, xterm_palette};

    #[test]
    fn palette_anchors_are_standard() {
        assert_eq!(xterm_palette(0), Rgb::new(0, 0, 0));
        assert_eq!(xterm_palette(15), Rgb::new(255, 255, 255));
        assert_eq!(xterm_palette(196), Rgb::new(255, 0, 0));
        assert_eq!(xterm_palette(232), Rgb::new(8, 8, 8));
        assert_eq!(xterm_palette(255), Rgb::new(238, 238, 238));
    }

    #[test]
    fn palette_colours_quantise_to_an_identical_colour() {
        for index in [1_u8, 9, 16, 21, 196, 232, 255] {
            let colour = xterm_palette(index);
            assert_eq!(xterm_palette(colour.to_ansi256()), colour, "index {index}");
        }
    }

    #[test]
    fn ansii16_matches_primary_colours() {
        assert_eq!(Rgb::new(255, 0, 0).to_ansi16(), 9);
        assert_eq!(Rgb::new(0, 0, 0).to_ansi16(), 0);
        assert_eq!(Rgb::new(255, 255, 255).to_ansi16(), 15);
    }

    #[test]
    fn degradation_respects_the_requested_depth() {
        let colour = Color::Rgb(Rgb::new(0x89, 0xb4, 0xfa));
        assert!(matches!(
            colour.degrade(ColorDepth::Truecolor),
            Color::Rgb(_)
        ));
        assert!(matches!(
            colour.degrade(ColorDepth::Ansi256),
            Color::Ansi256(_)
        ));
        assert!(matches!(
            colour.degrade(ColorDepth::Ansi16),
            Color::Ansi16(_)
        ));
        assert_eq!(colour.degrade(ColorDepth::Mono), Color::Default);
    }

    #[test]
    fn degradation_does_not_upgrade_a_palette_colour() {
        let colour = Color::Ansi16(3);
        assert_eq!(colour.degrade(ColorDepth::Ansi256), Color::Ansi16(3));
        let colour = Color::Ansi256(200);
        assert_eq!(colour.degrade(ColorDepth::Truecolor), Color::Ansi256(200));
    }

    #[test]
    fn hex_parsing_is_strict() {
        assert_eq!(Rgb::parse_hex("#0a0B0c"), Some(Rgb::new(10, 11, 12)));
        assert_eq!(Rgb::parse_hex("ffffff"), Some(Rgb::new(255, 255, 255)));
        assert!(Rgb::parse_hex("#fff").is_none());
        assert!(Rgb::parse_hex("#gggggg").is_none());
    }
}
