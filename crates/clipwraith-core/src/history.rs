//! In-memory clipboard history.

use std::collections::VecDeque;

use crate::entry::{Entry, EntryKind, EntryView};
use crate::search::{Filter, fuzzy_score};

/// Limits for the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryConfig {
    /// Maximum number of entries; the oldest entry is dropped first.
    pub max_entries: usize,
    /// Texts larger than this (in UTF-8 bytes) are not recorded.
    pub max_entry_bytes: usize,
}

impl Default for HistoryConfig {
    fn default() -> Self {
        Self {
            max_entries: 200,
            max_entry_bytes: 1024 * 1024,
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
}

impl History {
    pub fn new(config: HistoryConfig) -> Self {
        Self {
            config,
            entries: VecDeque::new(),
            next_id: 1,
        }
    }

    pub fn config(&self) -> HistoryConfig {
        self.config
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

    pub fn get(&self, id: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Size check that callers can run before copying a large buffer out of
    /// the clipboard.
    pub fn accepts_size(&self, bytes: usize) -> bool {
        bytes <= self.config.max_entry_bytes
    }

    /// Records copied text. Identical text is de-duplicated and moved to the
    /// top; its source app is updated when a new one is known.
    pub fn push(&mut self, text: String, source_app: Option<String>, now_ms: u64) -> PushOutcome {
        if text.trim().is_empty() {
            return PushOutcome::IgnoredEmpty;
        }
        if !self.accepts_size(text.len()) {
            return PushOutcome::IgnoredTooLarge { bytes: text.len() };
        }
        if let Some(pos) = self.entries.iter().position(|e| e.text == text) {
            let mut entry = self.entries.remove(pos).expect("position is valid");
            entry.copied_at_ms = now_ms;
            if source_app.is_some() {
                entry.source_app = source_app;
            }
            let id = entry.id;
            self.entries.push_front(entry);
            return PushOutcome::MovedToTop(id);
        }

        let id = self.next_id;
        self.next_id += 1;
        let kind = EntryKind::classify(&text);
        self.entries.push_front(Entry {
            id,
            text,
            kind,
            source_app,
            copied_at_ms: now_ms,
        });
        while self.entries.len() > self.config.max_entries.max(1) {
            self.entries.pop_back();
        }
        PushOutcome::Added(id)
    }

    /// Moves an entry to the top (used after pasting it). Returns false if
    /// the id is unknown.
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

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Filters and fuzzy-searches the history. An empty query keeps the
    /// newest-first order; otherwise results are ordered by score, then by
    /// recency.
    pub fn search(&self, query: &str, filter: Filter, limit: usize) -> Vec<EntryView> {
        let query = query.trim();
        let candidates = self.entries.iter().enumerate().filter(|(_, e)| filter.matches(e));
        if query.is_empty() {
            return candidates.take(limit).map(|(_, e)| e.view()).collect();
        }
        let mut scored: Vec<(i64, usize, &Entry)> = candidates
            .filter_map(|(idx, e)| fuzzy_score(query, &e.text).map(|s| (s, idx, e)))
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
