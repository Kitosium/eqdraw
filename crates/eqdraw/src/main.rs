#![forbid(unsafe_code)]

mod cli;

use std::env;
use std::io::{self, IsTerminal};
use std::panic;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use eqdraw_core::io as document_io;
use eqdraw_core::model::{ColorDepth as CoreDepth, Document, Flavour};
use eqdraw_core::plot::Viewport;
use eqdraw_term::color::ColorDepth as TermDepth;
use eqdraw_term::os::Backend;
use eqdraw_term::{Caps, Size, SystemBackend, Terminal};
use eqdraw_ui::theme::Theme;
use eqdraw_ui::{App, config};

use crate::cli::{Args, ThemeChoice};

const EXIT_USAGE: u8 = 1;
const EXIT_IO: u8 = 2;
const EXIT_TERMINAL: u8 = 3;
const POLL_TIMEOUT: Duration = Duration::from_millis(250);
const CRASH_LOG: &str = "eqdraw-crash.log";

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let args = match cli::parse(&arguments) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("eqdraw: {error}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    if args.help {
        print!("{}", cli::HELP);
        return ExitCode::SUCCESS;
    }
    if args.version {
        println!("eqdraw {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("eqdraw: {}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}

#[derive(Debug)]
struct Failure {
    code: u8,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_USAGE,
            message: message.into(),
        }
    }

    fn io(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_IO,
            message: message.into(),
        }
    }

    fn terminal(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_TERMINAL,
            message: message.into(),
        }
    }
}

fn run(args: Args) -> Result<(), Failure> {
    let stdout_tty = io::stdout().is_terminal();
    let stdin_tty = io::stdin().is_terminal();
    let caps = Caps::detect(|name| env::var(name).ok(), stdout_tty);
    let mut document = load_document(&args)?;
    let dumb = env::var("TERM").is_ok_and(|term| term == "dumb");
    if !stdout_tty || !stdin_tty || dumb {
        return Err(Failure::terminal(
            "eqdraw needs an interactive terminal; run it without a pipe or redirection",
        ));
    }
    let mut warning = None;
    let mut color_theme = config::ColorTheme::Auto;
    if let Some(path) = config::path() {
        match config::load(&path) {
            Ok(theme) => color_theme = theme,
            Err(error) => warning = Some(format!("settings.json: {error}")),
        }
    }
    if let Some(coordinates) = args.coordinates {
        document.settings.coordinates = coordinates;
    }
    add_queries(&mut document, &args.queries)?;
    let flavour = resolve_flavour(&args, color_theme);
    let depth = resolve_depth(&args, caps);
    let ascii = args.ascii || (stdout_tty && !caps.unicode);

    run_interactive(&args, document, caps, flavour, depth, ascii, warning)
}

fn load_document(args: &Args) -> Result<Document, Failure> {
    let mut document = match &args.file {
        Some(path) => match document_io::load(path) {
            Ok(loaded) => {
                for warning in &loaded.warnings {
                    eprintln!("eqdraw: warning: {}: {warning}", path.display());
                }
                loaded.document
            }
            Err(document_io::EqdError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                let title = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("Untitled graph");
                Document::new(title)
            }
            Err(error) => {
                let message = format!("{}: {error}", path.display());
                return Err(if matches!(error, document_io::EqdError::Io(_)) {
                    Failure::io(message)
                } else {
                    Failure::usage(message)
                });
            }
        },
        None => Document::default(),
    };

    apply_bounds(&mut document, args)?;
    Ok(document)
}

fn add_queries(document: &mut Document, queries: &[String]) -> Result<(), Failure> {
    let first_query = document.expressions.len();
    for query in queries {
        if document.add(query.clone()).is_none() {
            return Err(Failure::usage(format!(
                "cannot add `{query}`: the document is full"
            )));
        }
    }
    for index in first_query..document.expressions.len() {
        let expr = &document.expressions[index];
        if let Some(reason) = expr.coordinate_error(document.settings.coordinates) {
            return Err(Failure::usage(format!(
                "{}: {reason} (see --coordinates)",
                expr.source
            )));
        }
        document.add_missing_sliders(expr.id);
    }
    Ok(())
}

fn apply_bounds(document: &mut Document, args: &Args) -> Result<(), Failure> {
    if args.xmin.is_none() && args.xmax.is_none() && args.ymin.is_none() && args.ymax.is_none() {
        return Ok(());
    }
    let current = document.viewport;
    let x_min = args.xmin.unwrap_or(current.x_min);
    let x_max = args.xmax.unwrap_or(current.x_max);
    let y_min = args.ymin.unwrap_or(current.y_min);
    let y_max = args.ymax.unwrap_or(current.y_max);
    let Some(viewport) = Viewport::new(x_min, x_max, y_min, y_max) else {
        return Err(Failure::usage(format!(
            "invalid viewport: x∈[{x_min}, {x_max}], y∈[{y_min}, {y_max}] (bounds must be finite and increasing)"
        )));
    };
    document.viewport = viewport;
    Ok(())
}

fn resolve_flavour(args: &Args, theme: config::ColorTheme) -> Flavour {
    match args.theme {
        Some(ThemeChoice::Flavour(flavour)) => flavour,
        Some(ThemeChoice::Auto) => detect_flavour(),
        None => match theme {
            config::ColorTheme::Fixed(flavour) => flavour,
            config::ColorTheme::Auto => env::var("EQDRAW_THEME")
                .ok()
                .and_then(|name| Flavour::parse(&name))
                .unwrap_or_else(detect_flavour),
        },
    }
}

fn detect_flavour() -> Flavour {
    let background = env::var("COLORFGBG").ok().and_then(|value| {
        value
            .rsplit(';')
            .next()
            .and_then(|field| field.trim().parse::<u8>().ok())
    });
    match background {
        Some(index) if index >= 7 => Flavour::Latte,
        _ => Flavour::Mocha,
    }
}

fn resolve_depth(args: &Args, caps: Caps) -> TermDepth {
    if let Some(depth) = args.color.and_then(term_depth) {
        return depth;
    }
    if args.no_color || env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        return TermDepth::Mono;
    }
    if args.ascii {
        return TermDepth::Mono;
    }
    caps.color_depth()
}

fn term_depth(depth: CoreDepth) -> Option<TermDepth> {
    match depth {
        CoreDepth::Auto => None,
        CoreDepth::Truecolor => Some(TermDepth::Truecolor),
        CoreDepth::Ansi256 => Some(TermDepth::Ansi256),
        CoreDepth::Ansi16 => Some(TermDepth::Ansi16),
        CoreDepth::Mono => Some(TermDepth::Mono),
    }
}

fn apply_depth(caps: &mut Caps, depth: TermDepth) {
    match depth {
        TermDepth::Mono => {
            caps.set("color", false);
        }
        TermDepth::Ansi16 => {
            caps.set("truecolor", false);
            caps.set("256color", false);
            caps.set("color", true);
        }
        TermDepth::Ansi256 => {
            caps.set("truecolor", false);
            caps.set("256color", true);
            caps.set("color", true);
        }
        TermDepth::Truecolor => {
            caps.set("truecolor", true);
        }
    }
}

fn cell_aspect_for() -> impl Fn(Size) -> f64 {
    let manual = env::var("EQDRAW_CELL_ASPECT")
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| (0.5..=5.0).contains(v));
    let android = cfg!(target_os = "android")
        || env::var_os("TERMUX_VERSION").is_some()
        || env::var_os("ANDROID_ROOT").is_some();
    move |size| {
        if let Some(aspect) = manual {
            return aspect;
        }
        let aspect = size.cell_aspect();
        if size.cell_width_px > 0 && size.cell_height_px > 0 && (0.5..=5.0).contains(&aspect) {
            aspect
        } else if android {
            2.25
        } else {
            2.0
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_interactive(
    args: &Args,
    document: Document,
    caps: Caps,
    flavour: Flavour,
    depth: TermDepth,
    ascii: bool,
    warning: Option<String>,
) -> Result<(), Failure> {
    let mut caps = caps;
    apply_depth(&mut caps, depth);

    let Some(mut terminal) = Terminal::new(SystemBackend::new(), caps) else {
        return Err(Failure::terminal("the terminal reported an unusable size"));
    };
    let size = terminal.backend().size();
    if !size.is_usable() {
        return Err(Failure::terminal(format!(
            "the window is too small ({}x{}); resize to at least 20x8 cells",
            size.cols, size.rows
        )));
    }

    match terminal.enter() {
        Ok(()) => {}
        Err(error) => {
            return Err(Failure::terminal(format!("cannot enter raw mode: {error}")));
        }
    }

    install_panic_hook();

    let mut app = App::new(
        document,
        Theme::new(flavour, depth),
        ascii,
        args.width_mode.unwrap_or_default(),
    );
    app.configure_settings(config::path(), detect_flavour(), warning);
    if let Some(path) = &args.file {
        app.set_path(path.clone());
    }
    if !args.queries.is_empty() {
        app.mark_dirty();
    }

    let outcome = event_loop(&mut terminal, &mut app);
    let restored = terminal.leave();

    outcome.map_err(|error| Failure::terminal(format!("terminal I/O failed: {error}")))?;
    restored.map_err(|error| Failure::terminal(format!("cannot restore the terminal: {error}")))
}

fn event_loop<B: Backend>(terminal: &mut Terminal<B>, app: &mut App) -> io::Result<()> {
    let mut redraw = true;
    let aspect = cell_aspect_for();
    while !app.should_quit() {
        if app.tick(Instant::now()) || redraw || terminal.sync_size() {
            let (surface, size) = terminal.begin_frame_with_size();
            app.draw_with_aspect(surface, aspect(size));
            terminal.present()?;
        }
        let timeout = app.animation_deadline().map_or(POLL_TIMEOUT, |deadline| {
            let remaining = deadline.saturating_duration_since(Instant::now());
            remaining
                .saturating_add(Duration::from_nanos(999_999))
                .min(POLL_TIMEOUT)
        });
        let event = terminal.read_event(timeout)?;
        redraw = event.is_some();
        if let Some(event) = event {
            app.handle(&event);
        }
    }
    Ok(())
}

fn install_panic_hook() {
    panic::set_hook(Box::new(|info| {
        eqdraw_term::os::panic_restore();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| String::from("unknown panic"));
        let location = info.location().map_or_else(
            || String::from("unknown location"),
            |location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            },
        );
        let mut report = format!(
            "eqdraw {}\npanic at {location}\n{message}\n",
            env!("CARGO_PKG_VERSION")
        );
        if env::var_os("RUST_BACKTRACE").is_some_and(|value| value != "0") {
            report.push_str(&format!(
                "\n{}\n",
                std::backtrace::Backtrace::force_capture()
            ));
        }
        let _ = std::fs::write(CRASH_LOG, report);
        eprintln!("eqdraw: internal error; terminal restored, details in {CRASH_LOG}");
    }));
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    #[test]
    fn queries_follow_the_selected_coordinates() {
        let mut document = super::Document::default();
        assert!(super::add_queries(&mut document, &["r=sin(theta)".into()]).is_err());
        let mut document = super::Document::default();
        let args = super::cli::parse(&["--coordinates=polar".into()]).unwrap();
        document.settings.coordinates = args.coordinates.unwrap();
        assert!(super::add_queries(&mut document, &["r=sin(theta)".into()]).is_ok());
        assert!(super::add_queries(&mut document, &["y=sin(x)".into()]).is_err());
    }
}
