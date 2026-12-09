//! Signing in to LaraJobs: OAuth 2 authorization code flow with PKCE, a loopback redirect, and
//! dynamic client registration. LaraJobs' docs say it supports discovery and registration but
//! not the endpoint addresses, so they're found the standard way (RFC 9728, then RFC 8414).
//!
//! The access and refresh tokens are kept in the OS keychain, as one item so macOS asks for access
//! once rather than once per token. Nothing secret goes in the database.
//!
//! For development, the `LARAJOBS_MCP_ACCESS_TOKEN` environment variable works as a token when
//! nothing is stored in the keychain.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::error::{AppError, AppResult};
use crate::mcp::MCP_URL;

const ORIGIN: &str = "https://larajobs.com";
const SERVICE: &str = "com.larajobsclient.app";
const TOKENS: &str = "tokens";
// Before the tokens shared one item, each had its own.
const LEGACY_ACCESS: &str = "access-token";
const LEGACY_REFRESH: &str = "refresh-token";
const LEGACY_CLIENT: &str = "client";
const ENV_TOKEN: &str = "LARAJOBS_MCP_ACCESS_TOKEN";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

/// The sign-in as kept in the keychain: the tokens, and what's needed to refresh them.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Stored {
    access: String,
    refresh: Option<String>,
    client_id: String,
    token_endpoint: String,
    /// Unix seconds; None when the server didn't say.
    expires_at: Option<i64>,
}

/// The `client` item of the old three-item layout.
#[derive(Deserialize)]
struct LegacyClient {
    client_id: String,
    token_endpoint: String,
    expires_at: Option<i64>,
}

struct Endpoints {
    authorization: String,
    token: String,
    registration: Option<String>,
    scopes: Vec<String>,
}

// ---- keychain ----

fn entry(name: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).map_err(|e| AppError::Keychain(e.to_string()))
}

fn read(name: &str) -> Option<String> {
    entry(name).ok()?.get_password().ok()
}

fn write(name: &str, value: &str) -> AppResult<()> {
    entry(name)?
        .set_password(value)
        .map_err(|e| AppError::Keychain(e.to_string()))
}

fn remove(name: &str) {
    if let Ok(e) = entry(name) {
        let _ = e.delete_credential();
    }
}

fn env_token() -> Option<String> {
    std::env::var(ENV_TOKEN)
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// Whether the environment supplies a token (development only).
pub fn has_env_token() -> bool {
    env_token().is_some()
}

fn load() -> Option<Stored> {
    serde_json::from_str(&read(TOKENS)?).ok()
}

fn save(stored: &Stored) -> AppResult<()> {
    write(TOKENS, &serde_json::to_string(stored)?)
}

/// Moves a sign-in kept in the old three keychain items into the single one. True when there was
/// one. Looking for items that don't exist asks nothing of the user.
pub fn migrate_legacy() -> bool {
    let (Some(access), Some(client)) = (read(LEGACY_ACCESS), read(LEGACY_CLIENT)) else {
        return false;
    };
    let Ok(client) = serde_json::from_str::<LegacyClient>(&client) else {
        return false;
    };
    let stored = Stored {
        access,
        refresh: read(LEGACY_REFRESH),
        client_id: client.client_id,
        token_endpoint: client.token_endpoint,
        expires_at: client.expires_at,
    };
    if save(&stored).is_err() {
        return false;
    }
    for name in [LEGACY_ACCESS, LEGACY_REFRESH, LEGACY_CLIENT] {
        remove(name);
    }
    true
}

pub fn disconnect() {
    remove(TOKENS);
}

fn now_secs() -> i64 {
    chrono::Utc::now().timestamp()
}

fn store_tokens(
    token: &Value,
    client_id: &str,
    token_endpoint: &str,
    old_refresh: Option<String>,
) -> AppResult<()> {
    let access = token["access_token"]
        .as_str()
        .ok_or_else(|| AppError::Server("the sign-in reply has no access token".into()))?;
    let refresh = token["refresh_token"]
        .as_str()
        .map(str::to_string)
        .or(old_refresh);
    save(&Stored {
        access: access.to_string(),
        refresh,
        client_id: client_id.to_string(),
        token_endpoint: token_endpoint.to_string(),
        expires_at: token["expires_in"].as_i64().map(|s| now_secs() + s),
    })
}

/// A token that's good to use now, refreshed first when it has expired or is about to.
/// `force_refresh` is for when the server just refused the current one.
pub async fn access_token(http: &Client, force_refresh: bool) -> AppResult<String> {
    let Some(stored) = load() else {
        return env_token().ok_or(AppError::NotConnected);
    };
    let expiring = stored.expires_at.is_some_and(|t| t - now_secs() < 60);
    if !force_refresh && !expiring {
        return Ok(stored.access);
    }
    let Some(refresh) = stored.refresh.clone() else {
        // Nothing to renew it with. Let the server decide whether it still works.
        if force_refresh {
            disconnect();
            return Err(AppError::NotConnected);
        }
        return Ok(stored.access);
    };
    let reply = post_form(
        http,
        &stored.token_endpoint,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &stored.client_id),
        ],
    )
    .await;
    match reply {
        Ok(token) => {
            store_tokens(
                &token,
                &stored.client_id,
                &stored.token_endpoint,
                Some(refresh),
            )?;
            token["access_token"]
                .as_str()
                .map(str::to_string)
                .ok_or(AppError::NotConnected)
        }
        Err(AppError::Unauthorized) => {
            disconnect();
            Err(AppError::NotConnected)
        }
        Err(e) => Err(e),
    }
}

// ---- PKCE ----

fn random_b64(bytes: usize) -> AppResult<String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf)
        .map_err(|e| AppError::Invalid(format!("Couldn't get random bytes: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub fn code_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

// ---- discovery, registration, token calls ----

async fn get_json(http: &Client, url: &str) -> AppResult<Value> {
    let response = http
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(AppError::Server(format!(
            "{url} answered {}",
            response.status().as_u16()
        )));
    }
    Ok(response.json::<Value>().await?)
}

async fn discover(http: &Client) -> AppResult<Endpoints> {
    // Where does the MCP server say its sign-in server is? Same site, unless told otherwise.
    let mut issuer = ORIGIN.to_string();
    for path in [
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-protected-resource",
    ] {
        if let Ok(meta) = get_json(http, &format!("{ORIGIN}{path}")).await
            && let Some(found) = meta["authorization_servers"][0].as_str()
        {
            issuer = found.trim_end_matches('/').to_string();
            break;
        }
    }
    let mut meta: Option<Value> = None;
    for path in [
        "/.well-known/oauth-authorization-server",
        "/.well-known/openid-configuration",
    ] {
        if let Ok(found) = get_json(http, &format!("{issuer}{path}")).await {
            meta = Some(found);
            break;
        }
    }
    let meta = meta.ok_or_else(|| {
        AppError::Server(
            "LaraJobs didn't publish its sign-in settings (OAuth discovery failed).".into(),
        )
    })?;
    let text = |key: &str| meta[key].as_str().map(str::to_string);
    Ok(Endpoints {
        authorization: text("authorization_endpoint").ok_or_else(|| {
            AppError::Server("the sign-in settings have no authorization endpoint".into())
        })?,
        token: text("token_endpoint").ok_or_else(|| {
            AppError::Server("the sign-in settings have no token endpoint".into())
        })?,
        registration: text("registration_endpoint"),
        scopes: meta["scopes_supported"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

async fn register(http: &Client, endpoint: &str, redirect_uri: &str) -> AppResult<String> {
    let body = json!({
        "client_name": "LaraJobs Client",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    });
    let response = http.post(endpoint).json(&body).send().await?;
    let status = response.status();
    let reply: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let why = reply["error_description"]
            .as_str()
            .or(reply["error"].as_str())
            .unwrap_or("registration refused");
        return Err(AppError::Server(format!(
            "couldn't register this app with LaraJobs: {why}"
        )));
    }
    reply["client_id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| AppError::Server("the registration reply has no client id".into()))
}

/// POSTs a form and returns the JSON reply. A 400/401 with an OAuth error (an expired or revoked
/// refresh token, say) comes back as `Unauthorized`.
async fn post_form(http: &Client, url: &str, pairs: &[(&str, &str)]) -> AppResult<Value> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs)
        .finish();
    let response = http
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body)
        .send()
        .await?;
    let status = response.status();
    let reply: Value = response.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(reply);
    }
    if status.as_u16() == 400 || status.as_u16() == 401 {
        return Err(AppError::Unauthorized);
    }
    let why = reply["error_description"]
        .as_str()
        .or(reply["error"].as_str())
        .unwrap_or("the request was refused");
    Err(AppError::Server(format!("sign-in failed: {why}")))
}

// ---- the sign-in itself ----

/// The page shown in the browser once LaraJobs sends the user back.
fn landing_page(ok: bool) -> String {
    let (title, text) = if ok {
        (
            "You're connected",
            "You can close this tab and go back to LaraJobs Client.",
        )
    } else {
        (
            "Sign-in didn't finish",
            "Go back to LaraJobs Client and try again.",
        )
    };
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title>\
         <body style=\"font-family:system-ui,sans-serif;max-width:32rem;margin:15vh auto;padding:0 1rem\">\
         <h1>{title}</h1><p>{text}</p></body>"
    );
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    )
}

/// What the loopback server got back on `/callback`.
#[derive(Debug, PartialEq)]
pub enum Callback {
    Code(String),
    Denied(String),
}

/// Reads the request line of the browser's redirect. Returns None for anything that isn't the callback.
pub fn parse_callback(request_line: &str, expected_state: &str) -> Option<AppResult<Callback>> {
    let mut parts = request_line.split_whitespace();
    let (method, target) = (parts.next()?, parts.next()?);
    if method != "GET" || !target.starts_with("/callback") {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    let get = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    if get("state").as_deref() != Some(expected_state) {
        return Some(Err(AppError::Invalid(
            "The sign-in reply didn't match this request. Please try again.".into(),
        )));
    }
    if let Some(error) = get("error") {
        let detail = get("error_description").unwrap_or(error);
        return Some(Ok(Callback::Denied(detail)));
    }
    match get("code") {
        Some(code) => Some(Ok(Callback::Code(code))),
        None => Some(Err(AppError::Invalid(
            "The sign-in reply had no code.".into(),
        ))),
    }
}

async fn wait_for_callback(listener: TcpListener, expected_state: &str) -> AppResult<String> {
    let wait = async {
        loop {
            let (mut stream, _) = listener.accept().await?;
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 2048];
            while !buf.windows(2).any(|w| w == b"\r\n") && buf.len() < 16 * 1024 {
                let n = stream.read(&mut chunk).await?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            let text = String::from_utf8_lossy(&buf).into_owned();
            let line = text.lines().next().unwrap_or("");
            match parse_callback(line, expected_state) {
                None => {
                    // Probably a favicon request: answer and keep waiting.
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                }
                Some(result) => {
                    let ok = matches!(result, Ok(Callback::Code(_)));
                    let _ = stream.write_all(landing_page(ok).as_bytes()).await;
                    let _ = stream.shutdown().await;
                    return match result? {
                        Callback::Code(code) => Ok(code),
                        Callback::Denied(why) => Err(AppError::Invalid(format!(
                            "LaraJobs didn't grant access: {why}"
                        ))),
                    };
                }
            }
        }
    };
    match tokio::time::timeout(SIGN_IN_TIMEOUT, wait).await {
        Ok(result) => result,
        Err(_) => Err(AppError::Invalid(
            "Sign-in timed out after 5 minutes. Please try again.".into(),
        )),
    }
}

/// Signs in: registers this app, sends the user to LaraJobs in their browser (through `open`),
/// waits for the redirect back, and keeps the tokens in the keychain.
pub async fn connect(
    http: &Client,
    open: impl Fn(&str) -> Result<(), String> + Send + Sync,
) -> AppResult<()> {
    let endpoints = discover(http).await?;
    let registration = endpoints.registration.as_deref().ok_or_else(|| {
        AppError::Server(
            "LaraJobs doesn't offer app registration, so this app can't sign in itself.".into(),
        )
    })?;

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let client_id = register(http, registration, &redirect_uri).await?;
    let verifier = random_b64(64)?;
    let state = random_b64(16)?;

    let mut url = Url::parse(&endpoints.authorization)
        .map_err(|_| AppError::Server("the authorization address isn't a valid URL".into()))?;
    {
        let mut query = url.query_pairs_mut();
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", &client_id)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("code_challenge", &code_challenge(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state)
            .append_pair("resource", MCP_URL);
        if !endpoints.scopes.is_empty() {
            query.append_pair("scope", &endpoints.scopes.join(" "));
        }
    }
    open(url.as_str())
        .map_err(|e| AppError::Invalid(format!("Couldn't open your browser: {e}")))?;

    let code = wait_for_callback(listener, &state).await?;
    let token = post_form(
        http,
        &endpoints.token,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect_uri),
            ("client_id", &client_id),
            ("code_verifier", &verifier),
            ("resource", MCP_URL),
        ],
    )
    .await
    .map_err(|e| match e {
        AppError::Unauthorized => AppError::Server("LaraJobs refused the sign-in code.".into()),
        other => other,
    })?;
    store_tokens(&token, &client_id, &endpoints.token, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_matches_the_rfc_example() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            code_challenge(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_values_are_url_safe_and_long_enough() {
        let v = random_b64(64).unwrap();
        assert!(v.len() >= 43);
        assert!(
            v.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        assert_ne!(v, random_b64(64).unwrap());
    }

    #[test]
    fn callback_with_a_code() {
        let r = parse_callback("GET /callback?code=abc%20123&state=s1 HTTP/1.1", "s1")
            .unwrap()
            .unwrap();
        assert_eq!(r, Callback::Code("abc 123".into()));
    }

    #[test]
    fn callback_with_the_wrong_state_is_refused() {
        let r = parse_callback("GET /callback?code=abc&state=other HTTP/1.1", "s1").unwrap();
        assert!(r.is_err());
    }

    #[test]
    fn callback_with_an_error() {
        let r = parse_callback("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1")
            .unwrap()
            .unwrap();
        assert_eq!(r, Callback::Denied("access_denied".into()));
    }

    #[test]
    fn other_requests_are_ignored() {
        assert!(parse_callback("GET /favicon.ico HTTP/1.1", "s1").is_none());
        assert!(parse_callback("POST /callback HTTP/1.1", "s1").is_none());
    }
}
