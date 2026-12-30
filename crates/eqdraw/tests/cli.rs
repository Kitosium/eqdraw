#![allow(clippy::expect_used)]

use std::process::{Command, Output};

fn run(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_eqdraw"))
        .args(arguments)
        .env("TERM", "xterm-256color")
        .output()
        .expect("start eqdraw")
}

fn failure(args: &[&str], code: i32, message: &str) {
    let output = run(args);
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{error}");
    assert!(error.contains(message), "{error}");
    assert!(output.stdout.is_empty());
}

#[test]
fn help_and_version_work_without_a_terminal() {
    let help = run(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("save as"));
    assert!(!text.contains("--queries"));
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn removed_batch_options_are_usage_errors() {
    for option in [
        "-q",
        "--queries",
        "--plain",
        "--width",
        "--height",
        "--teleport",
    ] {
        failure(&[option, "y=x"], 1, "unknown option");
    }
}

#[test]
fn pipes_never_trigger_a_static_render() {
    for args in [&[][..], &["y=x"], &["--ascii", "g(t)=t_1*x"]] {
        failure(args, 3, "interactive terminal");
    }
}

#[test]
fn invalid_bounds_are_reported_before_terminal_setup() {
    failure(&["--xmin", "2", "--xmax", "1"], 1, "invalid viewport");
    failure(&["--xmin", "none"], 1, "invalid number");
}

#[test]
fn custom_extensions_load_eqdraw_documents_and_report_malformed_files() {
    let dir = std::env::temp_dir().join(format!("eqdraw-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("directory");
    let file = dir.join("my graph.plot");
    let path = file.to_str().expect("path");
    failure(&[path], 3, "interactive terminal");
    assert!(!file.exists());
    std::fs::write(&file, "not an eqdraw document").expect("write");
    failure(&[path], 1, "my graph.plot");
    let mut document = eqdraw_core::model::Document::default();
    document.add("a=0, [0; 2*pi]");
    assert!(eqdraw_core::io::save(&document, &file).is_err());
    std::fs::write(&file, eqdraw_core::io::render(&document)).expect("legacy file");
    failure(&[path], 3, "interactive terminal");
    std::fs::create_dir(dir.join("directory.eqd")).expect("directory");
    failure(
        &[dir.join("directory.eqd").to_str().expect("path")],
        2,
        "directory.eqd",
    );
    std::fs::remove_dir_all(dir).expect("cleanup");
}
