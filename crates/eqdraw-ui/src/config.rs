use std::env;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use eqdraw_core::io::{Paths, write_atomic};
use eqdraw_core::model::Flavour;
mod json;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorTheme {
    #[default]
    Auto,
    Fixed(Flavour),
}

impl ColorTheme {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Fixed(flavour) => flavour.as_str(),
        }
    }

    pub(crate) fn cycle(self, backwards: bool) -> Self {
        let choices = Flavour::ALL;
        let n = choices.len();
        let index = match self {
            Self::Auto => n,
            Self::Fixed(flavour) => choices.iter().position(|&f| f == flavour).unwrap_or(n),
        };
        let next = (index + if backwards { n } else { 1 }) % (n + 1);
        choices
            .get(next)
            .map_or(Self::Auto, |&flavour| Self::Fixed(flavour))
    }

    pub(crate) fn resolve(self, auto: Flavour) -> Flavour {
        match self {
            Self::Auto => auto,
            Self::Fixed(flavour) => flavour,
        }
    }
}

#[must_use]
pub fn path() -> Option<PathBuf> {
    let dir = |name| {
        env::var_os(name)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let base = dir("XDG_CONFIG_HOME").or_else(|| cfg!(windows).then(|| dir("APPDATA")).flatten());
    Paths::resolve(dir("EQDRAW_CONFIG_DIR"), base, None, None, dir("HOME"))
        .config_file("settings.json")
}

fn parse(source: &str) -> io::Result<(ColorTheme, Vec<&str>)> {
    let mut theme = ColorTheme::Auto;
    let mut extra = Vec::new();
    for entry in json::entries(source)? {
        match entry.key.as_str() {
            "workbench.colorTheme" => {
                theme = match entry.value {
                    json::Value::Text(text) if text == "auto" => Some(ColorTheme::Auto),
                    json::Value::Text(text) => Flavour::parse(&text).map(ColorTheme::Fixed),
                    _ => None,
                }
                .ok_or_else(|| {
                    io::Error::new(ErrorKind::InvalidData, "invalid workbench.colorTheme")
                })?;
            }
            "graph.coordinates" | "graph.grid" | "graph.minorGrid" | "graph.axes"
            | "graph.labels" | "math.angleUnit" => {}
            _ => extra.push(entry.raw),
        }
    }
    Ok((theme, extra))
}

pub(crate) fn read_theme(path: &Path) -> io::Result<ColorTheme> {
    match std::fs::read_to_string(path) {
        Ok(source) => Ok(parse(&source)?.0),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(ColorTheme::Auto),
        Err(error) => Err(error),
    }
}

pub fn load(path: &Path) -> io::Result<ColorTheme> {
    let theme = read_theme(path)?;
    if !path.try_exists()? {
        save(path, theme)?;
    }
    Ok(theme)
}

pub(crate) fn save(path: &Path, theme: ColorTheme) -> io::Result<()> {
    let source = match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(error) if error.kind() == ErrorKind::NotFound => "{}".into(),
        Err(error) => return Err(error),
    };
    let (_, extra) = parse(&source)?;
    let mut output = format!("{{\n  \"workbench.colorTheme\": \"{}\"", theme.as_str());
    for entry in extra {
        output.push_str(",\n  ");
        output.push_str(entry);
    }
    output.push_str("\n}\n");
    write_atomic(path, output.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_graph_preferences_are_ignored_and_unknown_entries_survive() -> io::Result<()> {
        let source = r#"{"graph.\u0067rid":false,"math.angleUnit":"degrees","extra":[-1.2e+3,{"k":"\ud83d\ude00"},null]}"#;
        let (theme, extra) = parse(source)?;
        assert_eq!(theme, ColorTheme::Auto);
        assert_eq!(extra, [r#""extra":[-1.2e+3,{"k":"\ud83d\ude00"},null]"#]);
        for bad in [
            r#"{"x":[1,]}"#,
            r#"{"x":01}"#,
            r#"{"x":"\uD800"}"#,
            "{}x",
            "[]",
            r#"{"x":1,}"#,
        ] {
            assert!(parse(bad).is_err());
        }
        Ok(())
    }

    #[test]
    fn theme_round_trips_without_overwriting_invalid_json() -> io::Result<()> {
        let path = env::temp_dir().join(format!("eqdraw-settings-{}.json", std::process::id()));
        assert_eq!(load(&path)?, ColorTheme::Auto);
        std::fs::write(&path, r#"{"graph.grid":"dot","other":42}"#)?;
        let theme = ColorTheme::Fixed(Flavour::Latte);
        save(&path, theme)?;
        assert_eq!(load(&path)?, theme);
        let source = std::fs::read_to_string(&path)?;
        assert!(!source.contains("graph.grid"));
        assert_eq!(parse(&source)?.1, [r#""other":42"#]);
        for bad in [
            "{",
            r#"{"workbench.colorTheme":true}"#,
            r#"{"workbench.colorTheme":"unknown"}"#,
        ] {
            std::fs::write(&path, bad)?;
            assert!(load(&path).is_err());
            assert!(save(&path, theme).is_err());
            assert_eq!(std::fs::read_to_string(&path)?, bad);
        }
        std::fs::remove_file(path)
    }
}
