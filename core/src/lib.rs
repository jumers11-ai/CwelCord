//! Core, platform-independent logic for talking to Discord: REST API calls
//! and the real-time Gateway. No UI code lives here, so this crate builds and
//! can be unit-tested on a normal desktop target even though the app it's
//! part of ultimately ships on Android.
//!
//! ### Important: this is a self-bot
//!
//! `rest::RestClient::login` authenticates with a normal user's email and
//! password, the same way the official app does, instead of a bot token.
//! Discord's Terms of Service prohibit automating or reimplementing a client
//! for a user account this way ("self-bots" / unofficial clients). Using this
//! is the account owner's own choice about their own account, but it can
//! result in a captcha challenge or Discord taking action on the account.
//! This crate does not try to defeat a captcha if Discord presents one; see
//! `Error::CaptchaRequired`.

pub mod error;
pub mod gateway;
pub mod markdown;
pub mod models;
pub mod rest;

#[cfg(test)]
mod models_test;

pub use error::Error;
pub use gateway::GatewayEvent;
pub use models::{Attachment, Channel, Embed, Emoji, Guild, Message, Reaction, Sticker, User};
pub use rest::RestClient;
