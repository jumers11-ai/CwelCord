use crate::state::{image_uri, DiscordApp, MainView};
use crate::ui::theme;
use discord_core::markdown::{self, Block, Span};
use discord_core::{Emoji, Message};
use egui::{Color32, Context, RichText, ScrollArea, Stroke, Ui, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    let Some(channel_id) = app.selected_channel.clone() else {
        app.view = MainView::Servers;
        return;
    };
    let (channel_name, is_dm) = app
        .channels_by_guild
        .values()
        .flatten()
        .find(|c| c.id == channel_id)
        .map(|c| (c.display_name(), c.is_dm()))
        .unwrap_or_default();

    egui::TopBottomPanel::top("chat_header")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .inner_margin(egui::Margin::symmetric(8.0, 6.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::click());
                let c = rect.center();
                let stroke = Stroke::new(2.5_f32, theme::TEXT);
                ui.painter()
                    .line_segment([c + Vec2::new(4.0, -9.0), c + Vec2::new(-5.0, 0.0)], stroke);
                ui.painter()
                    .line_segment([c + Vec2::new(-5.0, 0.0), c + Vec2::new(4.0, 9.0)], stroke);
                if resp.clicked() {
                    app.view = MainView::Servers;
                }
                ui.label(
                    RichText::new(if is_dm {
                        channel_name.clone()
                    } else {
                        format!("# {channel_name}")
                    })
                    .heading()
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    theme::ping_pill(ui, app.gateway_online, app.ping_ms);
                });
            });
        });

    egui::TopBottomPanel::bottom("chat_input")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .inner_margin(egui::Margin::symmetric(10.0, 8.0)),
        )
        .show(ctx, |ui| {
            if let Some(text) = app.typing_text(&channel_id) {
                ui.label(RichText::new(text).small().color(theme::TEXT_WEAK));
            }
            let banner = if app.editing.is_some() {
                Some("Edytujesz wiadomość".to_string())
            } else {
                app.reply_to
                    .as_ref()
                    .map(|m| format!("Odpowiadasz: {}", m.author.display_name()))
            };
            if let Some(text) = banner {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).small().color(theme::ACCENT_SOFT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Anuluj").clicked() {
                            app.cancel_compose_mode();
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                let width = ui.available_width() - 46.0 - ui.spacing().item_spacing.x - 32.0;
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.compose_input)
                        .hint_text("Napisz wiadomość…")
                        .desired_width(width)
                        .margin(egui::Margin::symmetric(16.0, 13.0)),
                );
                let send_clicked = theme::send_button(ui).clicked();
                let enter_pressed =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if send_clicked || enter_pressed {
                    app.send_current_message();
                    response.request_focus();
                }
            });
        });

    egui::CentralPanel::default().show(ctx, |ui| {
        let messages = app
            .messages_by_channel
            .get(&channel_id)
            .cloned()
            .unwrap_or_default();
        ScrollArea::vertical()
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(6.0);
                if !messages.is_empty() && !app.history_done.contains(&channel_id) {
                    if app.history_loading.contains(&channel_id) {
                        ui.vertical_centered(|ui| ui.spinner());
                    } else if ui
                        .add(
                            egui::Button::new(RichText::new("Wczytaj starsze wiadomości").small())
                                .rounding(egui::Rounding::same(18.0))
                                .min_size(Vec2::new(ui.available_width(), 36.0)),
                        )
                        .clicked()
                    {
                        app.load_older(&channel_id);
                    }
                    ui.add_space(6.0);
                }
                for message in &messages {
                    show_message(app, ui, message);
                    ui.add_space(8.0);
                }
            });
    });
}

fn show_message(app: &mut DiscordApp, ui: &mut Ui, message: &Message) {
    ui.horizontal_top(|ui| {
        crate::ui::avatar::show(
            app,
            ui,
            38.0,
            message.author.display_name(),
            message.author.avatar_url(64),
        );

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(message.author.display_name())
                        .strong()
                        .color(theme::name_color(message.author.display_name())),
                );
                if message.edited_timestamp.is_some() {
                    ui.label(RichText::new("(edytowano)").small().color(theme::TEXT_WEAK));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    message_menu(app, ui, message);
                });
            });
            if let Some(reply) = &message.referenced_message {
                let mut preview: String = reply.content.chars().take(60).collect();
                if reply.content.chars().count() > 60 {
                    preview.push_str("...");
                }
                ui.label(
                    RichText::new(format!(
                        "Odp. do {}: {}",
                        reply.author.display_name(),
                        preview
                    ))
                    .small()
                    .color(theme::TEXT_WEAK),
                );
            }
            for block in markdown::parse(&message.content, &message.mentions) {
                show_block(app, ui, &block);
            }
            show_attachments(app, ui, message);
            for embed in &message.embeds {
                show_embed(app, ui, embed);
            }
            for sticker in &message.sticker_items {
                match sticker.image_url() {
                    Some(url) => show_image(app, ui, &url, &url, 140.0, 140.0),
                    None => {
                        ui.label(RichText::new(format!("[naklejka: {}]", sticker.name)).weak());
                    }
                }
            }
            if !message.reactions.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for r in &message.reactions {
                        let fill = if r.me { theme::ACCENT } else { theme::CARD };
                        let button = egui::Button::new(
                            RichText::new(format!("{} {}", r.emoji.label(), r.count)).small(),
                        )
                        .fill(fill)
                        .rounding(egui::Rounding::same(14.0))
                        .min_size(Vec2::new(0.0, 28.0));
                        if ui.add(button).clicked() {
                            app.toggle_reaction(message, r.emoji.clone());
                        }
                    }
                });
            }
        });
    });
}

/// "..." button with the per-message actions (touch friendly: no long-press
/// needed).
fn message_menu(app: &mut DiscordApp, ui: &mut Ui, message: &Message) {
    let mine = app.me.as_ref().is_some_and(|u| u.id == message.author.id);
    ui.spacing_mut().interact_size.y = 24.0;
    ui.spacing_mut().button_padding = Vec2::new(8.0, 2.0);
    ui.menu_button(RichText::new("...").color(theme::TEXT_WEAK), |ui| {
        ui.horizontal(|ui| {
            for e in ["👍", "❤", "🔥", "😂", "😮"] {
                if ui.button(e).clicked() {
                    let emoji = Emoji {
                        id: None,
                        name: Some(e.to_string()),
                    };
                    app.toggle_reaction(message, emoji);
                    ui.close_menu();
                }
            }
        });
        if ui.button("Odpowiedz").clicked() {
            app.editing = None;
            app.reply_to = Some(message.clone());
            ui.close_menu();
        }
        if mine {
            if ui.button("Edytuj").clicked() {
                app.start_edit(message);
                ui.close_menu();
            }
            if ui
                .button(RichText::new("Usuń").color(theme::DANGER))
                .clicked()
            {
                app.delete_message(message.channel_id.clone(), message.id.clone());
                ui.close_menu();
            }
        }
    });
}

fn show_block(app: &mut DiscordApp, ui: &mut Ui, block: &Block) {
    match block {
        Block::Paragraph(spans) => show_spans(app, ui, spans, None),
        Block::Heading(level, spans) => {
            let size = match level {
                1 => 22.0,
                2 => 19.0,
                _ => 16.0,
            };
            show_spans(app, ui, spans, Some(size));
        }
        Block::Quote(spans) => {
            let inner = egui::Frame::none()
                .inner_margin(egui::Margin {
                    left: 12.0,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for span in spans {
                            show_span(app, ui, span, None);
                        }
                    });
                });
            let r = inner.response.rect;
            ui.painter().line_segment(
                [
                    r.left_top() + Vec2::new(3.0, 1.0),
                    r.left_bottom() + Vec2::new(3.0, -1.0),
                ],
                Stroke::new(3.0_f32, theme::ACCENT),
            );
        }
        Block::ListItem(spans) => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label("• ");
                for span in spans {
                    show_span(app, ui, span, None);
                }
            });
        }
        Block::CodeBlock(text) => {
            egui::Frame::none()
                .fill(Color32::from_black_alpha(90))
                .rounding(4.0)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(text).monospace());
                });
        }
    }
}

fn show_spans(app: &mut DiscordApp, ui: &mut Ui, spans: &[Span], size: Option<f32>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            show_span(app, ui, span, size);
        }
    });
}

fn show_span(app: &mut DiscordApp, ui: &mut Ui, span: &Span, size: Option<f32>) {
    if let Some(url) = &span.emoji_url {
        if let Some(bytes) = app.image(url) {
            ui.add(
                egui::Image::from_bytes(image_uri(url), bytes).fit_to_exact_size(Vec2::splat(22.0)),
            );
            return;
        }
        // still loading or failed: fall through and show ":name:"
    }
    let mut text = RichText::new(&span.text);
    if let Some(size) = size {
        text = text.size(size).strong();
    }
    if span.bold {
        text = text.strong();
    }
    if span.italic {
        text = text.italics();
    }
    if span.underline {
        text = text.underline();
    }
    if span.strike {
        text = text.strikethrough();
    }
    if span.code {
        text = text.code();
    }
    if span.spoiler {
        let id = egui::Id::new(("spoiler", &span.text));
        let shown = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let label = if shown {
            egui::Label::new(text.background_color(theme::CARD))
        } else {
            egui::Label::new(
                RichText::new(&span.text)
                    .color(theme::STROKE)
                    .background_color(theme::STROKE),
            )
        };
        if ui.add(label.sense(egui::Sense::click())).clicked() {
            ui.data_mut(|d| d.insert_temp(id, !shown));
        }
        return;
    }
    match &span.link {
        Some(url) => {
            ui.hyperlink_to(text, url);
        }
        None => {
            ui.label(text);
        }
    }
}

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

/// Image from Discord's CDN; tap opens `link` (full size) in the browser.
fn show_image(app: &mut DiscordApp, ui: &mut Ui, url: &str, link: &str, max_w: f32, max_h: f32) {
    let max_w = max_w.min(ui.available_width());
    match app.image(url) {
        Some(bytes) => {
            let resp = ui.add(
                egui::Image::from_bytes(image_uri(url), bytes)
                    .max_size(Vec2::new(max_w, max_h))
                    .rounding(egui::Rounding::same(10.0))
                    .sense(egui::Sense::click()),
            );
            if resp.clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(link));
            }
        }
        None if app.image_failed(url) => {
            ui.hyperlink_to("Otwórz obraz", link);
        }
        None => {
            ui.label(RichText::new("ładowanie obrazka…").small().weak());
        }
    }
}

fn show_attachments(app: &mut DiscordApp, ui: &mut Ui, message: &Message) {
    for attachment in &message.attachments {
        if attachment.is_image() {
            show_image(
                app,
                ui,
                &attachment.preview_url(),
                &attachment.url,
                420.0,
                320.0,
            );
            continue;
        }
        let kind = match attachment.content_type.as_deref() {
            Some(t) if t.starts_with("video/") => "WIDEO",
            Some(t) if t.starts_with("audio/") => "AUDIO",
            _ => "PLIK",
        };
        egui::Frame::none()
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0_f32, theme::STROKE))
            .rounding(10.0)
            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(kind)
                            .small()
                            .strong()
                            .color(theme::ACCENT_SOFT),
                    );
                    ui.hyperlink_to(&attachment.filename, &attachment.url);
                    if attachment.size > 0 {
                        ui.label(
                            RichText::new(human_size(attachment.size))
                                .small()
                                .color(theme::TEXT_WEAK),
                        );
                    }
                });
            });
    }
}

fn show_embed(app: &mut DiscordApp, ui: &mut Ui, embed: &discord_core::Embed) {
    let color = embed
        .color
        .map(|c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8))
        .unwrap_or(theme::ACCENT);
    let has_text = embed.title.is_some()
        || embed.description.is_some()
        || embed.author.is_some()
        || !embed.fields.is_empty();
    let image_url = embed
        .image
        .as_ref()
        .and_then(|m| m.best_url())
        .map(str::to_string);
    let thumb_url = embed
        .thumbnail
        .as_ref()
        .and_then(|m| m.best_url())
        .map(str::to_string);
    if !has_text && image_url.is_none() && thumb_url.is_none() {
        return; // e.g. a bare video embed with nothing to show
    }
    let link = embed
        .url
        .clone()
        .or_else(|| embed.video.as_ref().and_then(|v| v.url.clone()))
        .unwrap_or_default();

    let framed = egui::Frame::none()
        .fill(theme::CARD)
        .rounding(10.0)
        .inner_margin(egui::Margin {
            left: 14.0,
            right: 10.0,
            top: 8.0,
            bottom: 8.0,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            if let Some(author) = &embed.author {
                ui.label(RichText::new(&author.name).small().color(theme::TEXT_WEAK));
            }
            if let Some(title) = &embed.title {
                let text = RichText::new(title).strong();
                if link.is_empty() {
                    ui.label(text);
                } else {
                    ui.hyperlink_to(text, &link);
                }
            }
            if let Some(desc) = &embed.description {
                for block in markdown::parse(desc, &[]) {
                    show_block(app, ui, &block);
                }
            }
            for field in &embed.fields {
                ui.label(RichText::new(&field.name).small().strong());
                for block in markdown::parse(&field.value, &[]) {
                    show_block(app, ui, &block);
                }
            }
            match (&image_url, &thumb_url) {
                (Some(url), _) => show_image(app, ui, url, &link_or(&link, url), 380.0, 280.0),
                (None, Some(url)) => show_image(app, ui, url, &link_or(&link, url), 120.0, 120.0),
                _ => {}
            }
            if let Some(footer) = &embed.footer {
                ui.label(RichText::new(&footer.text).small().color(theme::TEXT_WEAK));
            }
        });
    let r = framed.response.rect;
    ui.painter().line_segment(
        [
            r.left_top() + Vec2::new(3.0, 2.0),
            r.left_bottom() + Vec2::new(3.0, -2.0),
        ],
        Stroke::new(4.0_f32, color),
    );
}

fn link_or(link: &str, fallback: &str) -> String {
    if link.is_empty() {
        fallback.to_string()
    } else {
        link.to_string()
    }
}
