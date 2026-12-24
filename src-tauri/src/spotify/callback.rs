//! The page the browser comes back to once connected.

use super::*;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CallbackOutcome {
    Ignore,
    Code(String),
    Denied,
    InvalidState,
    BadRequest,
}

/// Parses the first line of an HTTP request sent to the local OAuth callback listener.
pub(super) fn parse_callback_request(request: &str, expected_state: &str) -> CallbackOutcome {
    let Some(first_line) = request.lines().next() else {
        return CallbackOutcome::BadRequest;
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    if method != "GET" {
        return CallbackOutcome::Ignore;
    }
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    if path != "/callback" {
        return CallbackOutcome::Ignore;
    }

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;

    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let Some(val) = url_decode_query(v) else {
            return CallbackOutcome::BadRequest;
        };
        match k {
            "code" => code = Some(val),
            "state" => state = Some(val),
            "error" => error = Some(val),
            _ => {}
        }
    }

    let Some(got_state) = state else {
        return CallbackOutcome::InvalidState;
    };
    if expected_state.is_empty() || !ct_eq(got_state.as_bytes(), expected_state.as_bytes()) {
        return CallbackOutcome::InvalidState;
    }
    if error.is_some() {
        return CallbackOutcome::Denied;
    }
    match code {
        Some(c) if !c.is_empty() && !c.bytes().any(|b| b.is_ascii_control()) => {
            CallbackOutcome::Code(c)
        }
        _ => CallbackOutcome::BadRequest,
    }
}

pub(super) fn callback_html(title: &str, body: &str) -> String {
    let language = crate::official::current_language();
    format!(
        "<!doctype html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,sans-serif;background:#0b0d11;color:#f3f4f6;\
         display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;\
         text-align:center;padding:24px}}main{{max-width:420px}}h1{{font-size:1.35rem;margin:0 0 12px}}\
         p{{color:#cbd5e1;line-height:1.5;margin:0}}</style></head>\
         <body><main><h1>{title}</h1><p>{body}</p></main></body></html>"
    )
}

pub(super) fn write_http_response(stream: &mut TcpStream, status: &str, html: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

pub(super) fn read_bounded_request(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while buf.len() < MAX_CALLBACK_REQUEST_BYTES {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(MAX_CALLBACK_REQUEST_BYTES - buf.len());
                buf.extend_from_slice(&chunk[..take]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n")
                    || buf.windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8(buf).ok()
}

/// Waits for a single valid OAuth callback on `listener`, ignoring stray requests (e.g. favicon).
pub(super) fn wait_for_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| tr!("Échec de la connexion à Spotify. Réessayez."))?;
    let deadline = Instant::now() + timeout;

    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(tr!("Connexion Spotify annulée."));
        }
        if Instant::now() >= deadline {
            return Err(tr!("Délai de connexion Spotify dépassé (3 minutes)."));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let Some(req) = read_bounded_request(&mut stream) else {
                    write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        &callback_html(&tr!("Page introuvable"), &tr!("Fermez cet onglet et revenez sur Vesper.")),
                    );
                    continue;
                };
                match parse_callback_request(&req, expected_state) {
                    CallbackOutcome::Ignore => {
                        write_http_response(
                            &mut stream,
                            "404 Not Found",
                            &callback_html(&tr!("Page introuvable"), &tr!("Fermez cet onglet et revenez sur Vesper.")),
                        );
                    }
                    CallbackOutcome::Code(code) => {
                        write_http_response(
                            &mut stream,
                            "200 OK",
                            &callback_html(
                                &tr!("Spotify connecté"),
                                &tr!("Fermez cet onglet et revenez sur Vesper."),
                            ),
                        );
                        return Ok(code);
                    }
                    CallbackOutcome::Denied => {
                        write_http_response(
                            &mut stream,
                            "200 OK",
                            &callback_html(
                                &tr!("Connexion Spotify annulée."),
                                &tr!("Fermez cet onglet et revenez sur Vesper."),
                            ),
                        );
                        return Err(tr!("Connexion Spotify refusée ou annulée."));
                    }
                    CallbackOutcome::InvalidState => {
                        write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            &callback_html(
                                &tr!("Échec de la connexion à Spotify. Réessayez."),
                                &tr!("Fermez cet onglet et revenez sur Vesper."),
                            ),
                        );
                        return Err(
                            tr!("Échec de la connexion à Spotify. Réessayez."),
                        );
                    }
                    CallbackOutcome::BadRequest => {
                        write_http_response(
                            &mut stream,
                            "400 Bad Request",
                            &callback_html(
                                &tr!("Échec de la connexion à Spotify. Réessayez."),
                                &tr!("Fermez cet onglet et revenez sur Vesper."),
                            ),
                        );
                        return Err(tr!("Échec de la connexion à Spotify. Réessayez."));
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                return Err(tr!("Échec de la connexion à Spotify. Réessayez."));
            }
        }
    }
}
