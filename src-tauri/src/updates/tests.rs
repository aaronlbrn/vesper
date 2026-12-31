use super::*;

fn temp_dir(tag: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "vesper_updates_{tag}_{}_{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn steam_acf(m: &SteamUpdateManifest) -> String {
    format!(
        r#""AppState"
{{
    "appid" "{}"
    "Universe" "1"
    "name" "{}"
    "StateFlags" "{}"
    "installdir" "{}"
    "buildid" "{}"
    "BytesToDownload" "{}"
    "BytesDownloaded" "{}"
    "BytesToStage" "{}"
    "BytesStaged" "{}"
    "TargetBuildID" "{}"
    "ScheduledAutoUpdate" "{}"
    "UserConfig"
    {{
        "name" "nested_should_not_override"
    }}
}}
"#,
        m.appid,
        m.name,
        m.state_flags,
        m.name,
        m.buildid,
        m.bytes_to_download,
        m.bytes_downloaded,
        m.bytes_to_stage,
        m.bytes_staged,
        m.target_build_id,
        m.scheduled_auto_update
    )
}

#[test]
fn update_state_serializes_in_lowercase() {
    assert_eq!(
        serde_json::to_string(&UpdateState::Queued).unwrap(),
        "\"queued\""
    );
    assert_eq!(
        serde_json::to_string(&UpdateState::Downloading).unwrap(),
        "\"downloading\""
    );
    assert_eq!(
        serde_json::to_string(&UpdateState::Paused).unwrap(),
        "\"paused\""
    );
    assert_eq!(
        serde_json::to_string(&UpdateState::Installing).unwrap(),
        "\"installing\""
    );
    assert_eq!(
        serde_json::to_string(&UpdateState::Available).unwrap(),
        "\"available\""
    );
}

#[test]
fn steam_installed_up_to_date_and_tools_never_appear() {
    // StateFlags = 4 (installed and up to date), even with TargetBuildID = 0.
    let up_to_date = steam_acf(&SteamUpdateManifest {
        appid: "431960".into(),
        name: "Wallpaper Engine".into(),
        state_flags: 4,
        buildid: 27098361,
        ..Default::default()
    });
    let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&up_to_date) else {
        panic!("should parse");
    };
    assert_eq!(parsed.name, "Wallpaper Engine");
    assert!(steam_manifest_to_update(&parsed).is_none());

    // StateFlags = 4 | 64 (installed and currently running).
    let running = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: 68,
        buildid: 100,
        target_build_id: 100,
        ..Default::default()
    });
    let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&running) else {
        panic!("should parse");
    };
    assert!(steam_manifest_to_update(&parsed).is_none());

    // StateFlags = 2048 | 4 (uninstalling).
    let uninstalling = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: 2052,
        buildid: 100,
        target_build_id: 100,
        ..Default::default()
    });
    let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&uninstalling)
    else {
        panic!("should parse");
    };
    assert!(steam_manifest_to_update(&parsed).is_none());

    // Steamworks Common Redistributables (228980) must be excluded even with UpdateRequired.
    let tool = steam_acf(&SteamUpdateManifest {
        appid: "228980".into(),
        name: "Steamworks Common Redistributables".into(),
        state_flags: 6,
        bytes_to_download: 1000,
        buildid: 1,
        target_build_id: 2,
        ..Default::default()
    });
    let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&tool) else {
        panic!("should parse");
    };
    assert!(steam_manifest_to_update(&parsed).is_none());
}

#[test]
fn steam_classifies_all_update_and_install_states() {
    // Available / scheduled update (StateFlags = 6 = FullyInstalled | UpdateRequired).
    let available = steam_acf(&SteamUpdateManifest {
        appid: "1097150".into(),
        name: "Fall Guys".into(),
        state_flags: 6,
        bytes_to_download: 75_060_048,
        buildid: 24457741,
        target_build_id: 26765941,
        scheduled_auto_update: 1797995208,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&available) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.game_id, "steam:1097150");
    assert_eq!(u.store, "steam");
    assert_eq!(u.state, UpdateState::Available);
    assert_eq!(u.downloaded, None);
    assert_eq!(u.total, Some(75_060_048));
    assert_eq!(u.progress, None);
    assert!(!u.new_install);

    // Downloading new install (UpdateRequired | UpdateRunning | UpdateStarted | Downloading).
    let flags_dl_new = STEAM_STATE_UPDATE_REQUIRED
        | STEAM_STATE_UPDATE_RUNNING
        | STEAM_STATE_UPDATE_STARTED
        | STEAM_STATE_DOWNLOADING;
    let dl_new = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: flags_dl_new,
        bytes_downloaded: 250,
        bytes_to_download: 1000,
        target_build_id: 500,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&dl_new) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Downloading);
    assert_eq!(u.downloaded, Some(250));
    assert_eq!(u.total, Some(1000));
    assert!((u.progress.unwrap() - 0.25).abs() < 1e-5);
    assert!(u.new_install);

    // Downloading + Staging simultaneously, bytes still left to download -> Downloading.
    let dl_and_stage = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_DOWNLOADING
            | STEAM_STATE_STAGING,
        bytes_downloaded: 500,
        bytes_to_download: 1000,
        bytes_staged: 200,
        bytes_to_stage: 2000,
        buildid: 100,
        target_build_id: 101,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&dl_and_stage) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Downloading);
    assert_eq!(u.downloaded, Some(500));
    assert_eq!(u.total, Some(1000));
    assert!(!u.new_install);

    // Staging after download finished -> Installing with staging progress.
    let staging = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_RUNNING
            | STEAM_STATE_STAGING,
        bytes_downloaded: 1000,
        bytes_to_download: 1000,
        bytes_staged: 1500,
        bytes_to_stage: 2000,
        buildid: 100,
        target_build_id: 101,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&staging) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Installing);
    assert_eq!(u.downloaded, Some(1500));
    assert_eq!(u.total, Some(2000));
    assert!((u.progress.unwrap() - 0.75).abs() < 1e-5);

    // Paused update.
    let paused = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_PAUSED
            | STEAM_STATE_UPDATE_STARTED,
        bytes_downloaded: 400,
        bytes_to_download: 1000,
        buildid: 100,
        target_build_id: 101,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&paused) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Paused);
    assert_eq!(u.downloaded, Some(400));
    assert_eq!(u.total, Some(1000));

    // Queued update (UpdateStarted without Running/Paused).
    let queued = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_STARTED,
        bytes_to_download: 1000,
        buildid: 100,
        target_build_id: 101,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&queued) else {
        panic!("valid");
    };
    assert!(m.has_newer_target_build());
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Queued);
    assert!(!u.new_install);

    // Scheduled update (UpdateStarted + ScheduledAutoUpdate > 0 + 0 downloaded) -> Available.
    let scheduled = steam_acf(&SteamUpdateManifest {
        appid: "1245620".into(),
        name: "ELDEN RING".into(),
        state_flags: STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_STARTED,
        bytes_to_download: 1000,
        buildid: 100,
        target_build_id: 101,
        scheduled_auto_update: 1797995208,
        ..Default::default()
    });
    let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&scheduled) else {
        panic!("valid");
    };
    let u = steam_manifest_to_update(&m).unwrap();
    assert_eq!(u.state, UpdateState::Available);
    assert!(!u.new_install);
}

#[test]
fn steam_partial_write_keeps_previous_state_without_flickering() {
    let dir = temp_dir("steam_partial");
    let steamapps = dir.join("steamapps");
    fs::create_dir_all(&steamapps).unwrap();
    let manifest_path = steamapps.join("appmanifest_1245620.acf");

    let flags_dl = STEAM_STATE_FULLY_INSTALLED
        | STEAM_STATE_UPDATE_REQUIRED
        | STEAM_STATE_UPDATE_RUNNING
        | STEAM_STATE_UPDATE_STARTED
        | STEAM_STATE_DOWNLOADING;

    fs::write(
        &manifest_path,
        steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: flags_dl,
            bytes_downloaded: 1_000,
            bytes_to_download: 10_000,
            buildid: 1,
            target_build_id: 2,
            ..Default::default()
        }),
    )
    .unwrap();

    let sources = UpdateSources {
        epic_launcher_dir: None,
        steam_libraries: vec![dir.clone()],
        ..Default::default()
    };
    let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
    let t0 = Instant::now();
    let wall = SystemTime::now();

    let r0 = tracker.poll_sources(&sources, t0, wall);
    assert_eq!(r0.len(), 1);
    assert_eq!(r0[0].downloaded, Some(1_000));
    assert_eq!(r0[0].speed, None);

    // Simulate Steam truncating the manifest mid-write.
    fs::write(
        &manifest_path,
        "\"AppState\"\n{\n\t\"appid\"\t\t\"1245620\"\n",
    )
    .unwrap();
    let r1 = tracker.poll_sources(&sources, t0 + Duration::from_secs(2), wall);
    assert_eq!(
        r1.len(),
        1,
        "must keep previous entry instead of flickering"
    );
    assert_eq!(r1[0].downloaded, Some(1_000));
    assert_eq!(r1[0].state, UpdateState::Downloading);

    // Steam finishes writing updated byte count at t0 + 4s (4000 bytes over 4s = 1000 B/s).
    // The file has its first size again: only its date tells them apart, and it moves by steps.
    std::thread::sleep(Duration::from_millis(50));
    fs::write(
        &manifest_path,
        steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: flags_dl,
            bytes_downloaded: 5_000,
            bytes_to_download: 10_000,
            buildid: 1,
            target_build_id: 2,
            ..Default::default()
        }),
    )
    .unwrap();
    let r2 = tracker.poll_sources(&sources, t0 + Duration::from_secs(4), wall);
    assert_eq!(r2.len(), 1);
    assert_eq!(r2[0].downloaded, Some(5_000));
    assert_eq!(r2[0].speed, Some(1_000));

    // Update completes (StateFlags = 4) -> disappears cleanly.
    fs::write(
        &manifest_path,
        steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: 4,
            buildid: 2,
            target_build_id: 2,
            ..Default::default()
        }),
    )
    .unwrap();
    let r3 = tracker.poll_sources(&sources, t0 + Duration::from_secs(6), wall);
    assert!(r3.is_empty());

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn speed_smoothing_handles_flushes_changes_and_stalls() {
    let t0 = Instant::now();
    let mut s = SpeedSample::new(UpdateState::Downloading, 0, t0);

    // No progress yet after 2s (Steam hasn't flushed) -> still None, baseline kept at t0.
    assert_eq!(
        s.update(UpdateState::Downloading, 0, t0 + Duration::from_secs(2)),
        None
    );

    // 40 MB after 4s -> 10 MB/s.
    assert_eq!(
        s.update(
            UpdateState::Downloading,
            40_000_000,
            t0 + Duration::from_secs(4)
        ),
        Some(10_000_000)
    );

    // 2s later, no flush yet -> keeps previous smoothed speed instead of dipping to 0.
    assert_eq!(
        s.update(
            UpdateState::Downloading,
            40_000_000,
            t0 + Duration::from_secs(6)
        ),
        Some(10_000_000)
    );

    // 2s later (4s since last delta), 8 MB more -> 2 MB/s instant, smoothed = 0.35*2M + 0.65*10M = 7.2M.
    assert_eq!(
        s.update(
            UpdateState::Downloading,
            48_000_000,
            t0 + Duration::from_secs(8)
        ),
        Some(7_200_000)
    );

    // Stalled past timeout -> cleared to None.
    assert_eq!(
        s.update(
            UpdateState::Downloading,
            48_000_000,
            t0 + Duration::from_secs(25)
        ),
        None
    );

    // Switching to Installing resets baseline so staging bytes aren't subtracted from download bytes.
    assert_eq!(
        s.update(
            UpdateState::Installing,
            100_000_000,
            t0 + Duration::from_secs(27)
        ),
        None
    );
}

#[test]
fn epic_detects_pending_incomplete_and_egstore_without_false_positives() {
    let dir = temp_dir("epic");
    let manifests = dir.join("Manifests");
    let pending_dir = manifests.join("Pending");
    fs::create_dir_all(&pending_dir).unwrap();

    // 1. Installed game with an EMPTY .egstore/Pending folder -> must NOT be reported!
    let idle_game = dir.join("IdleGame");
    fs::create_dir_all(idle_game.join(".egstore").join("Pending")).unwrap();
    fs::write(idle_game.join(".egstore").join("AAA.manifest"), b"ok").unwrap();
    let idle_json = serde_json::json!({
        "DisplayName": "Idle Game",
        "InstallLocation": idle_game.to_string_lossy(),
        "AppName": "IdleApp",
        "CatalogNamespace": "ns1",
        "CatalogItemId": "id1",
        "bIsIncompleteInstall": false,
        "AppCategories": ["games"]
    });
    fs::write(manifests.join("AAA.item"), idle_json.to_string()).unwrap();

    // 2. Installed game currently updating (non-empty .egstore/bps).
    let updating_game = dir.join("UpdatingGame");
    fs::create_dir_all(updating_game.join(".egstore").join("bps").join("Install")).unwrap();
    fs::write(
        updating_game
            .join(".egstore")
            .join("bps")
            .join("Install")
            .join("chunk.01"),
        b"data",
    )
    .unwrap();
    let upd_json = serde_json::json!({
        "DisplayName": "RocketLeague",
        "InstallLocation": updating_game.to_string_lossy(),
        "AppName": "Sugar",
        "CatalogNamespace": "ns2",
        "CatalogItemId": "id2",
        "bIsIncompleteInstall": false,
        "AppCategories": ["games"]
    });
    fs::write(manifests.join("BBB.item"), upd_json.to_string()).unwrap();

    // 3. Brand new install in Manifests/Pending (not yet in Manifests/).
    let new_game = dir.join("NewGame");
    let new_json = serde_json::json!({
        "DisplayName": "Alan Wake 2",
        "InstallLocation": new_game.to_string_lossy(),
        "AppName": "AlanWake2",
        "CatalogNamespace": "ns3",
        "CatalogItemId": "id3",
        "bIsIncompleteInstall": true,
        "AppCategories": ["games"]
    });
    fs::write(pending_dir.join("CCC.item"), new_json.to_string()).unwrap();

    // 4. Incomplete install with stale/no staging -> Paused, new_install = true.
    let paused_game = dir.join("PausedGame");
    fs::create_dir_all(&paused_game).unwrap();
    let paused_json = serde_json::json!({
        "DisplayName": "Control",
        "InstallLocation": paused_game.to_string_lossy(),
        "AppName": "ControlApp",
        "CatalogNamespace": "ns4",
        "CatalogItemId": "id4",
        "bIsIncompleteInstall": true,
        "AppCategories": ["games"]
    });
    fs::write(manifests.join("DDD.item"), paused_json.to_string()).unwrap();

    let sources = UpdateSources {
        epic_launcher_dir: None,
        epic_manifest_dirs: vec![manifests],
        ..Default::default()
    };
    let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
    let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());

    // IdleGame must NOT be present.
    assert!(!updates.iter().any(|u| u.game_id == "epic:IdleApp"));
    assert_eq!(updates.len(), 3);

    // Sorted: Downloading -> Queued -> Paused.
    assert_eq!(updates[0].game_id, "epic:Sugar");
    assert_eq!(updates[0].title, "Rocket League");
    assert_eq!(updates[0].state, UpdateState::Downloading);
    assert_eq!(updates[0].progress, None);
    assert_eq!(updates[0].downloaded, None);
    assert_eq!(updates[0].total, None);
    assert!(!updates[0].new_install);

    assert_eq!(updates[1].game_id, "epic:AlanWake2");
    assert_eq!(updates[1].state, UpdateState::Queued);
    assert_eq!(updates[1].progress, None);
    assert!(updates[1].new_install);

    assert_eq!(updates[2].game_id, "epic:ControlApp");
    assert_eq!(updates[2].state, UpdateState::Paused);
    assert_eq!(updates[2].progress, None);
    assert!(updates[2].new_install);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn epic_pending_update_of_installed_game_is_not_new_install_and_handles_partial_json() {
    let dir = temp_dir("epic_update");
    let manifests = dir.join("Manifests");
    let pending_dir = manifests.join("Pending");
    let game_dir = dir.join("Fortnite");
    fs::create_dir_all(&pending_dir).unwrap();
    fs::create_dir_all(&game_dir).unwrap();

    let item = serde_json::json!({
        "DisplayName": "Fortnite",
        "InstallLocation": game_dir.to_string_lossy(),
        "AppName": "Fortnite",
        "CatalogNamespace": "fn",
        "CatalogItemId": "fn_id",
        "bIsIncompleteInstall": false,
        "AppCategories": ["games"]
    });
    fs::write(manifests.join("FN.item"), item.to_string()).unwrap();
    let pending_path = pending_dir.join("FN_new.item");
    fs::write(&pending_path, item.to_string()).unwrap();

    let sources = UpdateSources {
        epic_launcher_dir: None,
        epic_manifest_dirs: vec![manifests],
        ..Default::default()
    };
    let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
    let t0 = Instant::now();
    let wall = SystemTime::now();

    let r0 = tracker.poll_sources(&sources, t0, wall);
    assert_eq!(r0.len(), 1);
    assert_eq!(r0[0].game_id, "epic:Fortnite");
    assert_eq!(r0[0].state, UpdateState::Queued);
    assert!(!r0[0].new_install);

    // Truncate pending manifest mid-write -> previous state is preserved.
    fs::write(&pending_path, "{\"DisplayName\": \"Fort").unwrap();
    let r1 = tracker.poll_sources(&sources, t0 + Duration::from_secs(2), wall);
    assert_eq!(r1.len(), 1);
    assert_eq!(r1[0].game_id, "epic:Fortnite");
    assert_eq!(r1[0].state, UpdateState::Queued);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn epic_new_launcher_reports_waiting_updates_and_groups_add_ons() {
    use crate::stores::epic_launcher::tests::{available, transition};
    let dir = temp_dir("eglv2");
    let manifests = dir.join("Manifests");
    let catalog = epic_launcher::catalog_path(&dir);
    fs::create_dir_all(&manifests).unwrap();
    fs::create_dir_all(dir.join("logs")).unwrap();
    fs::create_dir_all(catalog.parent().unwrap()).unwrap();
    for (app, item, version) in [("9631", "among", "7489"), ("Sugar", "rl", "62"), ("Fortnite", "fn1", "44")] {
        let json = serde_json::json!({
            "DisplayName": app, "AppName": app, "AppVersionString": version,
            "CatalogItemId": item, "CatalogNamespace": "ns", "AppCategories": ["games"]
        });
        fs::write(manifests.join(format!("{app}.item")), json.to_string()).unwrap();
    }
    let item = |id: &str, title: &str, main: Option<&str>| {
        serde_json::json!({ "item": {
            "id": id, "namespace": "ns", "title": title, "keyImages": [],
            "mainGameItem": main.map(|m| serde_json::json!({ "id": m }))
        }})
    };
    let json = serde_json::json!({ "items": {
        "among": item("among", "Among Us", None),
        "fn1": item("fn1", "Fortnite", None),
        "lego": item("lego", "Contenu de LEGO Fortnite", Some("fn1")),
        "new": item("new", "Alan Wake 2", None),
        "broken": { "item": { "id": 12 } }
    }});
    fs::write(&catalog, json.to_string()).unwrap();

    let log = [
        available("ns:among:9631", "7489", "7793"),
        // Already updated: the manifest moved on to 62
        available("ns:rl:Sugar", "61", "62"),
        transition("ns:fn1:Fortnite", "Some(Queued)", "Updating"),
        available("ns:lego:LegoApp", "43", "44"),
        transition("ns:new:Wake", "Some(CanInstall)", "Queued"),
        // Neither installed nor being installed
        available("ns:ghost:Ghost", "1", "2"),
    ]
    .concat();
    fs::write(dir.join("logs").join("EpicGamesLauncher_2026-12-19_08-30-32.log"), log).unwrap();

    let sources = UpdateSources {
        epic_manifest_dirs: vec![manifests],
        epic_launcher_dir: Some(dir.clone()),
        ..Default::default()
    };
    let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
    let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());
    let mut seen: Vec<_> = updates
        .iter()
        .map(|u| (u.game_id.as_str(), u.title.as_str(), u.state, u.new_install))
        .collect();
    seen.sort_by_key(|u| u.0);
    assert_eq!(
        seen,
        [
            ("epic:9631", "Among Us", UpdateState::Available, false),
            ("epic:Fortnite", "Fortnite", UpdateState::Downloading, false),
            ("epic:Wake", "Alan Wake 2", UpdateState::Queued, true),
        ]
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn current_returns_immediately() {
    let _ = current();
}

#[test]
fn riot_reports_only_installed_products_with_available_update() {
    let dir = temp_dir("riot");
    let meta = dir.join("Metadata");
    let val_install = dir.join("VALORANT").join("live");
    let lol_install = dir.join("LoL").join("live");
    fs::create_dir_all(&val_install).unwrap();
    fs::create_dir_all(&lol_install).unwrap();

    let add_riot = |name: &str, install: Option<&Path>, avail: bool, req: bool| {
        let folder = meta.join(name);
        fs::create_dir_all(&folder).unwrap();
        let mut yaml = "patching_policy: \"manual\"\n".to_string();
        if let Some(p) = install {
            yaml += &format!(
                "product_install_full_path: \"{}\"\n",
                p.to_string_lossy().replace('\\', "/")
            );
        }
        fs::write(folder.join(format!("{name}.product_settings.yaml")), yaml).unwrap();
        let status = serde_json::json!({
            "productSessionId": "test",
            "status": { "updateAvailable": avail, "updateRequired": req }
        });
        fs::write(
            folder.join(format!("{name}.update-status.json")),
            status.to_string(),
        )
        .unwrap();
    };

    add_riot("valorant.live", Some(&val_install), false, false);
    add_riot("league_of_legends.live", Some(&lol_install), true, false);
    add_riot("bacon.live", None, true, true);

    let sources = UpdateSources {
        epic_launcher_dir: None,
        riot_metadata_dir: Some(meta),
        ..Default::default()
    };
    let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
    let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());

    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].game_id, "riot:league_of_legends.live");
    assert_eq!(updates[0].store, "riot");
    assert_eq!(updates[0].title, "League of Legends");
    assert_eq!(updates[0].state, UpdateState::Available);
    assert_eq!(updates[0].progress, None);
    assert!(!updates[0].new_install);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn poll_interval_speeds_up_only_for_active_states() {
    let make = |state| GameUpdate {
        game_id: "steam:1".to_string(),
        store: "steam".to_string(),
        title: "Test".to_string(),
        state,
        progress: None,
        downloaded: None,
        total: None,
        speed: None,
        new_install: false,
    };

    assert_eq!(poll_interval(&[]), IDLE_POLL_INTERVAL);
    assert_eq!(
        poll_interval(&[make(UpdateState::Available)]),
        IDLE_POLL_INTERVAL
    );
    assert_eq!(
        poll_interval(&[make(UpdateState::Paused)]),
        IDLE_POLL_INTERVAL
    );
    assert_eq!(
        poll_interval(&[make(UpdateState::Queued)]),
        ACTIVE_POLL_INTERVAL
    );
    assert_eq!(
        poll_interval(&[make(UpdateState::Downloading)]),
        ACTIVE_POLL_INTERVAL
    );
    assert_eq!(
        poll_interval(&[make(UpdateState::Installing)]),
        ACTIVE_POLL_INTERVAL
    );
}

#[test]
fn downloads_uri_maps_known_stores_and_rejects_unknown() {
    assert_eq!(
        downloads_uri_for_store("steam").unwrap(),
        "steam://open/downloads"
    );
    assert_eq!(
        downloads_uri_for_store("EPIC").unwrap(),
        "com.epicgames.launcher://library"
    );
    assert_eq!(
        downloads_uri_for_store("xbox").unwrap(),
        "ms-windows-store://downloadsandupdates"
    );
    assert_eq!(downloads_uri_for_store("rockstar").unwrap(), "rockstar://");
    assert!(downloads_uri_for_store("hoyoplay").unwrap().starts_with("hyp-"));
    assert!(downloads_uri_for_store("manual").is_err());
    assert!(open_launcher("manual").is_err());
}

#[test]
#[ignore = "reads the real store manifests installed on this PC; read-only"]
fn real_pc_updates_scan() {
    let sources = discover_sources();
    println!("Steam libraries: {:?}", sources.steam_libraries);
    println!("Epic manifest dirs: {:?}", sources.epic_manifest_dirs);
    println!("Riot metadata dir: {:?}", sources.riot_metadata_dir);

    let mut tracker = UpdateTracker::new();
    let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());
    println!("Detected updates ({}):", updates.len());
    for u in &updates {
        println!("  {u:?}");
    }
}
