pub mod commands;
pub mod sync;
pub mod token;

use crate::spotify::auth::{Keychain, Secrets};
use p256::ecdsa::SigningKey;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use token::KeyConfig;
use tokio::sync::Mutex;

const API_BASE: &str = "https://api.music.apple.com";
const KEY_ACCOUNT: &str = "apple-musickit-key";
const USER_TOKEN_ACCOUNT: &str = "apple-music-user-token";
const TOKEN_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const TOKEN_RENEW_BEFORE: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub enum AppleError {
    NoKey,
    NotConnected,
    BadKey(String),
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
            Self::NoKey => f.write_str("add your MusicKit key in Settings first"),
            Self::NotConnected => f.write_str("connect Apple Music in Settings first"),
            Self::BadKey(e) => f.write_str(e),
            Self::DeveloperTokenRejected => {
                f.write_str("Apple rejected Accord's developer token; check the Team ID, Key ID and that the key has MusicKit enabled")
            }
            Self::SignInExpired => f.write_str("your Apple Music sign-in expired; connect again in Settings"),
            Self::RateLimited => f.write_str("Apple Music is rate limiting Accord; try again in a few minutes"),
            Self::Status(status, body) => write!(f, "Apple Music answered HTTP {status}: {}", body.chars().take(200).collect::<String>()),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Keychain(e) => write!(f, "Windows Credential Manager error: {e}"),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredKey {
    team_id: String,
    key_id: String,
    pem: String,
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub struct AppleMusic {
    http: reqwest::Client,
    key_store: Box<dyn Secrets>,
    user_store: Box<dyn Secrets>,
    developer_token: Mutex<Option<(String, u64)>>,
}

impl AppleMusic {
    pub fn connect(http: reqwest::Client) -> Result<Self, AppleError> {
        let store = |account| Keychain::new(account).map_err(|e| AppleError::Keychain(e.to_string()));
        Ok(Self::new(http, Box::new(store(KEY_ACCOUNT)?), Box::new(store(USER_TOKEN_ACCOUNT)?)))
    }

    pub fn new(http: reqwest::Client, key_store: Box<dyn Secrets>, user_store: Box<dyn Secrets>) -> Self {
        Self { http, key_store, user_store, developer_token: Mutex::new(None) }
    }

    fn stored_key(&self) -> Result<Option<StoredKey>, AppleError> {
        let raw = self.key_store.get().map_err(|e| AppleError::Keychain(e.to_string()))?;
        Ok(raw.and_then(|r| serde_json::from_str(&r).ok()))
    }

    pub fn key_config(&self) -> Result<Option<KeyConfig>, AppleError> {
        Ok(self.stored_key()?.map(|k| KeyConfig { team_id: k.team_id, key_id: k.key_id }))
    }

    pub async fn save_key(&self, team_id: &str, key_id: &str, pem: &str) -> Result<KeyConfig, AppleError> {
        let config = KeyConfig::new(team_id, key_id).map_err(AppleError::BadKey)?;
        token::parse_key(pem).map_err(AppleError::BadKey)?;
        let stored = StoredKey { team_id: config.team_id.clone(), key_id: config.key_id.clone(), pem: pem.trim().to_owned() };
        let json = serde_json::to_string(&stored).map_err(|e| AppleError::BadKey(e.to_string()))?;
        self.key_store.set(&json).map_err(|e| AppleError::Keychain(e.to_string()))?;
        *self.developer_token.lock().await = None;
        Ok(config)
    }

    pub async fn forget(&self) -> Result<(), AppleError> {
        *self.developer_token.lock().await = None;
        self.user_store.delete().map_err(|e| AppleError::Keychain(e.to_string()))?;
        self.key_store.delete().map_err(|e| AppleError::Keychain(e.to_string()))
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

    pub async fn developer_token(&self) -> Result<String, AppleError> {
        let mut cached = self.developer_token.lock().await;
        let now = unix_now();
        if let Some((token, _)) = cached.as_ref().filter(|(_, exp)| *exp > now + TOKEN_RENEW_BEFORE.as_secs()) {
            return Ok(token.clone());
        }
        let stored = self.stored_key()?.ok_or(AppleError::NoKey)?;
        let key: SigningKey = token::parse_key(&stored.pem).map_err(AppleError::BadKey)?;
        let config = KeyConfig { team_id: stored.team_id, key_id: stored.key_id };
        let token = token::developer_token(&key, &config, now, TOKEN_LIFETIME.as_secs());
        *cached = Some((token.clone(), now + TOKEN_LIFETIME.as_secs()));
        Ok(token)
    }

    pub async fn get(&self, path: &str) -> Result<Value, AppleError> {
        let user_token = self.user_token()?.ok_or(AppleError::NotConnected)?;
        let mut retried = false;
        loop {
            let response = self
                .http
                .get(format!("{API_BASE}{path}"))
                .bearer_auth(self.developer_token().await?)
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

    fn apple() -> (AppleMusic, Arc<MemorySecrets>, Arc<MemorySecrets>) {
        let (keys, users) = (Arc::new(MemorySecrets::default()), Arc::new(MemorySecrets::default()));
        (AppleMusic::new(reqwest::Client::new(), Box::new(keys.clone()), Box::new(users.clone())), keys, users)
    }

    #[tokio::test]
    async fn saving_a_key_enables_developer_tokens() {
        let (apple, keys, _) = apple();
        assert!(matches!(apple.developer_token().await, Err(AppleError::NoKey)));
        assert!(matches!(apple.save_key("AB12CD34EF", "KEY1234567", "nope").await, Err(AppleError::BadKey(_))));
        assert!(keys.value.lock().unwrap().is_none());
        let config = apple.save_key("ab12cd34ef", "key1234567", &token::tests::test_key_pem()).await.unwrap();
        assert_eq!(config.team_id, "AB12CD34EF");
        let first = apple.developer_token().await.unwrap();
        assert_eq!(apple.developer_token().await.unwrap(), first);
        assert_eq!(apple.key_config().unwrap(), Some(config));
        apple.forget().await.unwrap();
        assert!(matches!(apple.developer_token().await, Err(AppleError::NoKey)));
    }

    #[tokio::test]
    async fn api_calls_need_a_sign_in() {
        let (apple, _, users) = apple();
        apple.save_key("AB12CD34EF", "KEY1234567", &token::tests::test_key_pem()).await.unwrap();
        assert!(matches!(apple.get("/v1/me/storefront").await, Err(AppleError::NotConnected)));
        assert!(apple.set_user_token("  ").is_err());
        apple.set_user_token(" mut ").unwrap();
        assert_eq!(users.value.lock().unwrap().as_deref(), Some("mut"));
    }
}
