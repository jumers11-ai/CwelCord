//! Deserialization tests against JSON shaped like Discord's real API
//! responses, so a typo in a field name fails loudly here instead of only
//! showing up as a silent `None`/empty value once the app is actually
//! talking to Discord.

#[cfg(test)]
mod tests {
    use crate::models::{Channel, Guild, Message, User, CHANNEL_TYPE_GUILD_TEXT};

    #[test]
    fn parses_user_with_global_name() {
        let json = r#"{
            "id": "123456789012345678",
            "username": "exampleuser",
            "discriminator": "0",
            "global_name": "Example",
            "avatar": "abcdef1234567890"
        }"#;
        let user: User = serde_json::from_str(json).unwrap();
        assert_eq!(user.display_name(), "Example");
    }

    #[test]
    fn parses_user_without_global_name_falls_back_to_username() {
        let json = r#"{
            "id": "123456789012345678",
            "username": "exampleuser",
            "discriminator": "1234"
        }"#;
        let user: User = serde_json::from_str(json).unwrap();
        assert_eq!(user.display_name(), "exampleuser");
    }

    #[test]
    fn parses_guild_list() {
        let json = r#"[
            {"id": "1", "name": "Server One", "icon": null},
            {"id": "2", "name": "Server Two"}
        ]"#;
        let guilds: Vec<Guild> = serde_json::from_str(json).unwrap();
        assert_eq!(guilds.len(), 2);
        assert_eq!(guilds[0].name, "Server One");
        assert_eq!(guilds[1].icon, None);
    }

    #[test]
    fn parses_text_channel_and_category() {
        let json = r#"[
            {"id": "10", "guild_id": "1", "name": "general", "type": 0, "position": 1},
            {"id": "11", "guild_id": "1", "name": "Text Channels", "type": 4, "position": 0}
        ]"#;
        let channels: Vec<Channel> = serde_json::from_str(json).unwrap();
        assert!(channels[0].is_text_channel());
        assert!(!channels[1].is_text_channel());
        assert_eq!(channels[0].kind, CHANNEL_TYPE_GUILD_TEXT);
    }

    #[test]
    fn parses_message_with_nested_author() {
        let json = r#"{
            "id": "999",
            "channel_id": "10",
            "content": "hej!",
            "timestamp": "2026-01-01T12:00:00.000000+00:00",
            "author": {
                "id": "1",
                "username": "ktos",
                "discriminator": "0"
            }
        }"#;
        let message: Message = serde_json::from_str(json).unwrap();
        assert_eq!(message.content, "hej!");
        assert_eq!(message.author.display_name(), "ktos");
    }
}

#[test]
fn emoji_api_path_encodes_unicode_and_custom() {
    use crate::models::Emoji;
    let thumbs = Emoji {
        id: None,
        name: Some("👍".into()),
    };
    assert_eq!(thumbs.api_path(), "%F0%9F%91%8D");
    let custom = Emoji {
        id: Some("42".into()),
        name: Some("kek".into()),
    };
    assert_eq!(custom.api_path(), "kek:42");
    assert_eq!(custom.label(), ":kek:");
}

#[test]
fn message_with_reply_and_reactions_parses() {
    let json = r#"{"id":"1","channel_id":"2","author":{"id":"3","username":"a"},
      "content":"hi","timestamp":"t","edited_timestamp":"e",
      "referenced_message":{"id":"0","channel_id":"2","author":{"id":"4","username":"b"},"content":"yo","timestamp":"t"},
      "reactions":[{"emoji":{"id":null,"name":"🔥"},"count":3,"me":true}]}"#;
    let m: crate::models::Message = serde_json::from_str(json).unwrap();
    assert_eq!(m.referenced_message.unwrap().content, "yo");
    assert_eq!(m.reactions[0].count, 3);
    assert!(m.reactions[0].me);
}

#[test]
fn embeds_stickers_and_attachment_size_parse() {
    let json = r#"{"id":"1","channel_id":"2","author":{"id":"3","username":"a"},
      "content":"https://x.test","timestamp":"t",
      "attachments":[{"id":"9","filename":"a.zip","url":"https://cdn.discordapp.com/a.zip","size":2048}],
      "embeds":[{"type":"rich","title":"T","description":"D","color":16711680,
        "image":{"url":"https://x.test/i.png","proxy_url":"https://images-ext-1.discordapp.net/i.png"},
        "fields":[{"name":"n","value":"v"}]}],
      "sticker_items":[{"id":"7","name":"s","format_type":1}]}"#;
    let m: crate::models::Message = serde_json::from_str(json).unwrap();
    assert_eq!(m.attachments[0].size, 2048);
    let e = &m.embeds[0];
    assert_eq!(e.color, Some(16711680));
    assert_eq!(
        e.image.as_ref().unwrap().best_url(),
        Some("https://images-ext-1.discordapp.net/i.png")
    );
    assert!(m.sticker_items[0]
        .image_url()
        .unwrap()
        .contains("/stickers/7.png"));
}
