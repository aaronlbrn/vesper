//! Requests to Spotify, and what its errors mean.

use super::*;

pub(super) fn http_agent() -> ureq::Agent {
    crate::http::client()
        .http_status_as_error(false)
        .timeout_global(Some(HTTP_TIMEOUT))
        .build()
        .new_agent()
}

pub(super) fn parse_retry_after(header_value: Option<&str>) -> Option<u64> {
    let raw = header_value?.trim();
    let secs = raw.parse::<u64>().ok()?;
    Some(secs.clamp(1, MAX_RETRY_AFTER_REPORT_SECS))
}

pub(super) fn format_rate_limit_error(retry_after_secs: Option<u64>, quota_exceeded: bool) -> String {
    if quota_exceeded {
        return tr!("Trop de demandes envoyées à Spotify : réessayez plus tard.");
    }
    match retry_after_secs {
        Some(s) if s <= 60 => {
            tr!("Trop de demandes envoyées à Spotify : réessayez dans {s} s.", s)
        }
        _ => tr!("Trop de demandes envoyées à Spotify : réessayez plus tard."),
    }
}

/// Maps HTTP status + response body + `Retry-After` to distinct, simple French errors.
pub(super) fn classify_api_error(status: u16, body: &str, retry_after: Option<&str>) -> ApiError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let reason = parsed
        .as_ref()
        .and_then(|v| v["error"]["reason"].as_str())
        .unwrap_or_default();
    let msg = parsed
        .as_ref()
        .and_then(|v| v["error"]["message"].as_str())
        .unwrap_or(body);
    let msg_lower = msg.to_ascii_lowercase();

    match status {
        401 => ApiError::Unauthorized,
        403 => {
            if reason.eq_ignore_ascii_case("PREMIUM_REQUIRED") || msg_lower.contains("premium") {
                ApiError::Message(
                    tr!("Un abonnement Spotify Premium est nécessaire pour piloter la lecture."),
                )
            } else if msg_lower.contains("insufficient client scope") {
                ApiError::Message(
                    tr!("Autorisation Spotify insuffisante : déconnectez puis reconnectez votre compte."),
                )
            } else {
                ApiError::Message(
                    tr!("Accès refusé par Spotify : vérifiez que votre compte est ajouté dans « User Management » sur developer.spotify.com."),
                )
            }
        }
        404 => {
            if reason.eq_ignore_ascii_case("NO_ACTIVE_DEVICE")
                || msg_lower.contains("device")
                || msg_lower.contains("active")
            {
                ApiError::NotFound(
                    tr!("Spotify est fermé ou n’apparaît pas encore sur ce PC. Ouvrez Spotify puis réessayez."),
                )
            } else {
                ApiError::NotFound(tr!("Contenu introuvable sur Spotify."))
            }
        }
        429 => {
            let quota_exceeded = reason.eq_ignore_ascii_case("QUOTA_EXCEEDED");
            ApiError::RateLimited {
                retry_after_secs: parse_retry_after(retry_after),
                quota_exceeded,
            }
        }
        500..=599 => ApiError::Message(
            tr!("Le service Spotify rencontre une erreur temporaire : réessayez dans un instant."),
        ),
        _ => ApiError::Message(tr!("Le service Spotify rencontre une erreur temporaire : réessayez dans un instant.")),
    }
}

pub(super) fn classify_transport_error(_err: &ureq::Error) -> ApiError {
    ApiError::Message(
        tr!("Impossible de joindre Spotify : vérifiez votre connexion Internet."),
    )
}

pub(super) struct TokenResponse {
    pub(super) access_token: String,
    pub(super) refresh_token: Option<String>,
    pub(super) expires_in: u64,
}

/// Also recognised where it arrives, whatever the language.
pub(super) fn expired_session() -> String {
    tr!("La session Spotify a expiré : reconnectez votre compte.")
}

pub(super) fn parse_token_response(status: u16, body: &str) -> Result<TokenResponse, String> {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if status == 200 {
        let access_token = json["access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| tr!("Réponse de Spotify illisible. Réessayez."))?
            .to_string();
        let refresh_token = json["refresh_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let expires_in = json["expires_in"].as_u64().unwrap_or(3600);
        return Ok(TokenResponse {
            access_token,
            refresh_token,
            expires_in,
        });
    }

    let err_code = json["error"].as_str().unwrap_or_default();
    if err_code == "invalid_grant" {
        Err(expired_session())
    } else if err_code == "invalid_client" {
        Err(tr!("Identifiant client Spotify invalide : vérifiez-le dans developer.spotify.com."))
    } else if status == 429 {
        Err(tr!("Trop de demandes envoyées à Spotify : réessayez plus tard."))
    } else {
        Err(tr!("Échec de la connexion à Spotify. Réessayez."))
    }
}

pub(super) fn post_token_form(endpoints: &ApiEndpoints, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let body = form
        .iter()
        .map(|(k, v)| format!("{}={}", url_encode_form(k), url_encode_form(v)))
        .collect::<Vec<_>>()
        .join("&");
    let url = format!("{}/api/token", endpoints.accounts_base);
    let agent = http_agent();
    let mut resp = agent
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(body.as_str())
        .map_err(|e| classify_transport_error(&e).into_user_message())?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .unwrap_or_default();
    parse_token_response(status, &text)
}

pub(super) fn refresh_access_token_at(
    path: &Path,
    endpoints: &ApiEndpoints,
) -> Result<String, String> {
    let (client_id, refresh_token) = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let stored = load_stored_from(path);
        if stored.client_id.is_empty() {
            return Err(tr!("Aucun compte Spotify connecté."));
        }
        let Some(enc) = stored.refresh_token_dpapi.as_deref() else {
            return Err(tr!("Aucun compte Spotify connecté."));
        };
        let rt = decrypt_refresh_token(enc)?;
        (stored.client_id, rt)
    };

    let result = post_token_form(
        endpoints,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh_token),
            ("client_id", &client_id),
        ],
    );

    match result {
        Ok(tok) => {
            store_memory_token(&client_id, tok.access_token.clone(), tok.expires_in);
            // Persist rotated refresh token whenever Spotify issues a new one.
            if let Some(new_rt) = tok.refresh_token {
                let enc = encrypt_refresh_token(&new_rt)?;
                let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let mut stored = load_stored_from(path);
                if stored.client_id == client_id {
                    stored.refresh_token_dpapi = Some(enc);
                    save_stored_to(path, &stored)?;
                }
            }
            Ok(tok.access_token)
        }
        Err(msg) => {
            if msg == expired_session() {
                clear_memory_token_for(&client_id);
                let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let mut stored = load_stored_from(path);
                if stored.client_id == client_id {
                    stored.refresh_token_dpapi = None;
                    stored.display_name = None;
                    let _ = save_stored_to(path, &stored);
                }
            }
            Err(msg)
        }
    }
}

pub(super) fn ensure_access_token_at(path: &Path, endpoints: &ApiEndpoints) -> Result<String, String> {
    let client_id = {
        let _lock = STORAGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let stored = load_stored_from(path);
        if stored.client_id.is_empty() || stored.refresh_token_dpapi.is_none() {
            return Err(tr!("Aucun compte Spotify connecté."));
        }
        stored.client_id
    };
    if let Some(token) = get_valid_memory_token(&client_id) {
        return Ok(token);
    }
    refresh_access_token_at(path, endpoints)
}

pub(super) fn call_api_once(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    token: &str,
    json_body: Option<&str>,
) -> Result<(u16, String), ApiError> {
    let resp_res = match method {
        "GET" => agent
            .get(url)
            .header("Authorization", &format!("Bearer {token}"))
            .call(),
        "PUT" => agent
            .put(url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(json_body.unwrap_or("{}")),
        _ => return Err(ApiError::Message(crate::lang::technical("Méthode HTTP interne invalide."))),
    };
    let mut resp = resp_res.map_err(|e| classify_transport_error(&e))?;
    let status = resp.status().as_u16();
    let retry_after = resp
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = resp
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .unwrap_or_default();
    if (200..300).contains(&status) {
        Ok((status, body))
    } else {
        Err(classify_api_error(status, &body, retry_after.as_deref()))
    }
}

/// Calls a Spotify Web API endpoint with automatic 401 token refresh and bounded 429 Retry-After.
pub(super) fn api_request_at(
    path: &Path,
    endpoints: &ApiEndpoints,
    method: &str,
    url: &str,
    json_body: Option<&str>,
) -> Result<(u16, String), ApiError> {
    let agent = http_agent();
    let mut token = ensure_access_token_at(path, endpoints).map_err(ApiError::Message)?;
    let mut refreshed = false;
    let mut retried_rate_limit = false;

    loop {
        match call_api_once(&agent, method, url, &token, json_body) {
            Ok(res) => return Ok(res),
            Err(ApiError::Unauthorized) if !refreshed => {
                refreshed = true;
                token = refresh_access_token_at(path, endpoints).map_err(ApiError::Message)?;
            }
            Err(ApiError::RateLimited {
                retry_after_secs,
                quota_exceeded,
            }) if !retried_rate_limit && !quota_exceeded => {
                if let Some(secs) = retry_after_secs {
                    if secs <= MAX_RETRY_AFTER_SLEEP_SECS {
                        retried_rate_limit = true;
                        thread::sleep(Duration::from_secs(secs));
                        continue;
                    }
                }
                return Err(ApiError::RateLimited {
                    retry_after_secs,
                    quota_exceeded,
                });
            }
            Err(err) => return Err(err),
        }
    }
}
