pub mod commands;
pub mod sync;
pub mod token;

use crate::spotify::auth::{Keychain, Secrets};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const API_BASE: &str = "https://api.music.apple.com";
const USER_TOKEN_ACCOUNT: &str = "apple-music-user-token";
const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum AppleError {
    Unavailable,
    TokenExpired,
    NotConnected,
    DeveloperTokenRejected,
    SignInExpired,
    RateLimited,
    Status(u16, String),
    Network(String),
    Keychain(String),
}

impl std::fmt::Display for AppleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("this build of Accord doesn't include Apple Music access"),
            Self::TokenExpired => f.write_str("this version of Accord can no longer reach Apple Music; update Accord"),
            Self::NotConnected => f.write_str("connect Apple Music in Settings first"),
            Self::DeveloperTokenRejected => f.write_str("Apple Music turned this version of Accord away; update Accord"),
            Self::SignInExpired => f.write_str("your Apple Music sign-in expired; connect again in Settings"),
            Self::RateLimited => f.write_str("Apple Music is busy; try again in a few minutes"),
            Self::Status(status, body) => write!(f, "Apple Music answered HTTP {status}: {}", body.chars().take(200).collect::<String>()),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Keychain(e) => write!(f, "Windows Credential Manager error: {e}"),
        }
    }
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn bundled_developer_token() -> Option<String> {
    option_env!("ACCORD_APPLE_DEVELOPER_TOKEN")
        .map(str::to_owned)
        .or_else(|| std::env::var("ACCORD_APPLE_DEVELOPER_TOKEN").ok())
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
}

pub struct AppleMusic {
    http: reqwest::Client,
    developer_token: Option<String>,
    user_store: Box<dyn Secrets>,
}

impl AppleMusic {
    pub fn connect(http: reqwest::Client) -> Result<Self, AppleError> {
        let store = Keychain::new(USER_TOKEN_ACCOUNT).map_err(|e| AppleError::Keychain(e.to_string()))?;
        Ok(Self::new(http, bundled_developer_token(), Box::new(store)))
    }

    pub fn new(http: reqwest::Client, developer_token: Option<String>, user_store: Box<dyn Secrets>) -> Self {
        Self { http, developer_token, user_store }
    }

    pub fn token_expires_at(&self) -> Option<u64> {
        self.developer_token.as_deref().and_then(token::expiry)
    }

    pub fn developer_token(&self) -> Result<String, AppleError> {
        let token = self.developer_token.clone().ok_or(AppleError::Unavailable)?;
        match token::expiry(&token) {
            Some(exp) if exp > unix_now() => Ok(token),
            _ => Err(AppleError::TokenExpired),
        }
    }

    pub fn available(&self) -> bool {
        self.developer_token().is_ok()
    }

    pub fn user_token(&self) -> Result<Option<String>, AppleError> {
        self.user_store.get().map_err(|e| AppleError::Keychain(e.to_string()))
    }

    pub fn set_user_token(&self, token: &str) -> Result<(), AppleError> {
        if token.trim().is_empty() {
            return Err(AppleError::NotConnected);
        }
        self.user_store.set(token.trim()).map_err(|e| AppleError::Keychain(e.to_string()))
    }

    pub fn disconnect(&self) -> Result<(), AppleError> {
        self.user_store.delete().map_err(|e| AppleError::Keychain(e.to_string()))
    }

    pub async fn get(&self, path: &str) -> Result<Value, AppleError> {
        let user_token = self.user_token()?.ok_or(AppleError::NotConnected)?;
        let developer_token = self.developer_token()?;
        let mut retried = false;
        loop {
            let response = self
                .http
                .get(format!("{API_BASE}{path}"))
                .bearer_auth(&developer_token)
                .header("Music-User-Token", &user_token)
                .send()
                .await
                .map_err(|e| AppleError::Network(e.to_string()))?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse().ok())
                .map(Duration::from_secs);
            let body = response.text().await.map_err(|e| AppleError::Network(e.to_string()))?;
            match status {
                200..=299 => return serde_json::from_str(&body).map_err(|e| AppleError::Network(e.to_string())),
                401 => return Err(AppleError::DeveloperTokenRejected),
                403 => {
                    let _ = self.disconnect();
                    return Err(AppleError::SignInExpired);
                }
                429 | 500..=599 if !retried => {
                    let wait = retry_after.unwrap_or(Duration::from_secs(2));
                    if wait > MAX_RETRY_WAIT {
                        return Err(AppleError::RateLimited);
                    }
                    tokio::time::sleep(wait).await;
                    retried = true;
                }
                429 => return Err(AppleError::RateLimited),
                _ => return Err(AppleError::Status(status, body)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spotify::auth::tests::MemorySecrets;
    use std::sync::Arc;

    fn token_expiring_at(exp_from_now: i64) -> String {
        let key = token::parse_key(&token::tests::test_key_pem()).unwrap();
        let config = token::KeyConfig::new("AB12CD34EF", "KEY1234567").unwrap();
        let issued = (unix_now() as i64 + exp_from_now - 3600) as u64;
        token::developer_token(&key, &config, issued, 3600)
    }

    #[tokio::test]
    async fn bundled_token_gates_availability() {
        let users = Arc::new(MemorySecrets::default());
        let none = AppleMusic::new(reqwest::Client::new(), None, Box::new(users.clone()));
        assert!(matches!(none.developer_token(), Err(AppleError::Unavailable)));
        assert!(!none.available());

        let expired = AppleMusic::new(reqwest::Client::new(), Some(token_expiring_at(-60)), Box::new(users.clone()));
        assert!(matches!(expired.developer_token(), Err(AppleError::TokenExpired)));

        let garbage = AppleMusic::new(reqwest::Client::new(), Some("not.a.jwt".into()), Box::new(users.clone()));
        assert!(matches!(garbage.developer_token(), Err(AppleError::TokenExpired)));

        let fresh = token_expiring_at(86_400);
        let ok = AppleMusic::new(reqwest::Client::new(), Some(fresh.clone()), Box::new(users));
        assert_eq!(ok.developer_token().unwrap(), fresh);
        assert!(ok.token_expires_at().is_some_and(|exp| exp > unix_now()));
    }

    #[tokio::test]
    async fn api_calls_need_a_sign_in() {
        let users = Arc::new(MemorySecrets::default());
        let apple = AppleMusic::new(reqwest::Client::new(), Some(token_expiring_at(86_400)), Box::new(users.clone()));
        assert!(matches!(apple.get("/v1/me/storefront").await, Err(AppleError::NotConnected)));
        assert!(apple.set_user_token("  ").is_err());
        apple.set_user_token(" mut ").unwrap();
        assert_eq!(users.value.lock().unwrap().as_deref(), Some("mut"));
    }
}
