// Tests for lines: every website example and flag, help, version and exit status, end to end.
//
// Copyright (c) 2026 S-Tech Solutions — https://stech-sol.com
// SPDX-License-Identifier: MIT

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

const DESCRIPTION: &str =
    "Fast file content search with regex and coloured output. Respects .gitignore patterns.";

/// A small project:
///
/// ```text
/// app.log            error lines
/// notes.txt          TODO
/// src/main.rs        fn main, use, TODO
/// src/util.rs        use
/// src/gen/out.rs     TODO (ignored by .gitignore)
/// target/build.txt   TODO (ignored by .gitignore)
/// .cache/x.txt       TODO (hidden)
/// ```
fn project() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/gen")).unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::create_dir_all(root.join(".cache")).unwrap();
    fs::write(
        root.join("app.log"),
        "info: started\nerror: disk full\nwarn: slow\nerror: retry failed\n",
    )
    .unwrap();
    fs::write(root.join("notes.txt"), "TODO: write docs\n").unwrap();
    fs::write(
        root.join("src/main.rs"),
        "use std::io;\nuse std::fs;\n\nFN MAIN_DOC: &str = \"\";\nfn main() {\n    // TODO: handle errors\n}\n",
    )
    .unwrap();
    fs::write(root.join("src/util.rs"), "use std::env;\n").unwrap();
    fs::write(root.join("src/gen/out.rs"), "// TODO generated\n").unwrap();
    fs::write(root.join("target/build.txt"), "TODO build artefact\n").unwrap();
    fs::write(root.join(".cache/x.txt"), "TODO hidden\n").unwrap();
    fs::write(root.join(".gitignore"), "/target\nsrc/gen/\n").unwrap();
    dir
}

fn lines(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lines"))
        .args(args)
        .current_dir(cwd)
        .env_remove("NO_COLOR")
        .output()
        .expect("run lines")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn example_search_one_file() {
    // lines 'error' app.log
    let dir = project();
    let out = lines(dir.path(), &["error", "app.log"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "app.log:2:error: disk full\napp.log:4:error: retry failed\n"
    );
}

#[test]
fn example_ignore_case_in_directory() {
    // lines -i 'fn main' src/
    let dir = project();
    let out = lines(dir.path(), &["-i", "fn main", "src/"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "src/main.rs:4:FN MAIN_DOC: &str = \"\";\nsrc/main.rs:5:fn main() {\n"
    );

    let long = lines(dir.path(), &["--ignore-case", "fn main", "src/"]);
    assert_eq!(stdout(&long), stdout(&out));
}

#[test]
fn example_recursive_respects_gitignore_and_hidden() {
    // lines -r 'TODO' .
    let dir = project();
    let out = lines(dir.path(), &["-r", "TODO", "."]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        stdout(&out),
        "./notes.txt:1:TODO: write docs\n./src/main.rs:6:    // TODO: handle errors\n"
    );

    let long = lines(dir.path(), &["--recursive", "TODO", "."]);
    assert_eq!(stdout(&long), stdout(&out));
}

#[test]
fn without_recursive_only_the_top_level_is_searched() {
    let dir = project();
    let out = lines(dir.path(), &["TODO"]);
    assert_eq!(stdout(&out), "./notes.txt:1:TODO: write docs\n");
}

#[test]
fn example_count_per_file() {
    // lines -c 'use' src/
    let dir = project();
    let out = lines(dir.path(), &["-c", "use", "src/"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), "src/main.rs:2\nsrc/util.rs:1\n");

    let long = lines(dir.path(), &["--count", "use", "src/"]);
    assert_eq!(stdout(&long), stdout(&out));
}

#[test]
fn count_works_for_a_single_file() {
    let dir = project();
    let out = lines(dir.path(), &["-c", "error", "app.log"]);
    assert_eq!(stdout(&out), "app.log:2\n");
}

#[test]
fn no_color_output_has_no_escape_codes() {
    let dir = project();
    for flag in ["-n", "--no-color"] {
        let out = lines(dir.path(), &[flag, "-r", "TODO"]);
        assert_eq!(out.status.code(), Some(0));
        assert!(!stdout(&out).contains('\x1b'));
    }
}

#[test]
fn gitignored_file_can_still_be_named_explicitly() {
    let dir = project();
    let out = lines(dir.path(), &["TODO", "target/build.txt"]);
    assert_eq!(stdout(&out), "target/build.txt:1:TODO build artefact\n");
}

#[test]
fn exit_status_follows_grep() {
    let dir = project();
    assert_eq!(
        lines(dir.path(), &["error", "app.log"]).status.code(),
        Some(0)
    );
    assert_eq!(
        lines(dir.path(), &["absent", "app.log"]).status.code(),
        Some(1)
    );
    assert_eq!(
        lines(dir.path(), &["x", "missing.txt"]).status.code(),
        Some(2)
    );
    assert_eq!(lines(dir.path(), &["(unclosed"]).status.code(), Some(2));
    assert_eq!(lines(dir.path(), &["-z", "x"]).status.code(), Some(2));
}

#[test]
fn version_flag_prints_the_banner() {
    let dir = project();
    let expected = format!(
        "==> S-Tech Labs / lines v{} <==

  Description:  {DESCRIPTION}
  Repo:         https://github.com/s-tech-labs/lines
  License:      MIT
  Copyright:    (c) 2026 S-Tech Solutions — https://stech-sol.com

  Part of S-Tech Labs — https://labs.stech-sol.com
",
        env!("CARGO_PKG_VERSION")
    );
    for flag in ["--version", "-V"] {
        let out = lines(dir.path(), &[flag]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(stdout(&out), expected);
        assert_eq!(stderr(&out), "");
    }
}

#[test]
fn help_flag_documents_every_option() {
    let dir = project();
    let out = lines(dir.path(), &["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&lines(dir.path(), &["-h"])), stdout(&out));
    let text = stdout(&out);

    let title = format!("lines v{} — {DESCRIPTION}\n\n", env!("CARGO_PKG_VERSION"));
    assert!(text.starts_with(&title), "{text}");
    for option in [
        "-i, --ignore-case",
        "-r, --recursive",
        "-c, --count",
        "-n, --no-color",
        "-h, --help",
        "-V, --version",
    ] {
        assert!(
            text.contains(&format!("\n  {option}  ")),
            "help is missing {option}"
        );
    }
    for example in [
        "lines 'error' app.log",
        "lines -i 'fn main' src/",
        "lines -r 'TODO' .",
        "lines -c 'use' src/",
    ] {
        assert!(
            text.contains(&format!("\n  {example}\n")),
            "help is missing {example}"
        );
    }

    // Sections appear once each, in the house order.
    let mut from = 0;
    for heading in [
        "\nUsage:\n",
        "\nOptions:\n",
        "\nExamples:\n",
        "\nExit status:\n",
    ] {
        assert_eq!(text.matches(heading).count(), 1, "{heading:?}");
        let at = text.find(heading).unwrap();
        assert!(at > from, "{heading:?} is out of order");
        from = at;
    }
    assert!(text.contains("\n  2  Usage error (bad option or argument)"));
    assert!(text.ends_with("\n\nManual: https://labs.stech-sol.com/tools/lines\n"));
    for line in text.lines().skip(1) {
        assert!(line.chars().count() <= 80, "line too long: {line}");
    }
}

#[test]
fn unknown_option_is_a_usage_error() {
    let dir = project();
    let out = lines(dir.path(), &["--bogus", "TODO"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stdout(&out), "");
    assert_eq!(
        stderr(&out),
        "lines: unknown option '--bogus'\nRun 'lines --help' for usage.\n"
    );
}

#[test]
fn usage_errors_exit_with_2() {
    let dir = project();
    for (args, message) in [
        (&[][..], "lines: no pattern provided\n"),
        (&["-rz", "TODO"][..], "lines: unknown option '-z'\n"),
        (&["(unclosed"][..], "lines: invalid regex '(unclosed'"),
    ] {
        let out = lines(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "args {args:?}");
        assert_eq!(stdout(&out), "", "args {args:?}");
        let err = stderr(&out);
        assert!(err.starts_with(message), "args {args:?}: {err}");
        assert!(
            err.ends_with("\nRun 'lines --help' for usage.\n"),
            "args {args:?}: {err}"
        );
    }
}
