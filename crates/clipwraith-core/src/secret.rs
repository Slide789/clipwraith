//! Secret detection and masking.
//!
//! Detection runs in three stages, from most to least certain:
//!
//! 1. **Known formats** anywhere in the text (GitHub, AWS, Stripe, Slack,
//!    Anthropic/OpenAI and other API keys, JWTs, private keys, connection
//!    strings and `password = …` assignments).
//! 2. **Checksums** for a text that is a single value: credit cards (Luhn plus
//!    issuer prefix) and IBANs (country length plus mod 97).
//! 3. **Entropy** for a text that is a single random-looking token, with
//!    exceptions for hashes, UUIDs, words, identifiers, paths, numbers and
//!    URLs without credentials.
//!
//! Nothing in here logs or stores the text it looks at.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

/// Texts larger than this are only scanned for known formats, never for
/// checksums or entropy (a single value is never that long).
const SINGLE_VALUE_MAX_CHARS: usize = 512;

/// Kind of a detected secret. The German label is shown in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SecretKind {
    GitHubToken,
    AwsKey,
    StripeKey,
    SlackToken,
    ApiKey,
    Jwt,
    PrivateKey,
    ConnectionString,
    Password,
    CreditCard,
    Iban,
}

impl SecretKind {
    /// Type name for rows and notifications (DESIGN.md 6.2).
    pub fn label(self) -> &'static str {
        match self {
            SecretKind::GitHubToken => "GitHub-Token",
            SecretKind::AwsKey => "AWS-Key",
            SecretKind::StripeKey => "Stripe-Key",
            SecretKind::SlackToken => "Slack-Token",
            SecretKind::ApiKey => "API-Key",
            SecretKind::Jwt => "JWT",
            SecretKind::PrivateKey => "Private Key",
            SecretKind::ConnectionString => "Verbindungs-String",
            SecretKind::Password => "Passwort",
            SecretKind::CreditCard => "Kreditkarte",
            SecretKind::Iban => "IBAN",
        }
    }
}

/// Which stage found the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DetectionSource {
    /// A known token format or a private key.
    KnownFormat,
    /// Credit card or IBAN with a valid checksum.
    Checksum,
    /// Random-looking token.
    Entropy,
    /// The source app marked the content as sensitive (password managers).
    SourceApp,
}

/// Result of [`detect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub kind: SecretKind,
    pub source: DetectionSource,
    /// Masked form for display, e.g. `ghp_••••••••3f2a`. Never contains more
    /// than a known prefix and the last few characters.
    pub masked: String,
}

/// The mask character run used in every masked value.
pub const MASK: &str = "••••••••";

struct Pattern {
    kind: SecretKind,
    regex: Regex,
    /// Number of leading characters that are a public, fixed prefix and may
    /// be shown (at most 4 are shown).
    prefix_len: usize,
}

fn pattern(kind: SecretKind, re: &str, prefix_len: usize) -> Pattern {
    Pattern {
        kind,
        regex: Regex::new(re).expect("valid built-in regex"),
        prefix_len,
    }
}

/// Known formats, most specific first. Each regex matches the secret value
/// itself, so it can be masked.
static PATTERNS: LazyLock<Vec<Pattern>> = LazyLock::new(|| {
    vec![
        pattern(
            SecretKind::PrivateKey,
            r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY(?: BLOCK)?-----",
            0,
        ),
        pattern(SecretKind::GitHubToken, r"\bgithub_pat_[A-Za-z0-9_]{40,255}", 4),
        pattern(SecretKind::GitHubToken, r"\bgh[pousr]_[A-Za-z0-9]{36,251}\b", 4),
        pattern(SecretKind::AwsKey, r"\b(?:AKIA|ASIA|ABIA|ACCA)[A-Z0-9]{16}\b", 4),
        pattern(
            SecretKind::StripeKey,
            r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,247}\b",
            4,
        ),
        pattern(SecretKind::StripeKey, r"\bwhsec_[A-Za-z0-9]{24,}\b", 4),
        pattern(SecretKind::SlackToken, r"\bxox[abposre]-[A-Za-z0-9-]{10,250}", 4),
        pattern(
            SecretKind::SlackToken,
            r"https://hooks\.slack\.com/services/T[A-Za-z0-9_]+/B[A-Za-z0-9_]+/[A-Za-z0-9_]{16,}",
            0,
        ),
        pattern(SecretKind::ApiKey, r"\bsk-ant-[A-Za-z0-9_-]{20,}", 4),
        pattern(
            SecretKind::ApiKey,
            r"\bsk-(?:proj-|svcacct-|admin-)?[A-Za-z0-9_-]{20,}",
            3,
        ),
        pattern(SecretKind::ApiKey, r"\bAIza[0-9A-Za-z_-]{35}\b", 4),
        pattern(SecretKind::ApiKey, r"\bglpat-[A-Za-z0-9_-]{20,}", 4),
        pattern(SecretKind::ApiKey, r"\bnpm_[A-Za-z0-9]{36}\b", 4),
        pattern(SecretKind::ApiKey, r"\bhf_[A-Za-z0-9]{30,}\b", 3),
        pattern(
            SecretKind::ApiKey,
            r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{16,}",
            3,
        ),
        pattern(
            SecretKind::Jwt,
            r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
            3,
        ),
        // scheme://user:password@host (password must not be empty)
        pattern(
            SecretKind::ConnectionString,
            r"\b[a-zA-Z][a-zA-Z0-9+.-]{1,30}://[^\s:/@]+:[^\s/@]+@[^\s/@]+",
            0,
        ),
    ]
});

/// `Password=…` inside an ADO/ODBC style connection string.
static ADO_PASSWORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|;)\s*(?:password|pwd)\s*=\s*([^;\s][^;]*)").expect("valid regex"));
static ADO_HOST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|;)\s*(?:server|data source|host|address|addr)\s*=").expect("valid regex")
});

/// `api_key = "…"`, `PASSWORD: …`, `export GITHUB_TOKEN=…` and similar.
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b([a-z0-9_.-]*(?:api[_.-]?key|apikey|secret|token|passwor[dt]|passwd|pwd|access[_.-]?key|private[_.-]?key|client[_.-]?secret))[a-z0-9_.-]*["']?\s*[:=]\s*["']?([^\s"',;]{8,})"#,
    )
    .expect("valid regex")
});

/// Detects a secret in copied text. Returns `None` for ordinary text.
pub fn detect(text: &str) -> Option<Detection> {
    detect_known_format(text).or_else(|| single_value(text).and_then(detect_single_value))
}

/// Builds the detection for content that the source app marked as sensitive
/// (`CanIncludeInClipboardHistory = 0` etc.). Known formats still win so the
/// label is as precise as possible.
pub fn detect_marked_sensitive(text: &str) -> Detection {
    detect(text).unwrap_or_else(|| Detection {
        kind: SecretKind::Password,
        source: DetectionSource::SourceApp,
        masked: mask_tail(text.trim(), 0, 2),
    })
}

fn detect_known_format(text: &str) -> Option<Detection> {
    for p in PATTERNS.iter() {
        if let Some(m) = p.regex.find(text) {
            let masked = if p.kind == SecretKind::PrivateKey {
                MASK.to_string()
            } else if p.kind == SecretKind::ConnectionString || p.prefix_len == 0 {
                mask_tail(m.as_str(), 0, 0)
            } else {
                mask_tail(m.as_str(), p.prefix_len, 4)
            };
            return Some(Detection {
                kind: p.kind,
                source: DetectionSource::KnownFormat,
                masked,
            });
        }
    }
    if ADO_HOST.is_match(text) {
        if let Some(c) = ADO_PASSWORD.captures(text) {
            let value = c.get(1).map_or("", |m| m.as_str()).trim();
            if !value.is_empty() {
                return Some(Detection {
                    kind: SecretKind::ConnectionString,
                    source: DetectionSource::KnownFormat,
                    masked: MASK.to_string(),
                });
            }
        }
    }
    for c in ASSIGNMENT.captures_iter(text) {
        let key = c.get(1).map_or("", |m| m.as_str()).to_ascii_lowercase();
        let value = c.get(2).map_or("", |m| m.as_str());
        if !looks_like_literal_secret(value) {
            continue;
        }
        let kind = if key.contains("pass") || key.contains("pwd") {
            SecretKind::Password
        } else {
            SecretKind::ApiKey
        };
        return Some(Detection {
            kind,
            source: DetectionSource::KnownFormat,
            masked: mask_tail(value, 0, 2),
        });
    }
    None
}

/// A value on the right side of `key = value` that is a literal secret and
/// not code (`getPassword()`), a variable (`$TOKEN`, `${{ secrets.X }}`), a
/// placeholder (`<your-token>`, `xxxxxxxx`) or a plain word.
fn looks_like_literal_secret(value: &str) -> bool {
    if value.chars().count() < 8 {
        return false;
    }
    if value.contains(['(', ')', '$', '{', '}', '<', '>', '[', ']', '%']) {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    const PLACEHOLDERS: [&str; 12] = [
        "changeme",
        "password",
        "example",
        "placeholder",
        "your",
        "xxxx",
        "****",
        "redacted",
        "dummy",
        "secret",
        "token",
        "env.",
    ];
    if PLACEHOLDERS.iter().any(|p| lower.contains(p)) {
        return false;
    }
    if matches!(lower.as_str(), "true" | "false" | "null" | "none" | "undefined") {
        return false;
    }
    let classes = char_classes(value);
    // Plain words and dotted identifiers (`config.secret_key`) are no secrets.
    classes.count() >= 2 && !is_identifier(value)
}

/// The trimmed text if it is one value: a single line, no inner whitespace
/// except the spacing used by card numbers and IBANs.
fn single_value(text: &str) -> Option<&str> {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > SINGLE_VALUE_MAX_CHARS || t.contains(['\n', '\r', '\t']) {
        return None;
    }
    Some(t)
}

fn detect_single_value(value: &str) -> Option<Detection> {
    if let Some(d) = detect_credit_card(value).or_else(|| detect_iban(value)) {
        return Some(d);
    }
    if value.contains(' ') {
        return None;
    }
    if looks_random(value) {
        return Some(Detection {
            kind: SecretKind::Password,
            source: DetectionSource::Entropy,
            masked: mask_tail(value, 0, 2),
        });
    }
    None
}

// ---------------------------------------------------------------------------
// Stage 2: checksums

/// Credit card number: 13–19 digits, optionally grouped by single spaces or
/// dashes, a known issuer prefix and a valid Luhn checksum.
pub fn is_credit_card(value: &str) -> bool {
    if !value.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == '-') {
        return false;
    }
    if value.contains("  ") || value.contains("--") || value.starts_with(['-', ' ']) {
        return false;
    }
    let digits: Vec<u8> = value
        .bytes()
        .filter(u8::is_ascii_digit)
        .map(|b| b - b'0')
        .collect();
    if !(13..=19).contains(&digits.len()) {
        return false;
    }
    if digits.iter().all(|&d| d == digits[0]) {
        return false;
    }
    has_issuer_prefix(&digits) && luhn_valid(&digits)
}

fn has_issuer_prefix(d: &[u8]) -> bool {
    let n = |len: usize| d[..len].iter().fold(0u32, |acc, &x| acc * 10 + u32::from(x));
    let len = d.len();
    match d[0] {
        4 => matches!(len, 13 | 16 | 19),                // Visa
        5 => (51..=55).contains(&n(2)) && len == 16,     // Mastercard
        2 => (2221..=2720).contains(&n(4)) && len == 16, // Mastercard 2-series
        3 => match n(2) {
            34 | 37 => len == 15,                                            // Amex
            36 | 38 | 39 => (14..=19).contains(&len),                        // Diners
            30 => (300..=305).contains(&n(3)) && (14..=19).contains(&len),   // Diners
            35 => (3528..=3589).contains(&n(4)) && (16..=19).contains(&len), // JCB
            _ => false,
        },
        6 => {
            (n(4) == 6011 || n(2) == 65 || (644..=649).contains(&n(3)) || n(2) == 62)
                && (16..=19).contains(&len)
        } // Discover, UnionPay
        _ => false,
    }
}

/// Luhn (mod 10) checksum over a digit sequence.
pub fn luhn_valid(digits: &[u8]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, &d)| {
            let d = u32::from(d);
            if i % 2 == 1 {
                let x = d * 2;
                if x > 9 { x - 9 } else { x }
            } else {
                d
            }
        })
        .sum();
    sum % 10 == 0
}

fn detect_credit_card(value: &str) -> Option<Detection> {
    if !is_credit_card(value) {
        return None;
    }
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    Some(Detection {
        kind: SecretKind::CreditCard,
        source: DetectionSource::Checksum,
        masked: mask_tail(&digits, 0, 4),
    })
}

/// IBAN lengths by country (SEPA and other common countries).
const IBAN_LENGTHS: [(&str, usize); 54] = [
    ("AD", 24),
    ("AE", 23),
    ("AL", 28),
    ("AT", 20),
    ("BA", 20),
    ("BE", 16),
    ("BG", 22),
    ("BH", 22),
    ("BR", 29),
    ("CH", 21),
    ("CY", 28),
    ("CZ", 24),
    ("DE", 22),
    ("DK", 18),
    ("EE", 20),
    ("EG", 29),
    ("ES", 24),
    ("FI", 18),
    ("FO", 18),
    ("FR", 27),
    ("GB", 22),
    ("GI", 23),
    ("GL", 18),
    ("GR", 27),
    ("HR", 21),
    ("HU", 28),
    ("IE", 22),
    ("IL", 23),
    ("IS", 26),
    ("IT", 27),
    ("KW", 30),
    ("KZ", 20),
    ("LB", 28),
    ("LI", 21),
    ("LT", 20),
    ("LU", 20),
    ("LV", 21),
    ("MC", 27),
    ("MD", 24),
    ("ME", 22),
    ("MK", 19),
    ("MT", 31),
    ("NL", 18),
    ("NO", 15),
    ("PL", 28),
    ("PT", 25),
    ("QA", 29),
    ("RO", 24),
    ("RS", 22),
    ("SA", 24),
    ("SE", 24),
    ("SI", 19),
    ("SK", 24),
    ("TR", 26),
];

/// IBAN with known country length and a valid ISO 7064 mod-97 checksum.
/// Single spaces between groups are allowed.
pub fn is_iban(value: &str) -> bool {
    if value.contains("  ") {
        return false;
    }
    let compact: String = value.chars().filter(|&c| c != ' ').collect();
    let bytes = compact.as_bytes();
    if bytes.len() < 15 || bytes.len() > 34 || !compact.is_ascii() {
        return false;
    }
    let country = &compact[..2];
    if !bytes[..2].iter().all(u8::is_ascii_uppercase) || !bytes[2..4].iter().all(u8::is_ascii_digit) {
        return false;
    }
    if !bytes[4..]
        .iter()
        .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
    {
        return false;
    }
    match IBAN_LENGTHS.iter().find(|(c, _)| *c == country) {
        Some(&(_, len)) if len != bytes.len() => return false,
        Some(_) => {}
        None => return false,
    }
    // Move the first four characters to the end, letters become 10..35.
    let mut remainder: u32 = 0;
    for &b in bytes[4..].iter().chain(&bytes[..4]) {
        let v = if b.is_ascii_digit() {
            u32::from(b - b'0')
        } else {
            u32::from(b - b'A') + 10
        };
        remainder = if v >= 10 {
            (remainder * 100 + v) % 97
        } else {
            (remainder * 10 + v) % 97
        };
    }
    remainder == 1
}

fn detect_iban(value: &str) -> Option<Detection> {
    if !is_iban(value) {
        return None;
    }
    let compact: String = value.chars().filter(|&c| c != ' ').collect();
    Some(Detection {
        kind: SecretKind::Iban,
        source: DetectionSource::Checksum,
        masked: mask_tail(&compact, 2, 4),
    })
}

// ---------------------------------------------------------------------------
// Stage 3: entropy

#[derive(Debug, Default, Clone, Copy)]
struct Classes {
    lower: bool,
    upper: bool,
    digit: bool,
    symbol: bool,
}

impl Classes {
    fn count(self) -> usize {
        [self.lower, self.upper, self.digit, self.symbol]
            .iter()
            .filter(|&&b| b)
            .count()
    }
}

fn char_classes(s: &str) -> Classes {
    let mut c = Classes::default();
    for ch in s.chars() {
        if ch.is_lowercase() {
            c.lower = true;
        } else if ch.is_uppercase() {
            c.upper = true;
        } else if ch.is_ascii_digit() {
            c.digit = true;
        } else {
            c.symbol = true;
        }
    }
    c
}

fn class_of(ch: char) -> u8 {
    if ch.is_lowercase() {
        0
    } else if ch.is_uppercase() {
        1
    } else if ch.is_ascii_digit() {
        2
    } else {
        3
    }
}

/// Shannon entropy in bits per character.
pub fn shannon_entropy(s: &str) -> f64 {
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty() {
        return 0.0;
    }
    let mut counts = std::collections::HashMap::new();
    for &c in &chars {
        *counts.entry(c).or_insert(0usize) += 1;
    }
    let n = chars.len() as f64;
    counts
        .values()
        .map(|&k| {
            let p = k as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// Share of neighbouring characters that switch class (lower, upper, digit,
/// symbol). Random strings switch often, words and identifiers rarely.
fn class_switch_ratio(s: &str) -> f64 {
    let classes: Vec<u8> = s.chars().map(class_of).collect();
    if classes.len() < 2 {
        return 0.0;
    }
    let switches = classes.windows(2).filter(|w| w[0] != w[1]).count();
    switches as f64 / (classes.len() - 1) as f64
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5 && parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12]) && parts.iter().all(|p| is_hex(p))
}

/// Letters only, or letters/digits joined by `_ - .` where every part is a
/// word-ish segment (`snake_case`, `kebab-case`, `config.value`, `camelCase`).
fn is_identifier(s: &str) -> bool {
    if s.chars().all(char::is_alphabetic) {
        return true;
    }
    if !s
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return false;
    }
    s.split(['_', '-', '.']).all(|part| {
        part.is_empty()
            || part.chars().all(char::is_alphabetic)
            || part.chars().all(|c| c.is_ascii_digit())
            || (part.chars().filter(char::is_ascii_digit).count() <= 2 && class_switch_ratio(part) < 0.3)
    })
}

fn looks_like_path(s: &str) -> bool {
    s.starts_with('/')
        || s.starts_with("./")
        || s.starts_with("../")
        || s.starts_with("~/")
        || s.starts_with("\\\\")
        || s.contains('\\')
        || (s.len() > 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic())
}

fn looks_like_url_or_address(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    if lower.contains("://") || lower.starts_with("www.") || lower.starts_with("mailto:") {
        return true;
    }
    // e-mail address
    if let Some((local, domain)) = s.split_once('@') {
        if !local.is_empty() && domain.contains('.') && !domain.contains('@') {
            return true;
        }
    }
    // domain name like example.com or sub.example.co.uk
    let labels: Vec<&str> = lower.split('.').collect();
    labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Numbers, dates, times, version strings, phone numbers.
fn looks_numeric(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | '-' | '/' | '+' | '(' | ')' | 'v' | 'V'))
}

/// Database object ids such as `cus_9fK2LmQx7Z` or `msg_01AbCd`: a short
/// lowercase word, an underscore and a letters/digits body. Real keys with
/// such a prefix are caught by the known formats first.
fn is_prefixed_object_id(s: &str) -> bool {
    let Some((prefix, body)) = s.split_once('_') else {
        return false;
    };
    (2..=12).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_lowercase())
        && !body.is_empty()
        && body.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Entropy heuristic for a single token without whitespace.
pub fn looks_random(token: &str) -> bool {
    let len = token.chars().count();
    if !(8..=SINGLE_VALUE_MAX_CHARS).contains(&len) {
        return false;
    }
    if token.chars().any(char::is_whitespace) || !token.is_ascii() {
        return false;
    }
    // Git commit hashes (short and full), SHA-256 digests, UUIDs.
    if is_hex(token) && matches!(len, 7..=12 | 40 | 64) {
        return false;
    }
    if is_uuid(token) {
        return false;
    }
    if is_prefixed_object_id(token) {
        return false;
    }
    if looks_numeric(token)
        || looks_like_path(token)
        || looks_like_url_or_address(token)
        || is_identifier(token)
    {
        return false;
    }
    let classes = char_classes(token);
    let entropy = shannon_entropy(token);
    let switches = class_switch_ratio(token);
    if len < 16 {
        // Password-like: at least three character classes incl. a symbol or
        // all of lower/upper/digit mixed, and not a word with a number on it.
        classes.count() >= 3 && entropy >= 2.75 && switches >= 0.2 && (classes.symbol || switches >= 0.5)
    } else if len < 32 {
        classes.count() >= 2 && entropy >= 3.5 && switches >= 0.3
    } else {
        classes.count() >= 2 && entropy >= 3.7 && switches >= 0.25
    }
}

// ---------------------------------------------------------------------------
// Masking

/// Masks a value: shows at most `prefix` leading characters (capped at 4) and
/// `tail` trailing characters, with [`MASK`] in between. Short values show
/// less so that at least 8 characters always stay hidden.
pub fn mask_tail(value: &str, prefix: usize, tail: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    let len = chars.len();
    let mut prefix = prefix.min(4);
    let mut tail = tail;
    while prefix + tail > 0 && len < prefix + tail + 8 {
        if tail > 0 {
            tail -= 1;
        } else {
            prefix -= 1;
        }
    }
    let mut out: String = chars[..prefix].iter().collect();
    out.push_str(MASK);
    out.extend(&chars[len - tail..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str) -> Option<SecretKind> {
        detect(text).map(|d| d.kind)
    }

    // Test values are assembled at runtime so that secret scanners on
    // GitHub do not flag this file. None of them is a real credential.
    fn rep(s: &str, n: usize) -> String {
        s.repeat(n)
    }

    #[test]
    fn github_tokens() {
        let classic = format!("ghp_{}", rep("aB3x", 9));
        assert_eq!(kind(&classic), Some(SecretKind::GitHubToken));
        assert_eq!(
            kind(&format!("gho_{}", rep("Zz91", 9))),
            Some(SecretKind::GitHubToken)
        );
        let fine = format!("github_pat_11ABCDEFG0{}", rep("xY7_", 18));
        assert_eq!(kind(&fine), Some(SecretKind::GitHubToken));
        // inside other text
        assert_eq!(
            kind(&format!("export GH_TOKEN={classic}\n")),
            Some(SecretKind::GitHubToken)
        );
        let d = detect(&classic).unwrap();
        assert_eq!(d.masked, format!("ghp_{MASK}aB3x"));
        // too short is no token
        assert_eq!(kind("ghp_abc"), None);
    }

    #[test]
    fn aws_stripe_slack() {
        assert_eq!(
            kind(&format!("AKIA{}", "IOSFODNN7EXAMPLE")),
            Some(SecretKind::AwsKey)
        );
        assert_eq!(
            kind(&format!("sk_live_{}", rep("4eC39H", 4))),
            Some(SecretKind::StripeKey)
        );
        assert_eq!(
            kind(&format!("rk_test_{}", rep("abC1", 5))),
            Some(SecretKind::StripeKey)
        );
        // publishable keys are public
        assert_eq!(kind(&format!("pk_live_{}", rep("4eC39H", 4))), None);
        assert_eq!(
            kind(&format!("xoxb-{}-{}", "123456789012", rep("aB1", 8))),
            Some(SecretKind::SlackToken)
        );
        let aws = detect(&format!("AKIA{}", "IOSFODNN7EXAMPLE")).unwrap();
        assert_eq!(aws.masked, format!("AKIA{MASK}MPLE"));
    }

    #[test]
    fn ai_and_other_api_keys() {
        assert_eq!(
            kind(&format!("sk-ant-api03-{}", rep("Ab_9-", 12))),
            Some(SecretKind::ApiKey)
        );
        assert_eq!(
            kind(&format!("sk-proj-{}", rep("Qw3rT", 10))),
            Some(SecretKind::ApiKey)
        );
        assert_eq!(
            kind(&format!("AIza{}", rep("SyA1b2C", 5))),
            Some(SecretKind::ApiKey)
        );
        assert_eq!(
            kind(&format!("glpat-{}", rep("x1Y2z", 4))),
            Some(SecretKind::ApiKey)
        );
        // "sk-" in normal words is no key
        assert_eq!(kind("ask-me-anything is a format"), None);
        assert_eq!(kind("task-management"), None);
    }

    #[test]
    fn jwt() {
        let jwt = format!(
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.{}",
            "dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"
        );
        assert_eq!(kind(&jwt), Some(SecretKind::Jwt));
        assert_eq!(detect(&jwt).unwrap().masked, format!("eyJ{MASK}sR8U"));
    }

    #[test]
    fn private_keys() {
        for header in [
            "RSA PRIVATE KEY",
            "PRIVATE KEY",
            "OPENSSH PRIVATE KEY",
            "EC PRIVATE KEY",
            "ENCRYPTED PRIVATE KEY",
        ] {
            let pem = format!("-----BEGIN {header}-----\nMIIEow==\n-----END {header}-----");
            assert_eq!(kind(&pem), Some(SecretKind::PrivateKey), "{header}");
        }
        assert_eq!(
            kind("-----BEGIN PGP PRIVATE KEY BLOCK-----"),
            Some(SecretKind::PrivateKey)
        );
        assert_eq!(
            kind("-----BEGIN PUBLIC KEY-----\nMIIB\n-----END PUBLIC KEY-----"),
            None
        );
        assert_eq!(kind("-----BEGIN CERTIFICATE-----"), None);
        assert_eq!(detect("-----BEGIN PRIVATE KEY-----").unwrap().masked, MASK);
    }

    #[test]
    fn connection_strings() {
        assert_eq!(
            kind("postgres://admin:S3cr3t!@db.example.com:5432/app"),
            Some(SecretKind::ConnectionString)
        );
        assert_eq!(
            kind("mongodb+srv://user:pa55word@cluster0.mongodb.net/test"),
            Some(SecretKind::ConnectionString)
        );
        assert_eq!(
            kind("Server=tcp:db.example.com;Database=app;User Id=sa;Password=Xy7!pQ2z;"),
            Some(SecretKind::ConnectionString)
        );
        // no password: not a secret
        assert_eq!(kind("postgres://db.example.com:5432/app"), None);
        assert_eq!(kind("https://user@example.com/repo.git"), None);
        assert_eq!(kind("Server=db;Database=app;Integrated Security=true"), None);
        // masked without any part of the password
        let m = detect("redis://default:hunter2hunter2@cache:6379")
            .unwrap()
            .masked;
        assert!(!m.contains("hunter"));
    }

    #[test]
    fn assignments() {
        assert_eq!(kind("DB_PASSWORD=Xk9#mQ2!vL"), Some(SecretKind::Password));
        assert_eq!(kind("api_key: \"a8F3kL9qZ2xP\""), Some(SecretKind::ApiKey));
        assert_eq!(kind("CLIENT_SECRET='Zx81-PqLm-77aa'"), Some(SecretKind::ApiKey));
        // code, variables and placeholders are fine
        assert_eq!(kind("password = getPassword()"), None);
        assert_eq!(kind("token: ${{ secrets.GITHUB_TOKEN }}"), None);
        assert_eq!(kind("API_KEY=$API_KEY"), None);
        assert_eq!(kind("password=changeme123"), None);
        assert_eq!(kind("api_key = <your-api-key-here>"), None);
        assert_eq!(kind("secret = config.secret_value"), None);
        assert_eq!(kind("Bitte das Passwort: eingeben"), None);
        assert_eq!(kind("author = Slide789xyz"), None);
    }

    #[test]
    fn credit_cards() {
        for n in [
            "4111111111111111",
            "4111 1111 1111 1111",
            "5555-5555-5555-4444",
            "378282246310005",
            "6011111111111117",
        ] {
            assert_eq!(kind(n), Some(SecretKind::CreditCard), "{n}");
        }
        // wrong checksum, unknown prefix, too short, odd grouping
        for n in [
            "4111111111111112",
            "9111111111111111",
            "411111111111",
            "4111  1111 1111 1111",
            "1234567890123456",
        ] {
            assert_eq!(kind(n), None, "{n}");
        }
        assert_eq!(
            detect("4111 1111 1111 1111").unwrap().masked,
            format!("{MASK}1111")
        );
        // part of a sentence: not a single value
        assert_eq!(kind("Bestellung 4111111111111111 versendet"), None);
    }

    #[test]
    fn luhn() {
        assert!(luhn_valid(&[7, 9, 9, 2, 7, 3, 9, 8, 7, 1, 3]));
        assert!(!luhn_valid(&[7, 9, 9, 2, 7, 3, 9, 8, 7, 1, 4]));
    }

    #[test]
    fn ibans() {
        for iban in [
            "DE89370400440532013000",
            "DE89 3704 0044 0532 0130 00",
            "GB82WEST12345698765432",
            "AT611904300234573201",
            "CH9300762011623852957",
        ] {
            assert_eq!(kind(iban), Some(SecretKind::Iban), "{iban}");
        }
        for iban in [
            "DE89370400440532013001",
            "DE8937040044053201300",
            "XX89370400440532013000",
            "de89370400440532013000",
        ] {
            assert_eq!(kind(iban), None, "{iban}");
        }
        assert_eq!(
            detect("DE89370400440532013000").unwrap().masked,
            format!("DE{MASK}3000")
        );
    }

    #[test]
    fn random_tokens_are_secrets() {
        for t in [
            "Xk9#mQ2!vL",
            "p@55W0rd!x",
            "9f8Kq2LmZx7Vb3Np",
            "aZ3kL9qX2mP8vB7nR4tY6wQ1",
            "d2hhdGV2ZXIgaGFwcGVucyBpbiB2ZWdhcw7Kq",
            "7Hk2-pQ9z_Lm4xV8",
        ] {
            assert_eq!(kind(t), Some(SecretKind::Password), "{t}");
            assert_eq!(detect(t).unwrap().source, DetectionSource::Entropy);
        }
        assert_eq!(detect("Xk9#mQ2!vL").unwrap().masked, format!("{MASK}vL"));
    }

    #[test]
    fn ordinary_text_is_not_a_secret() {
        for t in [
            "Hallo Welt",
            "Bis morgen, viele Grüße!",
            "getElementById",
            "parseHTML5Document",
            "MAX_ENTRY_BYTES",
            "my-feature-branch",
            "feat/milestone-2",
            "config.secret_value",
            "a3f9c21",
            "a3f9c21e8b7d6f5e4d3c2b1a0f9e8d7c6b5a4f3e",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "550e8400-e29b-41d4-a716-446655440000",
            "https://example.com/path?q=1&utm_source=x",
            "www.example.com",
            "anna.schmidt@example.de",
            "C:\\Users\\Slide\\Documents\\notes.txt",
            "/usr/local/bin/cargo",
            "./src/lib/Row.svelte",
            "2026-12-18",
            "12:45:00",
            "+49 (30) 123456",
            "1.85.0",
            "v2.13.1",
            "README.md",
            "example.co.uk",
            "Version2Beta",
            "Windows11",
            "cus_9fK2LmQx7Z",
            "msg_01AbCdEf23",
            "",
            "        ",
            "fn main() { println!(\"hi\"); }",
        ] {
            assert_eq!(kind(t), None, "{t:?} -> {:?}", detect(t));
        }
    }

    #[test]
    fn marked_sensitive_falls_back_to_password() {
        let d = detect_marked_sensitive("Sommer2026");
        assert_eq!(d.kind, SecretKind::Password);
        assert_eq!(d.source, DetectionSource::SourceApp);
        assert_eq!(d.masked, format!("{MASK}26"));
        let gh = detect_marked_sensitive(&format!("ghp_{}", rep("aB3x", 9)));
        assert_eq!(gh.kind, SecretKind::GitHubToken);
    }

    #[test]
    fn masking_never_reveals_short_values() {
        assert_eq!(mask_tail("abc", 4, 4), MASK);
        assert_eq!(mask_tail("abcdefghij", 0, 4), format!("{MASK}ij"));
        assert_eq!(mask_tail("abcdefghijkl", 4, 4), format!("abcd{MASK}"));
        assert_eq!(mask_tail("abcdefghijklmnop", 4, 4), format!("abcd{MASK}mnop"));
        assert_eq!(mask_tail("ä€😀äöüßxyzzz", 0, 2), format!("{MASK}zz"));
    }

    #[test]
    fn labels() {
        assert_eq!(SecretKind::GitHubToken.label(), "GitHub-Token");
        assert_eq!(SecretKind::Iban.label(), "IBAN");
    }

    #[test]
    fn huge_text_is_only_scanned_for_known_formats() {
        let big = "x".repeat(100_000);
        assert_eq!(kind(&big), None);
        let with_key = format!("{big} AKIAIOSFODNN7EXAMPLE");
        assert_eq!(kind(&with_key), Some(SecretKind::AwsKey));
    }
}
