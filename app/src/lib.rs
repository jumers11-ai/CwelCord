pub mod state;
pub mod ui;

use state::{DiscordApp, Screen};

impl eframe::App for DiscordApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        match self.screen {
            Screen::Login | Screen::MfaCode { .. } => {
                ui::login::show(self, ctx);
            }
            Screen::Main => {
                ui::sidebar::show(self, ctx);
                ui::chat::show(self, ctx);
            }
        }

        // Gateway events and background task results can arrive at any time,
        // not just in response to user input, so keep repainting even when
        // idle rather than waiting for the next OS input event.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// Shared entry point used by the desktop binary (`src/main.rs`) below.
#[cfg(not(target_os = "android"))]
pub fn run() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "Discord Rust Client",
        options,
        Box::new(|cc| Ok(Box::new(DiscordApp::new(cc)))),
    )
}

/// Android entry point. `cargo-apk` looks for a symbol named `android_main`
/// in the cdylib built from this crate; see the README for how to build and
/// package an APK (requires the Android NDK, which this sandbox does not
/// have, so this path is written to match eframe/android-activity's current
/// API but has not been build-tested here).
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "Discord Rust Client",
        options,
        Box::new(|cc| Ok(Box::new(DiscordApp::new(cc)))),
    ) {
        log::error!("eframe::run_native failed: {e}");
    }
}
