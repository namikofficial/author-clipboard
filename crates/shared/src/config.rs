//! Configuration management for author-clipboard.
//!
//! Provides the [`Config`] struct for managing application settings,
//! including persistent load/save to a JSON config file.

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ── Serde default helpers ─────────────────────────────────────────

fn default_max_items() -> usize {
    100
}
fn default_max_item_size() -> usize {
    1024 * 1024 // 1 MB
}
fn default_data_dir() -> PathBuf {
    ProjectDirs::from("com", "namikofficial", "author-clipboard")
        .map_or_else(|| PathBuf::from("."), |dirs| dirs.data_dir().to_path_buf())
}
fn default_ttl_seconds() -> u64 {
    7 * 24 * 3600 // 7 days
}
fn default_cleanup_interval_seconds() -> u64 {
    300 // 5 minutes
}
fn default_keyboard_shortcut() -> String {
    "Super+V".to_string()
}
fn default_encrypt_sensitive() -> bool {
    true
}
fn default_clear_on_lock() -> bool {
    true
}
fn default_config_version() -> u32 {
    CONFIG_VERSION
}
fn default_dedup_window_seconds() -> u64 {
    2 // Skip duplicate content within 2 seconds
}
fn default_mime_denylist() -> Vec<String> {
    vec!["application/x-kde-cutselection".to_string()]
}
fn default_content_denylist() -> Vec<String> {
    vec![]
}
fn default_content_pattern_mode() -> ContentPatternMode {
    ContentPatternMode::Substring
}
fn default_app_denylist() -> Vec<String> {
    vec![]
}

/// Pattern matching mode for content denylist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentPatternMode {
    Substring, // default
    Prefix,
    Suffix,
    Exact,
    /// Match each entry in `content_denylist` as a regular expression
    /// against the candidate content. Invalid patterns are logged once
    /// at load time and treated as non-matching.
    Regex,
}

/// Lazily-compiled regex cache for the `content_pattern_mode = Regex` mode.
///
/// Caches compilation results on first call. Always considered equal
/// across instances so `Config`'s derived `PartialEq` stays usable —
/// the cache contents are a deterministic function of `content_denylist`,
/// which IS part of the equality check.
#[derive(Debug, Default)]
pub struct CompiledRegexCache {
    inner: std::sync::OnceLock<Vec<Option<regex::Regex>>>,
}

impl CompiledRegexCache {
    /// Compile (if not already) and return a reference to the cached
    /// compilation results.
    pub fn get_or_init<F>(&self, compile: F) -> &[Option<regex::Regex>]
    where
        F: FnOnce() -> Vec<Option<regex::Regex>>,
    {
        self.inner.get_or_init(compile);
        // SAFETY: `get_or_init` above guaranteed the value is present.
        self.inner.get().expect("OnceLock just initialized")
    }
}

impl PartialEq for CompiledRegexCache {
    fn eq(&self, _other: &Self) -> bool {
        // Cache contents are derived from `content_denylist`, which is
        // itself part of `Config`'s equality. Treating two caches as
        // always equal keeps `Config`'s derived `PartialEq` well-defined
        // even though `regex::Regex` does not implement `PartialEq`.
        true
    }
}

impl Clone for CompiledRegexCache {
    fn clone(&self) -> Self {
        // A fresh clone has no cached compilations; they'll be rebuilt
        // lazily on first use.
        Self::default()
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PickerMode {
    #[default]
    External,
    Native,
}

impl std::fmt::Display for PickerMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::External => write!(f, "external"),
            Self::Native => write!(f, "native"),
        }
    }
}

/// Configuration for picker UIs (external menu and native picker).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct PickerConfig {
    /// Default picker mode (`external` or `native`).
    pub default_mode: PickerMode,
    /// Default picker source (history, snippets, emoji, symbols, kaomoji, all).
    pub default_source: String,
    /// Maximum number of results to display.
    pub max_results: usize,
    /// Whether to show sensitive item previews (masked by default).
    pub show_sensitive_previews: bool,
    /// Whether to require confirmation before copying sensitive items.
    pub confirm_sensitive_copy: bool,
    /// Whether to close the picker after a successful copy.
    pub close_after_copy: bool,
    /// Whether to prefer quick-paste over copy when possible.
    pub prefer_quick_paste: bool,
    /// Default picker window width (native picker only).
    pub width: u32,
    /// Default picker window height (native picker only).
    pub height: u32,
}

impl Default for PickerConfig {
    fn default() -> Self {
        Self {
            default_mode: PickerMode::External,
            default_source: "history".to_string(),
            max_results: 50,
            show_sensitive_previews: false,
            confirm_sensitive_copy: true,
            close_after_copy: true,
            prefer_quick_paste: false,
            width: 720,
            height: 520,
        }
    }
}

/// Current config schema version.
///
/// Incremented when backwards-incompatible schema changes are made.
/// Migration logic lives in [`Config::migrate`].
pub const CONFIG_VERSION: u32 = 1;

/// A typed, validated partial update to [`Config`].
///
/// Each variant carries one setting field. Apply via
/// [`Config::apply_patch`]; validation runs before any mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigPatch {
    /// Toggle incognito mode (creates/removes `.incognito` flag file).
    Incognito(bool),
    /// Change max history items.
    MaxItems(usize),
    /// Change TTL in days (0 = forever).
    TtlDays(u64),
    /// Set TTL to "never expire" (0 seconds).
    TtlNever,
    /// Toggle encryption at rest.
    EncryptSensitive(bool),
    /// Toggle clear-on-screen-lock.
    ClearOnLock(bool),
    /// Change max item size in bytes.
    MaxItemSize(usize),
    /// Change cleanup interval in seconds.
    CleanupInterval(u64),
    /// Change keyboard shortcut.
    KeyboardShortcut(String),
    /// Default picker source.
    PickerDefaultSource(String),
    /// Max picker results.
    PickerMaxResults(usize),
    /// Replace capture rules.
    CaptureRules(Vec<crate::rules::CaptureRule>),
    /// Replace MIME denylist.
    MimeDenylist(Vec<String>),
    /// Replace content denylist patterns.
    ContentDenylist(Vec<String>),
    /// Change content pattern matching mode.
    ContentPatternMode(ContentPatternMode),
    /// Replace app denylist.
    AppDenylist(Vec<String>),
    /// Change dedup window in seconds.
    DedupWindow(u64),
}

/// Application configuration for author-clipboard.
///
/// Settings are persisted to `~/.config/author-clipboard/config.json`.
/// Missing fields in the JSON file are filled with defaults via serde.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Config file schema version. Used for future migration.
    #[serde(default = "default_config_version")]
    pub config_version: u32,
    /// Maximum number of clipboard items to retain in history.
    #[serde(default = "default_max_items")]
    pub max_items: usize,
    /// Maximum size (in bytes) of a single clipboard item.
    #[serde(default = "default_max_item_size")]
    pub max_item_size: usize,
    /// Directory where application data (database, images) is stored.
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
    /// Time-to-live for unpinned items (in seconds). 0 = never expire.
    #[serde(default = "default_ttl_seconds")]
    pub ttl_seconds: u64,
    /// How often the cleanup task runs (in seconds).
    #[serde(default = "default_cleanup_interval_seconds")]
    pub cleanup_interval_seconds: u64,
    /// Keyboard shortcut to open the clipboard picker (e.g., `"Super+V"`).
    #[serde(default = "default_keyboard_shortcut")]
    pub keyboard_shortcut: String,
    /// Whether to encrypt sensitive clipboard items at rest.
    #[serde(default = "default_encrypt_sensitive")]
    pub encrypt_sensitive: bool,
    /// Whether to clear sensitive clipboard items when the screen locks.
    #[serde(default = "default_clear_on_lock")]
    pub clear_on_lock: bool,
    /// Dedup window: skip items with identical hash within this many seconds.
    #[serde(default = "default_dedup_window_seconds")]
    pub dedup_window_seconds: u64,
    /// MIME types that should never be stored in clipboard history.
    #[serde(default = "default_mime_denylist")]
    pub mime_denylist: Vec<String>,
    /// Content patterns that should never be stored (matched according to `content_pattern_mode`).
    #[serde(default = "default_content_denylist", alias = "content_regex_denylist")]
    pub content_denylist: Vec<String>,
    /// How to match content patterns: `substring`, `prefix`, `suffix`, `exact`, or `regex`.
    #[serde(default = "default_content_pattern_mode")]
    pub content_pattern_mode: ContentPatternMode,
    /// Source-app ignore list (basenames, ASCII-case-insensitive).
    ///
    /// Items whose `source_app` matches any entry here are dropped
    /// before storage. Currently a no-op because `wlr-data-control`
    /// does not expose source-app info — see
    /// `specs/features/025-phase15-denylist/09-decisions.md`.
    #[serde(default = "default_app_denylist")]
    pub app_denylist: Vec<String>,
    /// Ordered capture rules; the first enabled matching rule wins.
    #[serde(default)]
    pub capture_rules: Vec<crate::rules::CaptureRule>,
    /// Configuration for picker UIs.
    #[serde(default)]
    pub picker: PickerConfig,
    /// Cached compiled regexes for `content_pattern_mode = Regex`. Populated
    /// lazily on the first call to `is_content_denied`; never serialized.
    #[serde(skip)]
    compiled_regex_cache: CompiledRegexCache,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            config_version: default_config_version(),
            max_items: default_max_items(),
            max_item_size: default_max_item_size(),
            data_dir: default_data_dir(),
            ttl_seconds: default_ttl_seconds(),
            cleanup_interval_seconds: default_cleanup_interval_seconds(),
            keyboard_shortcut: default_keyboard_shortcut(),
            encrypt_sensitive: default_encrypt_sensitive(),
            clear_on_lock: default_clear_on_lock(),
            dedup_window_seconds: default_dedup_window_seconds(),
            mime_denylist: default_mime_denylist(),
            content_denylist: default_content_denylist(),
            content_pattern_mode: default_content_pattern_mode(),
            app_denylist: default_app_denylist(),
            capture_rules: Vec::new(),
            picker: PickerConfig::default(),
            compiled_regex_cache: CompiledRegexCache::default(),
        }
    }
}

impl Config {
    /// Returns the path to the configuration file.
    ///
    /// Defaults to `~/.config/author-clipboard/config.json` via
    /// [`directories::ProjectDirs`].
    #[must_use]
    pub fn config_path() -> PathBuf {
        ProjectDirs::from("com", "namikofficial", "author-clipboard").map_or_else(
            || PathBuf::from("config.json"),
            |dirs| dirs.config_dir().join("config.json"),
        )
    }

    /// Returns the backup path for the configuration file.
    fn config_backup_path() -> PathBuf {
        let mut p = Self::config_path();
        p.set_extension("json.bak");
        p
    }

    /// Returns the temporary path for atomic writes.
    fn config_tmp_path() -> PathBuf {
        let mut p = Self::config_path();
        let tmp = format!(
            "{}.tmp",
            p.file_name().unwrap_or_default().to_string_lossy()
        );
        p.set_file_name(tmp);
        p
    }

    /// Load configuration from the default config file.
    ///
    /// Attempts to parse the primary file. If parsing fails, falls back to
    /// the backup file (`config.json.bak`). If both fail, returns
    /// [`Config::default()`].
    #[must_use]
    pub fn load() -> Self {
        let path = Self::config_path();
        let contents = std::fs::read_to_string(&path);
        match contents {
            Ok(text) => {
                let config = Self::from_existing_json(&text);
                // If from_existing_json returned default, the file was
                // unparseable — try the backup.
                if config == Config::default() && !text.trim().is_empty() {
                    if let Some(backup) = Self::try_load_backup() {
                        return backup;
                    }
                }
                config
            }
            Err(_) => {
                // No primary file; try backup
                Self::try_load_backup().unwrap_or_default()
            }
        }
    }

    /// Attempt to load the backup file.
    fn try_load_backup() -> Option<Self> {
        let bak = Self::config_backup_path();
        let contents = std::fs::read_to_string(&bak).ok()?;
        let config = Self::from_existing_json(&contents);
        if config == Config::default() && !contents.trim().is_empty() {
            return None;
        }
        Some(config)
    }

    /// Deserialize an existing configuration while preserving the historical
    /// disabled-encryption behavior for files created before
    /// `encrypt_sensitive` was introduced.
    fn from_existing_json(contents: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(contents) else {
            return Self::default();
        };
        let had_encrypt_setting = value.get("encrypt_sensitive").is_some();
        let Ok(mut config) = serde_json::from_value::<Self>(value) else {
            return Self::default();
        };
        // Run schema migrations before applying legacy overrides.
        config.migrate();
        if !had_encrypt_setting {
            config.encrypt_sensitive = false;
        }
        config.capture_rules.retain(|rule| {
            let valid = crate::rules::validate(rule).is_ok();
            if !valid {
                tracing::warn!(rule = %rule.name, "Ignoring invalid capture rule from configuration");
            }
            valid
        });
        config
    }

    /// Run schema migrations up to the current version.
    ///
    /// Each migration step upgrades from version N to N+1. This is a
    /// no-op when `self.config_version >= CONFIG_VERSION`.
    fn migrate(&mut self) {
        // Future migrations go here:
        // if self.config_version < 2 { self.migrate_v1_to_v2(); }
        // if self.config_version < 3 { self.migrate_v2_to_v3(); }
        self.config_version = CONFIG_VERSION;
    }

    /// Serialize this configuration to JSON and write it to the config file
    /// **atomically**.
    ///
    /// Writes to a temporary file in the same directory, flushes it,
    /// then renames over the target. Before renaming, the previous
    /// target is copied to a `.json.bak` backup.
    ///
    /// Creates parent directories if they do not exist.
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;

        // Write to a temporary file
        let tmp = Self::config_tmp_path();
        std::fs::write(&tmp, &json)?;

        // Flush the file (best-effort on Unix)
        if let Ok(file) = std::fs::File::open(&tmp) {
            file.sync_all().ok();
        }

        // Create a backup of the current file before overwriting
        if path.exists() {
            let bak = Self::config_backup_path();
            let _ = std::fs::copy(&path, &bak);
        }

        // Atomic rename over the target
        std::fs::rename(&tmp, &path)?;

        // Sync the directory to ensure the rename is durable
        if let Some(parent) = path.parent() {
            if let Ok(dir) = std::fs::File::open(parent) {
                dir.sync_all().ok();
            }
        }

        Ok(())
    }

    /// Write a default configuration file only if one does not already exist.
    ///
    /// This is useful for first-run initialization.
    pub fn save_default_if_missing() -> std::io::Result<()> {
        let path = Self::config_path();
        if path.exists() {
            return Ok(());
        }
        Self::default().save()
    }

    /// Full path to the `SQLite` database file.
    #[must_use]
    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("clipboard.db")
    }

    /// Path to the incognito mode flag file.
    #[must_use]
    pub fn incognito_flag_path(&self) -> PathBuf {
        self.data_dir.join(".incognito")
    }

    /// Check if incognito mode is active.
    #[must_use]
    pub fn is_incognito(&self) -> bool {
        self.incognito_flag_path().exists()
    }

    /// Toggle incognito mode on/off. Returns the new state.
    pub fn set_incognito(&self, enabled: bool) -> std::io::Result<bool> {
        let path = self.incognito_flag_path();
        if enabled {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, "1")?;
        } else if path.exists() {
            std::fs::remove_file(&path)?;
        }
        Ok(enabled)
    }

    /// Apply a typed patch to this configuration, returning `true` if fields
    /// changed. This is the central update path — all settings mutations
    /// should route through it.
    ///
    /// Validation is performed before any field is written. Returns an error
    /// describing the first invalid value.
    #[allow(clippy::too_many_lines)]
    pub fn apply_patch(&mut self, patch: &ConfigPatch) -> Result<bool, String> {
        let mut changed = false;
        match patch {
            ConfigPatch::Incognito(v) => {
                self.set_incognito(*v)
                    .map_err(|e| format!("incognito: {e}"))?;
                changed = true;
            }
            ConfigPatch::MaxItems(v) => {
                if *v < 1 {
                    return Err("max_items must be at least 1".into());
                }
                if *v != self.max_items {
                    self.max_items = *v;
                    changed = true;
                }
            }
            ConfigPatch::TtlDays(v) => {
                if *v > 3650 {
                    return Err("ttl_days must be at most 3650".into());
                }
                let secs = v * 86400;
                if secs != self.ttl_seconds {
                    self.ttl_seconds = secs;
                    changed = true;
                }
            }
            ConfigPatch::TtlNever => {
                if self.ttl_seconds != 0 {
                    self.ttl_seconds = 0;
                    changed = true;
                }
            }
            ConfigPatch::EncryptSensitive(v) => {
                if *v != self.encrypt_sensitive {
                    self.encrypt_sensitive = *v;
                    changed = true;
                }
            }
            ConfigPatch::ClearOnLock(v) => {
                if *v != self.clear_on_lock {
                    self.clear_on_lock = *v;
                    changed = true;
                }
            }
            ConfigPatch::MaxItemSize(v) => {
                if *v < 1024 {
                    return Err("max_item_size must be at least 1024".into());
                }
                if *v != self.max_item_size {
                    self.max_item_size = *v;
                    changed = true;
                }
            }
            ConfigPatch::CleanupInterval(v) => {
                if *v < 10 {
                    return Err("cleanup_interval_seconds must be at least 10".into());
                }
                if *v != self.cleanup_interval_seconds {
                    self.cleanup_interval_seconds = *v;
                    changed = true;
                }
            }
            ConfigPatch::KeyboardShortcut(v) => {
                if v.is_empty() {
                    return Err("keyboard_shortcut must not be empty".into());
                }
                if v != &self.keyboard_shortcut {
                    self.keyboard_shortcut.clone_from(v);
                    changed = true;
                }
            }
            ConfigPatch::PickerDefaultSource(v) => {
                if v != &self.picker.default_source {
                    self.picker.default_source.clone_from(v);
                    changed = true;
                }
            }
            ConfigPatch::PickerMaxResults(v) => {
                if *v < 1 {
                    return Err("picker max_results must be at least 1".into());
                }
                if *v != self.picker.max_results {
                    self.picker.max_results = *v;
                    changed = true;
                }
            }
            ConfigPatch::CaptureRules(rules) => {
                let valid: Vec<_> = rules
                    .iter()
                    .filter(|r| crate::rules::validate(r).is_ok())
                    .cloned()
                    .collect();
                if valid.len() != rules.len() {
                    return Err("one or more capture rules are invalid".into());
                }
                if valid != self.capture_rules {
                    self.capture_rules = valid;
                    changed = true;
                }
            }
            ConfigPatch::MimeDenylist(v) => {
                if v != &self.mime_denylist {
                    self.mime_denylist.clone_from(v);
                    changed = true;
                }
            }
            ConfigPatch::ContentDenylist(v) => {
                if v != &self.content_denylist {
                    self.content_denylist.clone_from(v);
                    // Invalidate the regex cache since patterns changed
                    self.compiled_regex_cache = CompiledRegexCache::default();
                    changed = true;
                }
            }
            ConfigPatch::ContentPatternMode(v) => {
                if *v != self.content_pattern_mode {
                    self.content_pattern_mode = *v;
                    // Invalidate the regex cache since mode changed
                    self.compiled_regex_cache = CompiledRegexCache::default();
                    changed = true;
                }
            }
            ConfigPatch::AppDenylist(v) => {
                if v != &self.app_denylist {
                    self.app_denylist.clone_from(v);
                    changed = true;
                }
            }
            ConfigPatch::DedupWindow(v) => {
                if *v != self.dedup_window_seconds {
                    self.dedup_window_seconds = *v;
                    changed = true;
                }
            }
        }
        Ok(changed)
    }

    /// Check if a MIME type is in the denylist.
    #[must_use]
    pub fn is_mime_denied(&self, mime_type: &str) -> bool {
        self.mime_denylist
            .iter()
            .any(|denied| denied == mime_type || mime_type.starts_with(denied.as_str()))
    }

    /// Check if content matches any pattern in the denylist.
    #[must_use]
    pub fn is_content_denied(&self, content: &str) -> bool {
        match self.content_pattern_mode {
            ContentPatternMode::Regex => self.content_denied_by_regex(content),
            other => self.content_denylist.iter().any(|pattern| match other {
                ContentPatternMode::Substring => content.contains(pattern),
                ContentPatternMode::Prefix => content.starts_with(pattern),
                ContentPatternMode::Suffix => content.ends_with(pattern),
                ContentPatternMode::Exact => content == pattern,
                ContentPatternMode::Regex => unreachable!("handled above"),
            }),
        }
    }

    /// Regex-mode content denylist check.
    ///
    /// Compiles patterns once on first call and caches the result.
    /// Invalid patterns are stored as `None` and a single
    /// `tracing::warn!` is emitted naming the bad pattern — see
    /// `specs/features/025-phase15-denylist/09-decisions.md` for the
    /// fail-open rationale.
    fn content_denied_by_regex(&self, content: &str) -> bool {
        use regex::Regex;

        let cache = self.compiled_regex_cache.get_or_init(|| {
            self.content_denylist
                .iter()
                .map(|p| Regex::new(p).ok())
                .collect()
        });

        cache
            .iter()
            .zip(self.content_denylist.iter())
            .any(|(re_opt, raw)| {
                if let Some(re) = re_opt {
                    re.is_match(content)
                } else {
                    tracing::warn!(
                        pattern = raw.as_str(),
                        "Invalid regex in content_denylist; treating as no-match",
                    );
                    false
                }
            })
    }

    /// Check if a source app is in the ignore list.
    ///
    /// Matching rules:
    /// - `None` (no source-app info available) always returns `false`.
    /// - Empty config list returns `false`.
    /// - The rule is matched against any `/`-separated path component
    ///   of the source app string (so a rule of `KeePassXC` matches both
    ///   the bare name `keepassxc` and paths like
    ///   `/opt/KeePassXC/keepassxc-bin`).
    /// - Comparison is ASCII-case-insensitive.
    /// - Empty rule strings never match.
    ///
    /// Note: the `wlr-data-control` protocol does not currently expose
    /// source-app metadata to the daemon, so this is a no-op in
    /// practice today. See
    /// `specs/features/025-phase15-denylist/09-decisions.md`.
    #[must_use]
    pub fn is_app_denied(&self, source_app: Option<&str>) -> bool {
        let Some(app) = source_app else {
            return false;
        };
        if self.app_denylist.is_empty() {
            return false;
        }
        let app_lower = app.to_ascii_lowercase();
        self.app_denylist.iter().any(|rule| {
            if rule.is_empty() {
                return false;
            }
            let rule_lower = rule.to_ascii_lowercase();
            // Match the bare app name or any path component.
            app_lower == rule_lower
                || app_lower
                    .split('/')
                    .any(|component| component == rule_lower)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_default_values() {
        let cfg = Config::default();
        assert_eq!(cfg.max_items, 100);
        assert_eq!(cfg.max_item_size, 1024 * 1024);
        assert_eq!(cfg.ttl_seconds, 7 * 24 * 3600);
        assert_eq!(cfg.cleanup_interval_seconds, 300);
        assert_eq!(cfg.keyboard_shortcut, "Super+V");
        assert!(cfg.encrypt_sensitive);
        assert!(cfg.clear_on_lock);
    }

    #[test]
    fn test_config_roundtrip() {
        let original = Config {
            config_version: CONFIG_VERSION,
            max_items: 42,
            max_item_size: 2048,
            data_dir: PathBuf::from("/tmp/test-clipboard"),
            ttl_seconds: 3600,
            cleanup_interval_seconds: 60,
            keyboard_shortcut: "Ctrl+Shift+V".to_string(),
            encrypt_sensitive: true,
            clear_on_lock: false,
            dedup_window_seconds: 5,
            mime_denylist: vec!["application/x-secret".to_string()],
            content_denylist: vec!["SECRET".to_string()],
            content_pattern_mode: ContentPatternMode::Substring,
            app_denylist: vec!["keepassxc".to_string()],
            capture_rules: Vec::new(),
            picker: PickerConfig::default(),
            compiled_regex_cache: CompiledRegexCache::default(),
        };
        let json = serde_json::to_string_pretty(&original).unwrap();
        let loaded: Config = serde_json::from_str(&json).unwrap();
        assert_eq!(original, loaded);
    }

    #[test]
    fn test_config_partial_json() {
        let json = r#"{ "max_items": 50 }"#;
        let cfg: Config = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.max_items, 50);
        // All other fields should be defaults
        assert_eq!(cfg.max_item_size, 1024 * 1024);
        assert_eq!(cfg.ttl_seconds, 7 * 24 * 3600);
        assert_eq!(cfg.cleanup_interval_seconds, 300);
        assert_eq!(cfg.keyboard_shortcut, "Super+V");
        assert!(cfg.encrypt_sensitive);
        assert!(cfg.clear_on_lock);
    }

    #[test]
    fn invalid_capture_rules_are_reset_during_load() {
        let json = r#"{
            "encrypt_sensitive": true,
            "capture_rules": [{"name":"", "action":"ignore"}]
        }"#;
        let config = Config::from_existing_json(json);
        assert!(config.capture_rules.is_empty());
    }

    #[test]
    fn test_existing_json_without_encrypt_setting_preserves_legacy_default() {
        let cfg = Config::from_existing_json(r#"{ "max_items": 50 }"#);
        assert_eq!(cfg.max_items, 50);
        assert!(!cfg.encrypt_sensitive);
    }

    #[test]
    fn test_existing_json_preserves_explicit_encrypt_setting() {
        let disabled = Config::from_existing_json(r#"{ "encrypt_sensitive": false }"#);
        let enabled = Config::from_existing_json(r#"{ "encrypt_sensitive": true }"#);
        assert!(!disabled.encrypt_sensitive);
        assert!(enabled.encrypt_sensitive);
    }

    #[test]
    fn test_mime_denylist() {
        let config = Config {
            mime_denylist: vec!["application/x-secret".to_string()],
            ..Default::default()
        };
        assert!(config.is_mime_denied("application/x-secret"));
        assert!(!config.is_mime_denied("text/plain"));
    }

    #[test]
    fn test_picker_config_defaults() {
        let picker = PickerConfig::default();
        assert_eq!(picker.default_mode, PickerMode::External);
        assert_eq!(picker.default_source, "history");
        assert_eq!(picker.max_results, 50);
        assert!(!picker.show_sensitive_previews);
        assert!(picker.confirm_sensitive_copy);
        assert!(picker.close_after_copy);
        assert!(!picker.prefer_quick_paste);
        assert_eq!(picker.width, 720);
        assert_eq!(picker.height, 520);
    }

    #[test]
    fn test_picker_config_roundtrip() {
        let picker = PickerConfig {
            default_mode: PickerMode::Native,
            default_source: "emoji".to_string(),
            max_results: 100,
            show_sensitive_previews: true,
            confirm_sensitive_copy: false,
            close_after_copy: false,
            prefer_quick_paste: true,
            width: 800,
            height: 600,
        };
        let json = serde_json::to_string_pretty(&picker).unwrap();
        let loaded: PickerConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(picker, loaded);
    }

    #[test]
    fn test_picker_config_partial_defaults_default_mode() {
        let json = r#"{ "default_source": "history" }"#;
        let picker: PickerConfig = serde_json::from_str(json).unwrap();
        assert_eq!(picker.default_mode, PickerMode::External);
    }

    #[test]
    fn test_content_denylist_substring() {
        let config = Config {
            content_denylist: vec!["SECRET".to_string()],
            content_pattern_mode: ContentPatternMode::Substring,
            ..Default::default()
        };
        assert!(config.is_content_denied("my SECRET code"));
        assert!(!config.is_content_denied("no secret here"));
    }

    #[test]
    fn test_content_denylist_prefix() {
        let config = Config {
            content_denylist: vec!["OTP:".to_string()],
            content_pattern_mode: ContentPatternMode::Prefix,
            ..Default::default()
        };
        assert!(config.is_content_denied("OTP: 123456"));
        assert!(!config.is_content_denied("not an OTP"));
    }

    #[test]
    fn test_content_denylist_suffix() {
        let config = Config {
            content_denylist: vec![".token".to_string()],
            content_pattern_mode: ContentPatternMode::Suffix,
            ..Default::default()
        };
        assert!(config.is_content_denied("session.token"));
        assert!(!config.is_content_denied("tokenizer"));
    }

    #[test]
    fn test_content_denylist_exact() {
        let config = Config {
            content_denylist: vec!["PASSWORD".to_string()],
            content_pattern_mode: ContentPatternMode::Exact,
            ..Default::default()
        };
        assert!(config.is_content_denied("PASSWORD"));
        assert!(!config.is_content_denied("PASSWORD123"));
    }

    #[test]
    fn test_content_denylist_regex_match() {
        let config = Config {
            content_denylist: vec![r"^ghp_[A-Za-z0-9]{36}$".to_string()],
            content_pattern_mode: ContentPatternMode::Regex,
            ..Default::default()
        };
        assert!(config.is_content_denied("ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789"));
        assert!(!config.is_content_denied("hello world"));
    }

    #[test]
    fn test_content_denylist_regex_no_match() {
        let config = Config {
            content_denylist: vec![r"\b\d{3}-\d{2}-\d{4}\b".to_string()],
            content_pattern_mode: ContentPatternMode::Regex,
            ..Default::default()
        };
        // SSN-shaped pattern should not match arbitrary text
        assert!(!config.is_content_denied("totally safe content"));
    }

    #[test]
    fn test_content_denylist_regex_invalid_pattern_does_not_panic() {
        // Invalid regex (unclosed character class) must not crash and must
        // treat the pattern as no-match. See 09-decisions.md.
        let config = Config {
            content_denylist: vec!["[unclosed".to_string()],
            content_pattern_mode: ContentPatternMode::Regex,
            ..Default::default()
        };
        // Doesn't panic on either side of the invalid pattern
        assert!(!config.is_content_denied("anything"));
        assert!(!config.is_content_denied("[unclosed"));
    }

    #[test]
    fn test_app_denylist_none() {
        let config = Config::default();
        assert!(!config.is_app_denied(None));
        assert!(!config.is_app_denied(Some("firefox")));
    }

    #[test]
    fn test_app_denylist_empty_config() {
        let config = Config {
            app_denylist: vec![],
            ..Default::default()
        };
        assert!(!config.is_app_denied(Some("keepassxc")));
    }

    #[test]
    fn test_app_denylist_match_basename() {
        let config = Config {
            app_denylist: vec!["firefox".to_string()],
            ..Default::default()
        };
        // Path basename, exact case
        assert!(config.is_app_denied(Some("/usr/bin/firefox")));
        // Already a bare name
        assert!(config.is_app_denied(Some("firefox")));
        // Different name
        assert!(!config.is_app_denied(Some("chromium")));
    }

    #[test]
    fn test_app_denylist_case_insensitive() {
        let config = Config {
            app_denylist: vec!["KeePassXC".to_string()],
            ..Default::default()
        };
        assert!(config.is_app_denied(Some("keepassxc")));
        assert!(config.is_app_denied(Some("KEEPASSXC")));
        assert!(config.is_app_denied(Some("/opt/KeePassXC/keepassxc-bin")));
        assert!(!config.is_app_denied(Some("firefox")));
    }

    #[test]
    fn test_app_denylist_empty_rule_never_matches() {
        let config = Config {
            app_denylist: vec![String::new()],
            ..Default::default()
        };
        assert!(!config.is_app_denied(Some("")));
        assert!(!config.is_app_denied(Some("firefox")));
    }
}
