use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

pub const SCOPES: &str = "streaming user-read-email user-read-private user-modify-playback-state user-read-playback-state user-read-currently-playing user-library-read user-library-modify playlist-read-private playlist-read-collaborative playlist-modify-private playlist-modify-public user-read-recently-played";
const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
pub const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(3);
const REFRESH_MARGIN: Duration = Duration::from_secs(300);
const KEYCHAIN_SERVICE: &str = "Accord";
pub const KEYCHAIN_ACCOUNT: &str = "spotify-refresh";

#[derive(Debug, Clone, PartialEq)]
pub enum AuthError {
    NotLoggedIn,
    Cancelled,
    TimedOut,
    LoggedOut,
    Spotify(String),
    Network(String),
    Keychain(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLoggedIn => f.write_str("not_logged_in"),
            Self::Cancelled => f.write_str("Spotify login was cancelled"),
            Self::TimedOut => f.write_str("Spotify login timed out after 5 minutes"),
            Self::LoggedOut => f.write_str("Spotify session expired, log in again"),
            Self::Spotify(e) => write!(f, "Spotify rejected the login: {e}"),
            Self::Network(e) => write!(f, "network error: {e}"),
            Self::Keychain(e) => write!(f, "Windows Credential Manager error: {e}"),
        }
    }
}

pub fn client_id() -> Option<String> {
    option_env!("ACCORD_SPOTIFY_CLIENT_ID")
        .map(str::to_owned)
        .or_else(|| std::env::var("ACCORD_SPOTIFY_CLIENT_ID").ok())
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
}

pub trait Secrets: Send + Sync {
    fn get(&self) -> Result<Option<String>, AuthError>;
    fn set(&self, value: &str) -> Result<(), AuthError>;
    fn delete(&self) -> Result<(), AuthError>;
}

pub struct Keychain(keyring::Entry);

impl Keychain {
    pub fn new(account: &str) -> Result<Self, AuthError> {
        keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .map(Self)
            .map_err(|e| AuthError::Keychain(e.to_string()))
    }
}

impl Secrets for Keychain {
    fn get(&self) -> Result<Option<String>, AuthError> {
        match self.0.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(AuthError::Keychain(e.to_string())),
        }
    }

    fn set(&self, value: &str) -> Result<(), AuthError> {
        self.0.set_password(value).map_err(|e| AuthError::Keychain(e.to_string()))
    }

    fn delete(&self) -> Result<(), AuthError> {
        match self.0.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AuthError::Keychain(e.to_string())),
        }
    }
}

fn b64(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn code_challenge(verifier: &str) -> String {
    b64(Sha256::digest(verifier.as_bytes()))
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

impl Pkce {
    pub fn generate() -> Result<Self, AuthError> {
        let mut verifier = [0u8; 64];
        let mut state = [0u8; 16];
        getrandom::fill(&mut verifier).map_err(|e| AuthError::Network(e.to_string()))?;
        getrandom::fill(&mut state).map_err(|e| AuthError::Network(e.to_string()))?;
        let verifier = b64(verifier);
        Ok(Self { challenge: code_challenge(&verifier), verifier, state: b64(state) })
    }
}

pub fn authorize_url(client_id: &str, redirect_uri: &str, pkce: &Pkce) -> Url {
    Url::parse_with_params(
        AUTHORIZE_URL,
        [
            ("response_type", "code"),
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("state", &pkce.state),
            ("code_challenge_method", "S256"),
            ("code_challenge", &pkce.challenge),
            ("scope", SCOPES),
        ],
    )
    .expect("authorize URL is a valid constant")
}

#[derive(Debug, PartialEq)]
pub enum Callback {
    Code(String),
    Denied,
    Failed(String),
    WrongState,
    NotCallback,
}

pub fn parse_callback(request_line: &str, expected_state: &str) -> Callback {
    let Some(target) = request_line.strip_prefix("GET ").and_then(|rest| rest.split(' ').next()) else {
        return Callback::NotCallback;
    };
    let Ok(url) = Url::parse(&format!("http://127.0.0.1{target}")) else { return Callback::NotCallback };
    if url.path() != "/callback" {
        return Callback::NotCallback;
    }
    let param = |name: &str| url.query_pairs().find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if param("state").as_deref() != Some(expected_state) {
        return Callback::WrongState;
    }
    match (param("code"), param("error")) {
        (Some(code), None) if !code.is_empty() => Callback::Code(code),
        (_, Some(e)) if e == "access_denied" => Callback::Denied,
        (_, Some(e)) => Callback::Failed(e),
        _ => Callback::Failed("missing code".into()),
    }
}

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Accord</title><body style=\"font:16px system-ui;padding:48px;background:#111318;color:#e7e9ee\"><h1>Accord is signed in to Spotify</h1><p>You can close this tab.</p>";
const FAILED_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Accord</title><body style=\"font:16px system-ui;padding:48px;background:#111318;color:#e7e9ee\"><h1>Spotify login did not finish</h1><p>Go back to Accord and try again.</p>";

async fn respond(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

pub async fn bind_loopback() -> Result<(TcpListener, String), AuthError> {
    let listener = TcpListener::bind("127.0.0.1:0").await.map_err(|e| AuthError::Network(e.to_string()))?;
    let port = listener.local_addr().map_err(|e| AuthError::Network(e.to_string()))?.port();
    Ok((listener, format!("http://127.0.0.1:{port}/callback")))
}

pub async fn await_code(listener: TcpListener, state: &str) -> Result<String, AuthError> {
    let wait = async {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { continue };
            let mut line = String::new();
            let read = tokio::time::timeout(REQUEST_READ_TIMEOUT, BufReader::new(&mut stream).read_line(&mut line)).await;
            if !matches!(read, Ok(Ok(n)) if n > 0) {
                continue;
            }
            match parse_callback(line.trim_end(), state) {
                Callback::NotCallback => respond(&mut stream, "404 Not Found", "").await,
                Callback::WrongState => respond(&mut stream, "400 Bad Request", FAILED_PAGE).await,
                Callback::Code(code) => {
                    respond(&mut stream, "200 OK", DONE_PAGE).await;
                    return Ok(code);
                }
                Callback::Denied => {
                    respond(&mut stream, "200 OK", FAILED_PAGE).await;
                    return Err(AuthError::Cancelled);
                }
                Callback::Failed(e) => {
                    respond(&mut stream, "200 OK", FAILED_PAGE).await;
                    return Err(AuthError::Spotify(e));
                }
            }
        }
    };
    tokio::time::timeout(LOGIN_TIMEOUT, wait).await.map_err(|_| AuthError::TimedOut)?
}

#[derive(Deserialize, Debug)]
pub struct TokenResponse {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
    pub scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenErrorBody {
    error: String,
    error_description: Option<String>,
}

struct Access {
    token: String,
    expires_at: Instant,
}

pub struct TokenManager {
    client_id: String,
    token_url: String,
    http: reqwest::Client,
    secrets: Box<dyn Secrets>,
    access: Mutex<Option<Access>>,
}

impl TokenManager {
    pub fn new(client_id: String, token_url: String, http: reqwest::Client, secrets: Box<dyn Secrets>) -> Self {
        Self { client_id, token_url, http, secrets, access: Mutex::new(None) }
    }

    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn has_login(&self) -> Result<bool, AuthError> {
        Ok(self.secrets.get()?.is_some())
    }

    async fn post_token(&self, form: &[(&str, &str)]) -> Result<TokenResponse, AuthError> {
        let response = self
            .http
            .post(&self.token_url)
            .form(form)
            .send()
            .await
            .map_err(|e| AuthError::Network(e.to_string()))?;
        let status = response.status();
        let body = response.text().await.map_err(|e| AuthError::Network(e.to_string()))?;
        if status.is_success() {
            return serde_json::from_str(&body).map_err(|e| AuthError::Spotify(format!("unexpected token response: {e}")));
        }
        match serde_json::from_str::<TokenErrorBody>(&body) {
            Ok(err) if err.error == "invalid_grant" => Err(AuthError::LoggedOut),
            Ok(err) => Err(AuthError::Spotify(err.error_description.unwrap_or(err.error))),
            Err(_) => Err(AuthError::Spotify(format!("HTTP {status}"))),
        }
    }

    fn remember(&self, slot: &mut Option<Access>, tokens: &TokenResponse) -> Result<(), AuthError> {
        *slot = Some(Access {
            token: tokens.access_token.clone(),
            expires_at: Instant::now() + Duration::from_secs(tokens.expires_in),
        });
        match &tokens.refresh_token {
            Some(refresh) => self.secrets.set(refresh),
            None => Ok(()),
        }
    }

    pub async fn exchange_code(&self, code: &str, redirect_uri: &str, verifier: &str) -> Result<TokenResponse, AuthError> {
        let mut slot = self.access.lock().await;
        let tokens = self
            .post_token(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect_uri),
                ("client_id", &self.client_id),
                ("code_verifier", verifier),
            ])
            .await?;
        if tokens.refresh_token.is_none() {
            return Err(AuthError::Spotify("no refresh token in the login response".into()));
        }
        self.remember(&mut slot, &tokens)?;
        Ok(tokens)
    }

    pub async fn access_token(&self) -> Result<String, AuthError> {
        let mut slot = self.access.lock().await;
        if let Some(access) = slot.as_ref().filter(|a| a.expires_at > Instant::now() + REFRESH_MARGIN) {
            return Ok(access.token.clone());
        }
        let refresh = self.secrets.get()?.ok_or(AuthError::NotLoggedIn)?;
        let result = self
            .post_token(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", &self.client_id)])
            .await;
        match result {
            Ok(tokens) => {
                self.remember(&mut slot, &tokens)?;
                Ok(tokens.access_token)
            }
            Err(AuthError::LoggedOut) => {
                *slot = None;
                self.secrets.delete()?;
                Err(AuthError::LoggedOut)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn invalidate(&self, stale: &str) {
        let mut slot = self.access.lock().await;
        if slot.as_ref().is_some_and(|a| a.token == stale) {
            *slot = None;
        }
    }

    pub async fn logout(&self) -> Result<(), AuthError> {
        *self.access.lock().await = None;
        self.secrets.delete()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    pub struct MemorySecrets {
        pub value: StdMutex<Option<String>>,
        pub writes: StdMutex<Vec<String>>,
    }

    impl Secrets for Arc<MemorySecrets> {
        fn get(&self) -> Result<Option<String>, AuthError> {
            Ok(self.value.lock().unwrap().clone())
        }
        fn set(&self, value: &str) -> Result<(), AuthError> {
            self.writes.lock().unwrap().push(value.to_owned());
            *self.value.lock().unwrap() = Some(value.to_owned());
            Ok(())
        }
        fn delete(&self) -> Result<(), AuthError> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    pub async fn token_server(responses: Vec<(u16, &'static str)>) -> (String, Arc<AtomicUsize>, Arc<StdMutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/api/token", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let bodies = Arc::new(StdMutex::new(Vec::new()));
        let (hits2, bodies2) = (hits.clone(), bodies.clone());
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let n = hits2.fetch_add(1, Ordering::SeqCst);
                let mut reader = BufReader::new(&mut stream);
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).await.unwrap();
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if line == "\r\n" {
                        break;
                    }
                }
                let mut body = vec![0; len];
                tokio::io::AsyncReadExt::read_exact(&mut reader, &mut body).await.unwrap();
                bodies2.lock().unwrap().push(String::from_utf8(body).unwrap());
                let (status, json) = responses[n.min(responses.len() - 1)];
                tokio::time::sleep(Duration::from_millis(50)).await;
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                    json.len()
                );
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        (url, hits, bodies)
    }

    fn manager(url: String, secrets: Arc<MemorySecrets>) -> TokenManager {
        TokenManager::new("cid".into(), url, reqwest::Client::new(), Box::new(secrets))
    }

    #[test]
    fn rfc7636_appendix_b_vector() {
        assert_eq!(code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn generated_pkce_is_well_formed_and_unique() {
        let a = Pkce::generate().unwrap();
        let b = Pkce::generate().unwrap();
        assert_eq!(a.verifier.len(), 86);
        assert!(a.verifier.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_eq!(a.challenge, code_challenge(&a.verifier));
        assert_ne!(a.verifier, b.verifier);
        assert_ne!(a.state, b.state);
    }

    #[test]
    fn authorize_url_carries_every_parameter() {
        let pkce = Pkce { verifier: "v".into(), challenge: "c".into(), state: "s t".into() };
        let url = authorize_url("cid", "http://127.0.0.1:5000/callback", &pkce);
        let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(q["redirect_uri"], "http://127.0.0.1:5000/callback");
        assert_eq!(q["state"], "s t");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["scope"], SCOPES);
        assert_eq!(q["response_type"], "code");
    }

    #[test]
    fn callback_parsing() {
        let p = |line| parse_callback(line, "abc");
        assert_eq!(p("GET /callback?code=xyz&state=abc HTTP/1.1"), Callback::Code("xyz".into()));
        assert_eq!(p("GET /callback?state=abc&error=access_denied HTTP/1.1"), Callback::Denied);
        assert_eq!(p("GET /callback?state=abc&error=server_error HTTP/1.1"), Callback::Failed("server_error".into()));
        assert_eq!(p("GET /callback?code=xyz&state=evil HTTP/1.1"), Callback::WrongState);
        assert_eq!(p("GET /callback?code=xyz HTTP/1.1"), Callback::WrongState);
        assert_eq!(p("GET /callback?error=access_denied HTTP/1.1"), Callback::WrongState);
        assert_eq!(p("GET /callback?state=abc HTTP/1.1"), Callback::Failed("missing code".into()));
        assert_eq!(p("GET /favicon.ico HTTP/1.1"), Callback::NotCallback);
        assert_eq!(p("POST /callback?code=xyz&state=abc HTTP/1.1"), Callback::NotCallback);
        assert_eq!(p("garbage"), Callback::NotCallback);
    }

    #[tokio::test]
    async fn loopback_ignores_strays_and_returns_the_code() {
        let (listener, redirect) = bind_loopback().await.unwrap();
        let base = redirect.trim_end_matches("/callback").to_owned();
        let waiter = tokio::spawn(async move { await_code(listener, "abc").await });
        let client = reqwest::Client::new();
        assert_eq!(client.get(format!("{base}/favicon.ico")).send().await.unwrap().status(), 404);
        assert_eq!(client.get(format!("{base}/callback?code=x&state=evil")).send().await.unwrap().status(), 400);
        let ok = client.get(format!("{base}/callback?code=good&state=abc")).send().await.unwrap();
        assert_eq!(ok.status(), 200);
        assert_eq!(waiter.await.unwrap(), Ok("good".into()));
    }

    #[tokio::test]
    async fn exchange_persists_refresh_token_and_sends_verifier() {
        let (url, _, bodies) =
            token_server(vec![(200, r#"{"access_token":"a1","expires_in":3600,"refresh_token":"r1","scope":"streaming"}"#)]).await;
        let secrets = Arc::new(MemorySecrets::default());
        let tm = manager(url, secrets.clone());
        tm.exchange_code("code1", "http://127.0.0.1:1/callback", "verif").await.unwrap();
        assert_eq!(secrets.value.lock().unwrap().as_deref(), Some("r1"));
        assert_eq!(tm.access_token().await.unwrap(), "a1");
        let body = bodies.lock().unwrap()[0].clone();
        for part in ["grant_type=authorization_code", "code=code1", "code_verifier=verif", "client_id=cid", "redirect_uri=http%3A%2F%2F127.0.0.1%3A1%2Fcallback"] {
            assert!(body.contains(part), "{part} missing from {body}");
        }
    }

    #[tokio::test]
    async fn concurrent_callers_share_one_refresh_and_rotation_is_persisted() {
        let (url, hits, _) =
            token_server(vec![(200, r#"{"access_token":"a2","expires_in":3600,"refresh_token":"r2"}"#)]).await;
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = Some("r1".into());
        let tm = Arc::new(manager(url, secrets.clone()));
        let calls: Vec<_> = (0..10).map(|_| tokio::spawn({ let tm = tm.clone(); async move { tm.access_token().await } })).collect();
        for c in calls {
            assert_eq!(c.await.unwrap().unwrap(), "a2");
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert_eq!(*secrets.writes.lock().unwrap(), vec!["r2".to_string()]);
    }

    #[tokio::test]
    async fn refresh_without_rotation_keeps_the_old_token() {
        let (url, _, _) = token_server(vec![(200, r#"{"access_token":"a2","expires_in":3600}"#)]).await;
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = Some("r1".into());
        let tm = manager(url, secrets.clone());
        assert_eq!(tm.access_token().await.unwrap(), "a2");
        assert_eq!(secrets.value.lock().unwrap().as_deref(), Some("r1"));
    }

    #[tokio::test]
    async fn short_lived_tokens_refresh_again_and_invalidate_is_targeted() {
        let (url, hits, _) = token_server(vec![
            (200, r#"{"access_token":"a1","expires_in":60}"#),
            (200, r#"{"access_token":"a2","expires_in":3600}"#),
            (200, r#"{"access_token":"a3","expires_in":3600}"#),
        ])
        .await;
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = Some("r1".into());
        let tm = manager(url, secrets);
        assert_eq!(tm.access_token().await.unwrap(), "a1");
        assert_eq!(tm.access_token().await.unwrap(), "a2");
        tm.invalidate("a1").await;
        assert_eq!(tm.access_token().await.unwrap(), "a2");
        tm.invalidate("a2").await;
        assert_eq!(tm.access_token().await.unwrap(), "a3");
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn invalid_grant_clears_the_login() {
        let (url, _, _) = token_server(vec![(400, r#"{"error":"invalid_grant","error_description":"Refresh token revoked"}"#)]).await;
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = Some("r1".into());
        let tm = manager(url, secrets.clone());
        assert_eq!(tm.access_token().await, Err(AuthError::LoggedOut));
        assert_eq!(*secrets.value.lock().unwrap(), None);
        assert_eq!(tm.access_token().await, Err(AuthError::NotLoggedIn));
    }

    #[tokio::test]
    async fn other_token_errors_keep_the_login() {
        let (url, _, _) = token_server(vec![(400, r#"{"error":"invalid_client","error_description":"Invalid client"}"#)]).await;
        let secrets = Arc::new(MemorySecrets::default());
        *secrets.value.lock().unwrap() = Some("r1".into());
        let tm = manager(url, secrets.clone());
        assert_eq!(tm.access_token().await, Err(AuthError::Spotify("Invalid client".into())));
        assert_eq!(secrets.value.lock().unwrap().as_deref(), Some("r1"));
    }
}
