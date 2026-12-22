use crate::state::{image_uri, DiscordApp};
use discord_core::markdown::{self, Block, Span};
use discord_core::Message;
use egui::{Color32, Context, RichText, ScrollArea, Ui, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    egui::CentralPanel::default().show(ctx, |ui| {
        let Some(channel_id) = app.selected_channel.clone() else {
            ui.centered_and_justified(|ui| {
                ui.label("Wybierz kanał z listy po lewej");
            });
            return;
        };

        let messages = app
            .messages_by_channel
            .get(&channel_id)
            .cloned()
            .unwrap_or_default();

        ui.vertical(|ui| {
            let available = ui.available_height();
            ScrollArea::vertical()
                .stick_to_bottom(true)
                .max_height(available - 48.0)
                .show(ui, |ui| {
                    for message in &messages {
                        show_message(app, ui, message);
                        ui.add_space(6.0);
                    }
                });

            ui.separator();
            ui.horizontal(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.compose_input)
                        .hint_text("Napisz wiadomość...")
                        .desired_width(ui.available_width() - 70.0),
                );
                let send_clicked = ui.button("Wyślij").clicked();
                let enter_pressed =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if send_clicked || enter_pressed {
                    app.send_current_message();
                }
            });
        });
    });
}

fn show_message(app: &mut DiscordApp, ui: &mut Ui, message: &Message) {
    ui.horizontal_top(|ui| {
        let size = Vec2::splat(36.0);
        let avatar = message.author.avatar_url(64);
        let bytes = avatar.as_deref().and_then(|u| app.image(u));
        match (avatar, bytes) {
            (Some(url), Some(bytes)) => {
                ui.add(
                    egui::Image::from_bytes(image_uri(&url), bytes)
                        .fit_to_exact_size(size)
                        .rounding(egui::Rounding::same(18.0)),
                );
            }
            _ => placeholder_avatar(ui, size, message.author.display_name()),
        }

        ui.vertical(|ui| {
            ui.label(RichText::new(message.author.display_name()).strong());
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
        });
    });
}

fn placeholder_avatar(ui: &mut Ui, size: Vec2, name: &str) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), size.x / 2.0, Color32::from_rgb(88, 101, 242));
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(18.0),
        Color32::WHITE,
    );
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
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label(RichText::new("▎ ").color(Color32::GRAY));
                for span in spans {
                    show_span(ui, span, None);
                }
            });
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
