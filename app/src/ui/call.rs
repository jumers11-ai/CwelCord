//! Call screen PREVIEW. There is no voice/video transport behind it yet: the
//! buttons only change local state. The one real number is the Gateway ping;
//! packet loss and the voice server latency need the voice connection and
//! are shown as "—" until it exists.

use crate::state::{DiscordApp, MainView};
use crate::ui::theme;
use egui::{Align, Color32, Context, Layout, RichText, Rounding, Stroke, Vec2};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    let Some(call) = app.call.as_ref() else {
        app.view = MainView::Servers;
        return;
    };
    let (muted, deafened, camera) = (call.muted, call.deafened, call.camera);
    let secs = call.started.elapsed().as_secs();
    let mut hang_up = false;
    let (mut toggle_mute, mut toggle_deaf, mut toggle_cam) = (false, false, false);

    egui::TopBottomPanel::top("call_header")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Kanał głosowy").heading().strong());
                    ui.label(
                        RichText::new(format!(
                            "{:02}:{:02}  ·  podgląd, bez dźwięku",
                            secs / 60,
                            secs % 60
                        ))
                        .small()
                        .color(theme::TEXT_WEAK),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::ping_pill(ui, app.gateway_online, app.ping_ms);
                });
            });
        });

    egui::TopBottomPanel::bottom("call_controls")
        .frame(
            egui::Frame::none()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(10.0, 12.0)),
        )
        .show(ctx, |ui| {
            ui.columns(4, |cols| {
                toggle_mute = round_button(
                    &mut cols[0],
                    if muted { "Mikrofon: wył." } else { "Mikrofon" },
                    muted,
                    false,
                );
                toggle_deaf = round_button(
                    &mut cols[1],
                    if deafened {
                        "Dźwięk: wył."
                    } else {
                        "Dźwięk"
                    },
                    deafened,
                    false,
                );
                toggle_cam = round_button(
                    &mut cols[2],
                    if camera { "Kamera: wł." } else { "Kamera" },
                    camera,
                    false,
                );
                hang_up = round_button(&mut cols[3], "Rozłącz", false, true);
            });
        });

    egui::CentralPanel::default().show(ctx, |ui| {
        ui.add_space(6.0);
        let me_name = app
            .me
            .as_ref()
            .map(|u| u.display_name().to_string())
            .unwrap_or_else(|| "Ty".into());
        let tiles: Vec<(String, bool)> = vec![
            (me_name, camera),
            ("Kacper".into(), false),
            ("Kasia".into(), true),
            ("Bartek".into(), false),
        ];
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        egui::Grid::new("tiles").num_columns(2).show(ui, |ui| {
            for (i, (name, video)) in tiles.iter().enumerate() {
                tile(ui, w, name, *video, i == 0 && (muted || deafened));
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(8.0);
        egui::Frame::none()
            .fill(theme::CARD)
            .stroke(Stroke::new(1.0_f32, theme::STROKE))
            .rounding(Rounding::same(16.0))
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Połączenie").strong());
                stat(ui, "Ping Gatewaya", app.ping_ms.map(|m| format!("{m} ms")));
                stat(ui, "Ping serwera głosu", None);
                stat(ui, "Utrata pakietów", None);
                ui.label(
                    RichText::new("— = pojawi się po dodaniu prawdziwego połączenia głosowego")
                        .small()
                        .color(theme::TEXT_WEAK),
                );
            });
    });

    if let Some(call) = app.call.as_mut() {
        if toggle_mute {
            call.muted = !call.muted;
        }
        if toggle_deaf {
            call.deafened = !call.deafened;
        }
        if toggle_cam {
            call.camera = !call.camera;
        }
    }
    if hang_up {
        app.call = None;
        app.view = MainView::Servers;
    }
}

fn stat(ui: &mut egui::Ui, name: &str, value: Option<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).color(theme::TEXT_WEAK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value.unwrap_or_else(|| "—".into())).strong());
        });
    });
}

fn tile(ui: &mut egui::Ui, width: f32, name: &str, video: bool, muted: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * 0.8), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        rect,
        Rounding::same(18.0),
        if video {
            Color32::from_rgb(40, 34, 100)
        } else {
            theme::CARD
        },
    );
    p.rect_stroke(
        rect,
        Rounding::same(18.0),
        Stroke::new(1.0_f32, theme::STROKE),
    );
    let color = theme::name_color(name);
    p.circle_stroke(
        rect.center() - Vec2::new(0.0, 8.0),
        28.0,
        Stroke::new(2.0_f32, color),
    );
    p.text(
        rect.center() - Vec2::new(0.0, 8.0),
        egui::Align2::CENTER_CENTER,
        name.chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string(),
        egui::FontId::proportional(24.0),
        color,
    );
    let label = if muted {
        format!("{name} (wyciszony)")
    } else {
        name.to_string()
    };
    p.text(
        rect.center_bottom() - Vec2::new(0.0, 14.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(14.0),
        theme::TEXT,
    );
}

/// Pill button with a text label; `active` = highlighted (e.g. muted).
fn round_button(ui: &mut egui::Ui, text: &str, active: bool, danger: bool) -> bool {
    let fill = if danger {
        theme::DANGER
    } else if active {
        theme::ACCENT
    } else {
        theme::CARD
    };
    ui.add(
        egui::Button::new(RichText::new(text).small().strong())
            .fill(fill)
            .rounding(Rounding::same(22.0))
            .min_size(Vec2::new(ui.available_width(), 48.0)),
    )
    .clicked()
}
