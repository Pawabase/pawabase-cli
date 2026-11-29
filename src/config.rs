//! Where the URL, environment and key come from: flags, then `PAWABASE_*` variables, then the folder's `.pawabase.json`
//! (URL and environment only), then the profile saved by `pawabase login`.
//!
//! Profiles live in `$PAWABASE_CONFIG`, else `$XDG_CONFIG_HOME/pawabase/credentials.json`, else
//! `~/.config/pawabase/credentials.json` (`%APPDATA%\pawabase` on Windows), readable by you alone.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_PROFILE: &str = "default";

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    pub key: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Credentials {
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

pub fn path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("PAWABASE_CONFIG") {
        return Some(PathBuf::from(explicit));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.map(|dir| dir.join("pawabase").join("credentials.json"))
}

pub fn load() -> Credentials {
    path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(credentials: &Credentials) -> Result<PathBuf, String> {
    let path = path().ok_or("can't find a home folder to keep the key in: set PAWABASE_CONFIG")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    let text =
        serde_json::to_string_pretty(credentials).expect("credentials are plain data") + "\n";
    write_private(&path, &text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // A file made earlier with wider permissions keeps them through `mode`; narrow it.
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(text.as_bytes())
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    fs::write(path, text)
}

/// A key shown without its secret part: its prefix and last four characters.
pub fn masked(key: &str) -> String {
    if key.chars().count() <= 12 {
        return "****".to_string();
    }
    // `pb_sk_…` keeps its kind, which is not secret.
    let prefix = match key.splitn(3, '_').collect::<Vec<_>>()[..] {
        [a, b, _] if a.len() <= 4 && b.len() <= 6 => format!("{a}_{b}_"),
        _ => String::new(),
    };
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_never_shown_whole() {
        assert_eq!(masked("pb_sk_abcdefghijklmnop1234"), "pb_sk_…1234");
        assert_eq!(masked("short"), "****");
        assert!(!masked("pbm_live_0123456789abcdef").contains("0123456789"));
    }

    #[cfg(unix)]
    #[test]
    fn the_saved_key_is_readable_by_its_owner_alone() {
        use std::os::unix::fs::PermissionsExt;
        let path =
            std::env::temp_dir().join(format!("pawabase-cli-creds-{}.json", std::process::id()));
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, "{}").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
