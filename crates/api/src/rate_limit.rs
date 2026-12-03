use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{extract::ConnectInfo, http::request::Parts};

use crate::AppState;

/// Client identity for rate limiting: the peer address, or `X-Forwarded-For`
/// when `trust_proxy` is set. Requests without either share one bucket.
pub struct ClientKey(pub String);

impl axum::extract::FromRequestParts<AppState> for ClientKey {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if state.trust_proxy
            && let Some(forwarded) = parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(',').next())
                .map(str::trim)
                .filter(|v| !v.is_empty())
        {
            return Ok(Self(forwarded.to_string()));
        }

        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(addr)| addr.ip().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        Ok(Self(ip))
    }
}

/// Small in-process fixed-window limiter.
///
/// The API runs as a single process, so no external store is needed. Keys are
/// client identifiers (IP address); each key keeps the timestamps of recent hits.
pub struct RateLimiter {
    max: usize,
    window: Duration,
    hits: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    pub fn new(max: usize, window: Duration) -> Self {
        Self {
            max,
            window,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Records a hit and returns the seconds to wait when the limit is exceeded.
    pub fn check(&self, key: &str) -> Result<(), u64> {
        let now = Instant::now();
        let mut hits = self.hits.lock().unwrap_or_else(|e| e.into_inner());

        // Keep the map bounded: drop keys whose window has fully elapsed.
        if hits.len() > 1024 {
            hits.retain(|_, times| {
                times.retain(|at| now.duration_since(*at) < self.window);
                !times.is_empty()
            });
        }

        let times = hits.entry(key.to_string()).or_default();
        times.retain(|at| now.duration_since(*at) < self.window);

        if times.len() >= self.max {
            let oldest = times.first().copied().unwrap_or(now);
            let elapsed = now.duration_since(oldest);
            let wait = self.window.saturating_sub(elapsed);
            return Err(wait.as_secs().max(1));
        }

        times.push(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_up_to_the_limit_then_reports_a_wait() {
        let limiter = RateLimiter::new(3, Duration::from_secs(60));
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_ok());
        let wait = limiter.check("a").unwrap_err();
        assert!((1..=60).contains(&wait));
    }

    #[test]
    fn keys_are_independent() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        assert!(limiter.check("a").is_ok());
        assert!(limiter.check("a").is_err());
        assert!(limiter.check("b").is_ok());
    }

    #[test]
    fn window_expiry_frees_capacity() {
        let limiter = RateLimiter::new(1, Duration::from_millis(0));
        assert!(limiter.check("a").is_ok());
        assert!(
            limiter.check("a").is_ok(),
            "zero-length window never blocks"
        );
    }
}
