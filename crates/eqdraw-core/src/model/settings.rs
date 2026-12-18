//! persisted rendering and interaction settings

/// angle unit used by trigonometric functions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleMode {
    /// radians (default).
    #[default]
    Radians,
    /// degrees.
    Degrees,
}

impl AngleMode {
    /// stable name used by the `.eqd` format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Radians => "radians",
            Self::Degrees => "degrees",
        }
    }

    /// parses a stable name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "radians" => Some(Self::Radians),
            "degrees" => Some(Self::Degrees),
            _ => None,
        }
    }
}

/// catppuccin flavour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavour {
    /// dark, medium contrast (default).
    #[default]
    Mocha,
    /// darkest of the dark flavours.
    Macchiato,
    /// dark but softer.
    Frappe,
    /// light flavour.
    Latte,
}

impl Flavour {
    /// stable name used by the `.eqd` format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mocha => "mocha",
            Self::Macchiato => "macchiato",
            Self::Frappe => "frappe",
            Self::Latte => "latte",
        }
    }

    /// parses a stable name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "mocha" => Some(Self::Mocha),
            "macchiato" => Some(Self::Macchiato),
            "frappe" => Some(Self::Frappe),
            "latte" => Some(Self::Latte),
            _ => None,
        }
    }

    /// all flavours, in menu order.
    pub const ALL: [Self; 4] = [Self::Mocha, Self::Macchiato, Self::Frappe, Self::Latte];

    /// returns `true` for the light flavour.
    #[must_use]
    pub const fn is_light(self) -> bool {
        matches!(self, Self::Latte)
    }
}

/// terminal colour capability.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorDepth {
    /// detect at startup, then pin in the document.
    #[default]
    Auto,
    /// 24-bit SGR.
    Truecolor,
    /// xterm 256-colour palette.
    Ansi256,
    /// the 16 base SGR colours.
    Ansi16,
    /// no colour; attributes only.
    Mono,
}

impl ColorDepth {
    /// stable name used by the `.eqd` format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Truecolor => "truecolor",
            Self::Ansi256 => "ansi256",
            Self::Ansi16 => "ansi16",
            Self::Mono => "mono",
        }
    }

    /// parses a stable name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "auto" => Some(Self::Auto),
            "truecolor" => Some(Self::Truecolor),
            "ansi256" => Some(Self::Ansi256),
            "ansi16" => Some(Self::Ansi16),
            "mono" => Some(Self::Mono),
            _ => None,
        }
    }

    /// all depths, richest first.
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Truecolor,
        Self::Ansi256,
        Self::Ansi16,
        Self::Mono,
    ];
}

/// braille line density.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineWidth {
    /// one dot per stroke.
    #[default]
    Thin,
    /// three dots per stroke.
    Thick,
}

impl LineWidth {
    /// stable name used by the `.eqd` format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Thick => "thick",
        }
    }

    /// parses a stable name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "thin" => Some(Self::Thin),
            "thick" => Some(Self::Thick),
            _ => None,
        }
    }
}

/// rendering and interaction settings persisted with a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// angle unit.
    pub angle: AngleMode,
    /// major grid.
    pub grid: bool,
    /// minor grid.
    pub minor_grid: bool,
    /// axis lines.
    pub axes: bool,
    /// tick labels.
    pub labels: bool,
    /// trace overlay state.
    pub trace: bool,
    /// catppuccin flavour.
    pub theme: Flavour,
    /// whether the flavour was auto-detected before being pinned.
    pub theme_auto: bool,
    /// colour capability.
    pub color_depth: ColorDepth,
    /// braille line density.
    pub line_width: LineWidth,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            angle: AngleMode::Radians,
            grid: true,
            minor_grid: false,
            axes: true,
            labels: true,
            trace: false,
            theme: Flavour::Mocha,
            theme_auto: false,
            color_depth: ColorDepth::Auto,
            line_width: LineWidth::Thin,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{AngleMode, ColorDepth, Flavour, LineWidth, Settings};

    #[test]
    fn stable_names_round_trip() {
        for flavour in Flavour::ALL {
            assert_eq!(Flavour::parse(flavour.as_str()), Some(flavour));
        }
        for depth in ColorDepth::ALL {
            assert_eq!(ColorDepth::parse(depth.as_str()), Some(depth));
        }
        for width in [LineWidth::Thin, LineWidth::Thick] {
            assert_eq!(LineWidth::parse(width.as_str()), Some(width));
        }
        for angle in [AngleMode::Radians, AngleMode::Degrees] {
            assert_eq!(AngleMode::parse(angle.as_str()), Some(angle));
        }
    }

    #[test]
    fn unknown_names_are_rejected() {
        assert!(Flavour::parse("espresso").is_none());
        assert!(ColorDepth::parse("16m").is_none());
        assert!(LineWidth::parse("bold").is_none());
        assert!(AngleMode::parse("gradians").is_none());
    }

    #[test]
    fn defaults_match_the_specification() {
        let settings = Settings::default();
        assert_eq!(settings.angle, AngleMode::Radians);
        assert_eq!(settings.theme, Flavour::Mocha);
        assert_eq!(settings.color_depth, ColorDepth::Auto);
        assert!(settings.grid && settings.axes && settings.labels);
        assert!(!settings.minor_grid, "the dense minor lattice is opt-in");
        assert!(!settings.trace);
        assert!(!Flavour::Mocha.is_light());
        assert!(Flavour::Latte.is_light());
    }
}
