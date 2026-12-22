use crate::state::{DiscordApp, Screen};
use crate::ui::theme;
use egui::{Context, RichText, Stroke};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            ui.label(
                RichText::new("CwelCord")
                    .size(34.0)
                    .strong()
                    .color(theme::ACCENT_SOFT),
            );
            ui.label(RichText::new("Nieoficjalny klient Discorda").color(theme::TEXT_WEAK));
            ui.add_space(28.0);

            egui::Frame::none()
                .fill(theme::PANEL)
                .stroke(Stroke::new(1.0_f32, theme::STROKE))
                .rounding(22.0)
                .inner_margin(20.0)
                .show(ui, |ui| {
                    ui.set_width((ui.available_width() - 40.0).clamp(240.0, 420.0));
                    match &app.screen {
                        Screen::Login => show_login_form(app, ui),
                        Screen::MfaCode { ticket } => {
                            let ticket = ticket.clone();
                            show_mfa_form(app, ui, ticket);
                        }
                        Screen::Main => {}
                    }
                    if let Some(err) = &app.login_error {
                        ui.add_space(4.0);
                        ui.colored_label(theme::DANGER, err);
                    }
                });

            ui.add_space(16.0);
            ui.label(
                RichText::new(
                    "Logowanie jako zwykły użytkownik łamie ToS Discorda i może \
                     skutkować captchą lub działaniem na koncie.",
                )
                .small()
                .color(theme::TEXT_WEAK),
            );
        });
    });
}

fn field(ui: &mut egui::Ui, label: &str, text: &mut String, password: bool) {
    ui.label(RichText::new(label).small().color(theme::TEXT_WEAK));
    ui.add(
        egui::TextEdit::singleline(text)
            .password(password)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(12.0, 10.0)),
    );
}

fn show_login_form(app: &mut DiscordApp, ui: &mut egui::Ui) {
    field(ui, "E-mail lub numer telefonu", &mut app.login_input, false);
    field(ui, "Hasło", &mut app.password_input, true);
    ui.add_space(6.0);
    let can_submit = !app.login_input.trim().is_empty() && !app.password_input.is_empty();
    ui.add_enabled_ui(can_submit, |ui| {
        if theme::primary_button(ui, "Zaloguj").clicked() {
            app.submit_login();
        }
    });
}

fn show_mfa_form(app: &mut DiscordApp, ui: &mut egui::Ui, ticket: String) {
    field(
        ui,
        "Kod z aplikacji uwierzytelniającej",
        &mut app.mfa_input,
        false,
    );
    ui.add_space(6.0);
    let can_submit = app.mfa_input.trim().len() >= 6;
    ui.add_enabled_ui(can_submit, |ui| {
        if theme::primary_button(ui, "Potwierdź").clicked() {
            app.submit_mfa(ticket);
        }
    });
}
