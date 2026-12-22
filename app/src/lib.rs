//! Android-only client. There is no desktop build of this crate — the sole
//! target is the Android `cdylib` that `cargo-apk` packages into an APK.
//! `android_main` stays behind `#[cfg(target_os = "android")]` purely so
//! `cargo check`/`cargo test` on a normal host still work for quick
//! iteration on the shared UI code; it is never meant to run anywhere but
//! Android.

pub mod state;
pub mod ui;

use state::{DiscordApp, MainView, Screen};

impl eframe::App for DiscordApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();

        match self.screen {
            Screen::Login | Screen::MfaCode { .. } => {
                ui::login::show(self, ctx);
            }
            Screen::Main => match self.view {
                MainView::Servers => ui::sidebar::show(self, ctx),
                MainView::Chat => ui::chat::show(self, ctx),
                MainView::Call => ui::call::show(self, ctx),
            },
        }

        if let Some((msg, at)) = &self.toast {
            if at.elapsed() < std::time::Duration::from_secs(5) {
                ui::theme::toast(ctx, msg);
            } else {
                self.toast = None;
            }
        }

        // Gateway events and background task results can arrive at any time,
        // not just in response to user input, so keep repainting even when
        // idle rather than waiting for the next OS input event.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// `cargo-apk` looks for a symbol named `android_main` in the cdylib built
/// from this crate; see the README for how to build and package an APK.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default().with_max_level(log::LevelFilter::Info),
    );

    // eframe 0.29 has no `android_app` field; the AndroidApp handle has to be
    // given to winit through the event-loop-builder hook instead.
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let data_dir = app.internal_data_path();
    let options = eframe::NativeOptions {
        event_loop_builder: Some(Box::new(move |builder| {
            builder.with_android_app(app);
        })),
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "Discord Rust Client",
        options,
        Box::new(move |cc| Ok(Box::new(DiscordApp::new(cc, data_dir)))),
    ) {
        log::error!("eframe::run_native failed: {e}");
    }
}
