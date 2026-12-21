//! In-memory clipboard history.

use std::collections::VecDeque;

use zeroize::Zeroizing;

use crate::entry::{Entry, EntryKind, EntryView, ImageData, SecretState};
use crate::search::{Filter, fuzzy_score};
use crate::secret::Detection;

/// How long a wiped secret stays visible as a placeholder ("verweht").
pub const WIPED_LINGER_MS: u64 = 10_000;

/// A secret whose time ran out. The caller clears the clipboard if it still
/// holds exactly this text. The text is zeroed when this value is dropped.
pub struct WipedSecret {
    pub id: u64,
    pub text: Zeroizing<String>,
}

/// Limits for the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryConfig {
    /// Maximum number of entries; the oldest entry is dropped first.
    pub max_entries: usize,
    /// Texts larger than this (in UTF-8 bytes) are not recorded.
    pub max_entry_bytes: usize,
    /// Images whose PNG is larger than this are not recorded.
    pub max_image_bytes: usize,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            max_entries: 200,
            max_entry_bytes: 1024 * 1024,
            max_image_bytes: 16 * 1024 * 1024,
        }
    }
}

/// Result of [`History::push`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    /// A new entry was created.
    Added(u64),
    /// The same text already existed; it was moved to the top.
    MovedToTop(u64),
    /// Text was empty or whitespace only.
    IgnoredEmpty,
    /// Text exceeded [`HistoryConfig::max_entry_bytes`].
    IgnoredTooLarge { bytes: usize },
}

impl PushOutcome {
    /// True if the visible history changed.
    pub fn changed(self) -> bool {
        matches!(self, PushOutcome::Added(_) | PushOutcome::MovedToTop(_))
    }
}

/// Newest-first list of entries.
#[derive(Debug, Default)]
pub struct History {
    config: HistoryConfig,
    entries: VecDeque<Entry>,
    next_id: u64,
    /// Ids dropped by the size limit since the last [`History::take_evicted`].
    evicted: Vec<u64>,
}

impl History {
    pub fn new(config: HistoryConfig) -> Self {
        Self {
            config,
            entries: VecDeque::new(),
            next_id: 1,
            evicted: Vec::new(),
        }
    }

    pub fn config(&self) -> HistoryConfig {
        self.config
    }

    /// Changes the limits; drops the oldest unpinned entries if needed.
    pub fn set_config(&mut self, config: HistoryConfig) {
        self.config = config;
        self.enforce_limit();
    }

    /// Restores entries loaded from storage (any order). Ids are kept.
    pub fn restore(&mut self, mut entries: Vec<Entry>) {
        entries.sort_by(|a, b| b.copied_at_ms.cmp(&a.copied_at_ms).then(b.id.cmp(&a.id)));
        self.next_id = self
            .next_id
            .max(entries.iter().map(|e| e.id + 1).max().unwrap_or(1));
        self.entries = entries.into();
        self.enforce_limit();
    }

    /// Ids of entries that the size limit dropped since the last call.
    pub fn take_evicted(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.evicted)
    }

    fn enforce_limit(&mut self) {
        let max = self.config.max_entries.max(1);
        while self.entries.len() > max {
            // Drop the oldest entry that is not pinned.
            match self.entries.iter().rposition(|e| !e.pinned) {
                Some(pos) => {
                    let e = self.entries.remove(pos).expect("position is valid");
                    self.evicted.push(e.id);
                }
                None => break,
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entries, newest first.
    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// Frees the full image of an entry once it is safely on disk. Only the
    /// preview stays in memory. Returns whether anything was freed.
    pub fn offload_image(&mut self, id: u64) -> bool {
        match self.get_mut(id).and_then(|e| e.image.as_mut()) {
            Some(img) if img.png.is_some() => {
                img.png = None;
                true
            }
            _ => false,
        }
    }

    /// Puts a full image back into memory (before the database is deleted).
    pub fn restore_image(&mut self, id: u64, png: Vec<u8>) {
        if let Some(img) = self.get_mut(id).and_then(|e| e.image.as_mut()) {
            img.png = Some(png);
        }
    }

    /// Ids of image entries whose full image is only on disk.
    pub fn offloaded_images(&self) -> Vec<u64> {
        self.entries
            .iter()
            .filter(|e| e.image.as_ref().is_some_and(|i| i.png.is_none()))
            .map(|e| e.id)
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn view_of(&self, id: u64) -> Option<EntryView> {
        self.get(id).map(Entry::view)
    }

    /// Size check that callers can run before copying a large buffer out of
    /// the clipboard.
    pub fn accepts_size(&self, bytes: usize) -> bool {
        bytes <= self.config.max_entry_bytes
    }

    /// Records copied text. Identical text is de-duplicated and moved to the
    /// top; its source app is updated when a new one is known.
    pub fn push(&mut self, text: String, source_app: Option<String>, now_ms: u64) -> PushOutcome {
        self.push_inner(text, source_app, now_ms, None)
    }

    /// Records a detected secret. `timeout_ms = None` means it never expires.
    /// Copying the same secret again restarts its timer (unless it was kept).
    pub fn push_secret(
        &mut self,
        text: String,
        source_app: Option<String>,
        now_ms: u64,
        detection: Detection,
        timeout_ms: Option<u64>,
    ) -> PushOutcome {
        let state = SecretState {
            kind: detection.kind,
            masked: detection.masked,
            detected_at_ms: now_ms,
            expires_at_ms: timeout_ms.map(|t| now_ms.saturating_add(t)),
            kept: false,
            wiped_at_ms: None,
        };
        self.push_inner(text, source_app, now_ms, Some(state))
    }

    /// Records copied files (paths).
    pub fn push_files(&mut self, paths: Vec<String>, source_app: Option<String>, now_ms: u64) -> PushOutcome {
        let text = paths.join("\n");
        if text.trim().is_empty() {
            return PushOutcome::IgnoredEmpty;
        }
        self.insert(EntryKind::Files, text, None, source_app, now_ms, None)
    }

    /// Records a copied image.
    pub fn push_image(&mut self, image: ImageData, source_app: Option<String>, now_ms: u64) -> PushOutcome {
        let bytes = image.png.as_ref().map_or(0, Vec::len);
        if bytes > self.config.max_image_bytes {
            return PushOutcome::IgnoredTooLarge { bytes };
        }
        self.insert(
            EntryKind::Image,
            String::new(),
            Some(image),
            source_app,
            now_ms,
            None,
        )
    }

    fn push_inner(
        &mut self,
        text: String,
        source_app: Option<String>,
        now_ms: u64,
        secret: Option<SecretState>,
    ) -> PushOutcome {
        let mut text = Zeroizing::new(text);
        if text.trim().is_empty() {
            return PushOutcome::IgnoredEmpty;
        }
        if !self.accepts_size(text.len()) {
            return PushOutcome::IgnoredTooLarge { bytes: text.len() };
        }
        let kind = EntryKind::classify(&text);
        let owned = std::mem::take(&mut *text);
        self.insert(kind, owned, None, source_app, now_ms, secret)
    }

    fn insert(
        &mut self,
        kind: EntryKind,
        text: String,
        image: Option<ImageData>,
        source_app: Option<String>,
        now_ms: u64,
        secret: Option<SecretState>,
    ) -> PushOutcome {
        let text = Zeroizing::new(text);
        let image_hash = image.as_ref().map(|i| i.hash.as_str());
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.same_content(kind, &text, image_hash))
        {
            let mut entry = self.entries.remove(pos).expect("position is valid");
            entry.copied_at_ms = now_ms;
            if source_app.is_some() {
                entry.source_app = source_app;
            }
            entry.secret = match (entry.secret.take(), secret) {
                // A kept secret stays kept when copied again.
                (Some(old), Some(mut new)) if old.kept => {
                    new.kept = true;
                    new.expires_at_ms = None;
                    Some(new)
                }
                (_, new) => new,
            };
            // A secret is never pinned.
            if entry.secret.is_some() {
                entry.pinned = false;
            }
            let id = entry.id;
            self.entries.push_front(entry);
            return PushOutcome::MovedToTop(id);
        }

        let id = self.next_id;
        self.next_id += 1;
        let mut text = text;
        self.entries.push_front(Entry {
            id,
            text: std::mem::take(&mut *text),
            kind,
            source_app,
            copied_at_ms: now_ms,
            secret,
            image,
            pinned: false,
        });
        self.enforce_limit();
        PushOutcome::Added(id)
    }

    /// Pins or unpins an entry. Secrets cannot be pinned. Returns the new
    /// state, or `None` if the entry does not exist or is a secret.
    pub fn toggle_pin(&mut self, id: u64) -> Option<bool> {
        let entry = self.get_mut(id).filter(|e| !e.is_secret())?;
        entry.pinned = !entry.pinned;
        let pinned = entry.pinned;
        if !pinned {
            self.enforce_limit();
        }
        Some(pinned)
    }

    /// Removes unpinned, non-secret entries older than `max_age_ms`.
    /// Returns the removed ids.
    pub fn prune_older_than(&mut self, max_age_ms: u64, now_ms: u64) -> Vec<u64> {
        let cutoff = now_ms.saturating_sub(max_age_ms);
        let mut removed = Vec::new();
        self.entries.retain(|e| {
            let keep = e.pinned || e.is_secret() || e.copied_at_ms >= cutoff;
            if !keep {
                removed.push(e.id);
            }
            keep
        });
        removed
    }

    /// Plain text of a live secret, for "hold to reveal". `None` for normal
    /// or wiped entries.
    pub fn secret_text(&self, id: u64) -> Option<&str> {
        self.get(id)
            .filter(|e| e.is_secret() && !e.is_wiped())
            .map(|e| e.text.as_str())
    }

    /// "Behalten": the secret is no longer wiped automatically. It stays
    /// masked and in RAM only.
    pub fn keep_secret(&mut self, id: u64) -> bool {
        match self.get_mut(id).and_then(|e| e.secret.as_mut()) {
            Some(s) if s.wiped_at_ms.is_none() => {
                s.kept = true;
                s.expires_at_ms = None;
                true
            }
            _ => false,
        }
    }

    /// "Kein Secret": turns the entry into a normal entry and returns its
    /// text so the caller can remember it.
    pub fn mark_not_secret(&mut self, id: u64) -> Option<&str> {
        let entry = self.get_mut(id).filter(|e| e.is_secret() && !e.is_wiped())?;
        entry.secret = None;
        Some(entry.text.as_str())
    }

    /// Applies a new timeout to all secrets that are neither kept nor wiped,
    /// counted from when they were copied.
    pub fn set_secret_timeout(&mut self, timeout_ms: Option<u64>) {
        for s in self.entries.iter_mut().filter_map(|e| e.secret.as_mut()) {
            if !s.kept && s.wiped_at_ms.is_none() {
                s.expires_at_ms = timeout_ms.map(|t| s.detected_at_ms.saturating_add(t));
            }
        }
    }

    /// Wipes every secret whose time is up: the text is taken out of the
    /// history (zeroed on drop) and the entry becomes a placeholder.
    pub fn expire_secrets(&mut self, now_ms: u64) -> Vec<WipedSecret> {
        let mut wiped = Vec::new();
        for e in self.entries.iter_mut() {
            let Some(s) = e.secret.as_mut() else { continue };
            if s.wiped_at_ms.is_none() && s.expires_at_ms.is_some_and(|t| t <= now_ms) {
                s.wiped_at_ms = Some(now_ms);
                s.expires_at_ms = Some(now_ms);
                wiped.push(WipedSecret {
                    id: e.id,
                    text: Zeroizing::new(std::mem::take(&mut e.text)),
                });
            }
        }
        wiped
    }

    /// Removes placeholders of wiped secrets after [`WIPED_LINGER_MS`].
    /// Returns true if anything was removed.
    pub fn purge_wiped(&mut self, now_ms: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| {
            e.secret
                .as_ref()
                .and_then(|s| s.wiped_at_ms)
                .is_none_or(|t| now_ms < t.saturating_add(WIPED_LINGER_MS))
        });
        before != self.entries.len()
    }

    /// True if any secret is still waiting for its timer or placeholder.
    pub fn has_pending_secrets(&self) -> bool {
        self.entries
            .iter()
            .filter_map(|e| e.secret.as_ref())
            .any(|s| s.expires_at_ms.is_some() || s.wiped_at_ms.is_some())
    }

    /// Removes all entries copied from `app` (case-insensitive, with or
    /// without `.exe`). Returns the removed ids.
    pub fn remove_from_app(&mut self, app: &str) -> Vec<u64> {
        let strip = |s: &str| {
            let l = s.trim().to_lowercase();
            l.strip_suffix(".exe").unwrap_or(&l).to_string()
        };
        let target = strip(app);
        let mut removed = Vec::new();
        self.entries.retain(|e| {
            let hit = e.source_app.as_deref().is_some_and(|a| strip(a) == target);
            if hit {
                removed.push(e.id);
            }
            !hit
        });
        removed
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    /// Moves an entry to the top (used after pasting it). Returns false if
    /// the id is unknown. A secret keeps its timer.
    pub fn touch(&mut self, id: u64, now_ms: u64) -> bool {
        match self.entries.iter().position(|e| e.id == id) {
            Some(pos) => {
                let mut entry = self.entries.remove(pos).expect("position is valid");
                entry.copied_at_ms = now_ms;
                self.entries.push_front(entry);
                true
            }
            None => false,
        }
    }

    pub fn remove(&mut self, id: u64) -> bool {
        match self.entries.iter().position(|e| e.id == id) {
            Some(pos) => {
                self.entries.remove(pos);
                true
            }
            None => false,
        }
    }

    /// Removes everything except pinned entries.
    pub fn clear(&mut self) {
        self.entries.retain(|e| e.pinned);
    }

    /// Filters and fuzzy-searches the history. An empty query keeps the
    /// newest-first order; otherwise results are ordered by score, then by
    /// recency. Secrets only match their type name ("token", "passwort").
    pub fn search(&self, query: &str, filter: Filter, limit: usize) -> Vec<EntryView> {
        let query = query.trim();
        let candidates = self.entries.iter().enumerate().filter(|(_, e)| filter.matches(e));
        if query.is_empty() {
            return candidates.take(limit).map(|(_, e)| e.view()).collect();
        }
        let mut scored: Vec<(i64, usize, &Entry)> = candidates
            .filter(|(_, e)| !e.is_wiped())
            .filter_map(|(idx, e)| {
                // Secret content is never searched; only its type name is.
                let label;
                let haystack = match (&e.secret, e.kind) {
                    (Some(s), _) => s.kind.label(),
                    (None, EntryKind::Image) => {
                        label = format!("Bild {}", e.title());
                        label.as_str()
                    }
                    (None, _) => e.text.as_str(),
                };
                fuzzy_score(query, haystack).map(|s| (s, idx, e))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.into_iter().take(limit).map(|(_, _, e)| e.view()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(max_entries: usize) -> History {
        History::new(HistoryConfig {
            max_entries,
            max_entry_bytes: 64,
            max_image_bytes: 1024,
        })
    }

    fn titles(h: &History) -> Vec<String> {
        h.iter().map(|e| e.text.clone()).collect()
    }

    #[test]
    fn newest_first() {
        let mut h = history(10);
        h.push("a".into(), None, 1);
        h.push("b".into(), None, 2);
        assert_eq!(titles(&h), ["b", "a"]);
    }

    #[test]
    fn ignores_empty_and_whitespace() {
        let mut h = history(10);
        assert_eq!(h.push("".into(), None, 1), PushOutcome::IgnoredEmpty);
        assert_eq!(h.push(" \n\t".into(), None, 1), PushOutcome::IgnoredEmpty);
        assert!(h.is_empty());
    }

    #[test]
    fn ignores_too_large() {
        let mut h = history(10);
        let big = "x".repeat(65);
        assert_eq!(h.push(big, None, 1), PushOutcome::IgnoredTooLarge { bytes: 65 });
        assert!(h.is_empty());
        assert!(h.accepts_size(64));
        assert!(!h.accepts_size(65));
    }

    #[test]
    fn duplicate_moves_to_top_and_keeps_id() {
        let mut h = history(10);
        let PushOutcome::Added(id) = h.push("a".into(), Some("one.exe".into()), 1) else {
            panic!("expected Added")
        };
        h.push("b".into(), None, 2);
        assert_eq!(h.push("a".into(), None, 3), PushOutcome::MovedToTop(id));
        assert_eq!(titles(&h), ["a", "b"]);
        let a = h.get(id).unwrap();
        assert_eq!(a.copied_at_ms, 3);
        assert_eq!(
            a.source_app.as_deref(),
            Some("one.exe"),
            "unknown source keeps old one"
        );
        h.push("a".into(), Some("two.exe".into()), 4);
        assert_eq!(h.get(id).unwrap().source_app.as_deref(), Some("two.exe"));
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn drops_oldest_over_capacity() {
        let mut h = history(3);
        for (i, t) in ["a", "b", "c", "d"].iter().enumerate() {
            h.push((*t).into(), None, i as u64);
        }
        assert_eq!(titles(&h), ["d", "c", "b"]);
    }

    #[test]
    fn ids_are_unique_even_after_removal() {
        let mut h = history(10);
        let PushOutcome::Added(a) = h.push("a".into(), None, 1) else {
            panic!()
        };
        assert!(h.remove(a));
        let PushOutcome::Added(b) = h.push("b".into(), None, 2) else {
            panic!()
        };
        assert_ne!(a, b);
        assert!(!h.remove(a));
    }

    #[test]
    fn touch_moves_to_top() {
        let mut h = history(10);
        let PushOutcome::Added(a) = h.push("a".into(), None, 1) else {
            panic!()
        };
        h.push("b".into(), None, 2);
        assert!(h.touch(a, 5));
        assert_eq!(titles(&h), ["a", "b"]);
        assert_eq!(h.get(a).unwrap().copied_at_ms, 5);
        assert!(!h.touch(999, 6));
    }

    #[test]
    fn clear_empties() {
        let mut h = history(10);
        h.push("a".into(), None, 1);
        h.clear();
        assert!(h.is_empty());
    }

    #[test]
    fn search_empty_query_keeps_order_and_applies_filter() {
        let mut h = history(10);
        h.push("hello".into(), None, 1);
        h.push("https://example.com".into(), None, 2);
        h.push("world".into(), None, 3);
        let all: Vec<_> = h
            .search("", Filter::All, 10)
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert_eq!(all, ["world", "https://example.com", "hello"]);
        let links: Vec<_> = h
            .search("  ", Filter::Links, 10)
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert_eq!(links, ["https://example.com"]);
        let text: Vec<_> = h
            .search("", Filter::Text, 10)
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert_eq!(text, ["world", "hello"]);
        assert_eq!(h.search("", Filter::All, 1).len(), 1);
    }

    fn detection(masked: &str) -> Detection {
        Detection {
            kind: crate::secret::SecretKind::Password,
            source: crate::secret::DetectionSource::Entropy,
            masked: masked.into(),
        }
    }

    fn add_secret(h: &mut History, text: &str, now: u64, timeout: Option<u64>) -> u64 {
        match h.push_secret(text.into(), None, now, detection("••••••••xx"), timeout) {
            PushOutcome::Added(id) | PushOutcome::MovedToTop(id) => id,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn secret_expires_becomes_placeholder_then_disappears() {
        let mut h = history(10);
        let id = add_secret(&mut h, "Xk9#mQ2!vL", 1_000, Some(30_000));
        assert_eq!(h.secret_text(id), Some("Xk9#mQ2!vL"));
        assert!(h.expire_secrets(30_999).is_empty());
        let wiped = h.expire_secrets(31_000);
        assert_eq!(wiped.len(), 1);
        assert_eq!(wiped[0].id, id);
        assert_eq!(wiped[0].text.as_str(), "Xk9#mQ2!vL");
        let e = h.get(id).unwrap();
        assert!(e.is_wiped());
        assert!(e.text.is_empty(), "text is taken out of the history");
        assert_eq!(h.secret_text(id), None);
        assert!(h.view_of(id).unwrap().secret.unwrap().wiped);
        // only once
        assert!(h.expire_secrets(40_000).is_empty());
        assert!(!h.purge_wiped(31_000 + WIPED_LINGER_MS - 1));
        assert!(h.purge_wiped(31_000 + WIPED_LINGER_MS));
        assert!(h.is_empty());
        assert!(!h.has_pending_secrets());
    }

    #[test]
    fn secret_without_timeout_never_expires() {
        let mut h = history(10);
        let id = add_secret(&mut h, "Xk9#mQ2!vL", 0, None);
        assert!(h.expire_secrets(u64::MAX).is_empty());
        assert_eq!(h.secret_text(id), Some("Xk9#mQ2!vL"));
    }

    #[test]
    fn keep_stops_the_timer_and_survives_recopy() {
        let mut h = history(10);
        let id = add_secret(&mut h, "Xk9#mQ2!vL", 0, Some(30_000));
        assert!(h.keep_secret(id));
        assert!(h.expire_secrets(1_000_000).is_empty());
        let again = add_secret(&mut h, "Xk9#mQ2!vL", 5, Some(30_000));
        assert_eq!(again, id);
        let s = h.get(id).unwrap().secret.clone().unwrap();
        assert!(s.kept);
        assert_eq!(s.expires_at_ms, None);
        assert!(!h.keep_secret(999));
    }

    #[test]
    fn recopy_restarts_timer() {
        let mut h = history(10);
        let id = add_secret(&mut h, "Xk9#mQ2!vL", 0, Some(30_000));
        add_secret(&mut h, "Xk9#mQ2!vL", 20_000, Some(30_000));
        assert!(h.expire_secrets(30_000).is_empty());
        assert_eq!(h.expire_secrets(50_000).len(), 1);
        assert!(h.get(id).unwrap().is_wiped());
    }

    #[test]
    fn mark_not_secret_turns_into_normal_entry() {
        let mut h = history(10);
        let id = add_secret(&mut h, "Version2Beta!", 0, Some(30_000));
        assert_eq!(h.mark_not_secret(id), Some("Version2Beta!"));
        let e = h.get(id).unwrap();
        assert!(!e.is_secret());
        assert_eq!(e.title(), "Version2Beta!");
        assert!(h.expire_secrets(u64::MAX).is_empty());
        assert_eq!(h.mark_not_secret(id), None);
    }

    #[test]
    fn timeout_change_applies_from_copy_time() {
        let mut h = history(10);
        let a = add_secret(&mut h, "Xk9#mQ2!vL", 1_000, Some(120_000));
        let b = add_secret(&mut h, "p@55W0rd!x", 1_000, Some(120_000));
        h.keep_secret(b);
        h.set_secret_timeout(Some(30_000));
        assert_eq!(
            h.get(a).unwrap().secret.as_ref().unwrap().expires_at_ms,
            Some(31_000)
        );
        assert_eq!(h.get(b).unwrap().secret.as_ref().unwrap().expires_at_ms, None);
        h.set_secret_timeout(None);
        assert_eq!(h.get(a).unwrap().secret.as_ref().unwrap().expires_at_ms, None);
    }

    #[test]
    fn secrets_are_only_found_by_type_name() {
        let mut h = history(10);
        add_secret(&mut h, "Xk9#mQ2!vL", 0, None);
        h.push("plain note".into(), None, 1);
        assert!(h.search("Xk9", Filter::All, 10).is_empty());
        let res = h.search("passwort", Filter::All, 10);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].title, "••••••••xx");
    }

    #[test]
    fn secret_and_normal_dedupe() {
        let mut h = history(10);
        let PushOutcome::Added(id) = h.push("Xk9#mQ2!vL".into(), None, 0) else {
            panic!()
        };
        // detection switched on later: the same text becomes a secret
        assert_eq!(add_secret(&mut h, "Xk9#mQ2!vL", 1, Some(10)), id);
        assert!(h.get(id).unwrap().is_secret());
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn remove_from_app() {
        let mut h = history(10);
        h.push("a".into(), Some("KeePassXC.exe".into()), 1);
        h.push("b".into(), Some("Code.exe".into()), 2);
        h.push("c".into(), Some("keepassxc.exe".into()), 3);
        assert_eq!(h.remove_from_app("KEEPASSXC"), vec![3, 1]);
        assert_eq!(titles(&h), ["b"]);
    }

    fn img(seed: u8) -> ImageData {
        ImageData {
            width: 2,
            height: 1,
            png: Some(vec![seed; 10]),
            thumb_png: vec![seed; 4],
            hash: format!("hash{seed}"),
        }
    }

    #[test]
    fn offloaded_images_keep_preview_and_can_be_restored() {
        let mut h = history(10);
        let PushOutcome::Added(id) = h.push_image(img(1), None, 1) else {
            panic!()
        };
        assert!(h.offloaded_images().is_empty());
        assert!(h.offload_image(id));
        assert!(!h.offload_image(id));
        let e = h.get(id).unwrap().image.as_ref().unwrap();
        assert_eq!(e.png, None);
        assert_eq!(e.thumb_png, vec![1; 4]);
        assert_eq!(h.offloaded_images(), vec![id]);
        // Copying the same image again moves the entry, it stays offloaded.
        assert_eq!(h.push_image(img(1), None, 2), PushOutcome::MovedToTop(id));
        h.restore_image(id, vec![1; 10]);
        assert_eq!(h.get(id).unwrap().image.as_ref().unwrap().png, Some(vec![1; 10]));
        assert!(h.offloaded_images().is_empty());
    }

    #[test]
    fn images_dedupe_by_hash() {
        let mut h = history(10);
        let PushOutcome::Added(a) = h.push_image(img(1), None, 1) else {
            panic!()
        };
        assert_eq!(h.push_image(img(1), None, 2), PushOutcome::MovedToTop(a));
        assert!(matches!(h.push_image(img(2), None, 3), PushOutcome::Added(_)));
        // empty text must not collide with images
        assert_eq!(h.len(), 2);
        let mut big = img(3);
        big.png = Some(vec![0; 2000]);
        assert_eq!(
            h.push_image(big, None, 4),
            PushOutcome::IgnoredTooLarge { bytes: 2000 }
        );
        assert_eq!(h.get(a).unwrap().title(), "Bild 2 × 1");
        assert_eq!(h.search("bild", Filter::Images, 10).len(), 2);
    }

    #[test]
    fn files_are_recorded_and_filtered() {
        let mut h = history(10);
        h.push("C:\\a.txt".into(), None, 1);
        let PushOutcome::Added(f) = h.push_files(vec!["C:\\a.txt".into()], Some("explorer.exe".into()), 2)
        else {
            panic!()
        };
        assert_eq!(
            h.len(),
            2,
            "text and files with the same path are different entries"
        );
        assert_eq!(h.search("", Filter::Files, 10)[0].id, f);
        assert_eq!(h.push_files(vec![], None, 3), PushOutcome::IgnoredEmpty);
    }

    #[test]
    fn pinned_entries_survive_limit_and_clear() {
        let mut h = history(2);
        let PushOutcome::Added(a) = h.push("a".into(), None, 1) else {
            panic!()
        };
        assert_eq!(h.toggle_pin(a), Some(true));
        h.push("b".into(), None, 2);
        h.push("c".into(), None, 3);
        assert_eq!(titles(&h), ["c", "a"]);
        assert_eq!(h.take_evicted().len(), 1);
        assert!(h.take_evicted().is_empty());
        assert_eq!(h.search("", Filter::Pinned, 10).len(), 1);
        h.clear();
        assert_eq!(titles(&h), ["a"]);
        assert_eq!(h.toggle_pin(a), Some(false));
        let s = add_secret(&mut h, "Xk9#mQ2!vL", 5, None);
        assert_eq!(h.toggle_pin(s), None, "secrets cannot be pinned");
    }

    #[test]
    fn prune_by_age_keeps_pinned_and_secrets() {
        let mut h = history(10);
        let PushOutcome::Added(old) = h.push("old".into(), None, 1_000) else {
            panic!()
        };
        let PushOutcome::Added(pinned) = h.push("pinned".into(), None, 1_000) else {
            panic!()
        };
        h.toggle_pin(pinned);
        add_secret(&mut h, "Xk9#mQ2!vL", 1_000, None);
        h.push("new".into(), None, 9_000);
        assert_eq!(h.prune_older_than(5_000, 10_000), vec![old]);
        assert_eq!(h.len(), 3);
    }

    #[test]
    fn restore_orders_and_continues_ids() {
        let mut h = history(10);
        let mk = |id, t: &str, at| Entry {
            id,
            text: t.into(),
            kind: EntryKind::Text,
            source_app: None,
            copied_at_ms: at,
            secret: None,
            image: None,
            pinned: false,
        };
        h.restore(vec![mk(3, "x", 10), mk(7, "y", 30), mk(5, "z", 20)]);
        assert_eq!(titles(&h), ["y", "z", "x"]);
        let PushOutcome::Added(id) = h.push("new".into(), None, 40) else {
            panic!()
        };
        assert_eq!(id, 8);
    }

    #[test]
    fn search_ranks_better_matches_first() {
        let mut h = history(10);
        h.push("cargo build --release".into(), None, 1);
        h.push("a car is going".into(), None, 2);
        h.push("unrelated".into(), None, 3);
        let res: Vec<_> = h
            .search("cargo", Filter::All, 10)
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert_eq!(res, ["cargo build --release", "a car is going"]);
    }
}
