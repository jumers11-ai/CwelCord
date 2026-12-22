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
use crate::models::{Guild, Message};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};

#[derive(Debug, Clone)]
pub enum GatewayEvent {
    /// The session is up; carries the session id (useful later for resuming).
    Ready {
        session_id: String,
    },
    MessageCreate(Message),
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

    let mut heartbeat_timer = tokio::time::interval(Duration::from_millis(heartbeat_interval));
    heartbeat_timer.tick().await; // first tick fires immediately; we just identified

    loop {
        tokio::select! {
            _ = heartbeat_timer.tick() => {
                let hb = json!({ "op": 1, "d": Value::Null });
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
                match val["op"].as_i64() {
                    Some(0) => handle_dispatch(&val, &tx),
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
            let _ = tx.send(GatewayEvent::Ready { session_id });
        }
        "MESSAGE_CREATE" => {
            if let Ok(m) = serde_json::from_value::<Message>(d.clone()) {
                let _ = tx.send(GatewayEvent::MessageCreate(m));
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
