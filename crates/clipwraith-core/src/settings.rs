//! User settings that Milestone 2 needs. Stored as `settings.json` in the
//! app's config folder. The file never contains clipboard content.

use serde::{Deserialize, Serialize};

/// How long a detected secret stays on the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SecretTimeout {
    #[serde(rename = "30s")]
    Sec30,
    #[default]
    #[serde(rename = "2m")]
    Min2,
    #[serde(rename = "5m")]
    Min5,
    #[serde(rename = "never")]
    Never,
}

impl SecretTimeout {
    pub const ALL: [SecretTimeout; 4] = [
        SecretTimeout::Sec30,
        SecretTimeout::Min2,
        SecretTimeout::Min5,
        SecretTimeout::Never,
    ];

    pub fn millis(self) -> Option<u64> {
        match self {
            SecretTimeout::Sec30 => Some(30_000),
            SecretTimeout::Min2 => Some(120_000),
            SecretTimeout::Min5 => Some(300_000),
            SecretTimeout::Never => None,
        }
    }

    /// Menu label.
    pub fn label(self) -> &'static str {
        match self {
            SecretTimeout::Sec30 => "30 Sekunden",
            SecretTimeout::Min2 => "2 Minuten",
            SecretTimeout::Min5 => "5 Minuten",
            SecretTimeout::Never => "Nie",
        }
    }

    /// Stable id, also used in menus.
    pub fn id(self) -> &'static str {
        match self {
            SecretTimeout::Sec30 => "30s",
            SecretTimeout::Min2 => "2m",
            SecretTimeout::Min5 => "5m",
            SecretTimeout::Never => "never",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }
}

/// Where the popup opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupPosition {
    #[default]
    Cursor,
    Center,
}

pub const DEFAULT_HOTKEY: &str = "ctrl+shift+v";
/// How long the popup stays loaded after it was hidden, with the memory
/// saver on.
pub const MEMORY_SAVER_IDLE_SECS: u64 = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    // --- General
    pub popup_hotkey: String,
    pub popup_position: PopupPosition,
    /// Start with Windows (mirrors the autostart registry entry).
    pub autostart: bool,
    /// Remove tracking parameters (utm_*, fbclid, …) from copied links.
    pub clean_links: bool,
    /// Memory saver: the popup is closed completely after
    /// [`MEMORY_SAVER_IDLE_SECS`] hidden and created again when needed.
    /// Saves the WebView2 memory while idle; opening then takes a moment
    /// longer.
    pub memory_saver: bool,
    // --- Storage
    /// Keep the (non-secret) history in the encrypted database.
    pub save_history: bool,
    pub max_entries: usize,
    /// Texts above this size (MB) are not recorded.
    pub max_text_mb: u32,
    /// Images above this size (MB, as PNG) are not recorded.
    pub max_image_mb: u32,
    /// Entries older than this are removed (0 = keep forever). Pinned
    /// entries are always kept.
    pub retention_days: u32,
    pub record_images: bool,
    pub record_files: bool,
    // --- Secrets
    /// Secret protection on/off. Off means secrets are recorded like normal
    /// text (still never written to disk in later milestones).
    pub detect_secrets: bool,
    pub secret_timeout: SecretTimeout,
    /// Also remove secrets from the Windows clipboard history (Win+V).
    pub remove_from_windows_history: bool,
    /// Show a Windows notification when a secret is detected.
    pub notify_on_secret: bool,
    /// Recording paused.
    pub incognito: bool,
    /// Executable names (e.g. `KeePassXC.exe`) whose copies are ignored.
    pub excluded_apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            popup_hotkey: DEFAULT_HOTKEY.to_string(),
            popup_position: PopupPosition::default(),
            autostart: false,
            clean_links: true,
            memory_saver: false,
            save_history: true,
            max_entries: 200,
            max_text_mb: 1,
            max_image_mb: 16,
            retention_days: 0,
            record_images: true,
            record_files: true,
            detect_secrets: true,
            secret_timeout: SecretTimeout::default(),
            remove_from_windows_history: true,
            notify_on_secret: true,
            incognito: false,
            excluded_apps: Vec::new(),
        }
    }
}

impl Settings {
    /// Parses `settings.json`. Unknown keys are ignored and missing keys get
    /// defaults, so older and newer files both load.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let mut s: Settings = serde_json::from_str(json).map_err(|e| e.to_string())?;
        s.normalize();
        Ok(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("settings serialize")
    }

    /// Limits for the in-memory history.
    pub fn history_config(&self) -> crate::HistoryConfig {
        crate::HistoryConfig {
            max_entries: self.max_entries,
            max_entry_bytes: self.max_text_mb as usize * 1024 * 1024,
            max_image_bytes: self.max_image_mb as usize * 1024 * 1024,
        }
    }

    /// Retention in milliseconds, `None` = forever.
    pub fn retention_ms(&self) -> Option<u64> {
        (self.retention_days > 0).then(|| u64::from(self.retention_days) * 86_400_000)
    }

    /// Clamps values into sane ranges, trims and de-duplicates the excluded
    /// apps (case-insensitive).
    pub fn normalize(&mut self) {
        self.max_entries = self.max_entries.clamp(10, 5000);
        self.max_text_mb = self.max_text_mb.clamp(1, 64);
        self.max_image_mb = self.max_image_mb.clamp(1, 64);
        self.retention_days = self.retention_days.min(3650);
        self.popup_hotkey = self.popup_hotkey.trim().to_lowercase();
        if self.popup_hotkey.is_empty() {
            self.popup_hotkey = DEFAULT_HOTKEY.to_string();
        }
        let mut seen = std::collections::HashSet::new();
        self.excluded_apps = self
            .excluded_apps
            .iter()
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty() && seen.insert(a.to_lowercase()))
            .collect();
    }

    /// True if copies from `app` (an executable name) must be ignored.
    /// Matches with or without `.exe`, case-insensitive.
    pub fn is_excluded(&self, app: Option<&str>) -> bool {
        let Some(app) = app else { return false };
        let app = strip_exe(app);
        self.excluded_apps
            .iter()
            .any(|a| strip_exe(a).eq_ignore_ascii_case(app))
    }

    /// Adds an app to the exclusion list. Returns false if it was already in.
    pub fn exclude_app(&mut self, app: &str) -> bool {
        if self.is_excluded(Some(app)) || app.trim().is_empty() {
            return false;
        }
        self.excluded_apps.push(app.trim().to_string());
        true
    }
}

fn strip_exe(name: &str) -> &str {
    let n = name.trim();
    if n.len() > 4 && n[n.len() - 4..].eq_ignore_ascii_case(".exe") {
        &n[..n.len() - 4]
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert!(s.detect_secrets);
        assert_eq!(s.secret_timeout, SecretTimeout::Min2);
        assert_eq!(s.secret_timeout.millis(), Some(120_000));
        assert!(!s.incognito);
    }

    #[test]
    fn json_roundtrip_and_partial_files() {
        let s = Settings {
            secret_timeout: SecretTimeout::Sec30,
            excluded_apps: vec!["KeePassXC.exe".into()],
            ..Settings::default()
        };
        let back = Settings::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
        let partial = Settings::from_json(r#"{"secretTimeout":"never","unknown":1}"#).unwrap();
        assert_eq!(partial.secret_timeout, SecretTimeout::Never);
        assert!(partial.detect_secrets);
        assert!(Settings::from_json("not json").is_err());
    }

    #[test]
    fn excluded_apps_match_case_insensitive_with_or_without_exe() {
        let mut s = Settings::default();
        assert!(s.exclude_app("KeePassXC.exe"));
        assert!(!s.exclude_app("keepassxc"));
        assert!(s.is_excluded(Some("keepassxc.EXE")));
        assert!(s.is_excluded(Some("KeePassXC")));
        assert!(!s.is_excluded(Some("Code.exe")));
        assert!(!s.is_excluded(None));
        assert!(!s.exclude_app("  "));
    }

    #[test]
    fn normalize_dedupes() {
        let s = Settings::from_json(r#"{"excludedApps":[" a.exe ","A.EXE","","b"]}"#).unwrap();
        assert_eq!(s.excluded_apps, ["a.exe", "b"]);
    }

    #[test]
    fn clamps_and_limits() {
        let s =
            Settings::from_json(r#"{"maxEntries":1,"maxTextMb":0,"retentionDays":30,"popupHotkey":"  "}"#)
                .unwrap();
        assert_eq!(s.max_entries, 10);
        assert_eq!(s.max_text_mb, 1);
        assert_eq!(s.popup_hotkey, DEFAULT_HOTKEY);
        assert_eq!(s.retention_ms(), Some(30 * 86_400_000));
        assert_eq!(Settings::default().retention_ms(), None);
        let c = s.history_config();
        assert_eq!(c.max_entries, 10);
        assert_eq!(c.max_entry_bytes, 1024 * 1024);
    }

    #[test]
    fn timeout_ids() {
        for t in SecretTimeout::ALL {
            assert_eq!(SecretTimeout::from_id(t.id()), Some(t));
        }
        assert_eq!(SecretTimeout::from_id("x"), None);
    }
}
