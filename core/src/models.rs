use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct User {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub discriminator: String,
    #[serde(default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
}

impl User {
    /// What to show in the UI: Discord's newer "global name" when the account has
    /// one, falling back to the classic username.
    pub fn display_name(&self) -> &str {
        self.global_name.as_deref().unwrap_or(&self.username)
    }

    /// CDN URL of the avatar as a PNG (Discord converts animated ones to a
    /// still frame), or `None` if the account uses a default avatar.
    pub fn avatar_url(&self, size: u32) -> Option<String> {
        let hash = self.avatar.as_deref()?;
        Some(format!(
            "https://cdn.discordapp.com/avatars/{}/{hash}.png?size={size}",
            self.id
        ))
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Guild {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

impl Guild {
    pub fn icon_url(&self, size: u32) -> Option<String> {
        let hash = self.icon.as_deref()?;
        Some(format!(
            "https://cdn.discordapp.com/icons/{}/{hash}.png?size={size}",
            self.id
        ))
    }
}

/// Discord channel "type" values we care about (there are more; anything else we
/// don't recognize is still kept around, just not specially labeled).
pub const CHANNEL_TYPE_GUILD_TEXT: i64 = 0;
pub const CHANNEL_TYPE_GUILD_CATEGORY: i64 = 4;

#[derive(Debug, Clone, Deserialize, Serialize, Default, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(rename = "type", default)]
    pub kind: i64,
    #[serde(default)]
    pub position: Option<i64>,
    #[serde(default)]
    pub parent_id: Option<String>,
    /// For DMs and group DMs: the other people.
    #[serde(default)]
    pub recipients: Vec<User>,
    #[serde(default)]
    pub last_message_id: Option<String>,
}

impl Channel {
    pub fn is_text_channel(&self) -> bool {
        self.kind == CHANNEL_TYPE_GUILD_TEXT
    }

    /// 1:1 or group direct message.
    pub fn is_dm(&self) -> bool {
        self.kind == 1 || self.kind == 3
    }

    /// Channel name, or the recipients' names for a DM.
    pub fn display_name(&self) -> String {
        if let Some(n) = self.name.as_deref().filter(|n| !n.is_empty()) {
            return n.to_string();
        }
        if !self.recipients.is_empty() {
            return self
                .recipients
                .iter()
                .map(|u| u.display_name().to_string())
                .collect::<Vec<_>>()
                .join(", ");
        }
        self.id.clone()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub author: User,
    #[serde(default)]
    pub content: String,
    pub timestamp: String,
    #[serde(default)]
    pub mentions: Vec<User>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub edited_timestamp: Option<String>,
    /// The message this one replies to, when Discord includes it.
    #[serde(default)]
    pub referenced_message: Option<Box<Message>>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub embeds: Vec<Embed>,
    #[serde(default)]
    pub sticker_items: Vec<Sticker>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct EmbedMedia {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub proxy_url: Option<String>,
}

impl EmbedMedia {
    /// Prefer Discord's proxied copy (always on Discord's CDN).
    pub fn best_url(&self) -> Option<&str> {
        self.proxy_url.as_deref().or(self.url.as_deref())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct EmbedField {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct EmbedAuthor {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct EmbedFooter {
    #[serde(default)]
    pub text: String,
}

/// A link preview / rich embed attached to a message.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct Embed {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub color: Option<u32>,
    #[serde(default)]
    pub author: Option<EmbedAuthor>,
    #[serde(default)]
    pub footer: Option<EmbedFooter>,
    #[serde(default)]
    pub image: Option<EmbedMedia>,
    #[serde(default)]
    pub thumbnail: Option<EmbedMedia>,
    #[serde(default)]
    pub video: Option<EmbedMedia>,
    #[serde(default)]
    pub fields: Vec<EmbedField>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Sticker {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// 1 = PNG, 2 = APNG, 3 = Lottie, 4 = GIF.
    #[serde(default)]
    pub format_type: u8,
}

impl Sticker {
    /// Static image URL, or `None` for Lottie stickers (not renderable here).
    pub fn image_url(&self) -> Option<String> {
        match self.format_type {
            1 | 2 => Some(format!(
                "https://media.discordapp.net/stickers/{}.png?size=160",
                self.id
            )),
            4 => Some(format!(
                "https://media.discordapp.net/stickers/{}.gif?size=160",
                self.id
            )),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, Default)]
pub struct Emoji {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

impl Emoji {
    /// What to show on a reaction pill.
    pub fn label(&self) -> String {
        match (&self.id, &self.name) {
            (Some(_), Some(n)) => format!(":{n}:"),
            (None, Some(n)) => n.clone(),
            _ => "?".into(),
        }
    }

    /// The path segment the reactions endpoints expect (percent-encoded
    /// unicode, or `name:id` for custom emoji).
    pub fn api_path(&self) -> String {
        let raw = match (&self.id, &self.name) {
            (Some(id), Some(n)) => format!("{n}:{id}"),
            (_, Some(n)) => n.clone(),
            _ => String::new(),
        };
        raw.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.' {
                    (b as char).to_string()
                } else if b == b':' {
                    ":".to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: Emoji,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub me: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Attachment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub filename: String,
    pub url: String,
    #[serde(default)]
    pub proxy_url: Option<String>,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub content_type: Option<String>,
}

impl Attachment {
    pub fn is_image(&self) -> bool {
        match self.content_type.as_deref() {
            Some(t) => t.starts_with("image/") && !t.contains("svg"),
            None => false,
        }
    }

    /// URL to fetch for an inline preview: the media proxy resized and
    /// re-encoded as PNG (so GIF/WebP/etc. need no extra decoders), falling
    /// back to the original URL.
    pub fn preview_url(&self) -> String {
        match &self.proxy_url {
            Some(p) => {
                let sep = if p.contains('?') { '&' } else { '?' };
                format!("{p}{sep}format=png&width=480&height=480")
            }
            None => self.url.clone(),
        }
    }
}
