#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleMode {
    #[default]
    Radians,
    Degrees,
}

impl AngleMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Radians => "radians",
            Self::Degrees => "degrees",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "radians" => Some(Self::Radians),
            "degrees" => Some(Self::Degrees),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavour {
    #[default]
    Mocha,
    Macchiato,
    Frappe,
    Latte,
}

impl Flavour {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mocha => "mocha",
            Self::Macchiato => "macchiato",
            Self::Frappe => "frappe",
            Self::Latte => "latte",
        }
    }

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

    pub const ALL: [Self; 4] = [Self::Mocha, Self::Macchiato, Self::Frappe, Self::Latte];

    #[must_use]
    pub const fn is_light(self) -> bool {
        matches!(self, Self::Latte)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorDepth {
    #[default]
    Auto,
    Truecolor,
    Ansi256,
    Ansi16,
    Mono,
}

impl ColorDepth {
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

    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Truecolor,
        Self::Ansi256,
        Self::Ansi16,
        Self::Mono,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineWidth {
    #[default]
    Thin,
    Thick,
}

impl LineWidth {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Thick => "thick",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "thin" => Some(Self::Thin),
            "thick" => Some(Self::Thick),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Coordinates {
    #[default]
    Cartesian,
    Polar,
}

impl Coordinates {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cartesian => "cartesian",
            Self::Polar => "polar",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cartesian" => Some(Self::Cartesian),
            "polar" => Some(Self::Polar),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridMode {
    #[default]
    On,
    Dot,
    Off,
}

impl GridMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Dot => "dot",
            Self::Off => "off",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "on" | "true" | "1" => Some(Self::On),
            "dot" => Some(Self::Dot),
            "off" | "false" | "0" => Some(Self::Off),
            _ => None,
        }
    }

    #[must_use]
    pub const fn cycle(self, backwards: bool) -> Self {
        match (self, backwards) {
            (Self::On, false) | (Self::Off, true) => Self::Dot,
            (Self::Dot, false) | (Self::On, true) => Self::Off,
            (Self::Off, false) | (Self::Dot, true) => Self::On,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub coordinates: Coordinates,
    pub angle: AngleMode,
    pub grid: GridMode,
    pub axes: bool,
    pub labels: bool,
    pub trace: bool,
    pub line_width: LineWidth,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            coordinates: Coordinates::Cartesian,
            angle: AngleMode::Radians,
            grid: GridMode::On,
            axes: true,
            labels: true,
            trace: false,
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
        assert_eq!(settings.grid, super::GridMode::On);
        assert!(settings.axes && settings.labels);
        assert!(!settings.trace);
        assert!(!Flavour::Mocha.is_light());
        assert!(Flavour::Latte.is_light());
    }
}
