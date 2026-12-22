//! A deliberately simple client for Discord's real-time Gateway (the
//! WebSocket that pushes new messages, etc. as they happen).
//!
//! What this does: connect, Identify with the account token, keep the
//! connection alive with heartbeats, and forward the handful of dispatch
//! events the MVP UI cares about through an `mpsc` channel.
//!
//! What this deliberately does *not* do (left as follow-up work, noted in the
//! README): session resuming after a dropped connection, gateway payload
//! compression, sharding, or handling every dispatch event type. A dropped
//! connection currently just ends the loop; the caller can call
//! `connect_and_run` again to start a fresh session.

use crate::error::Error;
use crate::models::{Emoji, Guild, Message};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum GatewayEvent {
    /// The session is up; carries the session id (useful later for resuming).
    Ready {
        session_id: String,
        /// Servers the account is in, as sent inside READY (fallback for
        /// when the REST guild list fails).
        guilds: Vec<Guild>,
    },
    MessageCreate(Message),
    /// Partial update: only the fields Discord sent are `Some`.
    MessageUpdate {
        id: String,
        channel_id: String,
        content: Option<String>,
        edited_timestamp: Option<String>,
    },
    MessageDelete {
        id: String,
        channel_id: String,
    },
    Reaction {
        channel_id: String,
        message_id: String,
        user_id: String,
        emoji: Emoji,
        added: bool,
    },
    Typing {
        channel_id: String,
        user_id: String,
    },
    /// Round-trip time of the last heartbeat, in milliseconds.
    Latency(u64),
    GuildCreate(Guild),
    /// Something we received but don't specially handle yet; the string is
    /// the dispatch event name (e.g. "MESSAGE_UPDATE").
    Unknown(String),
    /// The socket closed or the session was invalidated; the caller should
    /// decide whether/when to reconnect.
    Disconnected,
}

const GATEWAY_URL: &str = "wss://gateway.discord.gg/?v=9&encoding=json";

/// Connects to the Gateway, identifies with `token`, and runs until the
/// connection closes, sending events to `tx` as they arrive. Intended to be
/// spawned on its own `tokio` task.
pub async fn connect_and_run(
    token: String,
    tx: mpsc::UnboundedSender<GatewayEvent>,
) -> Result<(), Error> {
    let (ws_stream, _) = connect_async(GATEWAY_URL).await?;
    let (mut write, mut read) = ws_stream.split();

    // First frame from Discord is always Hello (op 10), carrying how often we
    // must heartbeat.
    let hello = read
        .next()
        .await
        .ok_or_else(|| Error::Unexpected("gateway closed before sending Hello".into()))??;
    let hello_val: Value = serde_json::from_str(hello.to_text()?)?;
    let heartbeat_interval = hello_val["d"]["heartbeat_interval"]
        .as_u64()
        .unwrap_or(41_250);

    let identify = json!({
        "op": 2,
        "d": {
            "token": token,
            // Bitmask of client "capabilities" the official client sends;
            // this value is commonly used by third-party clients and lets
            // the gateway know which newer dispatch event shapes we accept.
            "capabilities": 16381,
            "properties": {
                "os": "Linux",
                "browser": "Discord Client",
                "device": "",
            },
            "compress": false,
        }
    });
    write.send(WsMessage::Text(identify.to_string())).await?;

    // First heartbeat ~2 s after Identify (the spec allows any point within
    // the first interval) so the ping appears right away; then regular ones.
    let mut heartbeat_timer = tokio::time::interval_at(
        tokio::time::Instant::now()
            + Duration::from_secs(2).min(Duration::from_millis(heartbeat_interval)),
        Duration::from_millis(heartbeat_interval),
    );
    let mut last_seq: Option<i64> = None;
    let mut hb_sent_at: Option<std::time::Instant> = None;

    loop {
        tokio::select! {
            _ = heartbeat_timer.tick() => {
                let hb = json!({ "op": 1, "d": last_seq });
                hb_sent_at = Some(std::time::Instant::now());
                write.send(WsMessage::Text(hb.to_string())).await?;
            }
            msg = read.next() => {
                let Some(msg) = msg else {
                    let _ = tx.send(GatewayEvent::Disconnected);
                    break;
                };
                let msg = msg?;
                if !msg.is_text() {
                    continue;
                }
                let val: Value = serde_json::from_str(msg.to_text()?)?;
                if let Some(s) = val["s"].as_i64() {
                    last_seq = Some(s);
                }
                match val["op"].as_i64() {
                    Some(0) => handle_dispatch(&val, &tx),
                    Some(11) => {
                        if let Some(t) = hb_sent_at.take() {
                            let _ = tx.send(GatewayEvent::Latency(t.elapsed().as_millis() as u64));
                        }
                    }
                    Some(7) | Some(9) => {
                        // Reconnect requested / session invalidated. A fuller
                        // client would resume (op 6) using the session id and
                        // last sequence number; this MVP just stops the loop
                        // and lets the caller start over.
                        let _ = tx.send(GatewayEvent::Disconnected);
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn handle_dispatch(val: &Value, tx: &mpsc::UnboundedSender<GatewayEvent>) {
    let t = val["t"].as_str().unwrap_or_default();
    let d = &val["d"];
    match t {
        "READY" => {
            let session_id = d["session_id"].as_str().unwrap_or_default().to_string();
            let guilds = d["guilds"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|g| serde_json::from_value::<Guild>(g.clone()).ok())
                        .collect()
                })
                .unwrap_or_default();
            let _ = tx.send(GatewayEvent::Ready { session_id, guilds });
        }
        "MESSAGE_CREATE" => {
            if let Ok(m) = serde_json::from_value::<Message>(d.clone()) {
                let _ = tx.send(GatewayEvent::MessageCreate(m));
            }
        }
        "TYPING_START" => {
            if let (Some(channel_id), Some(user_id)) =
                (d["channel_id"].as_str(), d["user_id"].as_str())
            {
                let _ = tx.send(GatewayEvent::Typing {
                    channel_id: channel_id.into(),
                    user_id: user_id.into(),
                });
            }
        }
        "MESSAGE_UPDATE" => {
            if let (Some(id), Some(channel_id)) = (d["id"].as_str(), d["channel_id"].as_str()) {
                let _ = tx.send(GatewayEvent::MessageUpdate {
                    id: id.into(),
                    channel_id: channel_id.into(),
                    content: d["content"].as_str().map(str::to_string),
                    edited_timestamp: d["edited_timestamp"].as_str().map(str::to_string),
                });
            }
        }
        "MESSAGE_DELETE" => {
            if let (Some(id), Some(channel_id)) = (d["id"].as_str(), d["channel_id"].as_str()) {
                let _ = tx.send(GatewayEvent::MessageDelete {
                    id: id.into(),
                    channel_id: channel_id.into(),
                });
            }
        }
        "MESSAGE_REACTION_ADD" | "MESSAGE_REACTION_REMOVE" => {
            if let (Some(channel_id), Some(message_id), Some(user_id), Ok(emoji)) = (
                d["channel_id"].as_str(),
                d["message_id"].as_str(),
                d["user_id"].as_str(),
                serde_json::from_value::<Emoji>(d["emoji"].clone()),
            ) {
                let _ = tx.send(GatewayEvent::Reaction {
                    channel_id: channel_id.into(),
                    message_id: message_id.into(),
                    user_id: user_id.into(),
                    emoji,
                    added: t == "MESSAGE_REACTION_ADD",
                });
            }
        }
        "GUILD_CREATE" => {
            if let Ok(g) = serde_json::from_value::<Guild>(d.clone()) {
                let _ = tx.send(GatewayEvent::GuildCreate(g));
            }
        }
        other if !other.is_empty() => {
            let _ = tx.send(GatewayEvent::Unknown(other.to_string()));
        }
        _ => {}
    }
}
