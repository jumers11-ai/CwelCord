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
    let channel_name = app
        .channels_by_guild
        .values()
        .flatten()
        .find(|c| c.id == channel_id)
        .and_then(|c| c.name.clone())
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
                    RichText::new(format!("# {channel_name}"))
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
                show_block(ui, &block);
            }
            for attachment in &message.attachments {
                if attachment.is_image() {
                    let url = attachment.preview_url();
                    match app.image(&url) {
                        Some(bytes) => {
                            ui.add(
                                egui::Image::from_bytes(image_uri(&url), bytes)
                                    .max_size(Vec2::new(420.0, 320.0))
                                    .rounding(egui::Rounding::same(6.0)),
                            );
                        }
                        None if app.image_failed(&url) => {
                            ui.hyperlink_to(&attachment.filename, &attachment.url);
                        }
                        None => {
                            ui.label(RichText::new("ładowanie obrazka…").weak());
                        }
                    }
                } else {
                    ui.hyperlink_to(format!("📎 {}", attachment.filename), &attachment.url);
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

fn show_block(ui: &mut Ui, block: &Block) {
    match block {
        Block::Paragraph(spans) => show_spans(ui, spans, None),
        Block::Heading(level, spans) => {
            let size = match level {
                1 => 22.0,
                2 => 19.0,
                _ => 16.0,
            };
            show_spans(ui, spans, Some(size));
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
                            show_span(ui, span, None);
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
                    show_span(ui, span, None);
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

fn show_spans(ui: &mut Ui, spans: &[Span], size: Option<f32>) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for span in spans {
            show_span(ui, span, size);
        }
    });
}

fn show_span(ui: &mut Ui, span: &Span, size: Option<f32>) {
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
    match &span.link {
        Some(url) => {
            ui.hyperlink_to(text, url);
        }
        None => {
            ui.label(text);
        }
    }
}
