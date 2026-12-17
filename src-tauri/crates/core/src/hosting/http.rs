//! Shared HTTP helper: retries, rate-limit handling and error mapping.

use crate::{AppError, Result};
use reqwest::{header::HeaderMap, Client, RequestBuilder, Response, StatusCode};
use std::time::Duration;

pub fn client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .user_agent(concat!("DiffMind/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| AppError::Network(e.to_string()))
}

fn retry_after(h: &HeaderMap) -> Option<u64> {
    if let Some(v) = h.get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()) {
        return Some(v);
    }
    // GitHub primary rate limit: x-ratelimit-remaining: 0 + x-ratelimit-reset (epoch seconds)
    let remaining = h.get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok());
    let reset = h
        .get("x-ratelimit-reset")
        .or_else(|| h.get("ratelimit-reset"))
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<i64>().ok());
    if remaining == Some(0) {
        if let Some(r) = reset {
            let now = chrono::Utc::now().timestamp();
            return Some((r - now).max(1) as u64);
        }
    }
    None
}

/// Send with up to `attempts` tries for transient failures. `build` must create a fresh request.
pub async fn send(provider: &str, attempts: u32, build: impl Fn() -> RequestBuilder) -> Result<Response> {
    let mut last_err = None;
    for attempt in 0..attempts.max(1) {
        let res = build().send().await;
        match res {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() || status == StatusCode::NOT_MODIFIED {
                    return Ok(resp);
                }
                let headers = resp.headers().clone();
                let ra = retry_after(&headers);
                let is_rate = status == StatusCode::TOO_MANY_REQUESTS || (status == StatusCode::FORBIDDEN && ra.is_some());
                if is_rate {
                    let wait = ra.unwrap_or(30);
                    if wait <= 20 && attempt + 1 < attempts {
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                        continue;
                    }
                    return Err(AppError::RateLimited { provider: provider.into(), retry_after_secs: wait });
                }
                if status.is_server_error() && attempt + 1 < attempts {
                    tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await;
                    last_err = Some(AppError::Remote { status: status.as_u16(), message: "server error".into() });
                    continue;
                }
                return Err(map_error(provider, resp).await);
            }
            Err(e) => {
                let err: AppError = e.into();
                if attempt + 1 < attempts {
                    tokio::time::sleep(Duration::from_millis(500 * 2u64.pow(attempt))).await;
                    last_err = Some(err);
                    continue;
                }
                return Err(err);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| AppError::Network("request failed".into())))
}

pub async fn map_error(provider: &str, resp: Response) -> AppError {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("message")
                .or_else(|| v.get("error_description"))
                .or_else(|| v.get("error").and_then(|e| e.get("message").or(Some(e))))
                .map(|m| match m {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
        })
        .unwrap_or_else(|| text.chars().take(300).collect());
    let message = crate::security::redact::redact(&message);
    match status {
        StatusCode::UNAUTHORIZED => AppError::Auth(format!("{provider}: {message}")),
        StatusCode::FORBIDDEN => AppError::Forbidden(format!("{provider}: {message}")),
        StatusCode::NOT_FOUND => AppError::NotFound(format!("{provider}: {message}")),
        _ => AppError::Remote { status: status.as_u16(), message: format!("{provider}: {message}") },
    }
}

/// Parse an RFC 5988 Link header and return the "next" URL.
pub fn next_link(h: &HeaderMap) -> Option<String> {
    let link = h.get("link")?.to_str().ok()?;
    link.split(',').find_map(|part| {
        let mut segs = part.split(';');
        let url = segs.next()?.trim().trim_start_matches('<').trim_end_matches('>');
        segs.any(|s| s.trim() == "rel=\"next\"").then(|| url.to_string())
    })
}
