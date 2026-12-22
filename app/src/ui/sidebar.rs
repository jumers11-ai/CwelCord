use crate::state::DiscordApp;
use discord_core::Channel;
use egui::{Context, ScrollArea};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    egui::SidePanel::left("guilds_panel")
        .resizable(false)
        .exact_width(64.0)
        .show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                let guild_ids: Vec<(String, String)> = app
                    .guilds
                    .iter()
                    .map(|g| (g.id.clone(), g.name.clone()))
                    .collect();
                for (id, name) in guild_ids {
                    let initial = name.chars().next().unwrap_or('?').to_string();
                    let selected = app.selected_guild.as_deref() == Some(id.as_str());
                    let button = egui::Button::new(initial).min_size(egui::vec2(48.0, 48.0));
                    let response = ui.add(button).on_hover_text(&name);
                    if selected {
                        ui.painter().rect_stroke(
                            response.rect,
                            6.0,
                            egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                        );
                    }
                    if response.clicked() {
                        app.select_guild(id);
                    }
                    ui.add_space(4.0);
                }
            });
        });

    egui::SidePanel::left("channels_panel")
        .resizable(true)
        .default_width(220.0)
        .show(ctx, |ui| {
            let Some(guild_id) = app.selected_guild.clone() else {
                ui.label("Wybierz serwer");
                return;
            };
            let guild_name = app
                .guilds
                .iter()
                .find(|g| g.id == guild_id)
                .map(|g| g.name.clone())
                .unwrap_or_default();
            ui.heading(guild_name);
            ui.separator();

            let channels: Vec<Channel> = app
                .channels_by_guild
                .get(&guild_id)
                .cloned()
                .unwrap_or_default();
            let mut text_channels: Vec<&Channel> =
                channels.iter().filter(|c| c.is_text_channel()).collect();
            text_channels.sort_by_key(|c| c.position.unwrap_or(0));

            ScrollArea::vertical().show(ui, |ui| {
                for channel in text_channels {
                    let name = channel.name.clone().unwrap_or_else(|| channel.id.clone());
                    let selected = app.selected_channel.as_deref() == Some(channel.id.as_str());
                    if ui.selectable_label(selected, format!("# {name}")).clicked() {
                        app.select_channel(channel.id.clone());
                    }
                }
            });

            if let Some(me) = &app.me {
                ui.separator();
                ui.label(format!("Zalogowano jako {}", me.display_name()));
            }
        });
}
