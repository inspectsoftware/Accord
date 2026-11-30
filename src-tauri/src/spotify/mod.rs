pub mod auth;
pub mod http;
pub mod model;
pub mod probe;

use auth::{AuthError, Keychain, TokenManager};
use http::Spotify;
use std::sync::Arc;

pub fn connect(http: reqwest::Client) -> Result<Option<Arc<Spotify>>, AuthError> {
    let Some(client_id) = auth::client_id() else { return Ok(None) };
    let tokens = TokenManager::new(client_id, auth::TOKEN_URL.into(), http.clone(), Box::new(Keychain::new(auth::KEYCHAIN_ACCOUNT)?));
    Ok(Some(Arc::new(Spotify::new(tokens, http))))
}

pub async fn login(spotify: &Spotify, open: impl FnOnce(&str) -> Result<(), String>) -> Result<model::Me, http::ApiError> {
    let pkce = auth::Pkce::generate()?;
    let (listener, redirect_uri) = auth::bind_loopback().await?;
    let url = auth::authorize_url(spotify.tokens.client_id(), &redirect_uri, &pkce);
    open(url.as_str()).map_err(AuthError::Network)?;
    let code = auth::await_code(listener, &pkce.state).await?;
    let granted = spotify.tokens.exchange_code(&code, &redirect_uri, &pkce.verifier).await?;
    if let Some(scope) = granted.scope.as_deref() {
        let missing: Vec<_> = auth::SCOPES.split(' ').filter(|s| !scope.split(' ').any(|g| g == *s)).collect();
        if !missing.is_empty() {
            log::warn!("Spotify granted fewer scopes than requested, missing: {missing:?}");
        }
    }
    let me = spotify.get("/me").await;
    if me.is_err() {
        let _ = spotify.tokens.logout().await;
    }
    me
}

pub fn http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(30))
        .build()
}

