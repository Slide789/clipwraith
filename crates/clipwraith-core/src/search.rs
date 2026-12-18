//! Filters and a small fuzzy matcher for the popup search.

use serde::Deserialize;

use crate::entry::{Entry, EntryKind};

/// Only the first characters of an entry are searched, so typing stays fast
/// even with very long entries.
pub const SEARCH_WINDOW_CHARS: usize = 4096;

/// Filter chips in the popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Filter {
    #[default]
    All,
    Text,
    Links,
    Images,
    Files,
    Pinned,
}

impl Filter {
    pub fn matches(self, entry: &Entry) -> bool {
        match self {
            Filter::All => true,
            Filter::Text => entry.kind == EntryKind::Text,
            Filter::Links => entry.kind == EntryKind::Link,
            Filter::Images => entry.kind == EntryKind::Image,
            Filter::Files => entry.kind == EntryKind::Files,
            Filter::Pinned => entry.pinned,
        }
    }
}

/// Scores `haystack` against `query`. Every whitespace-separated word of the
/// query must match (case-insensitive), either as a substring or as a
/// subsequence. Returns `None` if any word does not match. Higher is better.
pub fn fuzzy_score(query: &str, haystack: &str) -> Option<i64> {
    let hay: Vec<char> = haystack
        .chars()
        .take(SEARCH_WINDOW_CHARS)
        .flat_map(char::to_lowercase)
        .collect();
    let mut total = 0i64;
    let mut words = 0;
    for word in query.split_whitespace() {
        let needle: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
        total += score_word(&needle, &hay)?;
        words += 1;
    }
    if words == 0 { Some(0) } else { Some(total) }
}

fn is_boundary(hay: &[char], idx: usize) -> bool {
    idx == 0 || !hay[idx - 1].is_alphanumeric()
}

fn score_word(needle: &[char], hay: &[char]) -> Option<i64> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > hay.len() {
        return None;
    }
    // 1. Substring match: best case.
    if let Some(pos) = find_substring(needle, hay) {
        let mut score = 1000 + 10 * needle.len() as i64;
        if pos == 0 {
            score += 200;
        } else if is_boundary(hay, pos) {
            score += 100;
        }
        score -= (pos as i64).min(100);
        return Some(score);
    }
    // 2. Greedy subsequence match with bonuses for runs and word starts.
    let mut score = 0i64;
    let mut hay_idx = 0;
    let mut prev: Option<usize> = None;
    for &nc in needle {
        let found = (hay_idx..hay.len()).find(|&i| hay[i] == nc)?;
        score += 10;
        if is_boundary(hay, found) {
            score += 8;
        }
        match prev {
            Some(p) if found == p + 1 => score += 15,
            Some(p) => score -= ((found - p - 1) as i64).min(20),
            None => score -= (found as i64).min(30),
        }
        prev = Some(found);
        hay_idx = found + 1;
    }
    Some(score)
}

fn find_substring(needle: &[char], hay: &[char]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(fuzzy_score("", "abc"), Some(0));
        assert_eq!(fuzzy_score("   ", ""), Some(0));
    }

    #[test]
    fn case_insensitive_and_unicode() {
        assert!(fuzzy_score("GRÜSSE", "viele grüße").is_none());
        assert!(fuzzy_score("GRÜ", "viele grüße").is_some());
        assert!(fuzzy_score("Hello", "hello world").is_some());
    }

    #[test]
    fn no_match_returns_none() {
        assert_eq!(fuzzy_score("xyz", "hello"), None);
        assert_eq!(fuzzy_score("hello!", "hello"), None);
    }

    #[test]
    fn substring_beats_subsequence() {
        let sub = fuzzy_score("tauri", "npm run tauri dev").unwrap();
        let seq = fuzzy_score("tauri", "the autumn rain is").unwrap();
        assert!(sub > seq, "{sub} vs {seq}");
    }

    #[test]
    fn prefix_and_word_start_rank_higher() {
        let prefix = fuzzy_score("git", "git status").unwrap();
        let word = fuzzy_score("git", "run git status").unwrap();
        let inner = fuzzy_score("git", "digit").unwrap();
        assert!(prefix > word && word > inner, "{prefix} {word} {inner}");
    }

    #[test]
    fn all_words_must_match() {
        assert!(fuzzy_score("npm dev", "npm run tauri dev").is_some());
        assert!(fuzzy_score("npm build", "npm run tauri dev").is_none());
    }

    #[test]
    fn subsequence_prefers_tight_matches() {
        let tight = fuzzy_score("cfg", "config file").unwrap();
        let loose = fuzzy_score("cfg", "c and some text then f and later g").unwrap();
        assert!(tight > loose);
    }

    #[test]
    fn only_window_is_searched() {
        let mut hay = "a".repeat(SEARCH_WINDOW_CHARS);
        hay.push_str("needle");
        assert_eq!(fuzzy_score("needle", &hay), None);
    }
}
