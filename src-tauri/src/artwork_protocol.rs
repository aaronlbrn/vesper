use crate::art_copies::Copies;
use crate::covers::ArtKind;
use crate::stores::MAX_COVER_BYTES;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::UNIX_EPOCH;
use tauri::http::{header, Method, Request, Response, StatusCode};

pub const SCHEME: &str = "vesper-art";
const ORIGIN: &str = "http://vesper-art.localhost";
const CACHE_IMMUTABLE: &str = "private, max-age=31536000, immutable";
const CACHE_NO_CACHE: &str = "no-cache";
const CACHE_NO_STORE: &str = "no-store";
/// Largest theme music served for a game.
pub(crate) const MAX_AUDIO_BYTES: u64 = 15 * 1024 * 1024;

/// Maps opaque IDs to local image and audio paths so requests can never pick arbitrary files.
#[derive(Default)]
struct ArtworkRegistry {
    next_id: u64,
    by_id: HashMap<String, Registered>,
    by_path: HashMap<PathBuf, String>,
    copies: Copies,
}

#[derive(Clone)]
struct Registered {
    path: PathBuf,
    /// Set for the pictures of the games: a smaller copy may be served
    kind: Option<ArtKind>,
}

impl ArtworkRegistry {
    fn register_validated(&mut self, canonical: PathBuf, meta: &fs::Metadata, kind: Option<ArtKind>) -> String {
        let id = match self.by_path.get(&canonical) {
            Some(existing) => existing.clone(),
            None => {
                self.next_id += 1;
                let id = format!("{:x}", self.next_id);
                self.by_path.insert(canonical.clone(), id.clone());
                id
            }
        };
        self.by_id.insert(id.clone(), Registered { path: canonical, kind });
        // Not the address used when only originals were served: the page may have kept one for a year
        let reduced = if kind.is_some() { "-r" } else { "" };
        format!("{ORIGIN}/{id}?v={}{reduced}", version_token(meta))
    }

    fn lookup(&self, id: &str) -> Option<Registered> {
        self.by_id.get(id).cloned()
    }
}

fn global_registry() -> &'static RwLock<ArtworkRegistry> {
    static REGISTRY: OnceLock<RwLock<ArtworkRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(ArtworkRegistry::default()))
}

pub(crate) fn mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

pub(crate) fn audio_mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => Some("audio/mpeg"),
        "ogg" => Some("audio/ogg"),
        "wav" => Some("audio/wav"),
        _ => None,
    }
}

/// Type and largest size of a file that may be served.
fn served_type(path: &Path) -> Option<(&'static str, u64)> {
    mime_for_path(path)
        .map(|mime| (mime, MAX_COVER_BYTES))
        .or_else(|| audio_mime_for_path(path).map(|mime| (mime, MAX_AUDIO_BYTES)))
}

fn validate_artwork_file(path: &Path) -> Option<(PathBuf, fs::Metadata)> {
    let canonical = fs::canonicalize(path).ok()?;
    mime_for_path(&canonical)?;
    let meta = fs::metadata(&canonical).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
        return None;
    }
    Some((canonical, meta))
}

fn validate_audio_file(path: &Path) -> Option<(PathBuf, fs::Metadata)> {
    let canonical = fs::canonicalize(path).ok()?;
    audio_mime_for_path(&canonical)?;
    let meta = fs::metadata(&canonical).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_AUDIO_BYTES {
        return None;
    }
    Some((canonical, meta))
}

fn version_token(meta: &fs::Metadata) -> String {
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{mtime_ns}-{}", meta.len())
}

fn extract_valid_id(uri_path: &str) -> Option<&str> {
    let id = uri_path.strip_prefix('/')?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(id)
}

fn empty_response(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, CACHE_NO_STORE)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Vec::new())
        .expect("valid empty HTTP response")
}

/// Registers an image file and returns its versioned `vesper-art` URL.
pub fn artwork_url_for_file(path: &Path) -> Option<String> {
    register_image(global_registry(), path, None)
}

/// Same for a picture of a game, served no larger than its place on a TV needs.
pub fn game_art_url(path: &Path, kind: ArtKind) -> Option<String> {
    register_image(global_registry(), path, Some(kind))
}

fn register_image(registry: &RwLock<ArtworkRegistry>, path: &Path, kind: Option<ArtKind>) -> Option<String> {
    let (canonical, meta) = validate_artwork_file(path)?;
    let mut guard = registry.write().ok()?;
    Some(guard.register_validated(canonical, &meta, kind))
}

/// Registers a theme music file (`.mp3`, `.ogg`, `.wav`) and returns its versioned `vesper-art` URL.
pub fn audio_url_for_file(path: &Path) -> Option<String> {
    let (canonical, meta) = validate_audio_file(path)?;
    let mut guard = global_registry().write().ok()?;
    Some(guard.register_validated(canonical, &meta, None))
}

fn handle_request_with(
    registry: &RwLock<ArtworkRegistry>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let is_head = match *request.method() {
        Method::GET => false,
        Method::HEAD => true,
        _ => return empty_response(StatusCode::METHOD_NOT_ALLOWED),
    };

    let asked = request.uri().path();
    let mine = |path| Registered { path, kind: None };
    let found = if let Some(name) = asked.strip_prefix("/mine/") {
        crate::pictures::file_of(name).map(mine)
    } else if let Some(name) = asked.strip_prefix("/planet/") {
        crate::planets::file_of(name).map(mine)
    } else if let Some(name) = asked.strip_prefix("/wallpaper/") {
        crate::themes::file_of(name).map(mine)
    } else {
        extract_valid_id(asked).and_then(|id| registry.read().ok()?.lookup(id))
    };
    let Some(Registered { mut path, kind }) = found else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    // The background of a game may also stand in for its square cover: much smaller then
    let as_tile = kind == Some(ArtKind::Hero) && request.uri().query().is_some_and(|q| q.ends_with("&tile"));
    let kind = if as_tile { Some(ArtKind::Tile) } else { kind };

    // The smaller copy if there is one, the original otherwise: the page never waits
    let mut without_copy = None;
    if let (Some(kind), Ok(meta)) = (kind, fs::metadata(&path)) {
        let copies = registry.read().map(|r| r.copies.clone()).unwrap_or_default();
        let version = version_token(&meta);
        match copies.find(&path, &version, kind) {
            Some(copy) => path = copy,
            None => without_copy = Some((copies, version, kind)),
        }
    }

    let Some((mime, max_bytes)) = served_type(&path) else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    let Ok(file) = fs::File::open(&path) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let Ok(meta) = file.metadata() else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > max_bytes {
        return empty_response(StatusCode::NOT_FOUND);
    }

    let mut cache_control = if request
        .uri()
        .query()
        .is_some_and(|q| q.starts_with("v=") && q.len() > 2)
    {
        CACHE_IMMUTABLE
    } else {
        CACHE_NO_CACHE
    };

    if is_head {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, meta.len())
            .header(header::CACHE_CONTROL, cache_control)
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Vec::new())
            .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR));
    }

    let mut bytes = Vec::with_capacity(meta.len() as usize);
    if file
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return empty_response(StatusCode::NOT_FOUND);
    }
    if bytes.is_empty() || bytes.len() as u64 > max_bytes {
        return empty_response(StatusCode::NOT_FOUND);
    }
    if without_copy.is_some_and(|(copies, version, kind)| copies.ask(&path, &version, kind, &bytes)) {
        // The next time the page asks, its copy will be there
        cache_control = CACHE_NO_CACHE;
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, bytes.len())
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(bytes)
        .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR))
}

/// Serves registered artwork off the main thread for Tauri's async URI scheme protocol.
pub fn handle_protocol_request<R: tauri::Runtime>(
    _ctx: tauri::UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let response = handle_request_with(global_registry(), &request);
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, SystemTime};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vesper_art_test_{}_{}_{}",
                std::process::id(),
                tag,
                n
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            fs::write(&path, bytes).expect("write temp file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn register_in(registry: &RwLock<ArtworkRegistry>, path: &Path) -> Option<String> {
        register_image(registry, path, None)
    }

    fn get_request(uri: &str) -> Request<Vec<u8>> {
        Request::builder()
            .method(Method::GET)
            .uri(uri)
            .body(Vec::new())
            .expect("valid request")
    }

    #[test]
    fn produces_versioned_url_and_serves_registered_image() {
        let dir = TempDir::new("serve");
        let payload = b"\x89PNG\r\n\x1a\nfake-png-bytes";
        let file = dir.write("cover.png", payload);
        let registry = RwLock::new(ArtworkRegistry::default());

        let url = register_in(&registry, &file).expect("valid png");
        assert!(url.starts_with("http://vesper-art.localhost/"), "{url}");
        assert!(url.contains("?v="), "{url}");
        assert!(!url.contains("cover.png"), "URL must not leak path: {url}");

        // Same unmodified file reuses the exact same URL.
        assert_eq!(register_in(&registry, &file).as_deref(), Some(url.as_str()));

        let resp = handle_request_with(&registry, &get_request(&url));
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers().get(header::CONTENT_TYPE).unwrap(), "image/png");
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            CACHE_IMMUTABLE
        );
        assert_eq!(
            resp.headers().get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(resp.body().as_slice(), payload);

        // WebView2 passes reverted scheme URIs to the handler; path and query still match.
        let reverted_uri = url.replacen("http://vesper-art.localhost", "vesper-art://localhost", 1);
        let reverted = handle_request_with(&registry, &get_request(&reverted_uri));
        assert_eq!(reverted.status(), StatusCode::OK);
        assert_eq!(reverted.body().as_slice(), payload);

        // HEAD returns headers without body.
        let head_req = Request::builder()
            .method(Method::HEAD)
            .uri(&url)
            .body(Vec::new())
            .unwrap();
        let head = handle_request_with(&registry, &head_req);
        assert_eq!(head.status(), StatusCode::OK);
        assert_eq!(
            head.headers().get(header::CONTENT_LENGTH).unwrap(),
            &payload.len().to_string()
        );
        assert!(head.body().is_empty());
    }

    #[test]
    #[cfg(windows)]
    fn a_huge_logo_is_served_at_once_then_as_a_smaller_copy() {
        use crate::art_copies::drawn::{picture, read};
        let dir = TempDir::new("copies");
        let registry = RwLock::new(ArtworkRegistry { copies: Copies::new(dir.0.join("reduced")), ..Default::default() });
        let get = |url: &str| {
            let resp = handle_request_with(&registry, &get_request(url));
            assert_eq!(resp.status(), StatusCode::OK);
            let caching = resp.headers().get(header::CACHE_CONTROL).unwrap().to_str().unwrap().to_string();
            (resp.into_body(), caching)
        };
        let wait_for_copy = |url: &str| {
            for _ in 0..1500 {
                let (body, caching) = get(url);
                if caching == CACHE_IMMUTABLE {
                    return body;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            panic!("no copy");
        };

        let huge = picture("png", (2800, 400), |_, _| [10, 20, 30, 128]);
        let file = dir.write("logo.png", &huge);
        let url = register_image(&registry, &file, Some(ArtKind::Logo)).unwrap();
        assert_eq!(get(&url), (huge.clone(), CACHE_NO_CACHE.to_string()), "the original, without waiting");
        assert_eq!(read(&wait_for_copy(&url)).size, (1400, 200));
        assert_eq!(fs::read(&file).unwrap(), huge);

        // Another picture chosen: never the copy of the previous one
        let new = picture("png", (3000, 600), |_, _| [1, 2, 3, 255]);
        dir.write("logo.png", &new);
        let new_url = register_image(&registry, &file, Some(ArtKind::Logo)).unwrap();
        assert_ne!(url, new_url);
        assert_eq!(get(&new_url), (new, CACHE_NO_CACHE.to_string()));
        assert_eq!(read(&wait_for_copy(&new_url)).size, (1400, 280));

        // The background of a game, whole or as a square cover
        let wide = picture("jpg", (2560, 1280), |_, _| [1, 2, 3, 255]);
        let hero = register_image(&registry, &dir.write("hero.jpg", &wide), Some(ArtKind::Hero)).unwrap();
        assert_eq!(get(&hero), (wide.clone(), CACHE_IMMUTABLE.to_string()));
        assert_eq!(get(&format!("{hero}&tile")), (wide, CACHE_NO_CACHE.to_string()));
        assert_eq!(read(&wait_for_copy(&format!("{hero}&tile"))).size, (1280, 640));

        // Small enough, or not a picture of a game: nothing changes
        let small = picture("png", (900, 300), |_, _| [1, 2, 3, 255]);
        let small_url = register_image(&registry, &dir.write("small.png", &small), Some(ArtKind::Logo)).unwrap();
        assert_eq!(get(&small_url), (small, CACHE_IMMUTABLE.to_string()));
        let capture_url = register_image(&registry, &dir.write("capture.png", &huge), None).unwrap();
        assert_eq!(get(&capture_url), (huge, CACHE_IMMUTABLE.to_string()));
    }

    #[test]
    fn url_version_changes_when_file_size_or_mtime_changes() {
        let dir = TempDir::new("version");
        let file = dir.write("hero.jpg", b"first-image-data");
        let registry = RwLock::new(ArtworkRegistry::default());

        let url1 = register_in(&registry, &file).unwrap();
        let (base1, ver1) = url1.split_once("?v=").unwrap();

        // Changing size updates the version while keeping the same opaque ID.
        fs::write(&file, b"second-image-data-longer").unwrap();
        let url2 = register_in(&registry, &file).unwrap();
        let (base2, ver2) = url2.split_once("?v=").unwrap();
        assert_eq!(base1, base2);
        assert_ne!(ver1, ver2);

        // Changing only mtime (same byte length) also updates the version.
        let later = SystemTime::now() + Duration::from_secs(10);
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let url3 = register_in(&registry, &file).unwrap();
        let (base3, ver3) = url3.split_once("?v=").unwrap();
        assert_eq!(base2, base3);
        assert_ne!(ver2, ver3);
    }

    #[test]
    fn rejects_unknown_ids_directory_listing_and_traversal_attempts() {
        let dir = TempDir::new("security");
        let registered = dir.write("allowed.jpg", b"allowed");
        let _secret = dir.write("secret.jpg", b"secret");
        let registry = RwLock::new(ArtworkRegistry::default());

        let valid_url = register_in(&registry, &registered).unwrap();
        let valid_path = valid_url
            .strip_prefix(ORIGIN)
            .unwrap()
            .split('?')
            .next()
            .unwrap();

        let rejected_uris = [
            "http://vesper-art.localhost/",
            "http://vesper-art.localhost/deadbeef?v=1-1",
            "http://vesper-art.localhost/../secret.jpg",
            "http://vesper-art.localhost/..%2Fsecret.jpg",
            "http://vesper-art.localhost/secret.jpg",
            "http://vesper-art.localhost/mine/",
            "http://vesper-art.localhost/mine/../secret.jpg",
            "http://vesper-art.localhost/mine/..%2Fsecret",
            "http://vesper-art.localhost/planet/",
            "http://vesper-art.localhost/planet/moon-20-30-7",
            "http://vesper-art.localhost/planet/..%2Fsecret-color",
            "http://vesper-art.localhost/wallpaper/",
            "http://vesper-art.localhost/wallpaper/catalog.json",
            "http://vesper-art.localhost/wallpaper/..%2Fcatalog",
            &format!("http://vesper-art.localhost{valid_path}/../secret.jpg"),
            &format!("http://vesper-art.localhost{valid_path}/extra"),
        ];

        for uri in rejected_uris {
            let resp = handle_request_with(&registry, &get_request(uri));
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "URI must be rejected: {uri}");
            assert!(resp.body().is_empty(), "Rejected URI returned body: {uri}");
        }

        let post_req = Request::builder()
            .method(Method::POST)
            .uri(&valid_url)
            .body(Vec::new())
            .unwrap();
        let post_resp = handle_request_with(&registry, &post_req);
        assert_eq!(post_resp.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[test]
    fn serves_expected_mime_types_and_enforces_extension_and_size_limits() {
        let dir = TempDir::new("mime");
        let registry = RwLock::new(ArtworkRegistry::default());

        let cases = [
            ("a.jpg", "image/jpeg"),
            ("b.jpeg", "image/jpeg"),
            ("c.JPG", "image/jpeg"),
            ("d.png", "image/png"),
            ("e.webp", "image/webp"),
            ("f.bmp", "image/bmp"),
        ];

        for (name, expected_mime) in cases {
            let file = dir.write(name, b"img-bytes");
            let url = register_in(&registry, &file).expect(name);
            let resp = handle_request_with(&registry, &get_request(&url));
            assert_eq!(resp.status(), StatusCode::OK, "{name}");
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                expected_mime,
                "{name}"
            );
        }

        for disallowed in ["page.html", "vector.svg", "notes.txt", "noext"] {
            let file = dir.write(disallowed, b"not-allowed");
            assert!(
                register_in(&registry, &file).is_none(),
                "Extension must be rejected: {disallowed}"
            );
        }

        // Empty and oversized files are rejected at registration time.
        let empty = dir.write("empty.png", b"");
        assert!(register_in(&registry, &empty).is_none());

        let too_big = dir.write("huge.png", &vec![0u8; MAX_COVER_BYTES as usize + 1]);
        assert!(register_in(&registry, &too_big).is_none());

        // Growing a registered file past the limit or deleting it yields 404 on serve.
        let dynamic = dir.write("dynamic.png", b"small");
        let url = register_in(&registry, &dynamic).unwrap();
        fs::write(&dynamic, vec![1u8; MAX_COVER_BYTES as usize + 1]).unwrap();
        assert_eq!(
            handle_request_with(&registry, &get_request(&url)).status(),
            StatusCode::NOT_FOUND
        );
        fs::remove_file(&dynamic).unwrap();
        assert_eq!(
            handle_request_with(&registry, &get_request(&url)).status(),
            StatusCode::NOT_FOUND
        );
    }

    #[test]
    fn serves_theme_audio_and_rejects_other_files() {
        let dir = TempDir::new("audio");
        let cases = [
            ("theme.mp3", "audio/mpeg"),
            ("theme2.OGG", "audio/ogg"),
            ("theme.wav", "audio/wav"),
        ];
        for (name, expected_mime) in cases {
            let file = dir.write(name, b"audio-bytes");
            let url = audio_url_for_file(&file).expect(name);
            let resp = handle_request_with(global_registry(), &get_request(&url));
            assert_eq!(resp.status(), StatusCode::OK, "{name}");
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                expected_mime,
                "{name}"
            );
            assert_eq!(resp.body().as_slice(), b"audio-bytes", "{name}");
            assert!(
                artwork_url_for_file(&file).is_none(),
                "Audio is not artwork: {name}"
            );
        }

        for disallowed in ["notes.txt", "page.html", "cover.png", "noext"] {
            let file = dir.write(disallowed, b"not-allowed");
            assert!(
                audio_url_for_file(&file).is_none(),
                "Extension must be rejected: {disallowed}"
            );
        }

        // Audio may be larger than an image, up to its own limit.
        let long = dir.write("long.mp3", &vec![0u8; MAX_AUDIO_BYTES as usize]);
        let url = audio_url_for_file(&long).expect("at the limit");
        let resp = handle_request_with(global_registry(), &get_request(&url));
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.body().len() as u64, MAX_AUDIO_BYTES);

        let too_long = dir.write("too_long.mp3", &vec![0u8; MAX_AUDIO_BYTES as usize + 1]);
        assert!(audio_url_for_file(&too_long).is_none());
        let empty = dir.write("empty.ogg", b"");
        assert!(audio_url_for_file(&empty).is_none());
    }
}
