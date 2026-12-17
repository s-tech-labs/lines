lines 0.1.1
Fast file content search with regex and coloured output. Respects .gitignore
patterns.

A fast file search tool that finds regex matches across files and directories.
Supports recursive directory traversal that skips hidden files and
directories, binary files and anything excluded by .gitignore. Colour-coded
output highlights matches in red, file paths in magenta, and line numbers in
yellow, and switches off automatically when output is piped. Can search single
files or entire directory trees. Lightweight alternative to grep with sensible
defaults.

  Version:   0.1.1
  Language:  Rust
  Platform:  Linux x86-64 (static binary)
  Licence:   MIT
  Manual:    https://labs.stech-sol.com/tools/lines
  Source:    https://github.com/s-tech-labs/lines

FEATURES
  - Regex pattern search with case-insensitive mode (-i)
  - Recursive directory traversal that skips hidden, binary and .gitignored
    files (-r)
  - Match count mode per file (-c)
  - Colour-coded output with match highlighting
  - Single file or full directory search

INSTALL
  curl -LO https://labs.stech-sol.com/downloads/lines/0.1.1/lines_linux_amd64
  chmod +x lines_linux_amd64
  sudo mv lines_linux_amd64 /usr/local/bin/lines

  Check the download against the published SHA-256 checksums:
    curl -LO https://labs.stech-sol.com/downloads/lines/0.1.1/lines_0.1.1_checksums.txt
    sha256sum --check --ignore-missing lines_0.1.1_checksums.txt

USAGE
  lines v0.1.1 — Fast file content search with regex and coloured output. Respects .gitignore patterns.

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

REQUIREMENTS
  - None for the binary. Building needs a stable Rust toolchain with Cargo.
  - Dependencies: regex and ignore crates for pattern matching and .gitignore
    support — single Rust binary, no runtime needed

BUILD FROM SOURCE
  git clone https://github.com/s-tech-labs/lines.git
  cd lines
  cargo build --release --locked
  ./target/release/lines --version

TEST
  cargo test --locked

LICENCE
  MIT. Copyright (c) 2026 S-Tech Solutions. See LICENSE.

---
Part of S-Tech Labs (https://labs.stech-sol.com), the open source side of
S-Tech Solutions (https://stech-sol.com). For work bigger than a small tool,
Corporate IO (https://corporate-io.com) is S-Tech's custom software house.
