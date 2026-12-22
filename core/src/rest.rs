//! Thin wrapper over Discord's HTTP API.
//!
//! This talks to the same undocumented `discord.com/api/v9` endpoints the
//! official client uses, with a user account's own login/password rather than
//! a bot token. That is explicitly against Discord's Terms of Service for
//! "unofficial clients" and can get flagged by their anti-automation systems
//! (up to and including a captcha challenge or an account action). This crate
//! does not attempt to get around a captcha — if Discord asks for one, we
//! surface `Error::CaptchaRequired` and stop, rather than trying to solve it.

use crate::error::Error;
use crate::models::{Channel, Guild, Message, User};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, USER_AGENT};
use serde::Deserialize;
use serde_json::{json, Value};

const API_BASE: &str = "https://discord.com/api/v9";

/// A minimal "super properties" blob. The real client sends a much richer one
/// (full OS version, build number, etc.); Discord uses it partly for
/// telemetry and partly as an anti-automation signal, so a sparse one like
/// this makes a login more likely to be challenged. There's no way around
/// that short of mimicking the official client closely, which is out of
/// scope here.
fn super_properties_header() -> HeaderValue {
    let props = json!({
        "os": "Linux",
        "browser": "Discord Client",
        "release_channel": "stable",
        "client_version": "1.0.0",
        "os_version": "",
        "os_arch": "x86_64",
        "system_locale": "en-US",
        "client_build_number": 0,
    });
    let encoded = STANDARD.encode(props.to_string());
    HeaderValue::from_str(&encoded).expect("base64 is always valid header value")
}

#[derive(Deserialize, Default)]
struct LoginResponse {
    token: Option<String>,
    mfa: Option<bool>,
    ticket: Option<String>,
    captcha_key: Option<Value>,
}

pub struct RestClient {
    http: reqwest::Client,
    pub token: Option<String>,
}

impl Default for RestClient {
    fn default() -> Self {
        Self::new()
    }
}

impl RestClient {
    pub fn new() -> Self {
        Self {
            http: reqwest::Client::new(),
            token: None,
        }
    }

    /// Build a `RestClient` that is already authenticated with a token you
    /// obtained earlier (e.g. one you saved from a previous login), skipping
    /// the login step entirely.
    pub fn with_token(token: impl Into<String>) -> Self {
        Self {
            http: reqwest::Client::new(),
            token: Some(token.into()),
        }
    }

    fn headers(&self) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("X-Super-Properties", super_properties_header());
        h.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) DiscordRustClient/0.1",
            ),
        );
        if let Some(t) = &self.token {
            if let Ok(v) = HeaderValue::from_str(t) {
                h.insert(AUTHORIZATION, v);
            }
        }
        h
    }

    /// Step one of login: email/phone + password. On success, stores and
    /// returns the account token. If the account has TOTP MFA turned on,
    /// returns `Error::MfaRequired { ticket }` — call `submit_mfa` next with
    /// that ticket and the 6-digit code from the person's authenticator app.
    pub async fn login(&mut self, login: &str, password: &str) -> Result<String, Error> {
        let resp = self
            .http
            .post(format!("{API_BASE}/auth/login"))
            .headers(self.headers())
            .json(&json!({ "login": login, "password": password, "undelete": false }))
            .send()
            .await?;

        let status = resp.status();
        let body: LoginResponse = resp.json().await.unwrap_or_default();

        if body.captcha_key.is_some() {
            return Err(Error::CaptchaRequired);
        }
        if body.mfa.unwrap_or(false) {
            let ticket = body.ticket.ok_or_else(|| {
                Error::Unexpected("MFA required but no ticket in response".into())
            })?;
            return Err(Error::MfaRequired { ticket });
        }
        if !status.is_success() {
            return Err(Error::InvalidCredentials);
        }
        let token = body.token.ok_or(Error::InvalidCredentials)?;
        self.token = Some(token.clone());
        Ok(token)
    }

    /// Step two of login when `login` returned `Error::MfaRequired`.
    pub async fn submit_mfa(&mut self, ticket: &str, code: &str) -> Result<String, Error> {
        let resp = self
            .http
            .post(format!("{API_BASE}/auth/mfa/totp"))
            .headers(self.headers())
            .json(&json!({ "code": code, "ticket": ticket }))
            .send()
            .await?;

        let status = resp.status();
        let body: LoginResponse = resp.json().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Error::InvalidMfaCode);
        }
        let token = body.token.ok_or(Error::InvalidMfaCode)?;
        self.token = Some(token.clone());
        Ok(token)
    }

    fn require_token(&self) -> Result<(), Error> {
        if self.token.is_none() {
            return Err(Error::NotAuthenticated);
        }
        Ok(())
    }

    pub async fn get_me(&self) -> Result<User, Error> {
        self.require_token()?;
        let resp = self
            .http
            .get(format!("{API_BASE}/users/@me"))
            .headers(self.headers())
            .send()
            .await?;
        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(Error::InvalidCredentials);
        }
        Ok(resp.json().await?)
    }

    pub async fn get_guilds(&self) -> Result<Vec<Guild>, Error> {
        self.require_token()?;
        let resp = self
            .http
            .get(format!("{API_BASE}/users/@me/guilds"))
            .headers(self.headers())
            .send()
            .await?;
        parse_json(resp, "get_guilds").await
    }

    pub async fn get_channels(&self, guild_id: &str) -> Result<Vec<Channel>, Error> {
        self.require_token()?;
        let resp = self
            .http
            .get(format!("{API_BASE}/guilds/{guild_id}/channels"))
            .headers(self.headers())
            .send()
            .await?;
        parse_json(resp, "get_channels").await
    }

    /// Open direct-message and group-DM channels.
    pub async fn get_dm_channels(&self) -> Result<Vec<Channel>, Error> {
        self.require_token()?;
        let resp = self
            .http
            .get(format!("{API_BASE}/users/@me/channels"))
            .headers(self.headers())
            .send()
            .await?;
        parse_json(resp, "get_dm_channels").await
    }

    /// Newest-first page of messages; `before` pages back in time.
    pub async fn get_messages(
        &self,
        channel_id: &str,
        limit: u32,
        before: Option<&str>,
    ) -> Result<Vec<Message>, Error> {
        self.require_token()?;
        let mut url = format!("{API_BASE}/channels/{channel_id}/messages?limit={limit}");
        if let Some(b) = before.filter(|b| b.chars().all(|c| c.is_ascii_digit())) {
            url.push_str(&format!("&before={b}"));
        }
        let resp = self.http.get(url).headers(self.headers()).send().await?;
        parse_json(resp, "get_messages").await
    }

    pub async fn send_message(
        &self,
        channel_id: &str,
        content: &str,
        reply_to: Option<&str>,
    ) -> Result<Message, Error> {
        self.require_token()?;
        let mut body = json!({ "content": content });
        if let Some(id) = reply_to {
            body["message_reference"] = json!({ "message_id": id, "channel_id": channel_id });
        }
        let resp = self
            .http
            .post(format!("{API_BASE}/channels/{channel_id}/messages"))
            .headers(self.headers())
            .json(&body)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::Unexpected(describe_failure(
                "send_message",
                status,
                &text,
            )));
        }
        Ok(resp.json().await?)
    }
}

impl RestClient {
    async fn expect_ok(&self, resp: reqwest::Response, what: &str) -> Result<(), Error> {
        if resp.status().is_success() {
            return Ok(());
        }
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        Err(Error::Unexpected(describe_failure(what, status, &text)))
    }

    pub async fn edit_message(
        &self,
        channel_id: &str,
        message_id: &str,
        content: &str,
    ) -> Result<(), Error> {
        self.require_token()?;
        let resp = self
            .http
            .patch(format!(
                "{API_BASE}/channels/{channel_id}/messages/{message_id}"
            ))
            .headers(self.headers())
            .json(&json!({ "content": content }))
            .send()
            .await?;
        self.expect_ok(resp, "edit_message").await
    }

    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<(), Error> {
        self.require_token()?;
        let resp = self
            .http
            .delete(format!(
                "{API_BASE}/channels/{channel_id}/messages/{message_id}"
            ))
            .headers(self.headers())
            .send()
            .await?;
        self.expect_ok(resp, "delete_message").await
    }

    /// Adds (`add == true`) or removes the current user's reaction.
    pub async fn set_reaction(
        &self,
        channel_id: &str,
        message_id: &str,
        emoji: &crate::models::Emoji,
        add: bool,
    ) -> Result<(), Error> {
        self.require_token()?;
        let url = format!(
            "{API_BASE}/channels/{channel_id}/messages/{message_id}/reactions/{}/@me",
            emoji.api_path()
        );
        let req = if add {
            self.http.put(url)
        } else {
            self.http.delete(url)
        };
        let resp = req.headers(self.headers()).send().await?;
        self.expect_ok(resp, "reaction").await
    }

    /// Sets the presence shown to others: online, idle, dnd or invisible.
    pub async fn set_status(&self, status: &str) -> Result<(), Error> {
        self.require_token()?;
        let resp = self
            .http
            .patch(format!("{API_BASE}/users/@me/settings"))
            .headers(self.headers())
            .json(&json!({ "status": status }))
            .send()
            .await?;
        self.expect_ok(resp, "set_status").await
    }
}

/// Human-readable (Polish) description of a failed API call. Recognises the
/// common account-level refusals instead of dumping raw JSON.
pub fn describe_failure(what: &str, status: reqwest::StatusCode, body: &str) -> String {
    let json: Option<serde_json::Value> = serde_json::from_str(body).ok();
    let code = json.as_ref().and_then(|j| j["code"].as_i64());
    let message = json
        .as_ref()
        .and_then(|j| j["message"].as_str())
        .map(str::to_string);
    match (code, status.as_u16()) {
        (Some(40002), _) => "Discord wymaga weryfikacji konta (kod 40002). Zweryfikuj konto \
             e-mailem lub telefonem w oficjalnej aplikacji i spróbuj ponownie."
            .to_string(),
        (Some(40001), _) => "Konto jest zablokowane przez Discord (kod 40001).".to_string(),
        (_, 429) => "Za dużo zapytań do Discorda — odczekaj chwilę.".to_string(),
        (_, 401) => "Sesja nieważna — zaloguj się ponownie.".to_string(),
        (_, 403) => format!(
            "{what}: brak uprawnień ({})",
            message.unwrap_or_else(|| "403".into())
        ),
        _ => {
            let detail = message.unwrap_or_else(|| body.chars().take(120).collect());
            format!("{what}: HTTP {} {detail}", status.as_u16())
        }
    }
}

/// Reads a JSON body, turning HTTP errors into messages that include the
/// status and the start of Discord's reply (so the UI can show them).
async fn parse_json<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
    what: &str,
) -> Result<T, Error> {
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        return Err(Error::Unexpected(describe_failure(what, status, &text)));
    }
    serde_json::from_str(&text)
        .map_err(|e| Error::Unexpected(format!("{what}: nieczytelna odpowiedź ({e})")))
}

/// Only Discord's own CDN hosts may be fetched for images, so a crafted
/// message can't make the client request arbitrary URLs.
fn is_discord_cdn(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.contains('@') || host.contains(':') {
        return false;
    }
    ["discordapp.com", "discordapp.net", "discord.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// Downloads an image from Discord's CDN. No auth header is sent.
pub async fn fetch_image(url: &str) -> Result<Vec<u8>, Error> {
    use std::sync::OnceLock;
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if !is_discord_cdn(url) {
        return Err(Error::Unexpected("image host not allowed".into()));
    }
    let resp = CLIENT
        .get_or_init(reqwest::Client::new)
        .get(url)
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(Error::Unexpected(format!("image HTTP {}", resp.status())));
    }
    if resp
        .content_length()
        .is_some_and(|l| l as usize > MAX_IMAGE_BYTES)
    {
        return Err(Error::Unexpected("image too large".into()));
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(Error::Unexpected("image too large".into()));
    }
    Ok(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::is_discord_cdn;

    #[test]
    fn cdn_allowlist() {
        assert!(is_discord_cdn(
            "https://cdn.discordapp.com/avatars/1/a.png?size=64"
        ));
        assert!(is_discord_cdn(
            "https://media.discordapp.net/attachments/1/2/x.png"
        ));
        assert!(!is_discord_cdn("http://cdn.discordapp.com/a.png"));
        assert!(!is_discord_cdn("https://evil.com/cdn.discordapp.com/a.png"));
        assert!(!is_discord_cdn("https://cdn.discordapp.com.evil.com/a.png"));
        assert!(!is_discord_cdn("https://cdn.discordapp.com@evil.com/a.png"));
    }
}

#[cfg(test)]
mod failure_tests {
    use super::describe_failure;
    use reqwest::StatusCode;

    #[test]
    fn verification_required_is_explained() {
        let msg = describe_failure(
            "get_guilds",
            StatusCode::FORBIDDEN,
            r#"{"message": "Musisz zweryfikowa\u0107 swoje konto", "code": 40002}"#,
        );
        assert!(msg.contains("weryfikacji konta"));
        assert!(!msg.contains('{'));
    }

    #[test]
    fn rate_limit_is_explained() {
        let msg = describe_failure("x", StatusCode::TOO_MANY_REQUESTS, "{}");
        assert!(msg.contains("Za dużo"));
    }
}
