use crate::state::{DiscordApp, Screen};
use egui::{Context, RichText};

pub fn show(app: &mut DiscordApp, ctx: &Context) {
    egui::CentralPanel::default().show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.heading("Discord (nieoficjalny klient Rust)");
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Uwaga: logowanie jako zwykły użytkownik łamie ToS Discorda \
                     i może skutkować captchą lub działaniem na koncie.",
                )
                .small()
                .color(egui::Color32::from_rgb(220, 120, 80)),
            );
            ui.add_space(20.0);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(320.0);

                match &app.screen {
                    Screen::Login => show_login_form(app, ui),
                    Screen::MfaCode { ticket } => {
                        let ticket = ticket.clone();
                        show_mfa_form(app, ui, ticket);
                    }
                    Screen::Main => {}
                }

                if let Some(err) = &app.login_error {
                    ui.add_space(8.0);
                    ui.colored_label(egui::Color32::RED, err);
                }
            });
        });
    });
}

fn show_login_form(app: &mut DiscordApp, ui: &mut egui::Ui) {
    ui.label("E-mail lub numer telefonu");
    ui.text_edit_singleline(&mut app.login_input);
    ui.add_space(8.0);
    ui.label("Hasło");
    ui.add(egui::TextEdit::singleline(&mut app.password_input).password(true));
    ui.add_space(12.0);

    let can_submit = !app.login_input.trim().is_empty() && !app.password_input.is_empty();
    if ui
        .add_enabled(can_submit, egui::Button::new("Zaloguj"))
        .clicked()
    {
        app.submit_login();
    }
}

fn show_mfa_form(app: &mut DiscordApp, ui: &mut egui::Ui, ticket: String) {
    ui.label("Ten kod z aplikacji uwierzytelniającej:");
    ui.text_edit_singleline(&mut app.mfa_input);
    ui.add_space(12.0);

    let can_submit = app.mfa_input.trim().len() >= 6;
    if ui
        .add_enabled(can_submit, egui::Button::new("Potwierdź"))
        .clicked()
    {
        app.submit_mfa(ticket);
    }
}
