//! Settings and remembered state, as JSON in the user's config folder
//! (`%APPDATA%\superfastcsv\superfastcsv\config` on Windows). The
//! `SUPERFASTCSV_CONFIG_DIR` environment variable overrides the folder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub dark_theme: bool,
    pub text_size: f32,
    pub header_rows: usize,
    pub freeze_header: bool,
    pub columns_as_letters: bool,
    pub shade_alternate_rows: bool,
    pub show_editor_pane: bool,
    pub show_file_metadata: bool,
    pub case_sensitive_sort: bool,
    pub default_column_width: f32,
    /// Ask before opening files larger than this many MB read-only (0: never).
    pub read_only_prompt_mb: u64,
    pub recent_max: usize,
    pub check_for_updates: bool,
    /// The folder view on the left, and the folders it lists.
    pub show_folders: bool,
    pub folders: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dark_theme: true,
            text_size: 14.0,
            header_rows: 1,
            freeze_header: true,
            columns_as_letters: false,
            shade_alternate_rows: true,
            show_editor_pane: false,
            show_file_metadata: false,
            case_sensitive_sort: true,
            default_column_width: 120.0,
            read_only_prompt_mb: 100,
            recent_max: 15,
            check_for_updates: true,
            show_folders: true,
            folders: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Persisted {
    pub recent_files: Vec<String>,
    /// When the last update check succeeded (Unix seconds).
    pub last_update_check: i64,
    /// The newest release found, if newer than the build that found it
    /// (version without `v`, release page).
    pub update_available: Option<(String, String)>,
    /// A release the user asked not to be alerted about again at startup.
    pub dismissed_update: Option<String>,
}

pub fn config_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SUPERFASTCSV_CONFIG_DIR") {
        return PathBuf::from(p);
    }
    directories::ProjectDirs::from("org", "superfastcsv", "superfastcsv")
        .map_or_else(|| PathBuf::from(".superfastcsv"), |d| d.config_dir().to_path_buf())
}

fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read_to_string(config_dir().join(name))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save<T: Serialize>(name: &str, value: &T) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(s) = serde_json::to_string_pretty(value) {
        let tmp = dir.join(format!("{name}.tmp"));
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, dir.join(name));
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        load("config.json")
    }
    pub fn save(&self) {
        save("config.json", self);
    }
}

impl Persisted {
    pub fn load() -> Persisted {
        load("persisted.json")
    }
    pub fn save(&self) {
        save("persisted.json", self);
    }

    pub fn add_recent(&mut self, path: &std::path::Path, max: usize) {
        let p = path.to_string_lossy().into_owned();
        self.recent_files.retain(|r| r != &p);
        self.recent_files.insert(0, p);
        self.recent_files.truncate(max);
    }
}
