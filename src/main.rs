// lines — Fast file content search with regex and coloured output. Respects .gitignore patterns.
//
// Copyright (c) 2026 S-Tech Solutions — https://stech-sol.com
// SPDX-License-Identifier: MIT
// https://github.com/s-tech-labs/lines · https://labs.stech-sol.com/tools/lines

use ignore::WalkBuilder;
use regex::bytes::{Regex, RegexBuilder};
use std::env;
use std::fs;
use std::io::{self, BufRead, BufWriter, IsTerminal, Write};
use std::path::Path;
use std::process;

const VERSION: &str = "0.1.1";
const DESCRIPTION: &str =
    "Fast file content search with regex and coloured output. Respects .gitignore patterns.";

const HELP: &str = "\
Usage:
  lines [options] <PATTERN> [<PATH>...]

Options:
  -i, --ignore-case   Case-insensitive search
  -r, --recursive     Search directories recursively (default: one level deep)
  -c, --count         Show match counts per file instead of matching lines
  -n, --no-color      Disable coloured output
  -h, --help          Show this help and exit
  -V, --version       Show version and licence and exit

Examples:
  lines 'error' app.log
  lines -i 'fn main' src/
  lines -r 'TODO' .
  lines -c 'use' src/
  lines -ri 'fixme' .
  lines -- '-v' notes.txt

Notes:
  PATH defaults to the current directory. Hidden and .gitignored files are
  skipped unless named as a PATH; binary files are always skipped. Colour
  is also off when output is piped or NO_COLOR is set. Short flags can be
  combined (-ri), and -- ends options so a pattern may start with -.

Exit status:
  0  At least one line matched
  1  No line matched
  2  Usage error (bad option or argument), or a path could not be read

Manual: https://labs.stech-sol.com/tools/lines
";

const MAGENTA: &str = "\x1b[35m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const CYAN: &str = "\x1b[36m";
const RESET: &str = "\x1b[0m";

/// The --version banner, built from VERSION and DESCRIPTION so it cannot drift.
fn version_text() -> String {
    format!(
        "==> S-Tech Labs / lines v{VERSION} <==

  Description:  {DESCRIPTION}
  Repo:         https://github.com/s-tech-labs/lines
  License:      MIT
  Copyright:    (c) 2026 S-Tech Solutions — https://stech-sol.com

  Part of S-Tech Labs — https://labs.stech-sol.com
"
    )
}

fn help_text() -> String {
    format!("lines v{VERSION} — {DESCRIPTION}\n\n{HELP}")
}

/// Prints help or version text. A closed pipe (`lines --help | head`) is not an error.
fn print_stdout(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|_| out.flush());
}

/// Reports a usage error and exits with status 2.
fn usage_error(msg: &str) -> ! {
    eprintln!("lines: {msg}");
    eprintln!("Run 'lines --help' for usage.");
    process::exit(2);
}

#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Version,
    Run(Options),
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    ignore_case: bool,
    recursive: bool,
    count_only: bool,
    no_color: bool,
    pattern: String,
    paths: Vec<String>,
}

/// Parses the arguments that follow the program name. Short flags may be
/// combined (`-ri`) and `--` ends option parsing, so `lines -- -x` searches
/// for `-x`.
fn parse_args(args: &[String]) -> Result<Command, String> {
    let mut opts = Options::default();
    let mut positional: Vec<String> = Vec::new();
    let mut only_positional = false;

    for arg in args {
        if only_positional || arg == "-" || !arg.starts_with('-') {
            positional.push(arg.clone());
            continue;
        }
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--ignore-case" => opts.ignore_case = true,
            "--recursive" => opts.recursive = true,
            "--count" => opts.count_only = true,
            "--no-color" => opts.no_color = true,
            "--" => only_positional = true,
            short if !short.starts_with("--") => {
                for flag in short[1..].chars() {
                    match flag {
                        'i' => opts.ignore_case = true,
                        'r' => opts.recursive = true,
                        'c' => opts.count_only = true,
                        'n' => opts.no_color = true,
                        _ => return Err(format!("unknown option '-{flag}'")),
                    }
                }
            }
            _ => return Err(format!("unknown option '{arg}'")),
        }
    }

    let mut positional = positional.into_iter();
    opts.pattern = positional.next().ok_or("no pattern provided")?;
    opts.paths = positional.collect();
    if opts.paths.is_empty() {
        opts.paths.push(".".to_string());
    }
    Ok(Command::Run(opts))
}

fn build_regex(pattern: &str, ignore_case: bool) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(ignore_case)
        .build()
}

/// Running totals across every file searched.
#[derive(Debug, Default, PartialEq)]
struct Totals {
    matches: usize,
    files_with_matches: usize,
    errors: usize,
}

struct Searcher<W: Write> {
    re: Regex,
    count_only: bool,
    color: bool,
    out: W,
    totals: Totals,
}

fn strip_line_ending(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

impl<W: Write> Searcher<W> {
    fn new(re: Regex, count_only: bool, color: bool, out: W) -> Self {
        Searcher {
            re,
            count_only,
            color,
            out,
            totals: Totals::default(),
        }
    }

    /// Searches one stream and returns the number of matching lines.
    /// Binary input (a NUL byte in the first block) is skipped.
    fn search_reader<R: BufRead>(&mut self, name: &str, mut reader: R) -> io::Result<usize> {
        if reader.fill_buf()?.contains(&0) {
            return Ok(0);
        }

        let mut matches = 0;
        let mut line_no = 0usize;
        let mut line = Vec::new();
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            line_no += 1;
            let content = strip_line_ending(&line);
            if self.re.is_match(content) {
                matches += 1;
                if !self.count_only {
                    self.write_line(name, line_no, content)?;
                }
            }
        }

        if matches > 0 {
            self.totals.matches += matches;
            self.totals.files_with_matches += 1;
            if self.count_only {
                if self.color {
                    writeln!(self.out, "{MAGENTA}{name}{RESET}:{YELLOW}{matches}{RESET}")?;
                } else {
                    writeln!(self.out, "{name}:{matches}")?;
                }
            }
        }
        Ok(matches)
    }

    fn write_line(&mut self, name: &str, line_no: usize, content: &[u8]) -> io::Result<()> {
        if !self.color {
            write!(self.out, "{name}:{line_no}:")?;
            self.out.write_all(content)?;
            return self.out.write_all(b"\n");
        }
        write!(self.out, "{MAGENTA}{name}{RESET}:{YELLOW}{line_no}{RESET}:")?;
        let mut last = 0;
        for m in self.re.find_iter(content) {
            if m.start() == m.end() {
                continue;
            }
            self.out.write_all(&content[last..m.start()])?;
            self.out.write_all(RED.as_bytes())?;
            self.out.write_all(m.as_bytes())?;
            self.out.write_all(RESET.as_bytes())?;
            last = m.end();
        }
        self.out.write_all(&content[last..])?;
        self.out.write_all(b"\n")
    }

    fn search_file(&mut self, path: &Path) -> io::Result<()> {
        let name = path.display().to_string();
        let result = fs::File::open(path)
            .and_then(|f| self.search_reader(&name, io::BufReader::new(f)).map(|_| ()));
        match result {
            Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
                eprintln!("lines: error reading '{name}': {e}");
                self.totals.errors += 1;
                Ok(())
            }
            other => other,
        }
    }

    /// Searches a file, or the files in a directory: one level deep, or the
    /// whole tree when `recursive` is set. Hidden entries and paths excluded
    /// by .gitignore (or .git/info/exclude and .ignore) are skipped, and
    /// symlinked directories are not followed, so link loops cannot recurse.
    fn search_path(&mut self, root: &Path, recursive: bool) -> io::Result<()> {
        if let Err(e) = fs::metadata(root) {
            eprintln!("lines: '{}': {e}", root.display());
            self.totals.errors += 1;
            return Ok(());
        }

        let walker = WalkBuilder::new(root)
            .max_depth(if recursive { None } else { Some(1) })
            .hidden(true)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(false)
            .ignore(true)
            .parents(true)
            .require_git(false)
            .follow_links(false)
            .sort_by_file_name(|a, b| a.cmp(b))
            .build();

        for entry in walker {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    eprintln!("lines: {e}");
                    self.totals.errors += 1;
                    continue;
                }
            };
            let is_file = match entry.file_type() {
                Some(ft) if ft.is_file() => true,
                // A symlink to a file is searched; a symlink to a directory is not entered.
                Some(ft) if ft.is_symlink() => entry.path().is_file(),
                _ => false,
            };
            if is_file {
                self.search_file(entry.path())?;
            }
        }
        Ok(())
    }
}

fn use_color(no_color: bool) -> bool {
    !no_color && io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    let opts = match parse_args(&args) {
        Ok(Command::Help) => {
            print_stdout(&help_text());
            return;
        }
        Ok(Command::Version) => {
            print_stdout(&version_text());
            return;
        }
        Ok(Command::Run(opts)) => opts,
        Err(e) => usage_error(&e),
    };

    let re = match build_regex(&opts.pattern, opts.ignore_case) {
        Ok(r) => r,
        Err(e) => usage_error(&format!("invalid regex '{}': {}", opts.pattern, e)),
    };

    let color = use_color(opts.no_color);
    let stdout = io::stdout();
    let out: Box<dyn Write> = if stdout.is_terminal() {
        Box::new(stdout.lock())
    } else {
        Box::new(BufWriter::new(stdout.lock()))
    };
    let mut searcher = Searcher::new(re, opts.count_only, color, out);

    let mut result = Ok(());
    for p in &opts.paths {
        result = searcher.search_path(Path::new(p), opts.recursive);
        if result.is_err() {
            break;
        }
    }
    if result.is_ok() && opts.count_only && color {
        let t = &searcher.totals;
        let files = if t.files_with_matches == 1 {
            "file"
        } else {
            "files"
        };
        result = writeln!(
            searcher.out,
            "\n{CYAN}{} matches across {} {files}{RESET}",
            t.matches, t.files_with_matches
        );
    }
    if let Err(e) = result.and_then(|_| searcher.out.flush()) {
        // Output was closed early, e.g. `lines x . | head`.
        if e.kind() == io::ErrorKind::BrokenPipe {
            process::exit(0);
        }
        eprintln!("lines: {e}");
        process::exit(2);
    }

    let t = &searcher.totals;
    process::exit(if t.errors > 0 {
        2
    } else if t.matches > 0 {
        0
    } else {
        1
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn opts(list: &[&str]) -> Options {
        match parse_args(&args(list)) {
            Ok(Command::Run(o)) => o,
            other => panic!("expected options, got {other:?}"),
        }
    }

    fn searcher(pattern: &str, count_only: bool, color: bool) -> Searcher<Vec<u8>> {
        Searcher::new(
            build_regex(pattern, false).unwrap(),
            count_only,
            color,
            Vec::new(),
        )
    }

    fn output(s: &Searcher<Vec<u8>>) -> String {
        String::from_utf8_lossy(&s.out).into_owned()
    }

    #[test]
    fn version_constant_matches_manifest() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn parse_every_flag() {
        assert_eq!(parse_args(&args(&["-V"])), Ok(Command::Version));
        assert_eq!(parse_args(&args(&["--version"])), Ok(Command::Version));
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["--help"])), Ok(Command::Help));

        let o = opts(&[
            "--ignore-case",
            "--recursive",
            "--count",
            "--no-color",
            "pat",
            "a",
            "b",
        ]);
        assert!(o.ignore_case && o.recursive && o.count_only && o.no_color);
        assert_eq!(o.pattern, "pat");
        assert_eq!(o.paths, vec!["a", "b"]);

        let o = opts(&["-i", "-r", "-c", "-n", "pat"]);
        assert!(o.ignore_case && o.recursive && o.count_only && o.no_color);
    }

    #[test]
    fn combined_short_flags_and_default_path() {
        let o = opts(&["-ri", "TODO"]);
        assert!(o.recursive && o.ignore_case);
        assert!(!o.count_only);
        assert_eq!(o.paths, vec!["."]);
    }

    #[test]
    fn double_dash_allows_patterns_starting_with_dash() {
        let o = opts(&["--", "-x", "file.txt"]);
        assert_eq!(o.pattern, "-x");
        assert_eq!(o.paths, vec!["file.txt"]);
    }

    #[test]
    fn parse_errors() {
        assert!(parse_args(&args(&["-z", "pat"])).is_err());
        assert!(parse_args(&args(&["--bogus", "pat"])).is_err());
        assert!(parse_args(&args(&["-i"])).is_err());
    }

    #[test]
    fn plain_output_is_path_line_text() {
        let mut s = searcher("hello", false, false);
        let n = s
            .search_reader("f.txt", "hello world\ngoodbye\nhello again\n".as_bytes())
            .unwrap();
        assert_eq!(n, 2);
        assert_eq!(output(&s), "f.txt:1:hello world\nf.txt:3:hello again\n");
        assert_eq!(s.totals.files_with_matches, 1);
    }

    #[test]
    fn coloured_output_highlights_matches() {
        let mut s = searcher("o", false, true);
        s.search_reader("f", "foo\n".as_bytes()).unwrap();
        assert_eq!(
            output(&s),
            "\x1b[35mf\x1b[0m:\x1b[33m1\x1b[0m:f\x1b[31mo\x1b[0m\x1b[31mo\x1b[0m\n"
        );
    }

    #[test]
    fn ignore_case() {
        let re = build_regex("hello", true).unwrap();
        assert!(re.is_match(b"HELLO"));
        assert!(re.is_match(b"Hello"));
        assert!(!build_regex("hello", false).unwrap().is_match(b"HELLO"));
    }

    #[test]
    fn count_mode_prints_one_line_per_file() {
        let mut s = searcher("use", true, false);
        s.search_reader("a.rs", "use a;\nuse b;\nfn x() {}\n".as_bytes())
            .unwrap();
        s.search_reader("b.rs", "fn y() {}\n".as_bytes()).unwrap();
        assert_eq!(output(&s), "a.rs:2\n");
        assert_eq!(s.totals.matches, 2);
        assert_eq!(s.totals.files_with_matches, 1);
    }

    #[test]
    fn handles_crlf_and_invalid_utf8() {
        let mut s = searcher("caf", false, false);
        s.search_reader("f", &b"caf\xe9\r\nother\r\n"[..]).unwrap();
        assert_eq!(s.out, b"f:1:caf\xe9\n");
    }

    #[test]
    fn binary_files_are_skipped() {
        let mut s = searcher("needle", false, false);
        let n = s
            .search_reader("bin", &b"needle\x00\x01needle"[..])
            .unwrap();
        assert_eq!(n, 0);
        assert!(s.out.is_empty());
    }

    fn tree() -> TempDir {
        let dir = TempDir::new().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src/nested")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::create_dir_all(root.join("build")).unwrap();
        fs::write(root.join("top.txt"), "TODO top\n").unwrap();
        fs::write(root.join("src/main.rs"), "// TODO main\n").unwrap();
        fs::write(root.join("src/nested/deep.rs"), "// TODO deep\n").unwrap();
        fs::write(root.join(".hidden/secret.txt"), "TODO hidden\n").unwrap();
        fs::write(root.join(".dotfile"), "TODO dotfile\n").unwrap();
        fs::write(root.join("build/out.txt"), "TODO build\n").unwrap();
        fs::write(root.join("debug.log"), "TODO log\n").unwrap();
        fs::write(root.join(".gitignore"), "build/\n*.log\n").unwrap();
        dir
    }

    fn found(dir: &TempDir, recursive: bool) -> String {
        let mut s = searcher("TODO", false, false);
        s.search_path(dir.path(), recursive).unwrap();
        let prefix = format!("{}/", dir.path().display());
        output(&s).replace(&prefix, "")
    }

    #[test]
    fn non_recursive_searches_one_level() {
        let dir = tree();
        assert_eq!(found(&dir, false), "top.txt:1:TODO top\n");
    }

    #[test]
    fn recursive_skips_hidden_and_gitignored_paths() {
        let dir = tree();
        assert_eq!(
            found(&dir, true),
            "src/main.rs:1:// TODO main\nsrc/nested/deep.rs:1:// TODO deep\ntop.txt:1:TODO top\n"
        );
    }

    #[test]
    fn explicit_file_is_searched_even_if_ignored() {
        let dir = tree();
        let mut s = searcher("TODO", false, false);
        s.search_path(&dir.path().join("debug.log"), false).unwrap();
        assert!(output(&s).ends_with("debug.log:1:TODO log\n"));
    }

    #[test]
    fn missing_path_is_an_error() {
        let dir = TempDir::new().unwrap();
        let mut s = searcher("x", false, false);
        s.search_path(&dir.path().join("nope"), true).unwrap();
        assert_eq!(s.totals.errors, 1);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_loops_do_not_recurse_forever() {
        let dir = tree();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("src/loop")).unwrap();
        let out = found(&dir, true);
        assert_eq!(out.matches("TODO main").count(), 1);
    }
}
