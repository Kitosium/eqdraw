//! terminal capability detection

use crate::color::ColorDepth;

/// what the terminal is believed to support.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// any colour at all.
    pub color: bool,
    /// 24-bit SGR colour.
    pub truecolor: bool,
    /// xterm-256 palette.
    pub ansi256: bool,
    /// braille and box-drawing glyphs render correctly.
    pub unicode: bool,
    /// alternate screen buffer (`?1049`).
    pub alt_screen: bool,
    /// bracketed paste (`?2004`).
    pub bracketed_paste: bool,
    /// SGR mouse reporting (`?1006` + `?1002`).
    pub sgr_mouse: bool,
    /// focus in/out reporting (`?1004`).
    pub focus_events: bool,
    /// synchronised output (`?2026`).
    pub sync_output: bool,
    /// OSC 52 clipboard writes.
    pub clipboard: bool,
    /// OSC 8 hyperlinks.
    pub hyperlinks: bool,
}

impl Default for Caps {
    fn default() -> Self {
        Self::plain()
    }
}

impl Caps {
    /// the safe baseline: no escapes, ASCII only.
    #[must_use]
    pub const fn plain() -> Self {
        Self {
            color: false,
            truecolor: false,
            ansi256: false,
            unicode: false,
            alt_screen: false,
            bracketed_paste: false,
            sgr_mouse: false,
            focus_events: false,
            sync_output: false,
            clipboard: false,
            hyperlinks: false,
        }
    }

    /// everything a fully capable terminal supports.
    #[must_use]
    pub const fn full() -> Self {
        Self {
            color: true,
            truecolor: true,
            ansi256: true,
            unicode: true,
            alt_screen: true,
            bracketed_paste: true,
            sgr_mouse: true,
            focus_events: true,
            sync_output: true,
            clipboard: true,
            hyperlinks: true,
        }
    }

    /// detect capabilities from `lookup` and the output stream’s `is_tty` flag
    #[must_use]
    pub fn detect<F>(lookup: F, is_tty: bool) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let term = lookup("TERM").unwrap_or_default().to_ascii_lowercase();
        let program = lookup("TERM_PROGRAM")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let colorterm = lookup("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let dumb = !is_tty || term == "dumb";

        let no_color = |name: &str| lookup(name).is_some_and(|value| !value.is_empty());
        let has = |name: &str| lookup(name).is_some_and(|value| !value.is_empty());

        let color = !dumb && !no_color("NO_COLOR");
        let truecolor = color
            && (colorterm == "truecolor"
                || colorterm == "24bit"
                || term.contains("direct")
                || program.contains("wezterm")
                || program.contains("ghostty")
                || program.contains("iterm")
                || program.contains("vscode")
                || program.contains("hyper")
                || has("KITTY_WINDOW_ID")
                || has("WEZTERM_EXECUTABLE")
                || has("WT_SESSION")
                || has("ALACRITTY_WINDOW_ID"));
        let ansi256 = color
            && (truecolor
                || term.contains("256")
                || program.contains("apple")
                || has("TERMUX_VERSION")
                || has("VTE_VERSION"));

        let known = term.is_empty()
            || [
                "xterm",
                "kitty",
                "wezterm",
                "foot",
                "alacritty",
                "screen",
                "tmux",
                "vte",
                "rxvt",
                "iterm",
                "contour",
                "rio",
                "ghostty",
            ]
            .iter()
            .any(|name| term.contains(name))
            || !program.is_empty()
            || has("WT_SESSION")
            || has("TERMUX_VERSION")
            || has("KITTY_WINDOW_ID")
            || has("WEZTERM_EXECUTABLE")
            || has("ALACRITTY_WINDOW_ID");

        let advanced = !dumb && known;
        let sync_output = advanced
            && (term.contains("kitty")
                || term.contains("wezterm")
                || term.contains("foot")
                || term.contains("contour")
                || term.contains("ghostty")
                || program.contains("wezterm")
                || program.contains("ghostty")
                || program.contains("iterm")
                || has("KITTY_WINDOW_ID")
                || has("WEZTERM_EXECUTABLE"));

        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|name| lookup(name).filter(|value| !value.is_empty()));
        let unicode = !dumb
            && match locale {
                Some(value) => {
                    let value = value.to_ascii_lowercase();
                    value.contains("utf-8") || value.contains("utf8")
                }
                None => true,
            };

        Self {
            color,
            truecolor,
            ansi256,
            unicode,
            alt_screen: !dumb,
            bracketed_paste: advanced,
            sgr_mouse: advanced,
            focus_events: advanced,
            sync_output,
            clipboard: advanced,
            hyperlinks: advanced,
        }
    }

    /// the richest colour depth these capabilities allow.
    #[must_use]
    pub const fn color_depth(self) -> ColorDepth {
        if self.truecolor {
            ColorDepth::Truecolor
        } else if self.ansi256 {
            ColorDepth::Ansi256
        } else if self.color {
            ColorDepth::Ansi16
        } else {
            ColorDepth::Mono
        }
    }

    /// forces one capability, returning `false` for an unknown name.
    pub fn set(&mut self, name: &str, value: bool) -> bool {
        match name {
            "color" | "colour" => {
                self.color = value;
                if !value {
                    self.truecolor = false;
                    self.ansi256 = false;
                }
            }
            "truecolor" => {
                self.truecolor = value;
                if value {
                    self.color = true;
                    self.ansi256 = true;
                }
            }
            "256color" | "ansi256" => self.ansi256 = value,
            "unicode" | "utf8" => self.unicode = value,
            "alt_screen" => self.alt_screen = value,
            "paste" | "bracketed_paste" => self.bracketed_paste = value,
            "mouse" | "sgr_mouse" => self.sgr_mouse = value,
            "focus" | "focus_events" => self.focus_events = value,
            "sync" | "sync_output" => self.sync_output = value,
            "clipboard" => self.clipboard = value,
            "hyperlinks" => self.hyperlinks = value,
            _ => return false,
        }
        true
    }

    /// returns one capability by name, or `None` for an unknown name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<bool> {
        match name {
            "color" | "colour" => Some(self.color),
            "truecolor" => Some(self.truecolor),
            "256color" | "ansi256" => Some(self.ansi256),
            "unicode" | "utf8" => Some(self.unicode),
            "alt_screen" => Some(self.alt_screen),
            "paste" | "bracketed_paste" => Some(self.bracketed_paste),
            "mouse" | "sgr_mouse" => Some(self.sgr_mouse),
            "focus" | "focus_events" => Some(self.focus_events),
            "sync" | "sync_output" => Some(self.sync_output),
            "clipboard" => Some(self.clipboard),
            "hyperlinks" => Some(self.hyperlinks),
            _ => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::Caps;
    use crate::color::ColorDepth;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn a_pipe_is_always_plain() {
        let caps = Caps::detect(env(&[("TERM", "xterm-256color")]), false);
        assert_eq!(caps, Caps::plain());
        assert_eq!(caps.color_depth(), ColorDepth::Mono);
    }

    #[test]
    fn dumb_terminals_get_no_escapes() {
        let caps = Caps::detect(env(&[("TERM", "dumb")]), true);
        assert!(!caps.color);
        assert!(!caps.alt_screen);
        assert!(!caps.unicode);
        assert!(!caps.bracketed_paste);
    }

    #[test]
    fn xterm_256_gets_a_palette_and_input_features() {
        let caps = Caps::detect(
            env(&[("TERM", "xterm-256color"), ("LANG", "en_US.UTF-8")]),
            true,
        );
        assert!(caps.color);
        assert!(!caps.truecolor);
        assert!(caps.ansi256);
        assert!(caps.bracketed_paste);
        assert!(caps.sgr_mouse);
        assert!(!caps.sync_output);
        assert_eq!(caps.color_depth(), ColorDepth::Ansi256);
    }

    #[test]
    fn colorterm_truecolor_upgrades_the_depth() {
        let caps = Caps::detect(
            env(&[
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("LANG", "en_GB.UTF-8"),
            ]),
            true,
        );
        assert!(caps.truecolor);
        assert_eq!(caps.color_depth(), ColorDepth::Truecolor);
    }

    #[test]
    fn kitty_supports_synchronised_output() {
        let caps = Caps::detect(
            env(&[
                ("TERM", "xterm-kitty"),
                ("KITTY_WINDOW_ID", "1"),
                ("LANG", "C.UTF-8"),
            ]),
            true,
        );
        assert!(caps.truecolor);
        assert!(caps.sync_output);
        assert!(caps.clipboard);
    }

    #[test]
    fn no_color_disables_every_depth() {
        let caps = Caps::detect(
            env(&[
                ("TERM", "xterm-256color"),
                ("COLORTERM", "truecolor"),
                ("NO_COLOR", "1"),
            ]),
            true,
        );
        assert!(!caps.color);
        assert!(!caps.truecolor);
        assert!(!caps.ansi256);
        assert_eq!(caps.color_depth(), ColorDepth::Mono);
        assert!(caps.bracketed_paste);
    }

    #[test]
    fn an_empty_no_color_is_ignored() {
        let caps = Caps::detect(env(&[("TERM", "xterm-256color"), ("NO_COLOR", "")]), true);
        assert!(caps.color);
        assert_eq!(caps.color_depth(), ColorDepth::Ansi256);
    }

    #[test]
    fn a_non_utf8_locale_disables_unicode() {
        let caps = Caps::detect(env(&[("TERM", "xterm-256color"), ("LANG", "C")]), true);
        assert!(!caps.unicode);
        let caps = Caps::detect(env(&[("TERM", "xterm-256color")]), true);
        assert!(caps.unicode, "no locale is treated as UTF-8");
    }

    #[test]
    fn windows_terminal_is_detected() {
        let caps = Caps::detect(
            env(&[("TERM", "xterm-256color"), ("WT_SESSION", "abc")]),
            true,
        );
        assert!(caps.truecolor);
        assert!(caps.sgr_mouse);
    }

    #[test]
    fn the_linux_console_stays_conservative() {
        let caps = Caps::detect(env(&[("TERM", "linux"), ("LANG", "C.UTF-8")]), true);
        assert!(caps.color);
        assert!(!caps.bracketed_paste);
        assert!(!caps.sgr_mouse);
        assert!(!caps.clipboard);
        assert_eq!(caps.color_depth(), ColorDepth::Ansi16);
    }

    #[test]
    fn overrides_can_force_and_clear_flags() {
        let mut caps = Caps::full();
        assert!(caps.set("mouse", false));
        assert!(!caps.sgr_mouse);
        assert_eq!(caps.get("mouse"), Some(false));

        assert!(caps.set("color", false));
        assert!(!caps.truecolor && !caps.ansi256);
        assert_eq!(caps.color_depth(), ColorDepth::Mono);

        assert!(caps.set("truecolor", true));
        assert!(caps.color && caps.ansi256);
        assert_eq!(caps.color_depth(), ColorDepth::Truecolor);

        assert!(!caps.set("teleport", true));
        assert!(caps.get("teleport").is_none());
    }

    #[test]
    fn aliases_resolve_to_the_same_field() {
        let caps = Caps::detect(env(&[("TERM", "xterm-256color")]), true);
        assert_eq!(caps.get("colour"), caps.get("color"));
        assert_eq!(caps.get("256color"), caps.get("ansi256"));
        assert_eq!(caps.get("utf8"), caps.get("unicode"));
    }
}
