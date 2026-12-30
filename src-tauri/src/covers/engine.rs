//! Downloads the pictures in the background, the games on screen first.

use super::*;

pub(super) struct DownloadedImage {
    pub(super) ext: &'static str,
    pub(super) bytes: Vec<u8>,
}

pub(super) trait ArtBackend: Send + Sync {
    fn fetch_official(&self, game: &DetectedGame) -> OfficialArt;
    fn resolve_sgdb_game_id(&self, api_key: &str, game: &DetectedGame) -> HttpFetch<Option<u64>>;
    fn find_sgdb_image(
        &self,
        api_key: &str,
        sgdb_id: u64,
        kind: ArtKind,
    ) -> HttpFetch<Option<RemoteImage>>;
    fn download_image(&self, url: &str) -> HttpFetch<DownloadedImage>;
    /// A cover made from the icon of the game, as a JPEG file.
    fn draw_icon(&self, game: &DetectedGame) -> Option<Vec<u8>>;
}

pub(super) struct RealArtBackend {
    pub(super) official_agent: ureq::Agent,
    pub(super) download_agent: ureq::Agent,
    pub(super) rate_limiter: Arc<RateLimiter>,
}

impl RealArtBackend {
    pub(super) fn new(rate_limiter: Arc<RateLimiter>) -> Self {
        Self {
            official_agent: build_http_agent(),
            download_agent: build_download_agent(),
            rate_limiter,
        }
    }
}

impl ArtBackend for RealArtBackend {
    fn fetch_official(&self, game: &DetectedGame) -> OfficialArt {
        self.rate_limiter.wait_if_paused();
        fetch_official(&self.official_agent, game)
    }

    fn resolve_sgdb_game_id(&self, api_key: &str, game: &DetectedGame) -> HttpFetch<Option<u64>> {
        resolve_sgdb_game_id_with(&self.download_agent, &self.rate_limiter, api_key, game)
    }

    fn find_sgdb_image(
        &self,
        api_key: &str,
        sgdb_id: u64,
        kind: ArtKind,
    ) -> HttpFetch<Option<RemoteImage>> {
        find_sgdb_image_with(
            &self.download_agent,
            &self.rate_limiter,
            api_key,
            sgdb_id,
            kind,
        )
    }

    fn download_image(&self, url: &str) -> HttpFetch<DownloadedImage> {
        fetch_image_bytes(&self.download_agent, &self.rate_limiter, url)
    }

    fn draw_icon(&self, game: &DetectedGame) -> Option<Vec<u8>> {
        crate::exe_icon::cover_of(game)
    }
}

pub(super) type EventSink = Arc<dyn Fn(CoverReadyEvent) + Send + Sync>;
pub(super) type PauseCheck = Arc<dyn Fn() -> bool + Send + Sync>;

pub(super) struct QueuedGame {
    pub(super) game: DetectedGame,
    pub(super) force: bool,
}

#[derive(Clone, Copy)]
pub(super) struct SeenEntry {
    pub(super) force: bool,
    pub(super) key_gen: u64,
    pub(super) recheck_rev: u64,
}

pub(super) struct WorkerJob {
    pub(super) item: QueuedGame,
    pub(super) key: Option<String>,
    pub(super) squares: bool,
    pub(super) on_event: Option<EventSink>,
}

#[derive(Default)]
pub(super) struct PassState {
    pub(super) running: bool,
    pub(super) sgdb_key: Option<String>,
    /// Bumped when more can be found than before: a new key, or square covers wanted
    pub(super) key_generation: u64,
    pub(super) squares: bool,
    /// Kept sorted in reverse priority order so `pop()` returns the highest-priority game.
    pub(super) pending: Vec<QueuedGame>,
    pub(super) seen: HashMap<String, SeenEntry>,
    pub(super) in_flight_ids: HashSet<String>,
    pub(super) requeue: HashMap<String, QueuedGame>,
    pub(super) passes_started: u64,
    pub(super) on_event: Option<EventSink>,
    pub(super) is_paused: Option<PauseCheck>,
}

pub(super) struct ArtworkEngine {
    pub(super) store: Arc<CoverStore>,
    pub(super) backend: Arc<dyn ArtBackend>,
    pub(super) coordinator: Mutex<PassState>,
    pub(super) wakeup: Condvar,
    pub(super) max_workers: usize,
    pub(super) pause_poll_interval: Duration,
}

impl ArtworkEngine {
    pub(super) fn new(
        store: Arc<CoverStore>,
        backend: Arc<dyn ArtBackend>,
        max_workers: usize,
        pause_poll_interval: Duration,
    ) -> Self {
        Self {
            store,
            backend,
            coordinator: Mutex::new(PassState::default()),
            wakeup: Condvar::new(),
            max_workers: max_workers.max(1),
            pause_poll_interval,
        }
    }

    pub(super) fn want_squares(&self, on: bool) -> bool {
        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        let new = on && !state.squares;
        if new {
            state.key_generation = state.key_generation.saturating_add(1);
        }
        state.squares = on;
        new
    }

    pub(super) fn wants_squares(&self) -> bool {
        self.coordinator.lock().unwrap_or_else(|e| e.into_inner()).squares
    }

    pub(super) fn enqueue(
        self: &Arc<Self>,
        games: Vec<DetectedGame>,
        sgdb_key: Option<String>,
        force: bool,
        on_event: EventSink,
        is_paused: PauseCheck,
    ) {
        let visible: Vec<DetectedGame> = games.into_iter().filter(|g| !g.hidden).collect();
        if visible.is_empty() {
            return;
        }

        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        state.on_event = Some(on_event);
        state.is_paused = Some(is_paused);

        if state.sgdb_key != sgdb_key {
            if sgdb_key.is_some() {
                state.key_generation = state.key_generation.saturating_add(1);
            }
            state.sgdb_key = sgdb_key;
        }
        let key_gen = state.key_generation;

        let mut pending_pos: HashMap<String, usize> = state
            .pending
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.game.id.clone(), idx))
            .collect();

        let mut changed = false;
        for game in visible {
            if let Some(&idx) = pending_pos.get(&game.id) {
                state.pending[idx].game = game;
                state.pending[idx].force |= force;
                changed = true;
                continue;
            }

            if let Some(&seen) = state.seen.get(&game.id) {
                let current_rev = self.store.recheck_rev(&game.id);
                let needs_recheck = (force && !seen.force)
                    || seen.key_gen != key_gen
                    || current_rev != seen.recheck_rev;
                if !needs_recheck {
                    continue;
                }
                if state.in_flight_ids.contains(&game.id) {
                    let entry =
                        state
                            .requeue
                            .entry(game.id.clone())
                            .or_insert_with(|| QueuedGame {
                                game: game.clone(),
                                force,
                            });
                    entry.game = game;
                    entry.force |= force;
                    changed = true;
                    continue;
                }
                state.seen.remove(&game.id);
            }

            let idx = state.pending.len();
            pending_pos.insert(game.id.clone(), idx);
            state.pending.push(QueuedGame { game, force });
            changed = true;
        }

        if changed {
            state
                .pending
                .sort_by(|a, b| compare_game_priority(&b.game, &a.game));
        }

        if state.running {
            if changed {
                self.wakeup.notify_all();
            }
            return;
        }

        if state.pending.is_empty() {
            return;
        }

        state.running = true;
        state.passes_started = state.passes_started.saturating_add(1);
        drop(state);

        let engine = Arc::clone(self);
        thread::spawn(move || engine.run_pass());
    }

    pub(super) fn run_pass(self: Arc<Self>) {
        loop {
            let worker_count = {
                let state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
                if state.pending.is_empty() {
                    0
                } else {
                    self.max_workers
                }
            };

            if worker_count > 0 {
                thread::scope(|scope| {
                    for _ in 0..worker_count {
                        scope.spawn(|| self.worker_loop());
                    }
                });
            }

            // Always persist remaining batched updates at the end of a pass.
            self.store.flush_index();

            let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
            if state.pending.is_empty() {
                state.running = false;
                state.seen.clear();
                state.requeue.clear();
                self.wakeup.notify_all();
                return;
            }
        }
    }

    pub(super) fn worker_loop(&self) {
        loop {
            let next = {
                let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if state.pending.is_empty() && state.in_flight_ids.is_empty() {
                        return;
                    }
                    if state.is_paused.as_ref().is_some_and(|check| check()) {
                        break None;
                    }
                    if let Some(item) = state.pending.pop() {
                        if state.in_flight_ids.contains(&item.game.id) {
                            state.requeue.insert(item.game.id.clone(), item);
                            continue;
                        }
                        let recheck_rev = self.store.recheck_rev(&item.game.id);
                        let key_gen = state.key_generation;
                        state.in_flight_ids.insert(item.game.id.clone());
                        state.seen.insert(
                            item.game.id.clone(),
                            SeenEntry {
                                force: item.force,
                                key_gen,
                                recheck_rev,
                            },
                        );
                        break Some(WorkerJob {
                            item,
                            key: state.sgdb_key.clone(),
                            squares: state.squares,
                            on_event: state.on_event.clone(),
                        });
                    }
                    state = self.wakeup.wait(state).unwrap_or_else(|e| e.into_inner());
                }
            };

            let Some(job) = next else {
                // Watchdog active: flush pending index updates once, then wait for game exit.
                self.store.flush_index();
                thread::sleep(self.pause_poll_interval);
                continue;
            };

            let game_id = job.item.game.id.clone();
            let (key, game, force) = (job.key.as_deref(), &job.item.game, job.item.force);
            let backend = self.backend.as_ref();
            let tell = |event: Option<CoverReadyEvent>| {
                if let (Some(event), Some(on_event)) = (event, &job.on_event) {
                    on_event(event);
                }
            };
            tell(refresh_game_with(&self.store, backend, key, game, force));
            if let Some(key) = key.filter(|_| job.squares) {
                tell(refresh_square_with(&self.store, backend, key, game, force));
            }

            let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
            state.in_flight_ids.remove(&game_id);
            if let Some(requeued) = state.requeue.remove(&game_id) {
                state.pending.push(requeued);
                state
                    .pending
                    .sort_by(|a, b| compare_game_priority(&b.game, &a.game));
            }
            self.wakeup.notify_all();
        }
    }

    #[cfg(test)]
    pub(super) fn wait_idle(&self) {
        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        while state.running {
            state = self.wakeup.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    #[cfg(test)]
    pub(super) fn passes_started(&self) -> u64 {
        self.coordinator
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .passes_started
    }
}

pub(super) fn global_engine() -> Arc<ArtworkEngine> {
    static ENGINE: Mutex<Option<Arc<ArtworkEngine>>> = Mutex::new(None);
    let store = global_store();
    let mut guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        if Arc::ptr_eq(&existing.store, &store) {
            return Arc::clone(existing);
        }
    }
    let backend: Arc<dyn ArtBackend> = Arc::new(RealArtBackend::new(global_rate_limiter()));
    let engine = Arc::new(ArtworkEngine::new(
        store,
        backend,
        MAX_CONCURRENT_WORKERS,
        WATCHDOG_PAUSE_POLL,
    ));
    *guard = Some(Arc::clone(&engine));
    engine
}
