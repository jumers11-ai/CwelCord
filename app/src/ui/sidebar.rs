//! Home screen of the logged-in app: server rail on the left, the selected
//! server's channels in the middle, who-you-are bar at the bottom.

use crate::state::DiscordApp;
use crate::ui::theme;
use discord_core::Channel;
use egui::{Align, Color32, Context, Layout, RichText, Rounding, ScrollArea, Stroke, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    let mut do_logout = false;

    egui::TopBottomPanel::top("home_header")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("CwelCord")
                        .heading()
                        .strong()
                        .color(theme::ACCENT_SOFT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::ping_pill(ui, app.gateway_online, app.ping_ms);
                });
            });
        });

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
                status_menu(app, ui);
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
                let dm_selected = app.selected_guild.as_deref() == Some("@me");
                let (count, mentions) = app.guild_unread("@me");
                let dm = egui::Button::new(RichText::new("DM").strong().color(if dm_selected {
                    Color32::WHITE
                } else {
                    theme::ACCENT_SOFT
                }))
                .fill(if dm_selected {
                    theme::ACCENT
                } else {
                    theme::CARD
                })
                .rounding(Rounding::same(26.0))
                .min_size(Vec2::splat(52.0));
                let resp = ui.add(dm).on_hover_text("Wiadomości prywatne");
                theme::badge(ui, resp.rect, count, mentions > 0);
                if resp.clicked() {
                    app.select_guild("@me".to_string());
                }
                ui.add_space(4.0);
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
                    let (count, mentions) = app.guild_unread(&id);
                    theme::badge(ui, resp.rect, count, mentions > 0);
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
                if app.guilds_loading {
                    ui.spinner();
                    ui.label(RichText::new("Ładowanie serwerów…").color(theme::TEXT_WEAK));
                } else if let Some(err) = app.guilds_error.clone() {
                    ui.colored_label(theme::DANGER, err);
                    ui.add_space(8.0);
                    if theme::primary_button(ui, "Spróbuj ponownie").clicked() {
                        app.load_guilds();
                    }
                } else if app.guilds.is_empty() {
                    ui.label(RichText::new("Brak serwerów").color(theme::TEXT_WEAK));
                } else {
                    ui.label(RichText::new("Wybierz serwer").color(theme::TEXT_WEAK));
                }
                if let Some(err) = &app.gateway_error {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!("Połączenie na żywo: {err}"))
                            .small()
                            .color(theme::TEXT_WEAK),
                    );
                }
            });
            return;
        };
        let is_dm_list = guild_id == "@me";
        let guild_name = if is_dm_list {
            "Wiadomości prywatne".to_string()
        } else {
            app.guilds
                .iter()
                .find(|g| g.id == guild_id)
                .map(|g| g.name.clone())
                .unwrap_or_default()
        };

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
        if ui
            .add(
                egui::Button::new(RichText::new("Rozmowa głosowa / wideo (podgląd)").strong())
                    .rounding(Rounding::same(22.0))
                    .min_size(Vec2::new(ui.available_width(), 44.0)),
            )
            .clicked()
        {
            app.call = Some(crate::state::CallState {
                muted: false,
                deafened: false,
                camera: false,
                started: std::time::Instant::now(),
            });
            app.view = crate::state::MainView::Call;
        }
        ui.add_space(4.0);
        ui.label(
            RichText::new(if is_dm_list {
                "ROZMOWY"
            } else {
                "KANAŁY TEKSTOWE"
            })
            .small()
            .color(theme::TEXT_WEAK),
        );

        let channels: Vec<Channel> = app
            .channels_by_guild
            .get(&guild_id)
            .cloned()
            .unwrap_or_default();
        let mut text_channels: Vec<&Channel> = channels
            .iter()
            .filter(|c| {
                if is_dm_list {
                    c.is_dm()
                } else {
                    c.is_text_channel()
                }
            })
            .collect();
        if is_dm_list {
            // Newest conversation first (snowflake ids: longer / larger = newer).
            text_channels.sort_by(|a, b| {
                let key = |c: &Channel| {
                    let id = c.last_message_id.clone().unwrap_or_default();
                    (id.len(), id)
                };
                key(b).cmp(&key(a))
            });
        } else {
            text_channels.sort_by_key(|c| c.position.unwrap_or(0));
        }

        ScrollArea::vertical().show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                for channel in text_channels {
                    let name = channel.display_name();
                    let selected = app.selected_channel.as_deref() == Some(channel.id.as_str());
                    let (unread, mentions) = app.unread.get(&channel.id).copied().unwrap_or((0, 0));
                    let mut label = RichText::new(if is_dm_list {
                        name.clone()
                    } else {
                        format!("#  {name}")
                    })
                    .size(17.0);
                    if unread > 0 {
                        label = label.strong();
                    }
                    let button = egui::Button::new(label)
                        .fill(if selected {
                            theme::CARD_HOVER
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .min_size(Vec2::new(0.0, 46.0));
                    let resp = ui.add(button);
                    theme::badge(
                        ui,
                        resp.rect.translate(Vec2::new(-6.0, 11.0)),
                        unread,
                        mentions > 0,
                    );
                    if resp.clicked() {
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

fn status_menu(app: &mut DiscordApp, ui: &mut egui::Ui) {
    const STATUSES: [(&str, &str, Color32); 4] = [
        ("online", "Dostępny", Color32::from_rgb(80, 220, 140)),
        ("idle", "Zaraz wracam", Color32::from_rgb(255, 200, 80)),
        ("dnd", "Nie przeszkadzać", Color32::from_rgb(240, 80, 90)),
        ("invisible", "Niewidoczny", Color32::from_rgb(150, 146, 198)),
    ];
    let current = STATUSES
        .iter()
        .find(|s| s.0 == app.status)
        .unwrap_or(&STATUSES[0]);
    ui.menu_button(RichText::new(current.1).small().color(current.2), |ui| {
        for (key, label, color) in STATUSES {
            if ui.button(RichText::new(label).color(color)).clicked() {
                app.set_status(key);
                ui.close_menu();
            }
        }
    });
}
