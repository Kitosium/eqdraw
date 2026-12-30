use std::path::PathBuf;

use eqdraw_core::model::{ColorDepth, Flavour};
use eqdraw_term::width::WidthMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ThemeChoice {
    Auto,
    Flavour(Flavour),
}

impl ThemeChoice {
    #[must_use]
    pub(crate) fn parse(text: &str) -> Option<Self> {
        if text.eq_ignore_ascii_case("auto") {
            return Some(Self::Auto);
        }
        Flavour::parse(text).map(Self::Flavour)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Args {
    pub(crate) queries: Vec<String>,
    pub(crate) xmin: Option<f64>,
    pub(crate) xmax: Option<f64>,
    pub(crate) ymin: Option<f64>,
    pub(crate) ymax: Option<f64>,
    pub(crate) theme: Option<ThemeChoice>,
    pub(crate) coordinates: Option<eqdraw_core::model::Coordinates>,
    pub(crate) color: Option<ColorDepth>,
    pub(crate) ascii: bool,
    pub(crate) no_color: bool,
    pub(crate) width_mode: Option<WidthMode>,
    pub(crate) file: Option<PathBuf>,
    pub(crate) help: bool,
    pub(crate) version: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CliError {
    pub(crate) message: String,
}

impl CliError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl core::fmt::Display for CliError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl core::error::Error for CliError {}

pub(crate) fn parse(arguments: &[String]) -> Result<Args, CliError> {
    let mut args = Args::default();
    let mut index = 0;
    let mut end_of_options = false;
    while index < arguments.len() {
        let argument = arguments[index].clone();
        if end_of_options {
            push_positional(&mut args, argument)?;
            index += 1;
            continue;
        }
        match argument.as_str() {
            "--" => end_of_options = true,
            "-h" | "--help" => args.help = true,
            "-v" | "--version" => args.version = true,
            "--ascii" => args.ascii = true,
            "--no-color" | "--no-colour" => args.no_color = true,
            "--xmin" | "--xmax" | "--ymin" | "--ymax" | "--theme" | "--color" | "--colour"
            | "--width-mode" | "--coordinates" => {
                index += 1;
                let Some(value) = arguments.get(index) else {
                    return Err(CliError::new(format!(
                        "missing value for `{argument}`\n       use --help for usage"
                    )));
                };
                apply_value(&mut args, &argument, value)?;
            }
            _ => {
                if let Some((name, value)) = split_option(&argument) {
                    apply_value(&mut args, name, value)?;
                } else if argument.starts_with('-') && argument != "-" {
                    return Err(CliError::new(format!(
                        "unknown option `{argument}`\n       use --help for usage"
                    )));
                } else {
                    push_positional(&mut args, argument)?;
                }
            }
        }
        index += 1;
    }
    Ok(args)
}

fn split_option(argument: &str) -> Option<(&str, &str)> {
    let (name, value) = argument.split_once('=')?;
    if name.starts_with("--") {
        Some((name, value))
    } else {
        None
    }
}

fn apply_value(args: &mut Args, name: &str, value: &str) -> Result<(), CliError> {
    match name {
        "--xmin" => args.xmin = Some(number(name, value)?),
        "--xmax" => args.xmax = Some(number(name, value)?),
        "--ymin" => args.ymin = Some(number(name, value)?),
        "--ymax" => args.ymax = Some(number(name, value)?),
        "--coordinates" => {
            args.coordinates = Some(
                eqdraw_core::model::Coordinates::parse(value)
                    .ok_or_else(|| CliError::new("expected cartesian or polar"))?,
            );
        }
        "--theme" => {
            args.theme = Some(ThemeChoice::parse(value).ok_or_else(|| {
                CliError::new(format!(
                    "invalid theme `{value}`\n       expected mocha, macchiato, frappe, latte or auto"
                ))
            })?);
        }
        "--color" | "--colour" => {
            args.color = Some(parse_depth(value)?);
        }
        "--width-mode" => {
            args.width_mode = Some(WidthMode::parse(value).ok_or_else(|| {
                CliError::new(format!(
                    "invalid width mode `{value}`\n       expected auto, wide or narrow"
                ))
            })?);
        }
        _ => {
            return Err(CliError::new(format!(
                "unknown option `{name}`\n       use --help for usage"
            )));
        }
    }
    Ok(())
}

fn parse_depth(value: &str) -> Result<ColorDepth, CliError> {
    let depth = match value {
        "auto" => ColorDepth::Auto,
        "truecolor" | "24bit" | "24" => ColorDepth::Truecolor,
        "256" | "ansi256" | "256color" => ColorDepth::Ansi256,
        "16" | "ansi16" | "16color" => ColorDepth::Ansi16,
        "mono" | "none" | "no" => ColorDepth::Mono,
        _ => {
            return Err(CliError::new(format!(
                "invalid colour depth `{value}`\n       expected auto, truecolor, 256, 16 or mono"
            )));
        }
    };
    Ok(depth)
}

fn number(name: &str, value: &str) -> Result<f64, CliError> {
    value
        .parse::<f64>()
        .map_err(|_| CliError::new(format!("invalid number for `{name}`: `{value}`")))
}

fn push_positional(args: &mut Args, argument: String) -> Result<(), CliError> {
    let path = std::path::Path::new(&argument);
    let named = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.starts_with(char::is_alphabetic)
                && ext
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        })
        && !argument.contains(['=', '+', '*', '^', '(', ')', '[', ']', '<', '>', ';'])
        && argument.parse::<f64>().is_err();
    let looks_like_file = !argument.trim_start().starts_with(['"', '#'])
        && !argument.trim_start().starts_with("//")
        && (argument.ends_with(".eqd") || path.is_file() || named);
    if looks_like_file {
        if args.file.is_some() {
            return Err(CliError::new("only one document may be opened"));
        }
        args.file = Some(PathBuf::from(argument));
    } else {
        args.queries.push(argument);
    }
    Ok(())
}

pub(crate) const HELP: &str = "\
eqdraw — plot equations in your terminal

USAGE
  eqdraw                        interactive TUI
  eqdraw NAME.eqd               open or create an eqdraw document
  eqdraw \"y=sin(x)\"             start with an expression

OPTIONS
      --xmin/--xmax <N>         x window
      --ymin/--ymax <N>         y window
      --coordinates <MODE>    cartesian or polar
      --theme <NAME>            mocha, macchiato, frappe, latte or auto
      --color <DEPTH>           auto, truecolor, 256, 16 or mono
      --no-color                disable colour
      --ascii                   use ASCII glyphs
      --width-mode <MODE>       auto, wide or narrow
  -h, --help                    show this help
  -v, --version                 show the version

FORMAT
  y = <expression>              y=sin(x)   y=x^2   y=1/x
  a = 0, [0; 2*pi]              slider with constant bounds
  y = ax+2                      use a slider (ax means a*x)
  g(x) = 2x*ln(x)               plot a function and call it with y=g(2)
  x^2 + y^2 = 1                 implicit circle
  // note                       a comment, not evaluated
  A(-3; 2)                      a named point
  AB=(A, B)                     segment between named points
  AB=[(-3; 2), (3; -2)]         segment between coordinates
  r = f(θ)                      a polar curve
  \"text\"                        a note

KEYS
  tab / shift+tab  cycle editor, list and graph
  enter            commit the editor, or edit the selected card
  c / C            next / previous curve colour in the list
  space            play slider or toggle curve in the list
  ctrl+z / ctrl+y  undo / redo
  f3 / ctrl+p      settings
  ctrl+s / f2      save / save as
  ctrl+b / ctrl+f  previous / next tab
  page up / down   zoom in / out
  ctrl+q           quit
";

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{ThemeChoice, parse};
    use eqdraw_core::model::ColorDepth;
    use eqdraw_term::width::WidthMode;

    fn parse_args(values: &[&str]) -> Result<super::Args, super::CliError> {
        parse(
            &values
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    fn args(values: &[&str]) -> super::Args {
        parse_args(values).expect("arguments")
    }

    #[test]
    fn positional_expressions_open_together() {
        let parsed = args(&["y=sin(x)", "y=cos(x)", "--xmin", "-5"]);
        assert_eq!(parsed.queries, ["y=sin(x)", "y=cos(x)"]);
        assert_eq!(parsed.xmin, Some(-5.0));
    }

    #[test]
    fn all_bounds_are_independent() {
        let parsed = args(&[
            "y=x",
            "--xmin",
            "-1",
            "--xmax",
            "1",
            "--ymin=-2",
            "--ymax=2",
        ]);
        assert_eq!(
            (parsed.xmin, parsed.xmax, parsed.ymin, parsed.ymax),
            (Some(-1.0), Some(1.0), Some(-2.0), Some(2.0))
        );
    }

    #[test]
    fn a_bad_number_is_a_usage_error() {
        assert!(parse_args(&["y=x", "--xmin", "left"]).is_err());
        assert!(parse_args(&["y=x", "--width", "0"]).is_err());
        assert!(parse_args(&["y=x", "--height", "99999"]).is_err());
    }

    #[test]
    fn themes_and_depths_are_typed() {
        let parsed = args(&["y=x", "--theme", "latte", "--color", "256"]);
        assert_eq!(
            parsed.theme,
            Some(ThemeChoice::Flavour(eqdraw_core::model::Flavour::Latte))
        );
        assert_eq!(parsed.color, Some(ColorDepth::Ansi256));

        let parsed = args(&["y=x", "--theme=auto", "--color=truecolor"]);
        assert_eq!(parsed.theme, Some(ThemeChoice::Auto));
        assert_eq!(parsed.color, Some(ColorDepth::Truecolor));
        assert!(parse_args(&["--theme", "espresso"]).is_err());
        assert!(parse_args(&["--color", "17m"]).is_err());
    }

    #[test]
    fn the_width_mode_is_validated() {
        assert_eq!(
            args(&["y=x", "--width-mode", "narrow"]).width_mode,
            Some(WidthMode::Narrow)
        );
        assert!(parse_args(&["--width-mode", "micro"]).is_err());
    }

    #[test]
    fn a_positional_ending_in_eqd_is_a_file() {
        let parsed = args(&["graph.eqd", "y=sin(x)"]);
        assert_eq!(
            parsed.file.as_deref(),
            Some(std::path::Path::new("graph.eqd"))
        );
        assert_eq!(parsed.queries, ["y=sin(x)"]);
    }

    #[test]
    fn custom_extensions_do_not_capture_decimal_expressions() {
        let parsed = args(&["my graph.plot", "0.5", "y=1.5*x", "// Note.txt"]);
        assert_eq!(
            parsed.file.as_deref(),
            Some(std::path::Path::new("my graph.plot"))
        );
        assert_eq!(parsed.queries, ["0.5", "y=1.5*x", "// Note.txt"]);
        assert!(args(&["/tmp/graph.plot"]).file.is_some());
        assert!(args(&["// graph.eqd", "1.e3"]).file.is_none());
    }

    #[test]
    fn two_files_are_rejected() {
        assert!(parse_args(&["a.eqd", "b.eqd"]).is_err());
    }

    #[test]
    fn a_double_dash_stops_option_parsing() {
        let parsed = args(&["y=x", "--", "-not-an-option"]);
        assert_eq!(parsed.queries, ["y=x", "-not-an-option"]);
    }

    #[test]
    fn unknown_options_are_rejected() {
        assert!(parse_args(&["--teleport"]).is_err());
        assert!(parse_args(&["-z"]).is_err());
    }

    #[test]
    fn help_and_version_do_not_require_anything_else() {
        assert!(args(&["-h"]).help);
        assert!(args(&["--version"]).version);
        assert!(args(&["--help"]).help);
    }
}
