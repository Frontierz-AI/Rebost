//! Passage vectors for search by meaning: one file per document at
//! `vectors/<shelf-id>/<document-id>.vec` inside the index folder, so a
//! schema change that rebuilds the index embeds every file again too.
//!
//! A file is one JSON header line, then for each passage its key (u64), a
//! scale (f32) and `DIMS` signed bytes. Vectors are L2-normalized before
//! they are scaled to i8, so the dot product with a normalized question is
//! their cosine. A Shelf's vectors are read on first use and stay in memory.

use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::core::mutex_lock;

/// EmbeddingGemma's full width.
pub(crate) const DIMS: usize = 768;
/// Files in another format are embedded again. Change it with the embedding
/// model, its prompts, or how passages are cut.
const FORMAT: &str = "embeddinggemma-300m-qat-q8_0/768/1";
const RECORD: usize = 8 + 4 + DIMS;

#[derive(Serialize, Deserialize)]
struct Header {
    format: String,
    /// Content hash of the document the vectors were made from.
    hash: String,
    count: usize,
}

struct DocVectors {
    hash: String,
    keys: Vec<u64>,
    scales: Vec<f32>,
    values: Vec<i8>,
}

pub struct VectorStore {
    dir: PathBuf,
    /// Shelves read since launch: document id → its vectors.
    loaded: Mutex<HashMap<String, HashMap<String, DocVectors>>>,
}

/// Names a passage in the index and in its vectors by the fields that tell
/// excerpts apart when result lists are fused.
pub(crate) fn passage_key(section: Option<&str>, page_start: Option<u32>, body: &str) -> u64 {
    let mut hasher = Sha256::new();
    hasher.update(section.unwrap_or_default().as_bytes());
    hasher.update([0]);
    hasher.update(page_start.map_or(u64::MAX, u64::from).to_le_bytes());
    hasher.update(body.as_bytes());
    let digest = hasher.finalize();
    u64::from_le_bytes(digest[..8].try_into().expect("8 bytes"))
}

fn normalized(vector: &[f32]) -> Vec<f32> {
    let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    let norm = if norm > 0.0 { norm } else { 1.0 };
    vector.iter().map(|v| v / norm).collect()
}

fn quantize(vector: &[f32]) -> (f32, Vec<i8>) {
    let unit = normalized(vector);
    let peak = unit.iter().fold(0f32, |max, v| max.max(v.abs()));
    let scale = if peak > 0.0 { peak / 127.0 } else { 1.0 };
    let values = unit.iter().map(|v| (v / scale).round() as i8).collect();
    (scale, values)
}

/// The header of a whole file in this format, given its first line (with the
/// newline) and the file's length.
fn parse_header(line: &[u8], file_len: usize) -> Option<Header> {
    let header: Header = serde_json::from_slice(line.strip_suffix(b"\n")?).ok()?;
    (header.format == FORMAT && file_len == line.len() + header.count * RECORD).then_some(header)
}

fn read_header(path: &Path) -> Option<Header> {
    use std::io::{BufRead, Read};
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len() as usize;
    let mut line = Vec::new();
    std::io::BufReader::new(file)
        .take(4096)
        .read_until(b'\n', &mut line)
        .ok()?;
    parse_header(&line, len)
}

fn read_file(path: &Path) -> Option<DocVectors> {
    let bytes = std::fs::read(path).ok()?;
    let newline = bytes.iter().position(|&b| b == b'\n')?;
    let header = parse_header(&bytes[..=newline], bytes.len())?;
    let records = &bytes[newline + 1..];
    let mut doc = DocVectors {
        hash: header.hash,
        keys: Vec::with_capacity(header.count),
        scales: Vec::with_capacity(header.count),
        values: Vec::with_capacity(header.count * DIMS),
    };
    for record in records.as_chunks::<RECORD>().0 {
        doc.keys
            .push(u64::from_le_bytes(record[..8].try_into().ok()?));
        doc.scales
            .push(f32::from_le_bytes(record[8..12].try_into().ok()?));
        doc.values
            .extend(record[12..].iter().map(|&byte| byte as i8));
    }
    Some(doc)
}

fn read_shelf(dir: &Path) -> HashMap<String, DocVectors> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return HashMap::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "vec"))
        .filter_map(|path| {
            let id = path.file_stem()?.to_str()?.to_string();
            Some((id, read_file(&path)?))
        })
        .collect()
}

impl VectorStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            loaded: Mutex::new(HashMap::new()),
        }
    }

    fn with_shelf<T>(
        &self,
        shelf_id: &str,
        f: impl FnOnce(&mut HashMap<String, DocVectors>) -> T,
    ) -> T {
        let mut loaded = mutex_lock(&self.loaded);
        let shelf = loaded
            .entry(shelf_id.to_string())
            .or_insert_with(|| read_shelf(&self.dir.join(shelf_id)));
        f(shelf)
    }

    fn path(&self, shelf_id: &str, document_id: &str) -> PathBuf {
        self.dir.join(shelf_id).join(format!("{document_id}.vec"))
    }

    /// The document has vectors made from this content. Reads only the
    /// file's header, so checking a Shelf does not load it.
    pub fn is_current(&self, shelf_id: &str, document_id: &str, hash: &str) -> bool {
        if let Some(shelf) = mutex_lock(&self.loaded).get(shelf_id) {
            return shelf.get(document_id).is_some_and(|doc| doc.hash == hash);
        }
        read_header(&self.path(shelf_id, document_id)).is_some_and(|header| header.hash == hash)
    }

    /// Replace a document's vectors, given as `(passage key, vector)`.
    pub fn write(
        &self,
        shelf_id: &str,
        document_id: &str,
        hash: &str,
        passages: &[(u64, Vec<f32>)],
    ) -> Result<()> {
        let mut doc = DocVectors {
            hash: hash.to_string(),
            keys: Vec::with_capacity(passages.len()),
            scales: Vec::with_capacity(passages.len()),
            values: Vec::with_capacity(passages.len() * DIMS),
        };
        let header = Header {
            format: FORMAT.into(),
            hash: hash.into(),
            count: passages.len(),
        };
        let mut bytes = serde_json::to_vec(&header)?;
        bytes.push(b'\n');
        for (key, vector) in passages {
            ensure!(
                vector.len() == DIMS,
                "vector has {} dimensions",
                vector.len()
            );
            let (scale, values) = quantize(vector);
            bytes.extend(key.to_le_bytes());
            bytes.extend(scale.to_le_bytes());
            bytes.extend(values.iter().map(|&value| value as u8));
            doc.keys.push(*key);
            doc.scales.push(scale);
            doc.values.extend(values);
        }
        crate::paths::atomic_write(&self.path(shelf_id, document_id), bytes)?;
        if let Some(shelf) = mutex_lock(&self.loaded).get_mut(shelf_id) {
            shelf.insert(document_id.to_string(), doc);
        }
        Ok(())
    }

    pub fn remove_document(&self, document_id: &str) {
        if let Ok(shelves) = std::fs::read_dir(&self.dir) {
            for shelf in shelves.flatten() {
                let _ = std::fs::remove_file(shelf.path().join(format!("{document_id}.vec")));
            }
        }
        for shelf in mutex_lock(&self.loaded).values_mut() {
            shelf.remove(document_id);
        }
    }

    /// Forget the vectors read into memory; the next search reads them again.
    pub fn unload(&self) {
        mutex_lock(&self.loaded).clear();
    }

    pub fn remove_shelf(&self, shelf_id: &str) {
        let _ = std::fs::remove_dir_all(self.dir.join(shelf_id));
        mutex_lock(&self.loaded).remove(shelf_id);
    }

    /// The `limit` passages closest to `query`, best first, as
    /// `(document id, passage key, cosine)`.
    pub fn nearest(&self, shelf_id: &str, query: &[f32], limit: usize) -> Vec<(String, u64, f32)> {
        let query = normalized(query);
        self.with_shelf(shelf_id, |shelf| {
            let mut scored: Vec<(f32, &str, u64)> = Vec::new();
            for (id, doc) in shelf.iter() {
                for (row, values) in doc.values.as_chunks::<DIMS>().0.iter().enumerate() {
                    let dot: f32 = values
                        .iter()
                        .zip(&query)
                        .map(|(&value, q)| f32::from(value) * q)
                        .sum();
                    scored.push((dot * doc.scales[row], id, doc.keys[row]));
                }
            }
            let best_first = |a: &(f32, &str, u64), b: &(f32, &str, u64)| b.0.total_cmp(&a.0);
            if scored.len() > limit {
                scored.select_nth_unstable_by(limit, best_first);
                scored.truncate(limit);
            }
            scored.sort_by(best_first);
            scored
                .into_iter()
                .map(|(score, id, key)| (id.to_string(), key, score))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(seed: usize) -> Vec<f32> {
        (0..DIMS)
            .map(|i| (((i * 31 + seed * 17) % 97) as f32 - 48.0) / 48.0)
            .collect()
    }

    fn cosine(a: &[f32], b: &[f32]) -> f32 {
        let (a, b) = (normalized(a), normalized(b));
        a.iter().zip(&b).map(|(x, y)| x * y).sum()
    }

    #[test]
    fn vectors_round_trip_through_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = VectorStore::new(dir.path().to_path_buf());
        let passages = [(11, unit(1)), (12, unit(2))];
        store.write("s1", "d_a", "sha256:a", &passages).unwrap();
        store
            .write("s1", "d_b", "sha256:b", &[(21, unit(3))])
            .unwrap();

        let reopened = VectorStore::new(dir.path().to_path_buf());
        assert!(reopened.is_current("s1", "d_a", "sha256:a"));
        assert!(reopened.loaded.lock().unwrap().is_empty());
        let hits = reopened.nearest("s1", &unit(2), 3);
        assert_eq!((hits[0].0.as_str(), hits[0].1), ("d_a", 12));
        for (_, key, score) in &hits {
            let seed = match key {
                11 => 1,
                12 => 2,
                _ => 3,
            };
            assert!((score - cosine(&unit(2), &unit(seed))).abs() < 0.01);
        }
        assert_eq!(reopened.nearest("s1", &unit(2), 1).len(), 1);
        assert!(reopened.nearest("s2", &unit(2), 2).is_empty());
    }

    #[test]
    fn changed_or_missing_files_are_embedded_again() {
        let dir = tempfile::tempdir().unwrap();
        let store = VectorStore::new(dir.path().to_path_buf());
        assert!(!store.is_current("s1", "d_a", "sha256:a"));
        store
            .write("s1", "d_a", "sha256:a", &[(1, unit(1))])
            .unwrap();
        assert!(store.is_current("s1", "d_a", "sha256:a"));
        assert!(!store.is_current("s1", "d_a", "sha256:edited"));

        let path = dir.path().join("s1").join("d_a.vec");
        let bytes = std::fs::read(&path).unwrap();
        let newline = bytes.iter().position(|&b| b == b'\n').unwrap();
        let header = std::str::from_utf8(&bytes[..newline]).unwrap();
        let mut older = header.replace(FORMAT, "an-older-model/768/1").into_bytes();
        older.extend_from_slice(&bytes[newline..]);
        std::fs::write(&path, older).unwrap();
        let reopened = VectorStore::new(dir.path().to_path_buf());
        assert!(!reopened.is_current("s1", "d_a", "sha256:a"));
        assert!(reopened.nearest("s1", &unit(1), 1).is_empty());

        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        assert!(!VectorStore::new(dir.path().to_path_buf()).is_current("s1", "d_a", "sha256:a"));
    }

    #[test]
    fn removing_a_document_or_shelf_deletes_its_vectors() {
        let dir = tempfile::tempdir().unwrap();
        let store = VectorStore::new(dir.path().to_path_buf());
        store
            .write("s1", "d_a", "sha256:a", &[(1, unit(1))])
            .unwrap();
        store
            .write("s1", "d_b", "sha256:b", &[(2, unit(2))])
            .unwrap();
        store
            .write("s2", "d_c", "sha256:c", &[(3, unit(3))])
            .unwrap();
        assert_eq!(store.nearest("s1", &unit(1), 5).len(), 2);

        store.remove_document("d_a");
        assert!(!dir.path().join("s1").join("d_a.vec").exists());
        let left: Vec<String> = store
            .nearest("s1", &unit(1), 5)
            .into_iter()
            .map(|hit| hit.0)
            .collect();
        assert_eq!(left, ["d_b"]);

        store.remove_shelf("s2");
        assert!(!dir.path().join("s2").exists());
        assert!(store.nearest("s2", &unit(3), 5).is_empty());
        assert!(!store.is_current("s2", "d_c", "sha256:c"));
    }

    #[test]
    fn wrong_widths_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = VectorStore::new(dir.path().to_path_buf());
        assert!(store
            .write("s1", "d_a", "sha256:a", &[(1, vec![0.5; 4])])
            .is_err());
    }

    #[test]
    fn passage_keys_tell_sections_and_pages_apart() {
        let body = "Same words.";
        assert_eq!(
            passage_key(Some("A"), Some(1), body),
            passage_key(Some("A"), Some(1), body)
        );
        assert_ne!(
            passage_key(Some("A"), None, body),
            passage_key(Some("B"), None, body)
        );
        assert_ne!(
            passage_key(None, None, body),
            passage_key(None, Some(0), body)
        );
    }
}
