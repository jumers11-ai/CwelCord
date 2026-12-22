use thiserror::Error;

/// Everything that can go wrong talking to Discord, surfaced in a form the UI
/// layer can match on and show something sensible to the person using the app.
#[derive(Debug, Error)]
pub enum Error {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("could not parse a response: {0}")]
    Json(#[from] serde_json::Error),

    #[error("websocket error: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),

    /// Discord asked for a captcha before it will finish the login. We never try to
    /// solve or bypass this ourselves (see the crate-level docs): the person has to
    /// complete one ordinary login in the official app or website first, which
    /// usually clears the flag on the account for a while.
    #[error("Discord is asking for a captcha before it will log in. Please sign in once with the official Discord app or website, then try again here")]
    CaptchaRequired,

    /// Login succeeded for the password step but the account has TOTP MFA enabled.
    /// Call `RestClient::submit_mfa` with this ticket and the 6-digit code.
    #[error("this account needs a one-time code from your authenticator app")]
    MfaRequired { ticket: String },

    #[error("invalid login or password")]
    InvalidCredentials,

    #[error("invalid one-time code")]
    InvalidMfaCode,

    #[error("not logged in yet")]
    NotAuthenticated,

    #[error("unexpected response from Discord: {0}")]
    Unexpected(String),
}
