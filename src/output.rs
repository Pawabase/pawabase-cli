//! Branded terminal output: banners, panels, tables, and errors.

use crate::{brand, json};
use serde_json::Value;
use std::io::{self, Write};

pub fn say(text: impl AsRef<str>) {
    println!("{}", text.as_ref());
}

#[allow(dead_code)]
pub fn warn(text: impl AsRef<str>) {
    eprintln!("{}", brand::paint(brand::WARN, text.as_ref()));
}

pub fn fail(text: impl AsRef<str>) -> ! {
    eprintln!(
        "{}  {}",
        brand::paint(brand::DANGER, "error"),
        text.as_ref()
    );
    std::process::exit(1);
}

pub fn ok(text: impl AsRef<str>) {
    say(format!(
        "{}  {}",
        brand::paint(brand::OK, "ok"),
        text.as_ref()
    ));
}

pub fn banner() {
    say(brand::banner(env!("CARGO_PKG_VERSION")));
    say("");
}

pub fn heading(title: &str) {
    say(format!(
        "{}  {}",
        brand::paint(brand::BRAND, brand::mark()),
        brand::bold(title)
    ));
}

pub fn kv(rows: &[(&str, String)]) {
    let width = rows.iter().map(|(k, _)| k.len()).max().unwrap_or(0);
    for (key, value) in rows {
        say(format!(
            "  {:<width$}  {}",
            brand::dim(key),
            value,
            width = width
        ));
    }
}

pub fn panel(title: &str, rows: &[(&str, String)]) {
    heading(title);
    kv(rows);
}

pub fn json_out(value: &Value) {
    say(json::pretty(value));
}

pub fn table(headers: &[&str], rows: &[Vec<String>]) {
    if rows.is_empty() {
        say(brand::dim("  none"));
        return;
    }
    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i < widths.len() {
                widths[i] = widths[i].max(cell.chars().count());
            }
        }
    }
    let line = |cells: &[String]| {
        cells
            .iter()
            .enumerate()
            .map(|(i, cell)| {
                format!(
                    "{cell:<width$}",
                    width = widths.get(i).copied().unwrap_or(cell.len())
                )
            })
            .collect::<Vec<_>>()
            .join("  ")
    };
    say(format!(
        "  {}",
        brand::dim(&line(
            &headers.iter().map(|h| h.to_string()).collect::<Vec<_>>()
        ))
    ));
    say(format!(
        "  {}",
        brand::dim(
            &widths
                .iter()
                .map(|w| "─".repeat(*w))
                .collect::<Vec<_>>()
                .join("  ")
        )
    ));
    for row in rows {
        say(format!("  {}", line(row)));
    }
}

pub fn ask(prompt: &str) -> String {
    eprint!("{prompt}");
    let _ = io::stderr().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    line.trim().to_owned()
}

pub fn help() {
    banner();
    say(brand::bold("Start"));
    say("  pawabase init [folder]          start a local instance and a project");
    say("  pawabase start | stop | status  the local instance");
    say("  pawabase tui                    open the terminal UI");
    say("");
    say(brand::bold("Connect"));
    say("  pawabase connect [url]          self-hosted, with an access token");
    say("  pawabase connect --cloud        Pawabase Cloud, in the browser");
    say("  pawabase logout                 forget the saved login");
    say("");
    say(brand::bold("Manage"));
    say("  overview  tables  policies  rows  sql  logs  audit");
    say("  functions  users  keys  jobs  buckets  webhooks");
    say("  realtime  mail  settings  doctor  open");
    say("");
    say(brand::dim("  pawabase <command> --help    every flag"));
    say(brand::dim(
        "  --json                       raw answers, for scripts",
    ));
}
