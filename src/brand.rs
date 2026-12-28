//! Pawabase's terminal brand: the same graphite, ink and status colours as Studio.

use std::io::{self, IsTerminal};

pub const NAME: &str = "Pawabase";
pub const TAGLINE: &str = "the backend, from the terminal";

pub const CANVAS: (u8, u8, u8) = (8, 9, 10);
pub const PANEL: (u8, u8, u8) = (21, 22, 25);
pub const LINE: (u8, u8, u8) = (43, 44, 47);
pub const FG: (u8, u8, u8) = (248, 249, 251);
pub const MUTED: (u8, u8, u8) = (196, 198, 202);
pub const FAINT: (u8, u8, u8) = (143, 147, 154);
pub const BRAND: (u8, u8, u8) = (237, 237, 239);
pub const OK: (u8, u8, u8) = (111, 207, 142);
pub const WARN: (u8, u8, u8) = (242, 193, 92);
pub const DANGER: (u8, u8, u8) = (242, 120, 92);
pub const INFO: (u8, u8, u8) = (127, 178, 240);

pub fn color_on() -> bool {
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if std::env::var("PAWABASE_COLOR").ok().as_deref() == Some("0") {
        return false;
    }
    io::stdout().is_terminal()
}

pub fn paint(rgb: (u8, u8, u8), text: &str) -> String {
    if color_on() {
        format!("\x1b[38;2;{};{};{}m{text}\x1b[0m", rgb.0, rgb.1, rgb.2)
    } else {
        text.to_owned()
    }
}

pub fn bold(text: &str) -> String {
    if color_on() {
        format!("\x1b[1m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

pub fn dim(text: &str) -> String {
    paint(FAINT, text)
}

pub fn mark() -> &'static str {
    "◆"
}

pub fn logo() -> String {
    let title = bold(&paint(BRAND, "PAWABASE"));
    let line = dim("────────────────────────────────────────");
    format!(
        "{mark}  {title}\n   {tag}\n   {line}",
        mark = paint(BRAND, mark()),
        tag = dim(TAGLINE),
    )
}

pub fn banner(version: &str) -> String {
    format!("{}\n   {}", logo(), dim(&format!("cli  {version}")))
}
