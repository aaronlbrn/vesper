use super::*;
use crate::stores::LaunchTarget;
use std::io::Write;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "vesper_covers_test_{}_{}_{}",
            std::process::id(),
            tag,
            n
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fake_game(id: &str, store_id: &str, title: &str, last_played_unix: u64) -> DetectedGame {
    DetectedGame {
        id: id.to_string(),
        store_id: store_id.to_string(),
        store_name: store_id.to_string(),
        title: title.to_string(),
        install_dir: String::new(),
        launch_target: LaunchTarget::ProtocolUri {
            uri: "steam://rungameid/1".to_string(),
        },
        cover_path: None,
        remote_cover_url: None,
        cover_data_url: None,
        cover_missing: false,
        hero_data_url: None,
        square_data_url: None,
        logo_data_url: None,
        details: None,
        last_played_unix,
        hidden: false,
    }
}

fn fake_jpg(seed: u8) -> Vec<u8> {
    let mut bytes = vec![seed; 2048];
    bytes[0] = 0xFF;
    bytes[1] = 0xD8;
    bytes
}

struct FakeBackend {
    delay: Duration,
    processed: Mutex<Vec<String>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    image_seed: AtomicUsize,
    version_tag: Mutex<String>,
    /// Address of the square cover SteamGridDB knows
    square: Mutex<Option<String>>,
    square_searches: AtomicUsize,
    /// No shop knows the game
    unknown: AtomicBool,
    offline: AtomicBool,
    icon: Mutex<Option<Vec<u8>>>,
}

impl FakeBackend {
    fn new(delay: Duration) -> Self {
        Self {
            delay,
            processed: Mutex::new(Vec::new()),
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
            image_seed: AtomicUsize::new(1),
            version_tag: Mutex::new("v1".to_string()),
            square: Mutex::new(None),
            square_searches: AtomicUsize::new(0),
            unknown: AtomicBool::new(false),
            offline: AtomicBool::new(false),
            icon: Mutex::new(None),
        }
    }

    fn processed_ids(&self) -> Vec<String> {
        self.processed.lock().unwrap().clone()
    }
}

impl ArtBackend for FakeBackend {
    fn fetch_official(&self, game: &DetectedGame) -> OfficialArt {
        let active = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(active, Ordering::SeqCst);
        self.processed.lock().unwrap().push(game.id.clone());
        if !self.delay.is_zero() {
            thread::sleep(self.delay);
        }
        self.in_flight.fetch_sub(1, Ordering::SeqCst);

        if self.unknown.load(Ordering::SeqCst) {
            return OfficialArt { incomplete: self.offline.load(Ordering::SeqCst), ..Default::default() };
        }
        let ver = self.version_tag.lock().unwrap().clone();
        OfficialArt {
            poster: Some(RemoteImage {
                url: format!("https://fake.local/{}/poster.jpg", game.id),
                version: format!("{}:{ver}", game.id),
            }),
            hero: None,
            logo: None,
            details: None,
            incomplete: false,
        }
    }

    fn resolve_sgdb_game_id(
        &self,
        _api_key: &str,
        _game: &DetectedGame,
    ) -> HttpFetch<Option<u64>> {
        HttpFetch::Ok(Some(7))
    }

    fn find_sgdb_image(
        &self,
        _api_key: &str,
        _sgdb_id: u64,
        kind: ArtKind,
    ) -> HttpFetch<Option<RemoteImage>> {
        if kind != ArtKind::Square {
            return HttpFetch::Ok(None);
        }
        self.square_searches.fetch_add(1, Ordering::SeqCst);
        let known = self.square.lock().unwrap().clone();
        HttpFetch::Ok(known.map(|url| RemoteImage { version: url.clone(), url }))
    }

    fn download_image(&self, _url: &str) -> HttpFetch<DownloadedImage> {
        let seed = (self.image_seed.load(Ordering::Relaxed) & 0xFF) as u8;
        HttpFetch::Ok(DownloadedImage {
            ext: "jpg",
            bytes: fake_jpg(seed),
        })
    }

    fn draw_icon(&self, _game: &DetectedGame) -> Option<Vec<u8>> {
        self.icon.lock().unwrap().clone()
    }
}

#[test]
fn humanizes_camelcase_manifest_titles() {
    assert_eq!(humanize_compact_title("AmongUs"), "Among Us");
    assert_eq!(humanize_compact_title("SlimeRancher2"), "Slime Rancher 2");
    assert_eq!(humanize_compact_title("VALORANT"), "VALORANT");
    assert_eq!(humanize_compact_title("Rocket League"), "Rocket League");
}

#[test]
fn emulated_games_never_get_the_picture_of_another_one() {
    let found: Vec<SgdbGameObj> = serde_json::from_str(
        r#"[{"id":1,"name":"Pokémon Pinball"},{"id":2,"name":"Pokémon Black Version 2"},
                {"id":3,"name":"Pokémon Black and White Pack"},{"id":4,"name":"Pokémon Black Version"},
                {"id":5,"name":"Pokémon Alpha Sapphire"},{"id":6,"name":"Pokémon HeartGold Version"}]"#,
    )
    .unwrap();
    let id = |title: &str| closest_emulated(&title_words(title).join(" "), &found);
    assert_eq!(id("Pokémon Bouclier"), None);
    assert_eq!(id("Pokemon Version Noire"), Some(4));
    assert_eq!(id("Pokemon - Version Noire 2"), Some(2));
    assert_eq!(id("Pokémon Saphir Alpha"), Some(5));
    assert_eq!(id("Pokemon - Version Or HeartGold"), Some(6));
}

#[test]
fn tells_episodes_apart() {
    assert_ne!(numbers_in("EA SPORTS FC 27"), numbers_in("EA SPORTS FC 24"));
    assert_ne!(numbers_in("Slime Rancher"), numbers_in("Slime Rancher 2"));
    assert_eq!(
        numbers_in("Forza Horizon 6"),
        numbers_in("Forza Horizon 6: Deluxe")
    );
}

#[test]
fn art_kinds_have_their_own_files() {
    assert_eq!(ArtKind::parse("poster"), Some(ArtKind::Poster));
    assert_eq!(ArtKind::parse("square"), Some(ArtKind::Square));
    assert_eq!(ArtKind::parse("grid"), None);
    assert_eq!(ArtKind::parse("tile"), None, "nobody chooses a reduced copy");
    assert_eq!(ArtKind::Logo.stem("epic:Fortnite"), "epic_Fortnite_logo");
    // Same file as earlier versions
    assert_eq!(ArtKind::Hero.stem("steam:1"), "steam_1_hero");
}

#[test]
fn a_game_never_found_is_asked_again_under_another_name() {
    let dir = TempDir::new("asked_again");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(2));
    let backend = FakeBackend::new(Duration::ZERO);
    let now = now_secs();
    let game = fake_game("prism:26.3", "prism", "Minecraft 26.3", 0);
    // An earlier version looked for "26.3": nothing
    store.update_record(&game.id, false, false, |r| {
        r.checked_at = now;
        r.asked = "26.3".to_string();
    });
    assert!(refresh_game_with(&store, &backend, None, &game, false).is_some());
    assert_eq!(store.get_record(&game.id).asked, "Minecraft");
    assert!(refresh_game_with(&store, &backend, None, &game, false).is_none());
    // Found under the old name: kept until its usual check
    store.update_record(&game.id, false, false, |r| r.asked = "26.3".to_string());
    assert!(refresh_game_with(&store, &backend, None, &game, false).is_none());
    assert_eq!(backend.processed_ids(), ["prism:26.3"]);
}

#[test]
fn a_game_nobody_knows_gets_its_icon_until_a_cover_is_found() {
    let dir = TempDir::new("icon");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    let backend = FakeBackend::new(Duration::ZERO);
    backend.unknown.store(true, Ordering::SeqCst);
    *backend.icon.lock().unwrap() = Some(fake_jpg(9));
    let mut game = fake_game("manual:a", "manual", "Mon jeu", 0);

    // Without the internet, nobody can say that there is none
    backend.offline.store(true, Ordering::SeqCst);
    assert!(refresh_game_with(&store, &backend, Some("key"), &game, false).is_none());
    backend.offline.store(false, Ordering::SeqCst);

    let event = refresh_game_with(&store, &backend, Some("key"), &game, false).unwrap();
    event.apply_to(&mut game);
    let icon = game.cover_data_url.clone();
    assert!(game.cover_missing && icon.is_some());
    assert!(dir.0.join("manual_a_icon.jpg").is_file());
    assert!(store.cached_art_file(&game.id, ArtKind::Poster).is_none(), "a real cover is still looked for");

    // Asked again: still nothing, nothing to redraw
    assert!(refresh_game_with(&store, &backend, Some("key"), &game, true).is_none());

    backend.unknown.store(false, Ordering::SeqCst);
    refresh_game_with(&store, &backend, Some("key"), &game, true).unwrap().apply_to(&mut game);
    assert!(!game.cover_missing && game.cover_data_url.is_some() && game.cover_data_url != icon);
}

#[test]
fn a_game_without_icon_is_only_said_to_have_no_cover() {
    let dir = TempDir::new("no_icon");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    let backend = FakeBackend::new(Duration::ZERO);
    backend.unknown.store(true, Ordering::SeqCst);
    let mut game = fake_game("emu-snes:a", "emu-snes", "Inconnu", 0);
    refresh_game_with(&store, &backend, None, &game, false).unwrap().apply_to(&mut game);
    assert!(game.cover_missing && game.cover_data_url.is_none());
    assert!(refresh_game_with(&store, &backend, None, &game, false).is_none());
}

#[test]
fn games_looked_for_by_an_earlier_version_get_their_icon_at_once() {
    let dir = TempDir::new("icon_later");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    let backend = FakeBackend::new(Duration::ZERO);
    *backend.icon.lock().unwrap() = Some(fake_jpg(9));
    let game = fake_game("manual:a", "manual", "Mon jeu", 0);
    store.update_record(&game.id, false, false, |r| {
        r.checked_at = now_secs();
        r.asked = "Mon jeu".into();
    });
    let event = refresh_game_with(&store, &backend, None, &game, false).unwrap();
    assert!(event.cover_missing && event.cover_data_url.is_some());
    assert!(backend.processed_ids().is_empty(), "the shops are not asked again");
    assert!(refresh_game_with(&store, &backend, None, &game, false).is_none(), "tried once");

    // One that has its cover keeps it
    let mut known = fake_game("manual:b", "manual", "Autre", 0);
    known.cover_data_url = Some("http://vesper-art.localhost/1".into());
    store.update_record(&known.id, false, false, |r| {
        r.checked_at = now_secs();
        r.asked = "Autre".into();
    });
    assert!(refresh_game_with(&store, &backend, None, &known, false).is_none());
}

#[test]
fn a_missing_cover_is_told_once_even_after_a_restart() {
    let dir = TempDir::new("told");
    let ids = |list: &[&str]| list.iter().map(|id| id.to_string()).collect::<Vec<_>>();
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert_eq!(take_untold_in(&store, ids(&["a", "b"])), ["a", "b"]);
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert_eq!(take_untold_in(&store, ids(&["a", "b", "c"])), ["c"]);
    assert!(take_untold_in(&store, ids(&["c"])).is_empty());
}

#[test]
fn a_square_cover_is_found_once_and_a_missing_one_is_not_asked_every_time() {
    let dir = TempDir::new("square");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    let backend = FakeBackend::new(Duration::ZERO);
    let mut game = fake_game("steam:1", "steam", "Portal", 0);
    let look = |game: &DetectedGame, force| refresh_square_with(&store, &backend, "key", game, force);
    let searches = || backend.square_searches.load(Ordering::SeqCst);

    assert!(look(&game, false).is_none() && look(&game, false).is_none());
    assert_eq!(searches(), 1, "nothing found: not before a week");
    let long_ago = now_secs() - SQUARE_AGAIN_AFTER_SECS;
    store.update_record(&game.id, false, false, |r| r.no_square_at = long_ago);
    *backend.square.lock().unwrap() = Some("https://cdn2.steamgriddb.com/a.png".into());
    let event = look(&game, false).unwrap();
    assert!(event.cover_data_url.is_none() && event.hero_data_url.is_none());
    event.apply_to(&mut game);
    assert!(game.square_data_url.is_some());
    assert!(look(&game, true).is_none());
    assert_eq!(searches(), 2, "found once, kept");

    // Chosen by hand: never replaced
    store.update_record(&game.id, false, false, |r| {
        r.versions.clear();
        r.pinned.push("square".into());
    });
    assert!(look(&game, true).is_none());
    assert_eq!(searches(), 2);
}

#[test]
fn square_covers_are_only_looked_for_when_wanted() {
    let dir = TempDir::new("square_wanted");
    let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(60)));
    let backend = Arc::new(FakeBackend::new(Duration::ZERO));
    *backend.square.lock().unwrap() = Some("https://cdn2.steamgriddb.com/a.png".into());
    let engine = Arc::new(ArtworkEngine::new(store, Arc::clone(&backend) as Arc<dyn ArtBackend>, 2, Duration::from_millis(5)));
    let found = Arc::new(AtomicUsize::new(0));
    let refresh = |key: Option<&str>| {
        let found = Arc::clone(&found);
        let sink: EventSink = Arc::new(move |event| {
            found.fetch_add(usize::from(event.square_data_url.is_some()), Ordering::SeqCst);
        });
        let games = vec![fake_game("steam:1", "steam", "A", 0), fake_game("steam:2", "steam", "B", 0)];
        engine.enqueue(games, key.map(str::to_string), false, sink, Arc::new(|| false));
        engine.wait_idle();
    };
    let searches = || backend.square_searches.load(Ordering::SeqCst);

    refresh(Some("key"));
    assert_eq!(searches(), 0, "vertical covers: nothing more is asked");
    assert!(engine.want_squares(true) && engine.wants_squares());
    assert!(!engine.want_squares(true), "already wanted");
    refresh(None);
    assert_eq!(searches(), 0, "no key, no question");
    refresh(Some("key"));
    assert_eq!((searches(), found.load(Ordering::SeqCst)), (2, 2));
    assert!(!engine.want_squares(false) && !engine.wants_squares());
}

#[test]
fn single_pass_merges_missing_games_without_restarting() {
    let dir = TempDir::new("single_pass");
    let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(2)));
    let backend = Arc::new(FakeBackend::new(Duration::from_millis(25)));
    let engine = Arc::new(ArtworkEngine::new(
        Arc::clone(&store),
        Arc::clone(&backend) as Arc<dyn ArtBackend>,
        4,
        Duration::from_millis(10),
    ));

    let initial: Vec<DetectedGame> = (0..12)
        .map(|i| fake_game(&format!("steam:{i}"), "steam", &format!("Game {i}"), 0))
        .collect();
    let mut second = initial.clone();
    second.push(fake_game("steam:99", "steam", "Missing Game", 0));

    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink: EventSink = {
        let events = Arc::clone(&events);
        Arc::new(move |ev| events.lock().unwrap().push(ev.game_id))
    };
    let never_paused: PauseCheck = Arc::new(|| false);

    engine.enqueue(
        initial.clone(),
        None,
        false,
        Arc::clone(&sink),
        Arc::clone(&never_paused),
    );
    // Simulate second startup request + a newly discovered game arriving mid-pass.
    thread::sleep(Duration::from_millis(10));
    engine.enqueue(second, None, false, sink, never_paused);
    engine.wait_idle();

    assert_eq!(engine.passes_started(), 1, "must run a single pass");
    let processed = backend.processed_ids();
    assert_eq!(processed.len(), 13, "each game must be processed once");
    let unique: HashSet<&str> = processed.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), 13);
    assert!(unique.contains("steam:99"));
    assert!(
        backend.max_in_flight.load(Ordering::SeqCst) <= 4,
        "must never exceed 4 concurrent workers"
    );
    assert_eq!(events.lock().unwrap().len(), 13);
}

#[test]
fn batched_writes_coalesce_and_pinned_writes_immediately() {
    let dir = TempDir::new("batched_writes");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));

    for i in 0..50 {
        store.update_record(&format!("steam:{i}"), false, false, |r| {
            r.checked_at = 1000 + i;
        });
    }
    // Within the batch window, nothing is flushed to disk yet.
    assert_eq!(store.stats().index_writes, 0);
    assert!(!store.index_path().exists());

    // End-of-pass flush writes all 50 updates in one atomic write.
    store.flush_index();
    assert_eq!(store.stats().index_writes, 1);
    assert!(store.index_path().is_file());
    assert!(!store.index_path().with_extension("json.tmp").exists());

    // Flushing again when clean does zero writes.
    store.flush_index();
    assert_eq!(store.stats().index_writes, 1);

    // User-pinned artwork writes immediately without waiting for the batch timer.
    store.update_record("steam:1", true, false, |r| {
        r.pinned.push("poster".to_string());
    });
    assert_eq!(store.stats().index_writes, 2);

    // Periodic batch flush triggers once the batch interval has elapsed.
    let fast_store = CoverStore::new(dir.0.clone(), Duration::from_millis(30));
    fast_store.update_record("steam:2", false, false, |r| r.checked_at = 2000);
    assert_eq!(fast_store.stats().index_writes, 0);
    thread::sleep(Duration::from_millis(45));
    fast_store.update_record("steam:3", false, false, |r| r.checked_at = 2001);
    assert_eq!(fast_store.stats().index_writes, 1);

    let reloaded = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert!(reloaded.get_record("steam:1").is_pinned(ArtKind::Poster));
    assert_eq!(reloaded.get_record("steam:49").checked_at, 1049);
    assert_eq!(reloaded.get_record("steam:3").checked_at, 2001);
    assert_eq!(reloaded.stats().index_reads, 1);
}

#[test]
fn corrupted_index_is_preserved_as_abime() {
    let dir = TempDir::new("corrupted_index");
    let broken = b"{ not valid json at all";
    fs::write(dir.0.join("index.json"), broken).unwrap();

    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert_eq!(store.get_record("steam:1").checked_at, 0);
    assert_eq!(
        fs::read(dir.0.join("index.json.abime")).unwrap(),
        broken,
        "corrupted index must be moved to index.json.abime"
    );

    // Writing new data creates a clean index.json while keeping index.json.abime intact.
    store.update_record("steam:1", true, false, |r| r.checked_at = 42);
    assert_eq!(fs::read(dir.0.join("index.json.abime")).unwrap(), broken);
    let reloaded = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert_eq!(reloaded.get_record("steam:1").checked_at, 42);
}

#[test]
fn dir_cache_reads_once_and_tracks_downloads_and_deletions() {
    let dir = TempDir::new("dir_cache");
    let existing = dir.0.join("steam_1_poster.png");
    fs::write(&existing, fake_jpg(7)).unwrap();

    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    assert_eq!(
        store.cached_art_file("steam:1", ArtKind::Poster),
        Some(existing)
    );
    assert_eq!(store.cached_art_file("steam:2", ArtKind::Poster), None);
    assert_eq!(store.cached_art_file("steam:3", ArtKind::Hero), None);
    assert_eq!(store.stats().dir_reads, 1, "folder must be read only once");

    // Download adds to the in-memory map without re-reading the folder.
    let (saved, changed) = save_downloaded_image(
        &store,
        &ArtKind::Poster.stem("steam:2"),
        "jpg",
        &fake_jpg(9),
    )
    .unwrap();
    assert!(changed);
    assert_eq!(
        store.cached_art_file("steam:2", ArtKind::Poster),
        Some(saved)
    );
    assert_eq!(store.stats().dir_reads, 1);

    // Deletion updates the in-memory map immediately.
    store.remove_cached_file(&ArtKind::Poster.stem("steam:2"), "jpg");
    assert_eq!(store.cached_art_file("steam:2", ArtKind::Poster), None);
    assert_eq!(store.stats().dir_reads, 1);
}

#[test]
fn prioritizes_recently_played_then_pc_then_emulated() {
    let dir = TempDir::new("priority");
    let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(60)));
    let backend = Arc::new(FakeBackend::new(Duration::ZERO));
    // 1 worker guarantees deterministic pop order matching priority.
    let engine = Arc::new(ArtworkEngine::new(
        store,
        Arc::clone(&backend) as Arc<dyn ArtBackend>,
        1,
        Duration::from_millis(5),
    ));

    let games = vec![
        fake_game("emu:ds:1", "ds", "Zelda Phantom Hourglass", 0),
        fake_game("steam:2", "steam", "Cyberpunk", 0),
        fake_game("emu:switch:1", "switch", "Mario Kart 8", 500),
        fake_game("epic:1", "epic", "Alan Wake 2", 1000),
        fake_game("manual:1", "manual", "Celeste", 0),
        fake_game("emu:ps2:1", "ps2", "Shadow of the Colossus", 0),
    ];

    engine.enqueue(games, None, false, Arc::new(|_| {}), Arc::new(|| false));
    engine.wait_idle();

    assert_eq!(
        backend.processed_ids(),
        vec![
            "epic:1",       // played most recently (1000)
            "emu:switch:1", // played recently (500)
            "manual:1",     // unplayed PC (alphabetical: Celeste)
            "steam:2",      // unplayed PC (Cyberpunk)
            "emu:ps2:1",    // unplayed emulated (Shadow...)
            "emu:ds:1",     // unplayed emulated (Zelda...)
        ]
    );
}

#[test]
fn rate_limit_429_pauses_all_workers_and_stops_after_max_attempts() {
    // Part 1: real HTTP 429 + Retry-After pauses all threads together, then succeeds.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = Arc::clone(&hits);

    let server = thread::spawn(move || {
        for stream in listener.incoming().take(5) {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            let n = hits_srv.fetch_add(1, Ordering::SeqCst);
            let resp = if n == 0 {
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            } else {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
            };
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let limiter = Arc::new(RateLimiter::new(
        Duration::from_millis(50),
        Duration::from_secs(5),
        3,
    ));
    let url = format!("http://{addr}/art");
    let start = Instant::now();

    // Thread 1 triggers 429 with Retry-After: 1s.
    let agent1 = build_download_agent();
    let limiter1 = Arc::clone(&limiter);
    let url1 = url.clone();
    let t1 = thread::spawn(move || get_string_with_retry(&agent1, &url1, None, &limiter1));

    // Wait until first 429 was received, then fire 3 other threads: all must share the pause.
    while hits.load(Ordering::SeqCst) == 0 {
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(20));
    let others: Vec<_> = (0..3)
        .map(|_| {
            let agent = build_download_agent();
            let limiter = Arc::clone(&limiter);
            let url = url.clone();
            thread::spawn(move || {
                let res = get_string_with_retry(&agent, &url, None, &limiter);
                (res, Instant::now())
            })
        })
        .collect();

    assert!(matches!(t1.join().unwrap(), HttpFetch::Ok(ref b) if b == "ok"));
    for handle in others {
        let (res, finished_at) = handle.join().unwrap();
        assert!(matches!(res, HttpFetch::Ok(ref b) if b == "ok"));
        assert!(
            finished_at.duration_since(start) >= Duration::from_millis(850),
            "sibling worker must respect shared Retry-After pause"
        );
    }
    let _ = server.join();

    // Part 2: persistent 429 stops after max_attempts (no infinite retry).
    let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_srv = Arc::clone(&attempts);
    let server2 = thread::spawn(move || {
        for stream in listener2.incoming().take(3) {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            attempts_srv.fetch_add(1, Ordering::SeqCst);
            let resp = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0.05\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    let limiter2 = RateLimiter::new(Duration::from_millis(20), Duration::from_secs(1), 3);
    let agent2 = build_download_agent();
    let outcome = get_string_with_retry(
        &agent2,
        &format!("http://{addr2}/always429"),
        None,
        &limiter2,
    );
    assert!(matches!(outcome, HttpFetch::RateLimited));
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    let _ = server2.join();
}

#[test]
fn pauses_refresh_while_watchdog_is_active() {
    let dir = TempDir::new("watchdog_pause");
    let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(60)));
    let backend = Arc::new(FakeBackend::new(Duration::ZERO));
    let engine = Arc::new(ArtworkEngine::new(
        store,
        Arc::clone(&backend) as Arc<dyn ArtBackend>,
        4,
        Duration::from_millis(15),
    ));

    let paused = Arc::new(AtomicBool::new(true));
    let pause_check: PauseCheck = {
        let paused = Arc::clone(&paused);
        Arc::new(move || paused.load(Ordering::SeqCst))
    };
    let games: Vec<DetectedGame> = (0..6)
        .map(|i| fake_game(&format!("steam:{i}"), "steam", &format!("Game {i}"), 0))
        .collect();

    engine.enqueue(games, None, false, Arc::new(|_| {}), pause_check);
    thread::sleep(Duration::from_millis(60));
    assert!(
        backend.processed_ids().is_empty(),
        "no game should be processed while watchdog is active"
    );

    paused.store(false, Ordering::SeqCst);
    engine.wait_idle();
    assert_eq!(backend.processed_ids().len(), 6);
}

#[test]
fn emits_cover_ready_only_when_artwork_actually_changes() {
    let dir = TempDir::new("event_dedup");
    let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
    let backend = FakeBackend::new(Duration::ZERO);
    let mut game = fake_game("steam:42", "steam", "Portal 2", 0);

    // First refresh downloads and emits once.
    let first = refresh_game_with(&store, &backend, None, &game, true).expect("first event");
    assert!(first.cover_data_url.is_some());
    first.apply_to(&mut game);

    // Forced refresh with identical bytes (even with a new version token) emits nothing.
    *backend.version_tag.lock().unwrap() = "v2".to_string();
    let unchanged = refresh_game_with(&store, &backend, None, &game, true);
    assert!(
        unchanged.is_none(),
        "identical image bytes must not emit a redundant cover-ready event"
    );

    // Forced refresh with new image bytes emits a new event.
    *backend.version_tag.lock().unwrap() = "v3".to_string();
    backend.image_seed.store(99, Ordering::Relaxed);
    let updated = refresh_game_with(&store, &backend, None, &game, true);
    assert!(updated.is_some());
}

#[test]
fn benchmark_before_after_300_games() {
    let mut games = Vec::with_capacity(300);
    for i in 0..41 {
        let played = if i < 5 { 10_000 - i as u64 } else { 0 };
        games.push(fake_game(
            &format!("steam:{}", 1000 + i),
            "steam",
            &format!("PC Game {i}"),
            played,
        ));
    }
    for i in 0..259 {
        games.push(fake_game(
            &format!("emu:ds:{i}"),
            "ds",
            &format!("Retro Game {i}"),
            0,
        ));
    }

    let fake_download_delay = Duration::from_millis(2);
    let payload = fake_jpg(42);

    // --- BEFORE: legacy behavior (2 startup passes, sequential, per-game index read/write & stat) ---
    let before_dir = TempDir::new("bench_before");
    let before_index = before_dir.0.join("index.json");
    let mut before_reads: u64 = 0;
    let mut before_writes: u64 = 0;
    let before_start = Instant::now();
    let now = now_secs();

    for pass in 0..2 {
        for game in &games {
            // Legacy load_record reads & parses full index.json
            before_reads += 1;
            let record = fs::read_to_string(&before_index)
                .ok()
                .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok())
                .and_then(|mut idx| idx.remove(&game.id))
                .unwrap_or_default();
            if now.saturating_sub(record.checked_at) < REFRESH_AFTER_SECS {
                continue;
            }
            // Legacy find_cached_file checks 3 extensions per kind
            for kind in ArtKind::ALL {
                let stem = kind.stem(&game.id);
                for ext in ART_EXTENSIONS {
                    let _ = before_dir.0.join(format!("{stem}.{ext}")).is_file();
                }
            }
            // Legacy sequential fake download + second load_record before download
            before_reads += 1;
            let _ = fs::read_to_string(&before_index)
                .ok()
                .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok());
            thread::sleep(fake_download_delay);
            let stem = ArtKind::Poster.stem(&game.id);
            let dest = before_dir.0.join(format!("{stem}.jpg"));
            let part = before_dir.0.join(format!("{stem}.part"));
            fs::write(&part, &payload).unwrap();
            fs::rename(&part, &dest).unwrap();
            let _ = game_art_url(&dest, ArtKind::Poster);

            // Legacy update_record reads full index.json and writes atomically per game
            before_reads += 1;
            let mut index = fs::read_to_string(&before_index)
                .ok()
                .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok())
                .unwrap_or_default();
            let entry = index.entry(game.id.clone()).or_default();
            entry
                .versions
                .insert("poster".to_string(), format!("{}:v1", game.id));
            entry.checked_at = now;
            let json = serde_json::to_string_pretty(&index).unwrap();
            write_atomic_file(&before_index, &json).unwrap();
            before_writes += 1;
        }
        if pass == 0 {
            // Second startup pass immediately follows as in spawn_first_scan + get_bootstrap_state.
        }
    }
    let before_elapsed = before_start.elapsed();

    // --- AFTER: in-memory index + dir cache + 4 workers + coalesced startup passes ---
    let after_dir = TempDir::new("bench_after");
    let store = Arc::new(CoverStore::new(after_dir.0.clone(), Duration::from_secs(2)));
    let backend = Arc::new(FakeBackend::new(fake_download_delay));
    let engine = Arc::new(ArtworkEngine::new(
        Arc::clone(&store),
        Arc::clone(&backend) as Arc<dyn ArtBackend>,
        4,
        Duration::from_millis(10),
    ));

    let events = Arc::new(AtomicUsize::new(0));
    let sink: EventSink = {
        let events = Arc::clone(&events);
        Arc::new(move |_| {
            events.fetch_add(1, Ordering::Relaxed);
        })
    };
    let never_paused: PauseCheck = Arc::new(|| false);

    let after_start = Instant::now();
    engine.enqueue(
        games.clone(),
        None,
        false,
        Arc::clone(&sink),
        Arc::clone(&never_paused),
    );
    // Second startup trigger merges into the running pass instead of restarting.
    engine.enqueue(games, None, false, sink, never_paused);
    engine.wait_idle();
    let after_elapsed = after_start.elapsed();

    let stats = store.stats();
    println!(
        "BENCH 300 games | BEFORE: reads={before_reads} writes={before_writes} time={:?} | AFTER: reads={} writes={} dir_reads={} passes={} events={} time={:?}",
        before_elapsed,
        stats.index_reads,
        stats.index_writes,
        stats.dir_reads,
        engine.passes_started(),
        events.load(Ordering::Relaxed),
        after_elapsed
    );

    assert_eq!(before_reads, 1200);
    assert_eq!(before_writes, 300);
    assert_eq!(stats.index_reads, 1);
    assert!(
        stats.index_writes <= 2,
        "expected <= 2 writes, got {}",
        stats.index_writes
    );
    assert_eq!(stats.dir_reads, 1);
    assert_eq!(engine.passes_started(), 1);
    assert_eq!(events.load(Ordering::Relaxed), 300);
    assert!(
        after_elapsed < before_elapsed,
        "after ({after_elapsed:?}) must be faster than before ({before_elapsed:?})"
    );
}

#[test]
fn sgdb_artwork_url_allowlist_blocks_ssrf_and_non_sgdb_hosts() {
    assert!(is_allowed_sgdb_image_url(
        "https://cdn2.steamgriddb.com/grid/abc123.png"
    ));
    assert!(is_allowed_sgdb_image_url(
        "https://cdn.steamgriddb.com/hero/abc123.jpg"
    ));
    assert!(!is_allowed_sgdb_image_url("http://cdn2.steamgriddb.com/grid/a.png"));
    assert!(!is_allowed_sgdb_image_url("https://127.0.0.1/secret.png"));
    assert!(!is_allowed_sgdb_image_url("https://cdn2.steamgriddb.com@evil.com/a.png"));
    assert!(!is_allowed_sgdb_image_url("https://cdn2.steamgriddb.com:8443/a.png"));
    assert!(!is_allowed_sgdb_image_url("https://evilsteamgriddb.com/a.png"));
}

/// Fills the cache of the folder given by APPDATA: run it with a temporary one.
#[test]
#[ignore = "downloads pictures from the shops"]
fn real_artwork() {
    let key = env::var("VESPER_TEST_SGDB_KEY").ok();
    let (persisted, _) = crate::settings::load_state();
    let mut library = crate::stores::scan_all_stores(
        &persisted.local_last_played,
        None,
        &persisted.manual_games,
        &[],
        &persisted.emulation,
        &persisted.watched_folders,
    );
    let store = global_store();
    let backend = RealArtBackend::new(global_rate_limiter());
    for game in &mut library.games {
        let event = refresh_game_with(&store, &backend, key.as_deref(), game, false);
        let again = refresh_game_with(&store, &backend, key.as_deref(), game, false).is_some();
        if let Some(event) = event {
            event.apply_to(game);
        }
        println!(
            "{} | poster {} hero {} logo {} again {again} | {:?}",
            game.title,
            cached_art_file(&game.id, ArtKind::Poster).is_some(),
            cached_art_file(&game.id, ArtKind::Hero).is_some(),
            cached_art_file(&game.id, ArtKind::Logo).is_some(),
            game.details
        );
    }
    store.flush_index();
    if let Ok(out) = env::var("VESPER_TEST_OUT") {
        fs::write(out, serde_json::to_string(&library).unwrap()).unwrap();
    }
}

#[test]
fn only_what_looks_like_a_key_is_taken_from_the_clipboard() {
    let key = "0123456789abcdef0123456789abcdef";
    assert_eq!(sgdb_key_in(key), Some(key));
    assert_eq!(sgdb_key_in(&format!("  {key}\r\n")), Some(key));
    // Whatever else was copied never leaves the PC
    for other in ["", "hunter2", "https://www.steamgriddb.com/profile/preferences/api", "my key is 0123456789abcdef0123456789abcdef"] {
        assert_eq!(sgdb_key_in(other), None, "{other}");
    }
    assert_eq!(sgdb_key_in(&"a".repeat(65)), None);
}

#[test]
fn a_key_is_kept_only_if_steamgriddb_accepts_it() {
    let answer = |status: &'static str| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap();
            let _ = stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
            String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase()
        });
        let checked = check_sgdb_key_at(&base, "abc123");
        assert!(server.join().unwrap().contains("authorization: bearer abc123"));
        checked
    };
    assert_eq!(answer("200 OK"), Ok(()));
    let refused = answer("401 Unauthorized").unwrap_err();
    let away = answer("503 Service Unavailable").unwrap_err();
    assert_ne!(refused, away, "a site that is down does not make the key wrong");
}

#[test]
#[ignore = "asks the real site, with a key that does not exist"]
fn real_steamgriddb_refuses_a_wrong_key() {
    let answer = check_sgdb_key("0123456789abcdef0123456789abcdef").unwrap_err();
    println!("{answer}");
    assert!(answer.contains("reconna") || answer.contains("recognize"), "{answer}");
}

/// SteamGridDB answers a Steam number it cannot read with some other game.
#[test]
fn a_game_added_to_steam_by_hand_is_looked_up_by_its_name() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).unwrap_or(0);
            let body = if String::from_utf8_lossy(&buf[..n]).starts_with("GET /games/steam/") {
                r#"{"success":true,"data":{"id":1,"name":"Skullgirls"}}"#
            } else {
                r#"{"success":true,"data":[{"id":2,"name":"Red Dead Redemption 2"}]}"#
            };
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(format!("{head}{body}").as_bytes());
        }
    });
    let agent = build_download_agent();
    let limiter = RateLimiter::new(Duration::from_millis(20), Duration::from_secs(1), 1);
    let found = |id: &str| {
        let game = fake_game(id, "steam", "Red Dead Redemption 2", 0);
        match resolve_sgdb_game_id_at(&base, &agent, &limiter, "key", &game) {
            HttpFetch::Ok(found) => found,
            _ => panic!("no answer"),
        }
    };
    assert_eq!(found("steam:shortcut_red-dead-redemption-2"), Some(2));
    assert_eq!(found("steam:245170"), Some(1), "a game sold by Steam keeps its number");
}

#[test]
fn a_shortcut_never_uses_its_id_as_a_steam_number() {
    let urls = |id: &str| build_fallback_cover_urls(&fake_game(id, "steam", "Red Dead Redemption 2", 0));
    assert!(urls("steam:shortcut_red-dead-redemption-2").is_empty());
    assert_eq!(urls("steam:1174180").len(), 3);
}

#[test]
fn wrong_pictures_of_shortcuts_are_forgotten_once() {
    let dir = TempDir::new("shortcuts");
    let (shortcut, chosen, sold) = ("steam:shortcut_red-dead", "steam:shortcut_mine", "steam:1");
    let sgdb = "https://cdn2.steamgriddb.com/logo/a.png";
    let save = |store: &CoverStore, id: &str, kind: ArtKind, version: &str| {
        fs::write(dir.0.join(format!("{}.png", kind.stem(id))), b"x").unwrap();
        store.update_record(id, true, false, |r| {
            r.versions.insert(kind.name().into(), version.into());
            r.checked_at = 42;
        });
    };
    let old = CoverStore::new(dir.0.clone(), Duration::ZERO);
    save(&old, shortcut, ArtKind::Logo, sgdb);
    save(&old, shortcut, ArtKind::Square, sgdb);
    save(&old, shortcut, ArtKind::Hero, "https://store-images.s-microsoft.com/image/a");
    save(&old, chosen, ArtKind::Logo, sgdb);
    save(&old, sold, ArtKind::Logo, sgdb);
    for id in [shortcut, chosen, sold] {
        old.update_record(id, true, false, |r| r.by_name = false);
    }
    old.update_record(chosen, true, false, |r| r.pinned.push("logo".into()));

    let store = CoverStore::new(dir.0.clone(), Duration::ZERO);
    store.forget_shortcut_pictures();
    assert!(store.cached_art_file(shortcut, ArtKind::Logo).is_none());
    assert!(store.cached_art_file(shortcut, ArtKind::Square).is_none());
    assert!(store.cached_art_file(shortcut, ArtKind::Hero).is_some(), "the shop looks for the name");
    let record = store.get_record(shortcut);
    assert_eq!((record.checked_at, record.versions.len()), (0, 1), "looked up again");
    assert!(store.cached_art_file(chosen, ArtKind::Logo).is_some(), "chosen by the user");
    assert!(store.cached_art_file(sold, ArtKind::Logo).is_some());
    assert_eq!(store.get_record(sold).checked_at, 42);

    // The right one, found since then, stays
    save(&store, shortcut, ArtKind::Logo, sgdb);
    save(&store, "steam:shortcut_new", ArtKind::Logo, sgdb);
    let next = CoverStore::new(dir.0.clone(), Duration::ZERO);
    next.forget_shortcut_pictures();
    assert!(next.cached_art_file(shortcut, ArtKind::Logo).is_some());
    assert!(next.cached_art_file("steam:shortcut_new", ArtKind::Logo).is_some());
}
