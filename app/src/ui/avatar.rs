//! Round avatar / server icon: the CDN image once it has loaded, a tinted
//! initial circle while loading or when there is no image.

use crate::state::{image_uri, DiscordApp};
use crate::ui::theme;
use egui::{Rounding, Ui, Vec2};

pub fn show(app: &mut DiscordApp, ui: &mut Ui, size: f32, name: &str, url: Option<String>) {
    if let Some(url) = url {
        if let Some(bytes) = app.image(&url) {
            ui.add(
                egui::Image::from_bytes(image_uri(&url), bytes)
                    .fit_to_exact_size(Vec2::splat(size))
                    .rounding(Rounding::same(size / 2.0)),
            );
            return;
        }
    }
    theme::initial_avatar(ui, size, name);
}
