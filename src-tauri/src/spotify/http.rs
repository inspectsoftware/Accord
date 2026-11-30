use super::auth::{AuthError, TokenManager};
use reqwest::Method;
use serde::de::DeserializeOwned;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub const API_BASE: &str = "https://api.spotify.com/v1";
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(5);
const SERVER_ERROR_RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq)]
pub enum Action {
    Done,
    RefreshAndRetry,
    WaitAndRetry(Duration),
    RateLimited(Duration),
    QuotaExceeded,
    PremiumRequired,
    Fail,
}

pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> Action {
    match status {
        200..=299 => Action::Done,
        401 => Action::RefreshAndRetry,
        403 if body.contains("PREMIUM_REQUIRED") => Action::PremiumRequired,
        429 if body.contains("QUOTA_EXCEEDED") => Action::QuotaExceeded,
        429 => match retry_after.and_then(|v| v.trim().parse().ok()).map_or(DEFAULT_RETRY_AFTER, Duration::from_secs) {
            wait if wait <= MAX_RETRY_WAIT => Action::WaitAndRetry(wait),
            wait => Action::RateLimited(wait),
        },
        500..=599 => Action::WaitAndRetry(SERVER_ERROR_RETRY),
        _ => Action::Fail,
    }
}

#[derive(Debug)]
pub enum ApiError {
    Auth(AuthError),
    Status { status: u16, body: String },
    RateLimited(Duration),
    QuotaExceeded,
    PremiumRequired,
    Network(String),
    Decode(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auth(e) => e.fmt(f),
            Self::Status { status, body } => write!(f, "Spotify answered HTTP {status}: {}", body.chars().take(200).collect::<String>()),
            Self::RateLimited(wait) => write!(f, "Spotify is rate limiting Accord; try again in {} minutes", wait.as_secs().div_ceil(60)),
            Self::PremiumRequired => f.write_str("This needs Spotify Premium; turn on Free mode in Settings to play in the Spotify app"),
            Self::QuotaExceeded => f.write_str("Spotify's development-mode quota is used up; try again later"),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Decode(e) => write!(f, "unexpected Spotify response: {e}"),
        }
    }
}

impl From<AuthError> for ApiError {
    fn from(e: AuthError) -> Self {
        Self::Auth(e)
    }
}

pub struct Response {
    pub status: u16,
    pub body: String,
}

pub struct Spotify {
    pub tokens: TokenManager,
    http: reqwest::Client,
    rate_gate: Mutex<Option<Instant>>,
}

impl Spotify {
    pub fn new(tokens: TokenManager, http: reqwest::Client) -> Self {
        Self { tokens, http, rate_gate: Mutex::new(None) }
    }

    async fn wait_for_gate(&self) {
        let until = *self.rate_gate.lock().await;
        if let Some(until) = until.filter(|u| *u > Instant::now()) {
            tokio::time::sleep_until(until.into()).await;
        }
    }

    pub async fn send(&self, method: Method, path: &str, body: Option<&serde_json::Value>) -> Result<Response, ApiError> {
        let url = format!("{API_BASE}{path}");
        let mut retried = false;
        loop {
            self.wait_for_gate().await;
            let token = self.tokens.access_token().await?;
            let mut request = self.http.request(method.clone(), &url).bearer_auth(&token);
            if let Some(body) = body {
                request = request.json(body);
            }
            let response = request.send().await.map_err(|e| ApiError::Network(e.to_string()))?;
            let status = response.status().as_u16();
            let retry_after = response.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(str::to_owned);
            let text = response.text().await.map_err(|e| ApiError::Network(e.to_string()))?;
            match classify(status, retry_after.as_deref(), &text) {
                Action::Done => return Ok(Response { status, body: text }),
                Action::QuotaExceeded => return Err(ApiError::QuotaExceeded),
                Action::RateLimited(wait) => return Err(ApiError::RateLimited(wait)),
                Action::PremiumRequired => return Err(ApiError::PremiumRequired),
                Action::RefreshAndRetry if !retried => self.tokens.invalidate(&token).await,
                Action::WaitAndRetry(wait) if !retried => {
                    if status == 429 {
                        *self.rate_gate.lock().await = Some(Instant::now() + wait);
                    } else {
                        tokio::time::sleep(wait).await;
                    }
                }
                _ => return Err(ApiError::Status { status, body: text }),
            }
            retried = true;
        }
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        let response = self.send(Method::GET, path, None).await?;
        serde_json::from_str(&response.body).map_err(|e| ApiError::Decode(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        assert_eq!(classify(200, None, ""), Action::Done);
        assert_eq!(classify(204, None, ""), Action::Done);
        assert_eq!(classify(401, None, ""), Action::RefreshAndRetry);
        assert_eq!(classify(403, None, ""), Action::Fail);
        assert_eq!(
            classify(403, None, r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#),
            Action::PremiumRequired
        );
        assert_eq!(classify(404, None, ""), Action::Fail);
        assert_eq!(classify(429, Some("7"), ""), Action::WaitAndRetry(Duration::from_secs(7)));
        assert_eq!(classify(429, Some(" 3 "), ""), Action::WaitAndRetry(Duration::from_secs(3)));
        assert_eq!(classify(429, None, ""), Action::WaitAndRetry(DEFAULT_RETRY_AFTER));
        assert_eq!(classify(429, Some("soon"), ""), Action::WaitAndRetry(DEFAULT_RETRY_AFTER));
        assert_eq!(classify(429, Some("30"), ""), Action::WaitAndRetry(MAX_RETRY_WAIT));
        assert_eq!(classify(429, Some("50000"), ""), Action::RateLimited(Duration::from_secs(50000)));
        assert_eq!(classify(429, Some("18446744073709551615"), ""), Action::RateLimited(Duration::from_secs(u64::MAX)));
        assert_eq!(
            classify(429, Some("7"), r#"{"error":{"status":429,"message":"Too many requests","reason":"QUOTA_EXCEEDED"}}"#),
            Action::QuotaExceeded
        );
        assert_eq!(classify(502, None, ""), Action::WaitAndRetry(SERVER_ERROR_RETRY));
    }
}
