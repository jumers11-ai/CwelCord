//! Home screen of the logged-in app: server rail on the left, the selected
//! server's channels in the middle, who-you-are bar at the bottom.

use crate::state::DiscordApp;
use crate::ui::theme;
use discord_core::Channel;
use egui::{Align, Color32, Context, Layout, RichText, Rounding, ScrollArea, Stroke, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    let mut do_logout = false;

    egui::TopBottomPanel::bottom("user_bar")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(me) = app.me.clone() {
                    crate::ui::avatar::show(app, ui, 34.0, me.display_name(), me.avatar_url(64));
                    ui.label(RichText::new(me.display_name()).strong());
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let logout = egui::Button::new(RichText::new("Wyloguj").color(theme::DANGER))
                        .rounding(Rounding::same(20.0));
                    if ui.add(logout).clicked() {
                        do_logout = true;
                    }
                });
            });
        });

    egui::SidePanel::left("guild_rail")
        .resizable(false)
        .exact_width(72.0)
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(10.0, 10.0)),
        )
        .show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                let guilds: Vec<(String, String, Option<String>)> = app
                    .guilds
                    .iter()
                    .map(|g| (g.id.clone(), g.name.clone(), g.icon_url(96)))
                    .collect();
                for (id, name, icon) in guilds {
                    let selected = app.selected_guild.as_deref() == Some(id.as_str());
                    let resp = ui
                        .scope(|ui| crate::ui::avatar::show(app, ui, 52.0, &name, icon))
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_text(&name);
                    if selected {
                        ui.painter().circle_stroke(
                            resp.rect.center(),
                            27.0,
                            Stroke::new(2.5_f32, theme::ACCENT_SOFT),
                        );
                    }
                    if resp.clicked() {
                        app.select_guild(id);
                    }
                }
            });
        });

    egui::CentralPanel::default().show(ctx, |ui| {
        let Some(guild_id) = app.selected_guild.clone() else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Wybierz serwer").color(theme::TEXT_WEAK));
            });
            return;
        };
        let guild_name = app
            .guilds
            .iter()
            .find(|g| g.id == guild_id)
            .map(|g| g.name.clone())
            .unwrap_or_default();

        egui::Frame::none()
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0_f32, theme::STROKE))
            .rounding(16.0)
            .inner_margin(egui::Margin::symmetric(14.0, 12.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(guild_name).heading().strong());
            });
        ui.add_space(4.0);
        ui.label(
            RichText::new("KANAŁY TEKSTOWE")
                .small()
                .color(theme::TEXT_WEAK),
        );

        let channels: Vec<Channel> = app
            .channels_by_guild
            .get(&guild_id)
            .cloned()
            .unwrap_or_default();
        let mut text_channels: Vec<&Channel> =
            channels.iter().filter(|c| c.is_text_channel()).collect();
        text_channels.sort_by_key(|c| c.position.unwrap_or(0));

        ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                for channel in text_channels {
                    let name = channel.name.clone().unwrap_or_else(|| channel.id.clone());
                    let selected = app.selected_channel.as_deref() == Some(channel.id.as_str());
                    let label = RichText::new(format!("#  {name}")).size(17.0);
                    let button = egui::Button::new(label)
                        .fill(if selected {
                            theme::CARD_HOVER
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(0.0, 46.0));
                    if ui.add(button).clicked() {
                        app.select_channel(channel.id.clone());
                    }
                }
            });
        });
    });

    if do_logout {
        app.logout();
    }
}
