use crate::config::atomic_write_string;
use crate::models::{Note, NoteColor};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ECHO_TTL: Duration = Duration::from_secs(10);

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn serialize_note_markdown(note: &Note) -> String {
    let id_q = serde_json::to_string(&note.id).unwrap_or_else(|_| "\"\"".to_string());
    let color_q = serde_json::to_string(note.color.as_str()).unwrap_or_else(|_| "\"yellow\"".to_string());
    let created_q = serde_json::to_string(&note.created_at.to_rfc3339()).unwrap_or_default();
    let updated_q = serde_json::to_string(&note.updated_at.to_rfc3339()).unwrap_or_default();

    let mut out = String::with_capacity(note.content.len() + 256);
    out.push_str("---\n");
    out.push_str(&format!("id: {id_q}\n"));
    out.push_str(&format!("color: {color_q}\n"));
    out.push_str(&format!("created_at: {created_q}\n"));
    out.push_str(&format!("updated_at: {updated_q}\n"));
    out.push_str(&format!("pinned: {}\n", note.pinned));
    if let Some(ref apple_id) = note.apple_note_id {
        if let Ok(q) = serde_json::to_string(apple_id) {
            out.push_str(&format!("apple_note_id: {q}\n"));
        }
    }
    if let Some(synced_at) = note.apple_note_synced_at {
        if let Ok(q) = serde_json::to_string(&synced_at.to_rfc3339()) {
            out.push_str(&format!("apple_note_synced_at: {q}\n"));
        }
    }
    out.push_str("---\n");
    out.push_str(&note.content);
    out
}

fn parse_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') {
        if let Ok(parsed) = serde_json::from_str::<String>(trimmed) {
            return parsed;
        }
    }
    if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2 {
        return trimmed[1..trimmed.len() - 1].replace("''", "'");
    }
    trimmed.to_string()
}

pub fn parse_note_markdown(raw: &str, fallback_id: &str, fallback_time: DateTime<Utc>) -> Note {
    let normalized = raw.replace("\r\n", "\n");

    let mut id = fallback_id.to_string();
    let mut color = NoteColor::Yellow;
    let mut created_at = fallback_time;
    let mut updated_at = fallback_time;
    let mut pinned = false;
    let mut apple_note_id: Option<String> = None;
    let mut apple_note_synced_at: Option<DateTime<Utc>> = None;

    let body = if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---\n").or_else(|| {
            if rest.ends_with("\n---") {
                Some(rest.len() - 4)
            } else {
                None
            }
        }) {
            let header = &rest[..end_idx];
            let content_start = if rest[end_idx..].starts_with("\n---\n") {
                end_idx + 5
            } else {
                rest.len()
            };
            let body_slice = &rest[content_start..];

            for line in header.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim();
                    let val = parse_scalar(v);
                    match key {
                        "id" if !val.is_empty() => id = val,
                        "color" => color = NoteColor::from_str_lossy(&val),
                        "created_at" => {
                            if let Ok(dt) = DateTime::parse_from_rfc3339(&val) {
                                created_at = dt.with_timezone(&Utc);
                            }
                        }
                        "updated_at" => {
                            if let Ok(dt) = DateTime::parse_from_rfc3339(&val) {
                                updated_at = dt.with_timezone(&Utc);
                            }
                        }
                        "pinned" => {
                            pinned = matches!(val.to_ascii_lowercase().as_str(), "true" | "1" | "yes");
                        }
                        "apple_note_id" if !val.is_empty() && val != "null" => {
                            apple_note_id = Some(val);
                        }
                        "apple_note_synced_at" if !val.is_empty() && val != "null" => {
                            if let Ok(dt) = DateTime::parse_from_rfc3339(&val) {
                                apple_note_synced_at = Some(dt.with_timezone(&Utc));
                            }
                        }
                        _ => {}
                    }
                }
            }
            body_slice.to_string()
        } else {
            normalized
        }
    } else {
        normalized
    };

    Note {
        id,
        content: body,
        color,
        created_at,
        updated_at,
        pinned,
        apple_note_id,
        apple_note_synced_at,
    }
}

pub struct NoteStorage {
    storage_dir: PathBuf,
    recent_writes: HashMap<String, (u64, Instant)>,
}

impl NoteStorage {
    pub fn new(storage_dir: PathBuf) -> Result<Self, String> {
        let storage = Self {
            storage_dir,
            recent_writes: HashMap::new(),
        };
        storage.ensure_dirs()?;
        Ok(storage)
    }

    pub fn storage_dir(&self) -> &Path {
        &self.storage_dir
    }

    pub fn notes_dir(&self) -> PathBuf {
        self.storage_dir.join("notes")
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        fs::create_dir_all(self.notes_dir())
            .map_err(|e| format!("Failed to create notes directory: {e}"))
    }

    pub fn note_path(&self, id: &str) -> PathBuf {
        let sanitized: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        self.notes_dir().join(format!("{sanitized}.md"))
    }

    pub fn set_storage_dir(&mut self, new_dir: PathBuf) -> Result<(), String> {
        self.storage_dir = new_dir;
        self.recent_writes.clear();
        self.ensure_dirs()
    }

    pub fn list_notes(&self) -> Result<Vec<Note>, String> {
        self.ensure_dirs()?;
        let mut notes = Vec::new();
        let entries = fs::read_dir(self.notes_dir())
            .map_err(|e| format!("Failed to read notes directory: {e}"))?;

        for entry in entries.flatten() {
            let path = entry.path();
            if !is_note_markdown_file(&path) {
                continue;
            }
            if let Ok(note) = Self::read_note_file(&path) {
                notes.push(note);
            }
        }

        notes.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        Ok(notes)
    }

    pub fn load_note(&self, id: &str) -> Result<Option<Note>, String> {
        let path = self.note_path(id);
        if !path.exists() {
            return Ok(None);
        }
        Self::read_note_file(&path).map(Some)
    }

    pub fn read_note_file(path: &Path) -> Result<Note, String> {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read note file {}: {e}", path.display()))?;
        let fallback_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown");
        let fallback_time = fs::metadata(path)
            .and_then(|m| m.modified())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());
        Ok(parse_note_markdown(&raw, fallback_id, fallback_time))
    }

    pub fn save_note(&mut self, note: &Note) -> Result<(), String> {
        self.ensure_dirs()?;
        let path = self.note_path(&note.id);
        let serialized = serialize_note_markdown(note);
        let hash = fnv1a_64(serialized.as_bytes());
        self.prune_echo_cache();
        self.recent_writes
            .insert(note.id.clone(), (hash, Instant::now()));
        atomic_write_string(&path, &serialized)
    }

    pub fn delete_note(&mut self, id: &str) -> Result<Option<Note>, String> {
        let existing = self.load_note(id)?;
        let path = self.note_path(id);
        self.prune_echo_cache();
        self.recent_writes
            .insert(id.to_string(), (0, Instant::now()));
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("Failed to delete note: {e}"))?;
        }
        Ok(existing)
    }

    pub fn is_echo_for_path(&mut self, path: &Path) -> bool {
        self.prune_echo_cache();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            return false;
        };
        let Some(&(expected_hash, recorded_at)) = self.recent_writes.get(stem) else {
            return false;
        };
        if recorded_at.elapsed() > ECHO_TTL {
            return false;
        }
        if !path.exists() {
            return expected_hash == 0;
        }
        if let Ok(bytes) = fs::read(path) {
            return fnv1a_64(&bytes) == expected_hash;
        }
        false
    }

    pub fn migrate_notes_to(&self, target_dir: &Path) -> Result<(usize, usize), String> {
        let target_notes_dir = target_dir.join("notes");
        fs::create_dir_all(&target_notes_dir)
            .map_err(|e| format!("Failed to create target notes directory: {e}"))?;

        let source_notes = self.list_notes()?;
        let mut copied_count = 0usize;

        for note in source_notes {
            let dest_path = target_notes_dir.join(format!("{}.md", note.id));
            let should_copy = if dest_path.exists() {
                match Self::read_note_file(&dest_path) {
                    Ok(existing) => note.updated_at > existing.updated_at,
                    Err(_) => true,
                }
            } else {
                true
            };

            if should_copy {
                let serialized = serialize_note_markdown(&note);
                atomic_write_string(&dest_path, &serialized)?;
                copied_count += 1;
            }
        }

        let total = fs::read_dir(&target_notes_dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| is_note_markdown_file(&e.path()))
                    .count()
            })
            .unwrap_or(0);

        Ok((copied_count, total))
    }

    fn prune_echo_cache(&mut self) {
        self.recent_writes
            .retain(|_, (_, ts)| ts.elapsed() <= ECHO_TTL);
    }
}

pub fn is_note_markdown_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("md"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_markdown_vietnamese_and_metadata() {
        let now = Utc::now();
        let note = Note {
            id: "note-viet-01".to_string(),
            content: "Mua cà phê sữa đá ☕\nHoàn thành kế hoạch \"DeskNote\"\n--- dòng có dấu gạch".to_string(),
            color: NoteColor::Charcoal,
            created_at: now,
            updated_at: now,
            pinned: true,
            apple_note_id: Some("x-coredata://ABC/ICNote/p42".to_string()),
            apple_note_synced_at: Some(now),
        };

        let serialized = serialize_note_markdown(&note);
        let parsed = parse_note_markdown(&serialized, "fallback", Utc::now());

        assert_eq!(parsed.id, note.id);
        assert_eq!(parsed.content, note.content);
        assert_eq!(parsed.color, NoteColor::Charcoal);
        assert!(parsed.pinned);
        assert_eq!(parsed.apple_note_id, note.apple_note_id);
        assert_eq!(
            parsed.created_at.timestamp(),
            note.created_at.timestamp()
        );
    }

    #[test]
    fn parses_plain_markdown_without_frontmatter() {
        let now = Utc::now();
        let parsed = parse_note_markdown("Ghi chú tạo từ iPhone\nDòng 2", "plain-id", now);
        assert_eq!(parsed.id, "plain-id");
        assert_eq!(parsed.color, NoteColor::Yellow);
        assert_eq!(parsed.content, "Ghi chú tạo từ iPhone\nDòng 2");
        assert!(!parsed.pinned);
        assert!(parsed.apple_note_id.is_none());
    }

    #[test]
    fn atomic_save_load_delete_and_echo_detection() {
        let temp_dir = std::env::temp_dir().join(format!(
            "desknote-storage-test-{}",
            uuid::Uuid::new_v4()
        ));
        let mut storage = NoteStorage::new(temp_dir.clone()).expect("init storage");

        let now = Utc::now();
        let note = Note {
            id: "test-123".to_string(),
            content: "Hello DeskNote!".to_string(),
            color: NoteColor::Blue,
            created_at: now,
            updated_at: now,
            pinned: false,
            apple_note_id: None,
            apple_note_synced_at: None,
        };

        storage.save_note(&note).expect("save");
        let path = storage.note_path(&note.id);
        assert!(path.exists());
        assert!(storage.is_echo_for_path(&path));

        // Verify no leftover .tmp files
        let entries: Vec<_> = fs::read_dir(storage.notes_dir())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["test-123.md".to_string()]);

        let loaded = storage.load_note("test-123").expect("load").expect("exists");
        assert_eq!(loaded.content, "Hello DeskNote!");
        assert_eq!(loaded.color, NoteColor::Blue);

        // External write changes hash -> no longer treated as echo
        fs::write(&path, "Externally modified").unwrap();
        assert!(!storage.is_echo_for_path(&path));

        storage.delete_note("test-123").expect("delete");
        assert!(!path.exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
