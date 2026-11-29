//! What the CLI prints: problems as `file:line: severity: message`, changes as `+ kind key`.

use std::io::IsTerminal;

use serde_json::Value;

fn paint(code: &str, text: &str) -> String {
    if std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn dim(text: &str) -> String {
    paint("2", text)
}

pub fn mark(action: &str) -> String {
    match action {
        "create" => paint("32", "+"),
        "update" => paint("33", "~"),
        "delete" => paint("31", "-"),
        _ => "?".to_string(),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn problem(p: &Value) -> String {
    let severity = match text(p, "severity") {
        "" => "error",
        other => other,
    };
    let line = p
        .get("line")
        .map(|l| l.to_string())
        .unwrap_or_else(|| "1".into());
    let label = if severity == "error" {
        paint("31", severity)
    } else {
        paint("33", severity)
    };
    format!(
        "{}:{}: {}: {}",
        text(p, "file"),
        line,
        label,
        text(p, "message")
    )
}

pub fn problems(list: Option<&Value>) {
    for p in list.and_then(Value::as_array).into_iter().flatten() {
        eprintln!("{}", problem(p));
    }
}

pub fn change(c: &Value) -> String {
    let loses = c
        .get("loses")
        .and_then(Value::as_array)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let parts: Vec<&str> = l.iter().filter_map(Value::as_str).collect();
            format!("  {}", paint("31", &format!("! {}", parts.join("; "))))
        })
        .unwrap_or_default();
    let rows = c
        .get("rows")
        .and_then(Value::as_u64)
        .map(|n| {
            format!(
                "  {}",
                dim(&format!("({n} rows, only into an empty table)"))
            )
        })
        .unwrap_or_default();
    // `settings`, `auth`, `mail_kit` and `status_page` are named by their kind: `~ auth`, not `~ auth auth`.
    let (kind, key) = (text(c, "kind"), text(c, "key"));
    let name = if key.is_empty() || key == kind {
        kind.to_string()
    } else {
        format!("{kind} {key}")
    };
    format!("  {} {}{}{}", mark(text(c, "action")), name, rows, loses)
}

pub fn changes(list: Option<&Value>) -> usize {
    let items = list.and_then(Value::as_array).cloned().unwrap_or_default();
    for c in &items {
        println!("{}", change(c));
    }
    items.len()
}

/// Values the server shows only once (keys it made, for example), by name.
pub fn revealed(value: Option<&Value>) {
    let Some(Value::Object(map)) = value else {
        return;
    };
    for (name, shown) in map {
        match shown {
            // Installing into several environments nests them by environment.
            Value::Object(inner) => {
                for (key, v) in inner {
                    println!(
                        "  {name} {key} {} {}",
                        dim("— shown once:"),
                        v.as_str()
                            .map(str::to_string)
                            .unwrap_or_else(|| v.to_string())
                    );
                }
            }
            v => println!(
                "  {name} {} {}",
                dim("— shown once:"),
                v.as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| v.to_string())
            ),
        }
    }
}

/// A 422 body that is a list of field errors.
pub fn validation(items: &[Value]) -> String {
    let parts: Vec<String> = items
        .iter()
        .map(|e| {
            let at = e
                .get("loc")
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .map(|p| {
                            p.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| p.to_string())
                        })
                        .collect::<Vec<_>>()
                        .join(".")
                })
                .unwrap_or_default();
            format!("{at}: {}", text(e, "msg"))
        })
        .collect();
    if parts.is_empty() {
        "the request was refused".into()
    } else {
        parts.join("; ")
    }
}

pub fn counts(value: Option<&Value>) -> String {
    let Some(Value::Object(map)) = value else {
        return String::new();
    };
    map.iter()
        .filter(|(_, n)| n.as_u64().unwrap_or(0) > 0)
        .map(|(kind, n)| format!("{n} {}", kind.replace('_', " ")))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn prints_problems_and_changes_like_a_compiler() {
        std::env::set_var("NO_COLOR", "1");
        let p = json!({"file": "tables.pwa", "line": 4, "severity": "error", "message": "unknown type"});
        assert_eq!(problem(&p), "tables.pwa:4: error: unknown type");
        let c = json!({"action": "delete", "kind": "field", "key": "posts.body", "loses": ["12 values"]});
        assert_eq!(change(&c), "  - field posts.body  ! 12 values");
        let single = json!({"action": "update", "kind": "auth", "key": "auth"});
        assert_eq!(change(&single), "  ~ auth");
    }

    #[test]
    fn counts_leave_out_what_is_not_there() {
        assert_eq!(
            counts(Some(&json!({"tables": 3, "flows": 0, "seed_rows": 2}))),
            "3 tables, 2 seed rows"
        );
    }
}
