use crate::state::DiscordApp;
use egui::{Context, ScrollArea};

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
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(message.author.display_name());
                            ui.label(&message.content);
                        });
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
