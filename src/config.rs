//! Saved logins and the project folder.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_PROFILE: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Profile {
    /// `hosted` or `cloud`.
    #[serde(default)]
    pub kind: String,
    /// The project's API.
    #[serde(default)]
    pub url: String,
    /// A secret key for a self-hosted project, or a Cloud Studio token.
    #[serde(default)]
    pub token: String,
    /// A project API key, when there is one.
    #[serde(default)]
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub current: String,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Project {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
}

pub fn config_dir() -> PathBuf {
    if let Some(explicit) = std::env::var_os("PAWABASE_CONFIG") {
        return PathBuf::from(explicit);
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("pawabase")
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".pawabase"))
        .unwrap_or_else(|| PathBuf::from(".pawabase"))
}

fn store_path() -> PathBuf {
    config_dir().join("cli.json")
}

pub fn load() -> Store {
    fs::read_to_string(store_path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save(store: &Store) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let path = store_path();
    let text = serde_json::to_string_pretty(store).unwrap_or_else(|_| "{}".into());
    let _ = fs::write(&path, text);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
}

pub fn profile_name(given: Option<&str>) -> String {
    given
        .map(str::to_owned)
        .or_else(|| std::env::var("PAWABASE_PROFILE").ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let store = load();
            if store.current.is_empty() {
                DEFAULT_PROFILE.into()
            } else {
                store.current
            }
        })
}

pub fn current(name: &str) -> Option<Profile> {
    load().profiles.get(name).cloned()
}

pub fn put(name: &str, profile: Profile) {
    let mut store = load();
    store.current = name.to_owned();
    store.profiles.insert(name.to_owned(), profile);
    save(&store);
}

pub fn forget(name: &str) {
    let mut store = load();
    store.profiles.remove(name);
    if store.current == name {
        store.current = store.profiles.keys().next().cloned().unwrap_or_default();
    }
    save(&store);
}

pub fn project_file(folder: &Path) -> PathBuf {
    folder.join(".pawabase").join("project.json")
}

pub fn read_project(folder: &Path) -> Option<Project> {
    fs::read_to_string(project_file(folder))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

pub fn write_project(folder: &Path, project: &Project) {
    let path = project_file(folder);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(
        path,
        serde_json::to_string_pretty(project).unwrap_or_default(),
    );
}

pub fn find_project() -> Option<(PathBuf, Project)> {
    let mut dir = std::env::current_dir().ok()?;
    loop {
        if let Some(project) = read_project(&dir) {
            return Some((dir, project));
        }
        if !dir.pop() {
            return None;
        }
    }
}
