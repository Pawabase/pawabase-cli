//! A function on disk: one file, or a folder whose `index.ts` is where it starts.

use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};

const KINDS: [&str; 6] = ["ts", "tsx", "js", "mjs", "cjs", "json"];
const MAIN: [&str; 2] = ["index.ts", "index.js"];
/// What a project keeps for its own tools; Pawabase has no use for it.
const LEFT: [&str; 6] = [
    "package.json",
    "package-lock.json",
    "tsconfig.json",
    "jsconfig.json",
    "function.ts",
    "node_modules",
];

/// The name a function gets when none is given: the file's, or the folder's.
pub fn name(path: &Path) -> Option<String> {
    let full = fs::canonicalize(path).ok()?;
    let part = if full.is_dir() {
        full.file_name()
    } else {
        full.file_stem()
    };
    part?.to_str().map(str::to_owned)
}

/// What to send for the function at `path`: `source`, and `files` when it is a folder. A single
/// file says nothing about `files`, so the ones a function already has stay.
pub fn read(path: &Path) -> Result<Value, String> {
    let text =
        |path: &Path| fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    if !path.is_dir() {
        return Ok(json!({"source": text(path)?}));
    }
    let main = MAIN
        .iter()
        .map(|name| path.join(name))
        .find(|main| main.is_file())
        .ok_or_else(|| format!("{} has no index.ts to start from", path.display()))?;
    let mut files = Map::new();
    gather(path, "", &mut files)?;
    Ok(json!({"source": text(&main)?, "files": files}))
}

/// Every code file under `folder` but the main one. Links are not followed, so nothing from
/// outside the folder is sent.
fn gather(folder: &Path, under: &str, files: &mut Map<String, Value>) -> Result<(), String> {
    let entries = fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') || LEFT.contains(&name.as_str()) {
            continue;
        }
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let path = format!("{under}{name}");
        if kind.is_dir() {
            gather(&entry.path(), &format!("{path}/"), files)?;
        } else if kind.is_file()
            && !(under.is_empty() && MAIN.contains(&name.as_str()))
            && entry
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| KINDS.contains(&e))
        {
            let code = fs::read_to_string(entry.path()).map_err(|e| format!("{path}: {e}"))?;
            files.insert(path, Value::String(code));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("pawabase-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(folder.join("lib")).unwrap();
        folder
    }

    #[test]
    fn a_folder_is_one_function() {
        let at = folder("function");
        for (path, code) in [
            ("index.ts", "main"),
            ("lib/mail.ts", "mail"),
            ("lib/words.json", "{}"),
            ("package.json", "{}"),
            (".env", "SECRET=1"),
            ("notes.md", "no"),
        ] {
            fs::write(at.join(path), code).unwrap();
        }
        let sent = read(&at).unwrap();
        assert_eq!(sent["source"], "main");
        assert_eq!(
            sent["files"],
            json!({"lib/mail.ts": "mail", "lib/words.json": "{}"})
        );
        assert_eq!(
            read(&at.join("index.ts")).unwrap(),
            json!({"source": "main"})
        );
        fs::remove_dir_all(&at).ok();
    }

    #[test]
    fn a_folder_needs_somewhere_to_start() {
        let at = folder("startless");
        assert!(read(&at).unwrap_err().contains("index.ts"));
        fs::remove_dir_all(&at).ok();
    }
}
