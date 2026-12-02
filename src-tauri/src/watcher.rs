use notify::RecommendedWatcher;
use notify::RecursiveMode;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, Debouncer};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct NotesWatcher {
    _debouncer: Debouncer<RecommendedWatcher>,
}

impl NotesWatcher {
    pub fn start<F>(notes_dir: &Path, on_paths: F) -> Result<Self, String>
    where
        F: Fn(Vec<PathBuf>) + Send + 'static,
    {
        std::fs::create_dir_all(notes_dir)
            .map_err(|e| format!("Failed to ensure watched directory: {e}"))?;

        let mut debouncer = new_debouncer(
            Duration::from_millis(450),
            move |res: DebounceEventResult| {
                if let Ok(events) = res {
                    let mut paths = Vec::new();
                    for ev in events {
                        let p = ev.path;
                        let is_hidden = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(|name| name.starts_with('.'))
                            .unwrap_or(true);
                        let is_md = p
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("md"))
                            .unwrap_or(false);
                        if !is_hidden && is_md && !paths.contains(&p) {
                            paths.push(p);
                        }
                    }
                    if !paths.is_empty() {
                        on_paths(paths);
                    }
                }
            },
        )
        .map_err(|e| format!("Failed to initialize file watcher: {e}"))?;

        debouncer
            .watcher()
            .watch(notes_dir, RecursiveMode::NonRecursive)
            .map_err(|e| format!("Failed to watch directory {}: {e}", notes_dir.display()))?;

        Ok(Self {
            _debouncer: debouncer,
        })
    }
}
