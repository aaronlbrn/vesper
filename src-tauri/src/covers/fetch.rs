//! Requests that wait when a site asks to slow down.

use super::*;

#[derive(Debug, Default)]
pub(super) struct RateLimitState {
    pub(super) paused_until: Option<Instant>,
    pub(super) consecutive_429: u32,
}

/// Shared pause across worker threads when a server replies HTTP 429.
pub(super) struct RateLimiter {
    pub(super) state: Mutex<RateLimitState>,
    pub(super) base_delay: Duration,
    pub(super) max_delay: Duration,
    pub(super) max_attempts: usize,
}

impl RateLimiter {
    pub(super) fn new(base_delay: Duration, max_delay: Duration, max_attempts: usize) -> Self {
        Self {
            state: Mutex::new(RateLimitState::default()),
            base_delay,
            max_delay,
            max_attempts: max_attempts.max(1),
        }
    }

    pub(super) fn wait_if_paused(&self) {
        loop {
            let remaining = {
                let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .paused_until
                    .and_then(|until| until.checked_duration_since(Instant::now()))
            };
            match remaining {
                Some(delay) if !delay.is_zero() => thread::sleep(delay),
                _ => return,
            }
        }
    }

    pub(super) fn record_429(&self, retry_after: Option<&str>) -> Duration {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let delay = compute_rate_limit_delay(
            retry_after,
            self.base_delay,
            self.max_delay,
            guard.consecutive_429,
        );
        guard.consecutive_429 = guard.consecutive_429.saturating_add(1);
        let deadline = Instant::now() + delay;
        guard.paused_until = Some(match guard.paused_until {
            Some(existing) if existing > deadline => existing,
            _ => deadline,
        });
        delay
    }

    pub(super) fn record_success(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.consecutive_429 = 0;
    }
}

pub(super) fn compute_rate_limit_delay(
    retry_after: Option<&str>,
    base_delay: Duration,
    max_delay: Duration,
    consecutive: u32,
) -> Duration {
    if let Some(raw) = retry_after.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(secs) = raw.parse::<u64>() {
            return if secs == 0 {
                base_delay.min(max_delay)
            } else {
                Duration::from_secs(secs).min(max_delay)
            };
        }
        if let Ok(secs) = raw.parse::<f64>() {
            if secs.is_finite() && secs > 0.0 {
                return Duration::from_secs_f64(secs).min(max_delay);
            }
        }
    }
    let factor = 1u32.checked_shl(consecutive.min(5)).unwrap_or(32);
    base_delay.saturating_mul(factor).min(max_delay)
}

pub(super) fn global_rate_limiter() -> Arc<RateLimiter> {
    static LIMITER: std::sync::OnceLock<Arc<RateLimiter>> = std::sync::OnceLock::new();
    Arc::clone(LIMITER.get_or_init(|| {
        Arc::new(RateLimiter::new(
            DEFAULT_RATE_LIMIT_DELAY,
            MAX_RATE_LIMIT_DELAY,
            MAX_HTTP_ATTEMPTS,
        ))
    }))
}

#[derive(Debug)]
pub(super) enum HttpFetch<T> {
    Ok(T),
    NotFoundOrError,
    RateLimited,
}

pub(super) fn build_http_agent() -> ureq::Agent {
    crate::http::client()
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

pub(super) fn build_download_agent() -> ureq::Agent {
    crate::http::client()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

pub(super) fn get_response_with_retry(
    agent: &ureq::Agent,
    url: &str,
    auth_header: Option<&str>,
    rate_limiter: &RateLimiter,
) -> HttpFetch<ureq::http::Response<ureq::Body>> {
    for attempt in 0..rate_limiter.max_attempts {
        rate_limiter.wait_if_paused();
        // The answer 429 is read below, also with an agent that takes it for an error
        let mut req = agent.get(url).config().http_status_as_error(false).build();
        if let Some(auth) = auth_header {
            req = req.header("Authorization", auth);
        }
        match req.call() {
            Ok(resp) => {
                let status = resp.status().as_u16();
                if status == 429 {
                    let retry_after = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok());
                    rate_limiter.record_429(retry_after);
                    if attempt + 1 < rate_limiter.max_attempts {
                        continue;
                    }
                    return HttpFetch::RateLimited;
                }
                if (200..300).contains(&status) {
                    rate_limiter.record_success();
                    return HttpFetch::Ok(resp);
                }
                return HttpFetch::NotFoundOrError;
            }
            Err(_) => return HttpFetch::NotFoundOrError,
        }
    }
    HttpFetch::RateLimited
}

pub(super) fn get_string_with_retry(
    agent: &ureq::Agent,
    url: &str,
    auth_header: Option<&str>,
    rate_limiter: &RateLimiter,
) -> HttpFetch<String> {
    match get_response_with_retry(agent, url, auth_header, rate_limiter) {
        HttpFetch::Ok(mut resp) => match resp.body_mut().read_to_string() {
            Ok(body) => HttpFetch::Ok(body),
            Err(_) => HttpFetch::NotFoundOrError,
        },
        HttpFetch::NotFoundOrError => HttpFetch::NotFoundOrError,
        HttpFetch::RateLimited => HttpFetch::RateLimited,
    }
}

/// The page at this address. All the requests wait together when a site asks to slow down.
pub(crate) fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, ()> {
    match get_string_with_retry(agent, url, None, &global_rate_limiter()) {
        HttpFetch::Ok(body) => Ok(body),
        HttpFetch::NotFoundOrError | HttpFetch::RateLimited => Err(()),
    }
}
