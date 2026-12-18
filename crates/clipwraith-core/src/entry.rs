//! A single clipboard history entry.

use serde::Serialize;
use zeroize::Zeroize;

use crate::secret::SecretKind;

/// Maximum number of characters sent to the UI as the row title.
pub const TITLE_MAX_CHARS: usize = 300;

/// What kind of content an entry holds. Milestone 1 only records text, which
/// is split into plain text and links so the "Links" filter works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Text,
    Link,
}

impl EntryKind {
    /// Classifies a piece of copied text.
    pub fn classify(text: &str) -> Self {
        if is_link(text.trim()) {
            EntryKind::Link
        } else {
            EntryKind::Text
        }
    }
}

/// Secret state of an entry. Secret entries live in RAM only: they are
/// never written to disk, logged or searched by content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretState {
    pub kind: SecretKind,
    /// Masked form, e.g. `ghp_••••••••3f2a`.
    pub masked: String,
    /// When the secret was (last) copied.
    pub detected_at_ms: u64,
    /// When it is wiped from the clipboard and the history. `None` = never
    /// (timeout "Nie" or "Behalten").
    pub expires_at_ms: Option<u64>,
    /// The user chose "Behalten".
    pub kept: bool,
    /// Set once the secret has been wiped. The entry then only shows a
    /// placeholder for a few seconds; its text is already zeroed.
    pub wiped_at_ms: Option<u64>,
}

/// A recorded clipboard entry, kept in memory only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub text: String,
    pub kind: EntryKind,
    /// Executable name of the app that put the text on the clipboard, e.g. `Code.exe`.
    pub source_app: Option<String>,
    /// Unix time in milliseconds of the (latest) copy.
    pub copied_at_ms: u64,
    /// `Some` for detected secrets.
    pub secret: Option<SecretState>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        // Overwrite secret text before the memory is freed.
        if self.secret.is_some() {
            self.text.zeroize();
        }
    }
}

impl Entry {
    pub fn is_secret(&self) -> bool {
        self.secret.is_some()
    }

    pub fn is_wiped(&self) -> bool {
        self.secret.as_ref().is_some_and(|s| s.wiped_at_ms.is_some())
    }

    /// A short, single-line title for the list row. Masked for secrets.
    pub fn title(&self) -> String {
        match &self.secret {
            Some(s) => s.masked.clone(),
            None => make_title(&self.text),
        }
    }

    /// Lightweight projection that is sent to the frontend. Never contains
    /// the full text, and for secrets nothing but the masked form.
    pub fn view(&self) -> EntryView {
        let secret = self.secret.as_ref().map(|s| SecretView {
            kind: s.kind,
            label: s.kind.label(),
            detected_at_ms: s.detected_at_ms,
            expires_at_ms: s.expires_at_ms,
            kept: s.kept,
            wiped: s.wiped_at_ms.is_some(),
        });
        let is_secret = secret.is_some();
        EntryView {
            id: self.id,
            title: self.title(),
            kind: self.kind,
            source_app: self.source_app.clone(),
            copied_at_ms: self.copied_at_ms,
            line_count: if is_secret {
                1
            } else {
                self.text.lines().count().max(1)
            },
            char_count: if is_secret { 0 } else { self.text.chars().count() },
            looks_like_code: is_secret || looks_like_code(&self.text),
            secret,
        }
    }
}

/// Secret part of [`EntryView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretView {
    pub kind: SecretKind,
    pub label: &'static str,
    pub detected_at_ms: u64,
    pub expires_at_ms: Option<u64>,
    pub kept: bool,
    pub wiped: bool,
}

/// What the popup needs to draw one row. Never contains the full text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryView {
    pub id: u64,
    pub title: String,
    pub kind: EntryKind,
    pub source_app: Option<String>,
    pub copied_at_ms: u64,
    pub line_count: usize,
    pub char_count: usize,
    pub looks_like_code: bool,
    pub secret: Option<SecretView>,
}

/// First non-blank line, whitespace collapsed, cut to [`TITLE_MAX_CHARS`].
pub fn make_title(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut out = String::with_capacity(line.len().min(TITLE_MAX_CHARS * 4));
    let mut count = 0;
    let mut pending_space = false;
    for ch in line.trim().chars() {
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space {
            if count == TITLE_MAX_CHARS {
                break;
            }
            out.push(' ');
            count += 1;
            pending_space = false;
        }
        if count == TITLE_MAX_CHARS {
            break;
        }
        out.push(ch);
        count += 1;
    }
    out
}

/// True if the whole text is a single http(s) URL.
pub fn is_link(text: &str) -> bool {
    let lower_prefix: String = text.chars().take(8).collect::<String>().to_ascii_lowercase();
    let rest = if lower_prefix.starts_with("https://") {
        &text[8..]
    } else if lower_prefix.starts_with("http://") {
        &text[7..]
    } else {
        return false;
    };
    !rest.is_empty() && !rest.starts_with('/') && !text.chars().any(char::is_whitespace) && text.len() <= 8192
}

/// Rough heuristic so the UI can render code-ish text in a monospace font.
pub fn looks_like_code(text: &str) -> bool {
    let sample: String = text.chars().take(2000).collect();
    let trimmed = sample.trim();
    if trimmed.is_empty() || is_link(trimmed) {
        return false;
    }
    const SHELL_PREFIXES: [&str; 12] = [
        "$ ", "> ", "npm ", "npx ", "pnpm ", "cargo ", "git ", "cd ", "docker ", "kubectl ", "pip ",
        "winget ",
    ];
    if trimmed.lines().count() == 1 && SHELL_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return true;
    }
    let symbols = trimmed
        .chars()
        .filter(|c| matches!(c, '{' | '}' | ';' | '(' | ')' | '[' | ']' | '=' | '<' | '>'))
        .count();
    let has_keyword = [
        "fn ",
        "let ",
        "const ",
        "function ",
        "def ",
        "import ",
        "return ",
        "class ",
    ]
    .iter()
    .any(|k| trimmed.contains(k));
    let len = trimmed.chars().count();
    (has_keyword && symbols >= 2) || (len >= 20 && symbols * 12 >= len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_links() {
        assert_eq!(EntryKind::classify("https://example.com/a?b=c"), EntryKind::Link);
        assert_eq!(EntryKind::classify("  http://localhost:1420  "), EntryKind::Link);
        assert_eq!(EntryKind::classify("HTTPS://EXAMPLE.COM"), EntryKind::Link);
        assert_eq!(EntryKind::classify("see https://example.com"), EntryKind::Text);
        assert_eq!(EntryKind::classify("https://"), EntryKind::Text);
        assert_eq!(EntryKind::classify("ftp://example.com"), EntryKind::Text);
        assert_eq!(
            EntryKind::classify("https://a.com\nhttps://b.com"),
            EntryKind::Text
        );
    }

    #[test]
    fn is_link_does_not_panic_on_multibyte_prefix() {
        assert!(!is_link("äöüäöüäöü"));
        assert!(!is_link("h"));
        assert!(!is_link(""));
    }

    #[test]
    fn title_uses_first_non_blank_line_and_collapses_whitespace() {
        assert_eq!(make_title("\n\n   hello    world  \nsecond"), "hello world");
        assert_eq!(make_title("\t tab\tseparated "), "tab separated");
        assert_eq!(make_title(""), "");
        assert_eq!(make_title("   \n  "), "");
    }

    #[test]
    fn title_is_truncated_by_chars_not_bytes() {
        let long = "ü".repeat(TITLE_MAX_CHARS + 50);
        let title = make_title(&long);
        assert_eq!(title.chars().count(), TITLE_MAX_CHARS);
    }

    #[test]
    fn view_counts_lines_and_chars() {
        let e = Entry {
            id: 7,
            text: "a\nbü\nc".into(),
            kind: EntryKind::Text,
            source_app: Some("notepad.exe".into()),
            copied_at_ms: 1,
            secret: None,
        };
        let v = e.view();
        assert_eq!(v.line_count, 3);
        assert_eq!(v.char_count, 6);
        assert_eq!(v.title, "a");
    }

    #[test]
    fn secret_view_is_masked() {
        let e = Entry {
            id: 1,
            text: "line1\nhunter2-secret".into(),
            kind: EntryKind::Text,
            source_app: None,
            copied_at_ms: 1,
            secret: Some(SecretState {
                kind: SecretKind::Password,
                masked: "••••••••et".into(),
                detected_at_ms: 1,
                expires_at_ms: Some(120_001),
                kept: false,
                wiped_at_ms: None,
            }),
        };
        let v = e.view();
        assert_eq!(v.title, "••••••••et");
        assert_eq!(v.char_count, 0);
        assert_eq!(v.line_count, 1);
        let s = v.secret.unwrap();
        assert_eq!(s.label, "Passwort");
        assert!(!s.wiped);
    }

    #[test]
    fn code_heuristic() {
        assert!(looks_like_code("npm run tauri dev"));
        assert!(looks_like_code("fn main() { println!(\"hi\"); }"));
        assert!(looks_like_code("const x = { a: [1, 2], b: f(3) };"));
        assert!(!looks_like_code("Bis morgen, viele Grüße!"));
        assert!(!looks_like_code("https://example.com/?a=(1)"));
        assert!(!looks_like_code(""));
    }
}
