//! Decides what happens with a piece of copied text: ignore it, record it
//! normally or record it as a secret.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};

use crate::secret::{Detection, detect, detect_marked_sensitive};
use crate::settings::Settings;

/// Why a copy was not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreReason {
    Incognito,
    ExcludedApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Ignore(IgnoreReason),
    /// Record as normal text.
    Record,
    /// Record as a secret (RAM only, masked, wiped after the timeout).
    Secret(Detection),
}

/// Texts the user marked as "Kein Secret". Only keyed hashes are kept, with
/// a random key per app start, so the set reveals nothing about the texts.
#[derive(Debug, Default)]
pub struct NotSecretList {
    hasher: RandomState,
    hashes: HashSet<u64>,
}

impl NotSecretList {
    pub fn new() -> Self {
        Self::default()
    }

    fn hash(&self, text: &str) -> u64 {
        self.hasher.hash_one(text.trim())
    }

    pub fn insert(&mut self, text: &str) {
        let h = self.hash(text);
        self.hashes.insert(h);
    }

    pub fn contains(&self, text: &str) -> bool {
        self.hashes.contains(&self.hash(text))
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }
}

/// What the clipboard listener knows about one copy.
#[derive(Debug, Clone, Copy)]
pub struct CopyInfo<'a> {
    pub text: &'a str,
    pub source_app: Option<&'a str>,
    /// The source app set `CanIncludeInClipboardHistory = 0` or
    /// `CanUploadToCloudClipboard = 0` (password managers do this).
    pub marked_sensitive: bool,
}

pub fn evaluate(settings: &Settings, not_secret: &NotSecretList, copy: CopyInfo<'_>) -> Verdict {
    if settings.incognito {
        return Verdict::Ignore(IgnoreReason::Incognito);
    }
    if settings.is_excluded(copy.source_app) {
        return Verdict::Ignore(IgnoreReason::ExcludedApp);
    }
    if !settings.detect_secrets || not_secret.contains(copy.text) {
        return Verdict::Record;
    }
    if copy.marked_sensitive {
        return Verdict::Secret(detect_marked_sensitive(copy.text));
    }
    match detect(copy.text) {
        Some(d) => Verdict::Secret(d),
        None => Verdict::Record,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::{DetectionSource, SecretKind};

    fn copy<'a>(text: &'a str, app: Option<&'a str>, sensitive: bool) -> CopyInfo<'a> {
        CopyInfo {
            text,
            source_app: app,
            marked_sensitive: sensitive,
        }
    }

    #[test]
    fn incognito_and_excluded_apps_are_ignored() {
        let mut s = Settings::default();
        let ns = NotSecretList::new();
        s.incognito = true;
        assert_eq!(
            evaluate(&s, &ns, copy("hi", None, false)),
            Verdict::Ignore(IgnoreReason::Incognito)
        );
        s.incognito = false;
        s.exclude_app("KeePassXC.exe");
        assert_eq!(
            evaluate(&s, &ns, copy("hi", Some("keepassxc.exe"), false)),
            Verdict::Ignore(IgnoreReason::ExcludedApp)
        );
        assert_eq!(
            evaluate(&s, &ns, copy("hi", Some("Code.exe"), false)),
            Verdict::Record
        );
    }

    #[test]
    fn secrets_are_detected() {
        let s = Settings::default();
        let ns = NotSecretList::new();
        let v = evaluate(&s, &ns, copy("Xk9#mQ2!vL", None, false));
        assert!(matches!(v, Verdict::Secret(d) if d.kind == SecretKind::Password));
    }

    #[test]
    fn password_manager_flag_makes_any_text_a_secret() {
        let s = Settings::default();
        let ns = NotSecretList::new();
        let Verdict::Secret(d) = evaluate(&s, &ns, copy("Sommer", None, true)) else {
            panic!()
        };
        assert_eq!(d.source, DetectionSource::SourceApp);
    }

    #[test]
    fn not_secret_list_and_switch_off() {
        let mut s = Settings::default();
        let mut ns = NotSecretList::new();
        ns.insert(" Xk9#mQ2!vL ");
        assert!(ns.contains("Xk9#mQ2!vL"));
        assert_eq!(ns.len(), 1);
        assert_eq!(
            evaluate(&s, &ns, copy("Xk9#mQ2!vL", None, false)),
            Verdict::Record
        );
        assert!(matches!(
            evaluate(&s, &ns, copy("p@55W0rd!x", None, false)),
            Verdict::Secret(_)
        ));
        s.detect_secrets = false;
        assert_eq!(evaluate(&s, &ns, copy("p@55W0rd!x", None, true)), Verdict::Record);
    }
}
