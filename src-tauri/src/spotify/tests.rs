use super::*;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_spotify_file(label: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir()
        .join(format!("vesper_spotify_test_{}_{}_{}_{}", label, std::process::id(), ts, n))
        .join("spotify.json")
}

#[test]
fn pkce_matches_rfc7636_appendix_b_vector() {
    // Exact test vector from RFC 7636 Appendix B.
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let expected = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    assert_eq!(pkce_code_challenge(verifier), expected);
}

#[test]
fn redirect_uri_uses_explicit_loopback_ip_and_fixed_port() {
    assert!(REDIRECT_URI.starts_with("http://127.0.0.1:"));
    assert!(REDIRECT_URI.ends_with("/callback"));
    assert!(!REDIRECT_URI.contains("localhost"));
    assert_eq!(REDIRECT_URI, format!("http://127.0.0.1:{REDIRECT_PORT}/callback"));
}

#[test]
fn validates_client_id_strictly() {
    let valid = "0123456789abcdefABCDEF0123456789";
    assert_eq!(
        validate_client_id(valid).unwrap().as_deref(),
        Some("0123456789abcdefabcdef0123456789")
    );
    assert_eq!(validate_client_id("   ").unwrap(), None);
    assert!(validate_client_id("too_short").is_err());
    assert!(validate_client_id("0123456789abcdef0123456789abcdeg").is_err());
    assert!(validate_client_id("0123456789abcdef0123456789abcdef0").is_err());
}

#[test]
fn validates_spotify_uris_strictly() {
    assert_eq!(
        parse_play_target("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"),
        Ok(PlayTarget::Context("spotify:playlist:37i9dQZF1DXcBWIGoYBM5M"))
    );
    assert_eq!(
        parse_play_target("spotify:album:2noRn2Aes5aoNVsU6iWThc"),
        Ok(PlayTarget::Context("spotify:album:2noRn2Aes5aoNVsU6iWThc"))
    );
    assert_eq!(
        parse_play_target("spotify:track:4iV5W9uYEdYUVa79Axb7Rh"),
        Ok(PlayTarget::Track("spotify:track:4iV5W9uYEdYUVa79Axb7Rh"))
    );
    assert_eq!(
        parse_play_target(LIKED_SONGS_URI),
        Ok(PlayTarget::LikedSongs)
    );

    assert!(parse_play_target("").is_err());
    assert!(parse_play_target("https://open.spotify.com/playlist/123").is_err());
    assert!(parse_play_target("spotify:user:alice:collection").is_err());
    assert!(parse_play_target("spotify:playlist:abc?evil=1").is_err());
    assert!(parse_play_target("spotify:playlist:abc:extra").is_err());
    assert!(parse_play_target("spotify:playlist:").is_err());
    assert!(parse_play_target("spotify:episode:4iV5W9uYEdYUVa79Axb7Rh").is_err());
}

#[test]
fn parses_callback_requests_and_rejects_bad_state() {
    assert_eq!(
        parse_callback_request(
            "GET /callback?code=AUTH_CODE_123&state=EXPECTED HTTP/1.1\r\nHost: 127.0.0.1\r\n",
            "EXPECTED"
        ),
        CallbackOutcome::Code("AUTH_CODE_123".to_string())
    );
    assert_eq!(
        parse_callback_request(
            "GET /callback?code=AUTH_CODE_123&state=WRONG HTTP/1.1\r\n",
            "EXPECTED"
        ),
        CallbackOutcome::InvalidState
    );
    assert_eq!(
        parse_callback_request("GET /callback?code=AUTH_CODE_123 HTTP/1.1\r\n", "EXPECTED"),
        CallbackOutcome::InvalidState
    );
    assert_eq!(
        parse_callback_request(
            "GET /callback?error=access_denied&state=EXPECTED HTTP/1.1\r\n",
            "EXPECTED"
        ),
        CallbackOutcome::Denied
    );
    assert_eq!(
        parse_callback_request("GET /favicon.ico HTTP/1.1\r\n", "EXPECTED"),
        CallbackOutcome::Ignore
    );
    assert_eq!(
        parse_callback_request("POST /callback?code=x&state=EXPECTED HTTP/1.1\r\n", "EXPECTED"),
        CallbackOutcome::Ignore
    );
}

#[test]
fn sanitizes_only_https_spotify_cdn_images() {
    assert_eq!(
        sanitize_image_url("https://i.scdn.co/image/ab67616d00001e02ff9ca10b").as_deref(),
        Some("https://i.scdn.co/image/ab67616d00001e02ff9ca10b")
    );
    assert_eq!(
        sanitize_image_url("https://mosaic.scdn.co/640/abc").as_deref(),
        Some("https://mosaic.scdn.co/640/abc")
    );
    assert_eq!(
        sanitize_image_url("https://image-cdn-ak.spotifycdn.com/image/ab67706c").as_deref(),
        Some("https://image-cdn-ak.spotifycdn.com/image/ab67706c")
    );
    assert_eq!(sanitize_image_url("http://i.scdn.co/image/insecure"), None);
    assert_eq!(sanitize_image_url("https://evil.example.com/track.png"), None);
    assert_eq!(sanitize_image_url("https://i.scdn.co@evil.com/x.jpg"), None);
    assert_eq!(sanitize_image_url("javascript:alert(1)"), None);
}

#[test]
fn parses_playlists_for_both_2026_items_and_legacy_tracks_fields() {
    let payload = json!({
        "next": "https://api.spotify.com/v1/me/playlists?offset=50&limit=50",
        "items": [
            {
                "uri": "spotify:playlist:1111111111111111111111",
                "name": "Salon Chill",
                "owner": { "display_name": "Alice" },
                "images": [
                    { "url": "http://i.scdn.co/ignored-http" },
                    { "url": "https://i.scdn.co/image/ok1" }
                ],
                "items": { "total": 42 }
            },
            {
                "uri": "spotify:playlist:2222222222222222222222",
                "name": "Legacy Format",
                "owner": { "display_name": null, "id": "bob" },
                "images": [
                    { "url": "https://image-cdn-fa.spotifycdn.com/image/ok2" }
                ],
                "tracks": { "total": 15 }
            },
            null,
            {
                "uri": "spotify:invalid:bad",
                "name": "Ignored"
            }
        ]
    })
    .to_string();

    let (list, next) = parse_playlists_page(&payload).unwrap();
    assert_eq!(
        next.as_deref(),
        Some("https://api.spotify.com/v1/me/playlists?offset=50&limit=50")
    );
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "Salon Chill");
    assert_eq!(list[0].owner, "Alice");
    assert_eq!(list[0].tracks, 42);
    assert_eq!(list[0].image.as_deref(), Some("https://i.scdn.co/image/ok1"));
    assert_eq!(list[1].owner, "bob");
    assert_eq!(list[1].tracks, 15);
    assert_eq!(
        list[1].image.as_deref(),
        Some("https://image-cdn-fa.spotifycdn.com/image/ok2")
    );
}

#[test]
fn distinguishes_french_api_errors_and_bounds_retry_after() {
    let premium = classify_api_error(
        403,
        r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#,
        None,
    );
    assert!(premium.into_user_message().contains("Premium"));

    let allowlist = classify_api_error(
        403,
        "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.",
        None,
    );
    assert!(allowlist.into_user_message().contains("User Management"));

    let closed = classify_api_error(
        404,
        r#"{"error":{"status":404,"message":"Player command failed: No active device found","reason":"NO_ACTIVE_DEVICE"}}"#,
        None,
    );
    assert!(closed.into_user_message().contains("Spotify est fermé"));

    let rate = classify_api_error(429, "", Some("12"));
    assert_eq!(
        rate,
        ApiError::RateLimited {
            retry_after_secs: Some(12),
            quota_exceeded: false
        }
    );
    assert!(rate.into_user_message().contains("12 s"));

    let quota = classify_api_error(
        429,
        r#"{"error":{"status":429,"message":"Too many requests","reason":"QUOTA_EXCEEDED"}}"#,
        Some("999999"),
    );
    assert_eq!(
        quota,
        ApiError::RateLimited {
            retry_after_secs: Some(MAX_RETRY_AFTER_REPORT_SECS),
            quota_exceeded: true
        }
    );
    assert!(quota.into_user_message().ends_with("réessayez plus tard."), "no point in counting the seconds");
}

#[test]
fn picks_this_pc_device_and_never_phones_or_speakers() {
    let devices = vec![
        ConnectDevice {
            id: "phone".into(),
            name: "iPhone".into(),
            kind: "Smartphone".into(),
            is_active: true,
            is_restricted: false,
        },
        ConnectDevice {
            id: "other-pc".into(),
            name: "WORK-LAPTOP".into(),
            kind: "Computer".into(),
            is_active: false,
            is_restricted: false,
        },
        ConnectDevice {
            id: "this-pc".into(),
            name: "SALON-PC".into(),
            kind: "Computer".into(),
            is_active: false,
            is_restricted: false,
        },
    ];
    assert_eq!(
        pick_local_device(&devices, Some("salon-pc")).as_deref(),
        Some("this-pc")
    );
    // Never falls back to Smartphone when PC is absent.
    assert_eq!(pick_local_device(&devices[0..1], Some("salon-pc")), None);
    // Restricted PC is skipped.
    let restricted = vec![ConnectDevice {
        id: "this-pc".into(),
        name: "SALON-PC".into(),
        kind: "Computer".into(),
        is_active: true,
        is_restricted: true,
    }];
    assert_eq!(pick_local_device(&restricted, Some("SALON-PC")), None);
}

#[cfg(windows)]
#[test]
fn dpapi_round_trip_and_temp_storage_never_saves_plaintext() {
    let path = temp_spotify_file("dpapi");
    let secret = "rt_super_secret_refresh_token_value";
    let encrypted = encrypt_refresh_token(secret).expect("dpapi encrypt");
    assert!(!encrypted.contains(secret));
    let decrypted = decrypt_refresh_token(&encrypted).expect("dpapi decrypt");
    assert_eq!(decrypted, secret);

    // Tampered ciphertext must fail cleanly.
    let mut tampered = base64::engine::general_purpose::STANDARD
        .decode(&encrypted)
        .unwrap();
    tampered[0] ^= 0xFF;
    let tampered_b64 = base64::engine::general_purpose::STANDARD.encode(tampered);
    assert!(decrypt_refresh_token(&tampered_b64).is_err());

    // Account CRUD in temp file only.
    let cid = "0123456789abcdef0123456789abcdef";
    let acc = set_client_id_at(&path, cid).unwrap();
    assert_eq!(acc.client_id, cid);
    assert!(!acc.connected);

    let stored = StoredAccount {
        client_id: cid.to_string(),
        refresh_token_dpapi: Some(encrypted),
        display_name: Some("Tester".to_string()),
        ..Default::default()
    };
    save_stored_to(&path, &stored).unwrap();
    let disk_raw = fs::read_to_string(&path).unwrap();
    assert!(!disk_raw.contains(secret));

    let loaded = account_at(&path);
    assert!(loaded.connected);
    assert_eq!(loaded.name.as_deref(), Some("Tester"));

    let after_disconnect = disconnect_at(&path);
    assert!(!after_disconnect.connected);
    assert_eq!(after_disconnect.client_id, cid);

    let after_forget = set_client_id_at(&path, "").unwrap();
    assert_eq!(after_forget, Account::default());
    assert!(!path.exists());

    if let Some(dir) = path.parent() {
        let _ = fs::remove_dir_all(dir);
    }
}

#[test]
fn callback_server_ignores_favicon_and_accepts_valid_callback() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_bg = Arc::clone(&cancelled);

    let handle = thread::spawn(move || {
        wait_for_callback(listener, "STATE_OK", Duration::from_secs(5), &cancelled_bg)
    });

    // 1. Stray favicon request should receive 404 and keep server listening.
    let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s1.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .unwrap();
    let mut r1 = String::new();
    s1.read_to_string(&mut r1).unwrap();
    assert!(r1.starts_with("HTTP/1.1 404"));

    // 2. Real callback with matching state succeeds without leaking code in HTML.
    let mut s2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s2.write_all(
        b"GET /callback?code=SECRET_CODE_99&state=STATE_OK HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    )
    .unwrap();
    let mut r2 = String::new();
    s2.read_to_string(&mut r2).unwrap();
    assert!(r2.starts_with("HTTP/1.1 200"));
    assert!(!r2.contains("SECRET_CODE_99"));
    assert!(!r2.contains("STATE_OK"));

    let code = handle.join().unwrap().unwrap();
    assert_eq!(code, "SECRET_CODE_99");
}

#[test]
fn callback_server_can_be_cancelled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let cancelled = Arc::new(AtomicBool::new(false));
    let cancelled_bg = Arc::clone(&cancelled);

    let handle = thread::spawn(move || {
        wait_for_callback(listener, "S", Duration::from_secs(10), &cancelled_bg)
    });
    thread::sleep(Duration::from_millis(80));
    cancelled.store(true, Ordering::SeqCst);

    let err = handle.join().unwrap().unwrap_err();
    assert!(err.contains("annulée"));
}

fn read_test_http_request(stream: &mut TcpStream) -> (String, String, String) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut raw = Vec::new();
    let mut chunk = [0u8; 1024];
    let mut header_end = None;
    let mut content_len = 0usize;

    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
        if header_end.is_none() {
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let headers = String::from_utf8_lossy(&raw[..pos]);
                for line in headers.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if let Some(end) = header_end {
            if raw.len() >= end + content_len {
                break;
            }
        }
    }

    let end = header_end.unwrap_or(raw.len());
    let headers = String::from_utf8_lossy(&raw[..end]);
    let first_line = headers.lines().next().unwrap_or_default();
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    let body = String::from_utf8_lossy(&raw[end..raw.len().min(end + content_len)]).to_string();
    (method, target, body)
}

#[cfg(windows)]
#[test]
fn mock_server_end_to_end_refresh_rotation_playlists_and_play_wait() {
    let path = temp_spotify_file("mock_api");
    let cid = "abcdef0123456789abcdef0123456789";

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let endpoints = ApiEndpoints {
        accounts_base: base.clone(),
        api_base: format!("{base}/v1"),
    };

    let devices_calls = Arc::new(AtomicUsize::new(0));
    let devices_calls_srv = Arc::clone(&devices_calls);
    let saw_play_bodies = Arc::new(Mutex::new(Vec::<String>::new()));
    let saw_play_bodies_srv = Arc::clone(&saw_play_bodies);
    let playlist_401_once = Arc::new(AtomicBool::new(true));
    let playlist_401_srv = Arc::clone(&playlist_401_once);
    let rate_limit_once = Arc::new(AtomicBool::new(true));
    let rate_limit_srv = Arc::clone(&rate_limit_once);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);
    let base_srv = base.clone();

    listener.set_nonblocking(true).unwrap();
    let srv = thread::spawn(move || {
        while !stop_srv.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            let (method, target, body) = read_test_http_request(&mut stream);

            let mut extra_headers = String::new();
            let (status, resp_body) = match (method.as_str(), target.as_str()) {
                ("POST", "/api/token") if body.contains("authorization_code") => (
                    "200 OK",
                    json!({
                        "access_token": "tok_initial",
                        "refresh_token": "rt_v1",
                        "expires_in": 3600
                    })
                    .to_string(),
                ),
                ("POST", "/api/token") if body.contains("refresh_token=rt_v1") => (
                    "200 OK",
                    json!({
                        "access_token": "tok_refreshed",
                        "refresh_token": "rt_v2_rotated",
                        "expires_in": 3600
                    })
                    .to_string(),
                ),
                ("GET", "/v1/me") => (
                    "200 OK",
                    json!({ "id": "u1", "display_name": "Vesper User" }).to_string(),
                ),
                ("GET", "/v1/me/tracks?limit=1") => (
                    "200 OK",
                    json!({
                        "total": 3,
                        "items": [{
                            "track": {
                                "uri": "spotify:track:1111111111111111111111",
                                "album": { "images": [{ "url": "https://i.scdn.co/image/liked" }] }
                            }
                        }]
                    })
                    .to_string(),
                ),
                ("GET", "/v1/me/tracks?limit=50") => (
                    "200 OK",
                    json!({
                        "total": 2,
                        "items": [
                            { "track": { "uri": "spotify:track:1111111111111111111111" } },
                            { "track": { "uri": "spotify:track:2222222222222222222222" } }
                        ]
                    })
                    .to_string(),
                ),
                ("GET", "/v1/me/playlists?limit=50") => {
                    if playlist_401_srv.swap(false, Ordering::SeqCst) {
                        (
                            "401 Unauthorized",
                            r#"{"error":{"status":401,"message":"expired"}}"#.to_string(),
                        )
                    } else if rate_limit_srv.swap(false, Ordering::SeqCst) {
                        extra_headers.push_str("Retry-After: 1\r\n");
                        (
                            "429 Too Many Requests",
                            r#"{"error":{"status":429,"message":"slow down"}}"#.to_string(),
                        )
                    } else {
                        (
                            "200 OK",
                            json!({
                                "next": format!("{base_srv}/v1/me/playlists?offset=1&limit=50"),
                                "items": [{
                                    "uri": "spotify:playlist:1111111111111111111111",
                                    "name": "Page 1",
                                    "owner": { "display_name": "Alice" },
                                    "images": [{ "url": "https://i.scdn.co/image/p1" }],
                                    "items": { "total": 10 }
                                }]
                            })
                            .to_string(),
                        )
                    }
                }
                ("GET", "/v1/me/playlists?offset=1&limit=50") => (
                    "200 OK",
                    json!({
                        "next": null,
                        "items": [{
                            "uri": "spotify:playlist:2222222222222222222222",
                            "name": "Page 2",
                            "owner": { "display_name": "Bob" },
                            "images": [{ "url": "https://mosaic.scdn.co/640/p2" }],
                            "items": { "total": 20 }
                        }]
                    })
                    .to_string(),
                ),
                ("GET", "/v1/me/player/devices") => {
                    let call = devices_calls_srv.fetch_add(1, Ordering::SeqCst);
                    if call == 0 {
                        ("200 OK", json!({ "devices": [] }).to_string())
                    } else {
                        (
                            "200 OK",
                            json!({
                                "devices": [{
                                    "id": "pc-dev-42",
                                    "name": "TEST-PC",
                                    "type": "Computer",
                                    "is_active": false,
                                    "is_restricted": false
                                }]
                            })
                            .to_string(),
                        )
                    }
                }
                ("PUT", t) if t.starts_with("/v1/me/player/play?device_id=pc-dev-42") => {
                    saw_play_bodies_srv.lock().unwrap().push(body);
                    ("204 No Content", String::new())
                }
                _ => (
                    "404 Not Found",
                    r#"{"error":{"status":404,"message":"not found"}}"#.to_string(),
                ),
            };

            let raw_resp = format!(
                "HTTP/1.1 {status}\r\n{extra_headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = stream.write_all(raw_resp.as_bytes());
            let _ = stream.flush();
        }
    });

    // 1. Exchange code -> verifies /me, encrypts refresh token in temp file.
    let acc = finish_connect_with_code(
        &path,
        &endpoints,
        cid,
        REDIRECT_URI,
        "code123",
        "verifier123",
    )
    .unwrap();
    assert!(acc.connected);
    assert_eq!(acc.name.as_deref(), Some("Vesper User"));

    // 2. Fetch playlists -> triggers 401 refresh + rotation, then 429 Retry-After: 1, then follows pages + Liked Songs.
    let started = Instant::now();
    let list = playlists_at(&path, &endpoints).unwrap();
    assert!(started.elapsed() >= Duration::from_millis(900));
    assert_eq!(list.len(), 3);
    assert_eq!(list[0].uri, LIKED_SONGS_URI);
    assert_eq!(list[0].tracks, 3);
    assert_eq!(list[1].name, "Page 1");
    assert_eq!(list[2].name, "Page 2");

    // Verify rotated refresh token was persisted encrypted.
    let stored = load_stored_from(&path);
    let rt_plain =
        decrypt_refresh_token(stored.refresh_token_dpapi.as_deref().unwrap()).unwrap();
    assert_eq!(rt_plain, "rt_v2_rotated");

    // 3. Play playlist -> first device poll empty, second finds TEST-PC and sends context_uri.
    play_at(
        &path,
        &endpoints,
        "spotify:playlist:1111111111111111111111",
        Some("TEST-PC"),
        Duration::from_secs(2),
        Duration::from_millis(20),
    )
    .unwrap();
    assert!(devices_calls.load(Ordering::SeqCst) >= 2);

    // 4. Play Liked Songs -> resolves saved track URIs and sends `uris` array.
    play_at(
        &path,
        &endpoints,
        LIKED_SONGS_URI,
        Some("TEST-PC"),
        Duration::from_secs(2),
        Duration::from_millis(20),
    )
    .unwrap();

    let bodies = saw_play_bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(bodies[0].contains("spotify:playlist:1111111111111111111111"));
    assert!(bodies[1].contains("spotify:track:1111111111111111111111"));
    assert!(bodies[1].contains("spotify:track:2222222222222222222222"));

    stop.store(true, Ordering::SeqCst);
    let _ = srv.join();
    clear_memory_token_for(cid);
    if let Some(dir) = path.parent() {
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(windows)]
#[test]
fn mock_server_rejects_unregistered_user_on_connect() {
    let path = temp_spotify_file("mock_403");
    let cid = "fedcba9876543210fedcba9876543210";

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let endpoints = ApiEndpoints {
        accounts_base: base.clone(),
        api_base: format!("{base}/v1"),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);

    listener.set_nonblocking(true).unwrap();
    let srv = thread::spawn(move || {
        while !stop_srv.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            let (method, target, _) = read_test_http_request(&mut stream);
            let (status, resp_body) = match (method.as_str(), target.as_str()) {
                ("POST", "/api/token") => (
                    "200 OK",
                    json!({
                        "access_token": "tok_unreg",
                        "refresh_token": "rt_unreg",
                        "expires_in": 3600
                    })
                    .to_string(),
                ),
                ("GET", "/v1/me") => (
                    "403 Forbidden",
                    "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.".to_string(),
                ),
                _ => ("404 Not Found", String::new()),
            };
            let raw_resp = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            let _ = stream.write_all(raw_resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let err = finish_connect_with_code(&path, &endpoints, cid, REDIRECT_URI, "c", "v")
        .unwrap_err();
    assert!(err.contains("User Management"));
    assert!(!path.exists());

    stop.store(true, Ordering::SeqCst);
    let _ = srv.join();
    clear_memory_token_for(cid);
}

#[test]
fn parses_iso8601_and_sorts_playlists_by_recency() {
    assert_eq!(parse_iso8601_unix("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_iso8601_unix("2026-12-19T17:45:12.345Z"), Some(1_797_702_312));
    assert_eq!(parse_iso8601_unix("invalid"), None);

    let body = json!({
        "items": [
            {
                "played_at": "2026-12-19T18:00:00.000Z",
                "context": { "uri": "spotify:playlist:recent1" }
            },
            {
                "played_at": "2026-12-19T17:00:00.000Z",
                "context": { "uri": "spotify:playlist:older2" }
            },
            {
                "played_at": "2026-12-19T16:00:00.000Z",
                "context": { "uri": "spotify:playlist:recent1" }
            },
            {
                "played_at": "2026-12-19T17:30:00.000Z",
                "context": { "uri": "spotify:user:demo_user:collection" }
            }
        ]
    })
    .to_string();
    let recency = parse_recently_played_contexts(&body);
    assert_eq!(recency.get("spotify:playlist:recent1"), Some(&1_797_703_200));
    assert_eq!(recency.get("spotify:playlist:older2"), Some(&1_797_699_600));
    assert_eq!(recency.get(LIKED_SONGS_URI), Some(&1_797_701_400));

    let mut list = vec![
        Playlist { uri: LIKED_SONGS_URI.to_string(), name: "Titres aimés".into(), ..Default::default() },
        Playlist { uri: "spotify:playlist:never1".into(), name: "Jamais 1".into(), ..Default::default() },
        Playlist { uri: "spotify:playlist:older2".into(), name: "Ancienne".into(), ..Default::default() },
        Playlist { uri: "spotify:playlist:active".into(), name: "En cours".into(), ..Default::default() },
        Playlist { uri: "spotify:playlist:recent1".into(), name: "Récente".into(), ..Default::default() },
        Playlist { uri: "spotify:playlist:never2".into(), name: "Jamais 2".into(), ..Default::default() },
    ];

    sort_playlists_by_recency(&mut list, &recency, Some("spotify:playlist:active"));
    let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["En cours", "Récente", "Titres aimés", "Ancienne", "Jamais 1", "Jamais 2"]
    );
}

#[cfg(windows)]
#[test]
#[ignore = "reads real computer name and DPAPI self-test without touching %APPDATA%"]
fn reads_local_computer_name_readonly() {
    println!("computer_name: {:?}", platform::computer_name());
}
