//! Encrypted history storage in SQLite.
//!
//! Every row's content (text, file paths, source app, image) is encrypted
//! with [`Cipher`]; only id, kind, time and the pin flag are stored in
//! plain form so the list can be ordered. Secrets are never passed in here.
//! `secure_delete` overwrites deleted rows on disk.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::crypto::{Cipher, KEY_LEN};
use crate::entry::{Entry, EntryKind, ImageData};

const SCHEMA_VERSION: i64 = 1;
/// Known plaintext to tell a wrong key from an empty database.
const KEY_CHECK: &[u8] = b"clipwraith-key-check";

#[derive(Serialize, Deserialize)]
struct StoredContent {
    text: String,
    source_app: Option<String>,
    image: Option<StoredImage>,
}

#[derive(Serialize, Deserialize)]
struct StoredImage {
    width: u32,
    height: u32,
    hash: String,
}

pub struct Store {
    conn: Connection,
    cipher: Cipher,
}

#[derive(Debug)]
pub enum StoreError {
    /// The database exists but cannot be read with this key.
    WrongKey,
    Other(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::WrongKey => write!(f, "Die Datenbank lässt sich mit diesem Schlüssel nicht lesen"),
            StoreError::Other(e) => write!(f, "{e}"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Other(e.to_string())
    }
}

fn aad(id: u64, column: &str) -> Vec<u8> {
    format!("entry:{id}:{column}").into_bytes()
}

impl Store {
    pub fn open(path: &Path, key: &[u8; KEY_LEN]) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        Self::init(conn, key)
    }

    pub fn open_in_memory(key: &[u8; KEY_LEN]) -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?, key)
    }

    fn init(conn: Connection, key: &[u8; KEY_LEN]) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value BLOB NOT NULL);
             CREATE TABLE IF NOT EXISTS entries (
                 id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL,
                 copied_at INTEGER NOT NULL,
                 pinned INTEGER NOT NULL DEFAULT 0,
                 content BLOB NOT NULL,
                 png BLOB,
                 thumb BLOB
             );
             CREATE TABLE IF NOT EXISTS not_secret (hash BLOB PRIMARY KEY);",
        )?;
        let store = Self {
            conn,
            cipher: Cipher::new(key),
        };
        let check: Option<Vec<u8>> = store
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'key_check'", [], |r| r.get(0))
            .optional()?;
        match check {
            Some(blob) => {
                let plain = store
                    .cipher
                    .decrypt(&blob, b"meta")
                    .map_err(|_| StoreError::WrongKey)?;
                if &**plain != KEY_CHECK {
                    return Err(StoreError::WrongKey);
                }
            }
            None => {
                let blob = store
                    .cipher
                    .encrypt(KEY_CHECK, b"meta")
                    .map_err(StoreError::Other)?;
                store.conn.execute(
                    "INSERT INTO meta (key, value) VALUES ('key_check', ?1), ('schema', ?2)",
                    params![blob, SCHEMA_VERSION.to_string().into_bytes()],
                )?;
            }
        }
        Ok(store)
    }

    /// Inserts or replaces an entry. Secret entries are refused.
    pub fn save(&self, e: &Entry) -> Result<(), StoreError> {
        if e.is_secret() {
            return Err(StoreError::Other("Secrets werden nie gespeichert".into()));
        }
        let content = StoredContent {
            text: e.text.clone(),
            source_app: e.source_app.clone(),
            image: e.image.as_ref().map(|i| StoredImage {
                width: i.width,
                height: i.height,
                hash: i.hash.clone(),
            }),
        };
        let json = zeroize::Zeroizing::new(
            serde_json::to_vec(&content).map_err(|e| StoreError::Other(e.to_string()))?,
        );
        let enc = |data: &[u8], col: &str| {
            self.cipher
                .encrypt(data, &aad(e.id, col))
                .map_err(StoreError::Other)
        };
        let content_blob = enc(&json, "content")?;
        let (png, thumb) = match &e.image {
            Some(i) => (Some(enc(&i.png, "png")?), Some(enc(&i.thumb_png, "thumb")?)),
            None => (None, None),
        };
        self.conn.execute(
            "INSERT OR REPLACE INTO entries (id, kind, copied_at, pinned, content, png, thumb)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                e.id as i64,
                e.kind.as_str(),
                e.copied_at_ms as i64,
                e.pinned,
                content_blob,
                png,
                thumb
            ],
        )?;
        Ok(())
    }

    pub fn delete(&self, ids: &[u64]) -> Result<(), StoreError> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            tx.execute("DELETE FROM entries WHERE id = ?1", params![*id as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Deletes everything that is not pinned.
    pub fn clear_unpinned(&self) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM entries WHERE pinned = 0", [])?;
        Ok(())
    }

    /// Deletes all entries and remembered "Kein Secret" hashes.
    pub fn wipe_all(&self) -> Result<(), StoreError> {
        self.conn
            .execute_batch("DELETE FROM entries; DELETE FROM not_secret; VACUUM;")?;
        Ok(())
    }

    /// Loads all entries. Rows that fail to decrypt are skipped (and
    /// counted in the second value).
    pub fn load(&self) -> Result<(Vec<Entry>, usize), StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, kind, copied_at, pinned, content, png, thumb FROM entries")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)? as u64,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)? as u64,
                r.get::<_, bool>(3)?,
                r.get::<_, Vec<u8>>(4)?,
                r.get::<_, Option<Vec<u8>>>(5)?,
                r.get::<_, Option<Vec<u8>>>(6)?,
            ))
        })?;
        let mut out = Vec::new();
        let mut broken = 0;
        for row in rows {
            let (id, kind, copied_at, pinned, content, png, thumb) = row?;
            match self.decode(
                id,
                &kind,
                copied_at,
                pinned,
                &content,
                png.as_deref(),
                thumb.as_deref(),
            ) {
                Some(e) => out.push(e),
                None => broken += 1,
            }
        }
        Ok((out, broken))
    }

    #[allow(clippy::too_many_arguments)]
    fn decode(
        &self,
        id: u64,
        kind: &str,
        copied_at: u64,
        pinned: bool,
        content: &[u8],
        png: Option<&[u8]>,
        thumb: Option<&[u8]>,
    ) -> Option<Entry> {
        let kind = EntryKind::from_str_opt(kind)?;
        let json = self.cipher.decrypt(content, &aad(id, "content")).ok()?;
        let c: StoredContent = serde_json::from_slice(&json).ok()?;
        let image = match (c.image, png, thumb) {
            (Some(meta), Some(png), Some(thumb)) => Some(ImageData {
                width: meta.width,
                height: meta.height,
                png: self.cipher.decrypt(png, &aad(id, "png")).ok()?.to_vec(),
                thumb_png: self.cipher.decrypt(thumb, &aad(id, "thumb")).ok()?.to_vec(),
                hash: meta.hash,
            }),
            (None, _, _) => None,
            _ => return None,
        };
        if kind == EntryKind::Image && image.is_none() {
            return None;
        }
        Some(Entry {
            id,
            text: c.text,
            kind,
            source_app: c.source_app,
            copied_at_ms: copied_at,
            secret: None,
            image,
            pinned,
        })
    }

    /// Remembers a "Kein Secret" text by its keyed hash.
    pub fn add_not_secret(&self, text: &str) -> Result<(), StoreError> {
        let h = self.cipher.keyed_hash(text.trim().as_bytes());
        self.conn.execute(
            "INSERT OR IGNORE INTO not_secret (hash) VALUES (?1)",
            params![h.to_vec()],
        )?;
        Ok(())
    }

    pub fn is_not_secret(&self, text: &str) -> Result<bool, StoreError> {
        let h = self.cipher.keyed_hash(text.trim().as_bytes());
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM not_secret WHERE hash = ?1",
                params![h.to_vec()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::SecretState;
    use crate::secret::SecretKind;

    fn entry(id: u64, text: &str) -> Entry {
        Entry {
            id,
            text: text.into(),
            kind: EntryKind::Text,
            source_app: Some("Code.exe".into()),
            copied_at_ms: id * 10,
            secret: None,
            image: None,
            pinned: false,
        }
    }

    #[test]
    fn save_load_delete_clear() {
        let key = [7u8; 32];
        let s = Store::open_in_memory(&key).unwrap();
        let mut pinned = entry(2, "pinned");
        pinned.pinned = true;
        let mut img = entry(3, "");
        img.kind = EntryKind::Image;
        img.image = Some(ImageData {
            width: 2,
            height: 1,
            png: vec![1, 2, 3],
            thumb_png: vec![4],
            hash: "abc".into(),
        });
        for e in [entry(1, "hello"), pinned.clone(), img.clone()] {
            s.save(&e).unwrap();
        }
        let (mut loaded, broken) = s.load().unwrap();
        loaded.sort_by_key(|e| e.id);
        assert_eq!(broken, 0);
        assert_eq!(loaded, vec![entry(1, "hello"), pinned.clone(), img.clone()]);

        s.delete(&[1]).unwrap();
        assert_eq!(s.load().unwrap().0.len(), 2);
        s.clear_unpinned().unwrap();
        assert_eq!(s.load().unwrap().0, vec![pinned]);
        s.wipe_all().unwrap();
        assert!(s.load().unwrap().0.is_empty());
    }

    #[test]
    fn content_is_not_stored_in_plain_text() {
        let dir = std::env::temp_dir().join(format!("cw-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("h.db");
        let _ = std::fs::remove_file(&path);
        {
            let s = Store::open(&path, &[9u8; 32]).unwrap();
            s.save(&entry(1, "very-unique-plaintext-marker")).unwrap();
        }
        let mut raw = std::fs::read(&path).unwrap();
        if let Ok(wal) = std::fs::read(path.with_extension("db-wal")) {
            raw.extend(wal);
        }
        let needle = b"very-unique-plaintext-marker";
        assert!(!raw.windows(needle.len()).any(|w| w == needle));
        assert!(!raw.windows(8).any(|w| w == b"Code.exe"));
        // wrong key is detected
        assert!(matches!(
            Store::open(&path, &[8u8; 32]),
            Err(StoreError::WrongKey)
        ));
        // right key works
        assert_eq!(Store::open(&path, &[9u8; 32]).unwrap().load().unwrap().0.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secrets_are_refused() {
        let s = Store::open_in_memory(&[1u8; 32]).unwrap();
        let mut e = entry(1, "Xk9#mQ2!vL");
        e.secret = Some(SecretState {
            kind: SecretKind::Password,
            masked: "x".into(),
            detected_at_ms: 0,
            expires_at_ms: None,
            kept: false,
            wiped_at_ms: None,
        });
        assert!(s.save(&e).is_err());
        assert!(s.load().unwrap().0.is_empty());
    }

    #[test]
    fn not_secret_hashes() {
        let s = Store::open_in_memory(&[1u8; 32]).unwrap();
        assert!(!s.is_not_secret("abc").unwrap());
        s.add_not_secret(" abc ").unwrap();
        s.add_not_secret("abc").unwrap();
        assert!(s.is_not_secret("abc").unwrap());
        assert!(!s.is_not_secret("abd").unwrap());
    }
}
