//! Text transformations for "paste as …" and link cleaning.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use serde::Deserialize;

/// Transformations offered in the popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transform {
    FormatJson,
    Base64Encode,
    Base64Decode,
    Upper,
    Lower,
    Trim,
}

impl Transform {
    pub fn apply(self, text: &str) -> Result<String, String> {
        match self {
            Transform::FormatJson => format_json(text),
            Transform::Base64Encode => Ok(base64_encode(text.as_bytes())),
            Transform::Base64Decode => base64_decode_text(text),
            Transform::Upper => Ok(text.to_uppercase()),
            Transform::Lower => Ok(text.to_lowercase()),
            Transform::Trim => Ok(trim_whitespace(text)),
        }
    }
}

pub fn base64_encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Decodes standard or URL-safe Base64 (with or without padding, line
/// breaks allowed) into UTF-8 text.
pub fn base64_decode_text(text: &str) -> Result<String, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD
        .decode(&compact)
        .or_else(|_| URL_SAFE.decode(&compact))
        .or_else(|_| URL_SAFE_NO_PAD.decode(compact.trim_end_matches('=')))
        .map_err(|_| "Kein gültiges Base64".to_string())?;
    String::from_utf8(bytes).map_err(|_| "Base64 enthält keinen Text".to_string())
}

/// Pretty-prints JSON with two spaces; keeps the key order.
pub fn format_json(text: &str) -> Result<String, String> {
    let value: serde_json::Value =
        serde_json::from_str(text.trim()).map_err(|e| format!("Kein gültiges JSON: {e}"))?;
    serde_json::to_string_pretty(&value).map_err(|e| e.to_string())
}

/// Trims every line, removes trailing blank lines and collapses runs of
/// spaces inside a line.
pub fn trim_whitespace(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(start, |i| i + 1);
    lines[start..end].join("\n")
}

/// Query parameters that only track clicks.
const TRACKING_PARAMS: [&str; 24] = [
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "mc_eid",
    "mc_cid",
    "igshid",
    "yclid",
    "twclid",
    "ttclid",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
    "rb_clickid",
    "s_cid",
    "ref_src",
    "si",
    "spm",
];

fn is_tracking_param(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("utm_") || TRACKING_PARAMS.contains(&lower.as_str())
}

/// Removes tracking parameters from an http(s) URL. Returns `None` if the
/// text is not a single URL or has nothing to remove.
pub fn clean_url(text: &str) -> Option<String> {
    let url = text.trim();
    if !crate::entry::is_link(url) {
        return None;
    }
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((a, f)) => (a, Some(f)),
        None => (url, None),
    };
    let (base, query) = before_fragment.split_once('?')?;
    let params: Vec<&str> = query.split('&').filter(|p| !p.is_empty()).collect();
    let kept: Vec<&str> = params
        .iter()
        .copied()
        .filter(|p| !is_tracking_param(p.split('=').next().unwrap_or("")))
        .collect();
    if kept.len() == params.len() {
        return None;
    }
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = fragment {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json() {
        assert_eq!(
            format_json(r#" {"b":1,"a":[1,2]} "#).unwrap(),
            "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2\n  ]\n}"
        );
        assert!(format_json("{nope").is_err());
    }

    #[test]
    fn base64() {
        assert_eq!(Transform::Base64Encode.apply("Grüße").unwrap(), "R3LDvMOfZQ==");
        assert_eq!(Transform::Base64Decode.apply("R3LDvMOfZQ==").unwrap(), "Grüße");
        assert_eq!(base64_decode_text("R3LDvMOfZQ").unwrap(), "Grüße");
        assert_eq!(base64_decode_text("aGVs\nbG8=").unwrap(), "hello");
        assert!(base64_decode_text("-_8").is_err()); // not UTF-8
        assert!(base64_decode_text("!!!").is_err());
    }

    #[test]
    fn case_and_trim() {
        assert_eq!(Transform::Upper.apply("straße").unwrap(), "STRASSE");
        assert_eq!(Transform::Lower.apply("ÄBC").unwrap(), "äbc");
        assert_eq!(trim_whitespace("\n\n  a   b \n\t c\n\n"), "a b\nc");
        assert_eq!(trim_whitespace("   "), "");
    }

    #[test]
    fn link_cleaning() {
        assert_eq!(
            clean_url("https://example.com/a?utm_source=x&id=5&fbclid=abc#top").as_deref(),
            Some("https://example.com/a?id=5#top")
        );
        assert_eq!(
            clean_url(" https://shop.example/p?gclid=1&UTM_Medium=m ").as_deref(),
            Some("https://shop.example/p")
        );
        assert_eq!(clean_url("https://example.com/a?id=5"), None);
        assert_eq!(clean_url("https://example.com/a"), None);
        assert_eq!(clean_url("see https://example.com/?utm_source=x"), None);
        assert_eq!(clean_url("not a url?utm_source=x"), None);
    }
}
