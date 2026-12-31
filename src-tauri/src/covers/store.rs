//! The pictures kept on this PC, and their index.

use super::*;

/// The pictures kept for each game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    /// Vertical 2:3 cover
    Poster,
    /// Full screen background, without text
    Hero,
    /// Title of the game in its own lettering
    Logo,
    /// Square cover, only looked for when this player wants them
    Square,
    /// The background reduced to the size of a square cover: served, never kept with the others
    Tile,
}

impl ArtKind {
    /// Those of every game
    pub const ALL: [ArtKind; 3] = [ArtKind::Poster, ArtKind::Hero, ArtKind::Logo];

    /// One that the user may choose.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().chain([ArtKind::Square]).find(|k| k.name() == name)
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            ArtKind::Poster => "poster",
            ArtKind::Hero => "hero",
            ArtKind::Logo => "logo",
            ArtKind::Square => "square",
            ArtKind::Tile => "tile",
        }
    }

    pub(super) fn stem(self, game_id: &str) -> String {
        format!("{}_{}", sanitize_id(game_id), self.name())
    }
}

/// What is known of the pictures of a game, so that only what changed is downloaded again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ArtRecord {
    pub(super) checked_at: u64,
    /// Last time a square cover was looked for, without finding one
    pub(super) no_square_at: u64,
    pub(super) details: Option<GameDetails>,
    /// Version of the saved picture, by kind name
    pub(super) versions: BTreeMap<String, String>,
    /// Kinds chosen by the user, never replaced automatically
    pub(super) pinned: Vec<String>,
    /// Name the last answer is for
    pub(super) asked: String,
    /// The icon of the game was looked for, to stand in for its cover
    pub(super) icon_tried: bool,
    /// The user was told that no cover was found
    pub(super) missing_told: bool,
    /// Saved since the games added to Steam by hand are looked up by their name
    pub(super) by_name: bool,
}

impl ArtRecord {
    pub(super) fn is_pinned(&self, kind: ArtKind) -> bool {
        self.pinned.iter().any(|k| k == kind.name())
    }
}

pub(super) type ArtIndex = BTreeMap<String, ArtRecord>;

#[derive(Debug, Default)]
pub(super) struct IndexData {
    pub(super) loaded: bool,
    pub(super) index: ArtIndex,
    pub(super) dirty: bool,
    pub(super) dirty_since: Option<Instant>,
    /// Bumped on explicit unpin/recheck so an active pass knows to re-process the game.
    pub(super) recheck_revs: HashMap<String, u64>,
    pub(super) index_reads: u64,
    pub(super) index_writes: u64,
}

#[derive(Debug, Default)]
pub(super) struct DirData {
    pub(super) loaded: bool,
    /// Lowercase stem -> filenames for [jpg, png, webp] in lookup priority order.
    pub(super) files: HashMap<String, [Option<String>; 3]>,
    pub(super) dir_reads: u64,
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct StoreStats {
    pub(super) index_reads: u64,
    pub(super) index_writes: u64,
    pub(super) dir_reads: u64,
}

/// In-memory index and directory cache for one covers folder, with batched atomic writes.
pub(super) struct CoverStore {
    pub(super) cache_dir: PathBuf,
    pub(super) flush_interval: Duration,
    /// Lock ordering: always acquire `io_lock` before `index`.
    pub(super) io_lock: Mutex<()>,
    pub(super) index: Mutex<IndexData>,
    pub(super) dir: Mutex<DirData>,
}

impl CoverStore {
    pub(super) fn new(cache_dir: PathBuf, flush_interval: Duration) -> Self {
        Self {
            cache_dir,
            flush_interval,
            io_lock: Mutex::new(()),
            index: Mutex::new(IndexData::default()),
            dir: Mutex::new(DirData::default()),
        }
    }

    pub(super) fn index_path(&self) -> PathBuf {
        self.cache_dir.join("index.json")
    }

    pub(super) fn corrupted_index_path(&self) -> PathBuf {
        self.cache_dir.join("index.json.abime")
    }

    pub(super) fn ensure_index_loaded(&self, data: &mut IndexData) {
        if data.loaded {
            return;
        }
        data.loaded = true;
        data.index_reads = data.index_reads.saturating_add(1);
        let path = self.index_path();
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<ArtIndex>(&bytes) {
                Ok(parsed) => data.index = parsed,
                Err(_) => {
                    quarantine_corrupted_index(&path, &self.corrupted_index_path());
                    data.index = ArtIndex::new();
                }
            },
            Err(_) => {
                data.index = ArtIndex::new();
            }
        }
    }

    pub(super) fn get_record(&self, game_id: &str) -> ArtRecord {
        let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_index_loaded(&mut data);
        data.index.get(game_id).cloned().unwrap_or_default()
    }

    pub(super) fn recheck_rev(&self, game_id: &str) -> u64 {
        let data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        data.recheck_revs.get(game_id).copied().unwrap_or(0)
    }

    pub(super) fn cached_details(&self) -> HashMap<String, GameDetails> {
        let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_index_loaded(&mut data);
        data.index
            .iter()
            .filter_map(|(id, record)| record.details.clone().map(|d| (id.clone(), d)))
            .collect()
    }

    pub(super) fn update_record(
        &self,
        game_id: &str,
        immediate: bool,
        bump_recheck: bool,
        change: impl FnOnce(&mut ArtRecord),
    ) {
        {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_index_loaded(&mut data);
            let new = || ArtRecord { by_name: true, ..Default::default() };
            change(data.index.entry(game_id.to_string()).or_insert_with(new));
            if bump_recheck {
                let rev = data.recheck_revs.entry(game_id.to_string()).or_insert(0);
                *rev = rev.saturating_add(1);
            }
            if !data.dirty {
                data.dirty = true;
                data.dirty_since = Some(Instant::now());
            }
        }
        if immediate {
            self.flush_index();
        } else {
            self.maybe_flush_index();
        }
    }

    /// Earlier versions gave the games added to Steam by hand the pictures of another one: those are looked up again.
    /// Done once for each game, and what the user chose stays.
    pub(super) fn forget_shortcut_pictures(&self) {
        let mut wrong = Vec::new();
        {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_index_loaded(&mut data);
            let mut changed = false;
            for (id, record) in &mut data.index {
                if record.by_name || !id.starts_with("steam:shortcut_") {
                    continue;
                }
                record.by_name = true;
                changed = true;
                for kind in ArtKind::ALL.into_iter().chain([ArtKind::Square]) {
                    let from_sgdb = record.versions.get(kind.name()).is_some_and(|v| v.contains("steamgriddb.com"));
                    if from_sgdb && !record.is_pinned(kind) {
                        record.versions.remove(kind.name());
                        record.checked_at = 0;
                        record.no_square_at = 0;
                        wrong.push(kind.stem(id));
                    }
                }
            }
            if !changed {
                return;
            }
            data.dirty = true;
            data.dirty_since.get_or_insert_with(Instant::now);
        }
        for stem in wrong {
            for ext in ART_EXTENSIONS {
                self.remove_cached_file(&stem, ext);
            }
        }
        self.flush_index();
    }

    pub(super) fn maybe_flush_index(&self) {
        let due = {
            let data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.dirty
                && data
                    .dirty_since
                    .is_some_and(|since| since.elapsed() >= self.flush_interval)
        };
        if !due {
            return;
        }
        let Ok(io_guard) = self.io_lock.try_lock() else {
            return;
        };
        self.flush_index_locked(&io_guard);
    }

    pub(super) fn flush_index(&self) {
        let io_guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.flush_index_locked(&io_guard);
    }

    pub(super) fn flush_index_locked(&self, _io_guard: &MutexGuard<'_, ()>) {
        let json = {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            if !data.dirty {
                return;
            }
            let Ok(serialized) = serde_json::to_string_pretty(&data.index) else {
                return;
            };
            data.dirty = false;
            data.dirty_since = None;
            serialized
        };

        if write_atomic_file(&self.index_path(), &json).is_ok() {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.index_writes = data.index_writes.saturating_add(1);
        } else {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.dirty = true;
            data.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    pub(super) fn ensure_dir_loaded(&self, dir: &mut DirData) {
        if dir.loaded {
            return;
        }
        dir.loaded = true;
        dir.dir_reads = dir.dir_reads.saturating_add(1);
        dir.files.clear();
        let Ok(entries) = fs::read_dir(&self.cache_dir) else {
            return;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(file_name) = entry.file_name().into_string() else {
                continue;
            };
            let Some((stem, ext)) = file_name.rsplit_once('.') else {
                continue;
            };
            if let Some(slot) = ext_slot(ext) {
                let key = stem.to_ascii_lowercase();
                dir.files.entry(key).or_default()[slot] = Some(file_name);
            }
        }
    }

    pub(super) fn find_cached_file(&self, stem: &str) -> Option<PathBuf> {
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_dir_loaded(&mut dir);
        let slots = dir.files.get(&stem.to_ascii_lowercase())?;
        slots
            .iter()
            .flatten()
            .next()
            .map(|file_name| self.cache_dir.join(file_name))
    }

    pub(super) fn cached_art_file(&self, game_id: &str, kind: ArtKind) -> Option<PathBuf> {
        self.find_cached_file(&kind.stem(game_id))
    }

    pub(super) fn record_cached_file(&self, stem: &str, ext: &str) {
        let Some(slot) = ext_slot(ext) else {
            return;
        };
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_dir_loaded(&mut dir);
        let mut slots: [Option<String>; 3] = Default::default();
        slots[slot] = Some(format!("{stem}.{ext}"));
        dir.files.insert(stem.to_ascii_lowercase(), slots);
    }

    pub(super) fn remove_cached_file(&self, stem: &str, ext: &str) {
        let Some(slot) = ext_slot(ext) else {
            return;
        };
        let _ = fs::remove_file(self.cache_dir.join(format!("{stem}.{ext}")));
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        if !dir.loaded {
            return;
        }
        let key = stem.to_ascii_lowercase();
        let remove_entry = if let Some(slots) = dir.files.get_mut(&key) {
            slots[slot] = None;
            slots.iter().all(Option::is_none)
        } else {
            false
        };
        if remove_entry {
            dir.files.remove(&key);
        }
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> StoreStats {
        let index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        StoreStats {
            index_reads: index.index_reads,
            index_writes: index.index_writes,
            dir_reads: dir.dir_reads,
        }
    }
}

pub(super) fn ext_slot(ext: &str) -> Option<usize> {
    if ext.eq_ignore_ascii_case("jpg") {
        Some(0)
    } else if ext.eq_ignore_ascii_case("png") {
        Some(1)
    } else if ext.eq_ignore_ascii_case("webp") {
        Some(2)
    } else {
        None
    }
}

pub(super) fn write_atomic_file(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, content)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

pub(super) fn quarantine_corrupted_index(path: &Path, backup_path: &Path) {
    if fs::rename(path, backup_path).is_ok() {
        return;
    }
    if fs::copy(path, backup_path).is_ok() {
        let _ = fs::remove_file(path);
    }
}
