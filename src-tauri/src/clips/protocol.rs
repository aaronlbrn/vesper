//! Custom `vesper-clip` URI scheme handler with HTTP Range (206) support,
//! strictly confined to the configured clips folder.

use crate::clips::storage::{mime_for_clip_path, resolve_inside_folder};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tauri::http::{header, Method, Request, Response, StatusCode};

pub const SCHEME: &str = "vesper-clip";
pub const ORIGIN: &str = "http://vesper-clip.localhost";

const CACHE_PRIVATE: &str = "private, max-age=3600";
const CACHE_NO_STORE: &str = "no-store";
/// Cap open-ended Range responses (e.g. `bytes=0-`) so large 4K MP4s stream smoothly in chunks.
const MAX_RANGE_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum size served in a single un-ranged 200 GET response.
const MAX_UNRANGED_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteRange {
    /// Inclusive byte range `[start, end]`.
    Satisfiable { start: u64, end: u64 },
    /// Malformed or outside `[0, total_len - 1]`.
    Unsatisfiable,
}

/// Encodes a relative clip ID (`Game/2026-12-19 20-00-00.mp4`) into a `vesper-clip` URL.
pub fn clip_url(rel_id: &str) -> String {
    let mut encoded = String::with_capacity(ORIGIN.len() + 1 + rel_id.len() * 2);
    encoded.push_str(ORIGIN);
    encoded.push('/');
    for (idx, seg) in rel_id.split('/').enumerate() {
        if idx > 0 {
            encoded.push('/');
        }
        percent_encode_segment(seg, &mut encoded);
    }
    encoded
}

fn percent_encode_segment(seg: &str, out: &mut String) {
    for &b in seg.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
}

pub fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses a single HTTP `Range` header (`bytes=start-end`, `bytes=start-`, `bytes=-suffix`).
pub fn parse_range_header(raw: &str, total_len: u64, max_open_chunk: u64) -> ByteRange {
    if total_len == 0 {
        return ByteRange::Unsatisfiable;
    }
    let Some(spec) = raw.trim().strip_prefix("bytes=") else {
        return ByteRange::Unsatisfiable;
    };
    // Reject multi-range specs or empty specs.
    if spec.is_empty() || spec.contains(',') {
        return ByteRange::Unsatisfiable;
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return ByteRange::Unsatisfiable;
    };

    if start_s.is_empty() {
        // Suffix range: `bytes=-N` (last N bytes).
        let Ok(suffix) = end_s.trim().parse::<u64>() else {
            return ByteRange::Unsatisfiable;
        };
        if suffix == 0 {
            return ByteRange::Unsatisfiable;
        }
        let take = suffix.min(total_len).min(max_open_chunk.max(1));
        let start = total_len - take;
        ByteRange::Satisfiable {
            start,
            end: total_len - 1,
        }
    } else {
        let Ok(start) = start_s.trim().parse::<u64>() else {
            return ByteRange::Unsatisfiable;
        };
        if start >= total_len {
            return ByteRange::Unsatisfiable;
        }
        if end_s.is_empty() {
            // Open-ended range: `bytes=start-`
            let max_end = start
                .saturating_add(max_open_chunk.saturating_sub(1))
                .min(total_len - 1);
            ByteRange::Satisfiable {
                start,
                end: max_end,
            }
        } else {
            let Ok(end_req) = end_s.trim().parse::<u64>() else {
                return ByteRange::Unsatisfiable;
            };
            if end_req < start {
                return ByteRange::Unsatisfiable;
            }
            let clamped_end = end_req.min(total_len - 1);
            let bounded_end = start
                .saturating_add(max_open_chunk.saturating_sub(1))
                .min(clamped_end);
            ByteRange::Satisfiable {
                start,
                end: bounded_end,
            }
        }
    }
}

fn empty_response(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CACHE_CONTROL, CACHE_NO_STORE)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Vec::new())
        .expect("valid empty HTTP response")
}

fn range_not_satisfiable(total_len: u64) -> Response<Vec<u8>> {
    Response::builder()
        .status(StatusCode::RANGE_NOT_SATISFIABLE)
        .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, CACHE_NO_STORE)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Vec::new())
        .expect("valid 416 HTTP response")
}

/// The first folder that holds the file answers.
pub(crate) fn handle_request_in_folders(folders: &[PathBuf], request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let asked = percent_decode(request.uri().path().strip_prefix('/').unwrap_or("")).unwrap_or_default();
    let folder = super::folder_of(folders, &asked).or(folders.first());
    handle_request_in_folder(folder.map(PathBuf::as_path), request)
}

pub(crate) fn handle_request_in_folder(
    folder: Option<&Path>,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let is_head = match *request.method() {
        Method::GET => false,
        Method::HEAD => true,
        _ => return empty_response(StatusCode::METHOD_NOT_ALLOWED),
    };

    let Some(folder) = folder else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    let raw_rel = request.uri().path().strip_prefix('/').unwrap_or("");
    let Some(decoded_rel) = percent_decode(raw_rel) else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    let Ok(path) = resolve_inside_folder(folder, &decoded_rel, true) else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    let Some(mime) = mime_for_clip_path(&path) else {
        return empty_response(StatusCode::NOT_FOUND);
    };

    let Ok(mut file) = fs::File::open(&path) else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let Ok(meta) = file.metadata() else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let total_len = meta.len();
    if !meta.is_file() || total_len == 0 {
        return empty_response(StatusCode::NOT_FOUND);
    }

    if let Some(range_val) = request.headers().get(header::RANGE) {
        let Ok(range_str) = range_val.to_str() else {
            return range_not_satisfiable(total_len);
        };
        match parse_range_header(range_str, total_len, MAX_RANGE_CHUNK_BYTES) {
            ByteRange::Unsatisfiable => return range_not_satisfiable(total_len),
            ByteRange::Satisfiable { start, end } => {
                let len = end - start + 1;
                let body = if is_head {
                    Vec::new()
                } else {
                    if file.seek(SeekFrom::Start(start)).is_err() {
                        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
                    }
                    let mut buf = vec![0u8; len as usize];
                    if file.read_exact(&mut buf).is_err() {
                        return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
                    }
                    buf
                };

                return Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::CONTENT_LENGTH, len)
                    .header(
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total_len}"),
                    )
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CACHE_CONTROL, CACHE_PRIVATE)
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .body(body)
                    .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR));
            }
        }
    }

    if is_head {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, total_len)
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CACHE_CONTROL, CACHE_PRIVATE)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Vec::new())
            .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR));
    }

    // For very large files requested without a Range header, serve the first chunk as 206.
    if total_len > MAX_UNRANGED_BYTES {
        let end = MAX_RANGE_CHUNK_BYTES - 1;
        let mut buf = vec![0u8; MAX_RANGE_CHUNK_BYTES as usize];
        if file.read_exact(&mut buf).is_err() {
            return empty_response(StatusCode::INTERNAL_SERVER_ERROR);
        }
        return Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, buf.len())
            .header(header::CONTENT_RANGE, format!("bytes 0-{end}/{total_len}"))
            .header(header::ACCEPT_RANGES, "bytes")
            .header(header::CACHE_CONTROL, CACHE_PRIVATE)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(buf)
            .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR));
    }

    let mut bytes = Vec::with_capacity(total_len as usize);
    if file.read_to_end(&mut bytes).is_err() {
        return empty_response(StatusCode::NOT_FOUND);
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, bytes.len())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CACHE_CONTROL, CACHE_PRIVATE)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(bytes)
        .unwrap_or_else(|_| empty_response(StatusCode::INTERNAL_SERVER_ERROR))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let id = N.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vesper_clips_proto_{}_{}_{}",
                std::process::id(),
                tag,
                id
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn parses_range_headers_accurately() {
        assert_eq!(
            parse_range_header("bytes=0-9", 100, 1024),
            ByteRange::Satisfiable { start: 0, end: 9 }
        );
        assert_eq!(
            parse_range_header("bytes=90-999", 100, 1024),
            ByteRange::Satisfiable { start: 90, end: 99 }
        );
        assert_eq!(
            parse_range_header("bytes=10-", 100, 1024),
            ByteRange::Satisfiable { start: 10, end: 99 }
        );
        assert_eq!(
            parse_range_header("bytes=0-", 1000, 100),
            ByteRange::Satisfiable { start: 0, end: 99 }
        );
        assert_eq!(
            parse_range_header("bytes=-20", 100, 1024),
            ByteRange::Satisfiable { start: 80, end: 99 }
        );
        assert_eq!(
            parse_range_header("bytes=100-110", 100, 1024),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_range_header("bytes=50-10", 100, 1024),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_range_header("items=0-10", 100, 1024),
            ByteRange::Unsatisfiable
        );
        assert_eq!(
            parse_range_header("bytes=0-1,2-3", 100, 1024),
            ByteRange::Unsatisfiable
        );
    }

    #[test]
    fn serves_partial_content_head_and_rejects_escape_attempts() {
        let outer = TempDir::new("proto");
        let clips = outer.0.join("clips");
        let game = clips.join("Hades II");
        fs::create_dir_all(&game).unwrap();

        let payload: Vec<u8> = (0u8..100).collect();
        fs::write(game.join("2026-12-19 20-00-00.mp4"), &payload).unwrap();
        fs::write(outer.0.join("outside.mp4"), b"secret").unwrap();

        let url = clip_url("Hades II/2026-12-19 20-00-00.mp4");
        assert_eq!(
            url,
            "http://vesper-clip.localhost/Hades%20II/2026-12-19%2020-00-00.mp4"
        );

        // Full GET -> 200
        let req = Request::builder()
            .method(Method::GET)
            .uri(&url)
            .body(Vec::new())
            .unwrap();
        let resp = handle_request_in_folder(Some(&clips), &req);
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "video/mp4"
        );
        assert_eq!(resp.headers().get(header::ACCEPT_RANGES).unwrap(), "bytes");
        assert_eq!(resp.body(), &payload);

        // Range GET -> 206
        let req_range = Request::builder()
            .method(Method::GET)
            .uri(&url)
            .header(header::RANGE, "bytes=10-19")
            .body(Vec::new())
            .unwrap();
        let resp_range = handle_request_in_folder(Some(&clips), &req_range);
        assert_eq!(resp_range.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            resp_range.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 10-19/100"
        );
        assert_eq!(
            resp_range.headers().get(header::CONTENT_LENGTH).unwrap(),
            "10"
        );
        assert_eq!(resp_range.body().as_slice(), &payload[10..=19]);

        // Unsatisfiable Range -> 416
        let req_416 = Request::builder()
            .method(Method::GET)
            .uri(&url)
            .header(header::RANGE, "bytes=200-300")
            .body(Vec::new())
            .unwrap();
        let resp_416 = handle_request_in_folder(Some(&clips), &req_416);
        assert_eq!(resp_416.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            resp_416.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes */100"
        );

        // HEAD with Range -> 206 with empty body
        let req_head = Request::builder()
            .method(Method::HEAD)
            .uri(&url)
            .header(header::RANGE, "bytes=0-9")
            .body(Vec::new())
            .unwrap();
        let resp_head = handle_request_in_folder(Some(&clips), &req_head);
        assert_eq!(resp_head.status(), StatusCode::PARTIAL_CONTENT);
        assert!(resp_head.body().is_empty());

        // Traversal attempt -> 404
        for bad in [
            "http://vesper-clip.localhost/../outside.mp4",
            "http://vesper-clip.localhost/..%2Foutside.mp4",
            "http://vesper-clip.localhost/Hades%20II/%2E%2E/%2E%2E/outside.mp4",
        ] {
            let r = Request::builder()
                .method(Method::GET)
                .uri(bad)
                .body(Vec::new())
                .unwrap();
            let resp = handle_request_in_folder(Some(&clips), &r);
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "must reject {bad}");
        }
    }
}
