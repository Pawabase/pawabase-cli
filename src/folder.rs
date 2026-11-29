//! An app folder: its `.pwa` files and `.pawabase.json`, which remembers the environment and the revision last pulled.
//! The key is never written here, so the folder is safe to commit.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const STATE: &str = ".pawabase.json";
/// The server takes up to 20 MB of code (`pawabase_server/pwa/files.py`); say so before sending more.
const MAX_SOURCE: u64 = 20_000_000;

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

pub fn state(folder: &Path) -> State {
    fs::read_to_string(folder.join(STATE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_state(folder: &Path, state: &State) -> Result<(), String> {
    let text = serde_json::to_string_pretty(state).expect("state is plain data") + "\n";
    fs::write(folder.join(STATE), text)
        .map_err(|e| format!("can't write {}: {e}", folder.join(STATE).display()))
}

/// Every `.pwa` file directly in *folder*, by name.
pub fn read(folder: &Path) -> Result<BTreeMap<String, String>, String> {
    let entries =
        fs::read_dir(folder).map_err(|e| format!("can't read {}: {e}", folder.display()))?;
    let mut files = BTreeMap::new();
    let mut size = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("pwa") || !path.is_file() {
            continue;
        }
        let text =
            fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        size += text.len() as u64;
        files.insert(entry.file_name().to_string_lossy().into_owned(), text);
    }
    if files.is_empty() {
        return Err(format!(
            "no .pwa files in {} (run `pawabase pull` or `pawabase init` first)",
            folder.display()
        ));
    }
    if size > MAX_SOURCE {
        return Err(format!(
            "the .pwa files are {} MB; an app can be at most 20 MB",
            size / 1_000_000
        ));
    }
    Ok(files)
}

/// Make *folder* hold exactly *files*: write each one and remove `.pwa` files the server no longer has.
pub fn write(folder: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|e| format!("can't create {}: {e}", folder.display()))?;
    let wanted: Vec<PathBuf> = files
        .keys()
        .map(|name| folder.join(safe_name(name)))
        .collect();
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("pwa") && !wanted.contains(&path) {
                fs::remove_file(&path)
                    .map_err(|e| format!("can't remove {}: {e}", path.display()))?;
            }
        }
    }
    for (name, text) in files {
        let path = folder.join(safe_name(name));
        if fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            fs::write(&path, text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// A server file name kept to its last part, so nothing is written outside the folder.
fn safe_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match last {
        "" | "." | ".." => "unnamed.pwa".to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pawabase-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_exactly_the_servers_files() {
        let dir = scratch("write");
        fs::write(dir.join("old.pwa"), "x").unwrap();
        fs::write(dir.join("notes.md"), "kept").unwrap();
        let files = BTreeMap::from([("tables.pwa".to_string(), "table a {}".to_string())]);
        write(&dir, &files).unwrap();
        assert!(!dir.join("old.pwa").exists());
        assert!(dir.join("notes.md").exists());
        assert_eq!(read(&dir).unwrap(), files);
    }

    #[test]
    fn never_writes_outside_the_folder() {
        assert_eq!(safe_name("../../etc/passwd.pwa"), "passwd.pwa");
        assert_eq!(safe_name("a\\b.pwa"), "b.pwa");
        assert_eq!(safe_name(".."), "unnamed.pwa");
    }

    #[test]
    fn remembers_the_environment_but_not_the_key() {
        let dir = scratch("state");
        let s = State {
            url: Some("https://api".into()),
            env: Some("dev".into()),
            revision: Some("r1".into()),
        };
        save_state(&dir, &s).unwrap();
        assert_eq!(state(&dir), s);
        assert!(!fs::read_to_string(dir.join(STATE)).unwrap().contains("key"));
    }

    #[test]
    fn an_empty_folder_says_what_to_do() {
        let dir = scratch("empty");
        assert!(read(&dir).unwrap_err().contains("pawabase pull"));
    }
}
