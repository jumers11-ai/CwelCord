use crate::state::{image_uri, DiscordApp};
use discord_core::Channel;
use egui::{Context, ScrollArea, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    egui::SidePanel::left("guilds_panel")
        .resizable(false)
        .exact_width(64.0)
        .show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                let guilds: Vec<_> = app
                    .guilds
                    .iter()
                    .map(|g| (g.id.clone(), g.name.clone(), g.icon_url(96)))
                    .collect();
                for (id, name, icon) in guilds {
                    let size = Vec2::splat(48.0);
                    let selected = app.selected_guild.as_deref() == Some(id.as_str());
                    let bytes = icon
                        .as_deref()
                        .and_then(|u| app.image(u).map(|b| (u.to_string(), b)));
                    let button = match bytes {
                        Some((url, bytes)) => egui::Button::image(
                            egui::Image::from_bytes(image_uri(&url), bytes)
                                .fit_to_exact_size(size)
                                .rounding(egui::Rounding::same(10.0)),
                        ),
                        None => {
                            let initial = name.chars().next().unwrap_or('?').to_string();
                            egui::Button::new(initial).min_size(size)
                        }
                    };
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

    let mut do_logout = false;
    egui::SidePanel::left("channels_panel")
        .resizable(true)
        .default_width(220.0)
        .show(ctx, |ui| {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                // Footer (pinned to the bottom): who you are + logout.
                if let Some(me) = app.me.clone() {
                    ui.horizontal(|ui| {
                        let avatar = me.avatar_url(64);
                        if let Some((url, bytes)) = avatar
                            .as_deref()
                            .and_then(|u| app.image(u).map(|b| (u.to_string(), b)))
                        {
                            ui.add(
                                egui::Image::from_bytes(image_uri(&url), bytes)
                                    .fit_to_exact_size(Vec2::splat(24.0))
                                    .rounding(egui::Rounding::same(12.0)),
                            );
                        }
                        ui.label(me.display_name());
                        if ui.button("Wyloguj").clicked() {
                            do_logout = true;
                        }
                    });
                }
                ui.separator();

                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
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
                            let selected =
                                app.selected_channel.as_deref() == Some(channel.id.as_str());
                            if ui.selectable_label(selected, format!("# {name}")).clicked() {
                                app.select_channel(channel.id.clone());
                            }
                        }
                    });
                });
            });
        });
    if do_logout {
        app.logout();
    }
}
