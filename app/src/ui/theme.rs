//! Dark navy/violet look: flat surfaces, soft borders, pill buttons, one
//! accent colour. No images or artwork — everything is drawn with egui.

use egui::{
    Color32, Context, FontId, Response, RichText, Rounding, Sense, Shape, Stroke, TextStyle, Ui,
    Vec2,
};

pub const BG: Color32 = Color32::from_rgb(11, 9, 30);
pub const PANEL: Color32 = Color32::from_rgb(19, 16, 48);
pub const CARD: Color32 = Color32::from_rgb(30, 26, 72);
pub const CARD_HOVER: Color32 = Color32::from_rgb(42, 36, 96);
pub const STROKE: Color32 = Color32::from_rgb(54, 48, 116);
pub const ACCENT: Color32 = Color32::from_rgb(108, 92, 255);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(158, 146, 255);
pub const TEXT: Color32 = Color32::from_rgb(234, 232, 255);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(150, 146, 198);
pub const DANGER: Color32 = Color32::from_rgb(240, 80, 90);

pub fn apply(ctx: &Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.faint_bg_color = PANEL;
    v.extreme_bg_color = Color32::from_rgb(15, 13, 40);
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT_SOFT;
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0_f32, TEXT);

    let round = Rounding::same(14.0);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, STROKE);
    v.widgets.hovered.bg_fill = CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_SOFT);
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = ACCENT;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_SOFT);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = round;
    }
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(14.0, 10.0);
        s.spacing.interact_size.y = 40.0;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(16.0));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(16.0));
        s.text_styles
            .insert(TextStyle::Heading, FontId::proportional(22.0));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(13.0));
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}

pub fn name_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 6] = [
        Color32::from_rgb(158, 146, 255),
        Color32::from_rgb(255, 140, 200),
        Color32::from_rgb(110, 200, 255),
        Color32::from_rgb(120, 230, 180),
        Color32::from_rgb(255, 190, 110),
        Color32::from_rgb(200, 150, 255),
    ];
    let sum: usize = name.bytes().map(|b| b as usize).sum();
    PALETTE[sum % PALETTE.len()]
}

/// Circle with the first letter of `name`, tinted by a colour derived from it.
pub fn initial_avatar(ui: &mut Ui, size: f32, name: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let color = name_color(name);
    ui.painter().circle_filled(rect.center(), size / 2.0, CARD);
    ui.painter()
        .circle_stroke(rect.center(), size / 2.0, Stroke::new(1.5_f32, color));
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        FontId::proportional(size * 0.45),
        color,
    );
}

/// Full-width accent pill.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
            .fill(ACCENT)
            .rounding(Rounding::same(22.0))
            .min_size(Vec2::new(ui.available_width(), 46.0)),
    )
}

/// Round accent button with a paper-plane-ish triangle, drawn by hand.
pub fn send_button(ui: &mut Ui) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(46.0), Sense::click());
    let fill = if resp.hovered() { ACCENT_SOFT } else { ACCENT };
    ui.painter().circle_filled(rect.center(), 23.0, fill);
    let c = rect.center();
    ui.painter().add(Shape::convex_polygon(
        vec![
            c + Vec2::new(-7.0, -9.0),
            c + Vec2::new(11.0, 0.0),
            c + Vec2::new(-7.0, 9.0),
        ],
        Color32::WHITE,
        Stroke::NONE,
    ));
    resp
}

pub fn ping_color(ms: Option<u64>) -> Color32 {
    match ms {
        None => TEXT_WEAK,
        Some(m) if m < 120 => Color32::from_rgb(80, 220, 140),
        Some(m) if m < 300 => Color32::from_rgb(255, 200, 80),
        Some(_) => DANGER,
    }
}

/// Small "● 42 ms" pill; grey and "offline" while the Gateway is down.
pub fn ping_pill(ui: &mut Ui, online: bool, ms: Option<u64>) {
    let (text, color) = match (online, ms) {
        (true, Some(m)) => (format!("{m} ms"), ping_color(ms)),
        (true, None) => ("łączenie…".to_string(), TEXT_WEAK),
        (false, _) => ("offline".to_string(), DANGER),
    };
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, STROKE))
        .rounding(Rounding::same(14.0))
        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.5, color);
            ui.label(RichText::new(text).small().color(color));
        });
}

/// Red count bubble drawn over the top-right corner of `rect`.
pub fn badge(ui: &Ui, rect: egui::Rect, count: u32, mention: bool) {
    if count == 0 {
        return;
    }
    let text = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    let center = rect.right_top() + Vec2::new(-4.0, 6.0);
    let fill = if mention { DANGER } else { ACCENT };
    let r = if text.len() > 1 { 10.0 } else { 8.5 };
    ui.painter().circle_filled(center, r + 2.0, BG);
    ui.painter().circle_filled(center, r, fill);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        Color32::WHITE,
    );
}

/// Transient error line at the bottom of the screen (5 s).
pub fn toast(ctx: &Context, message: &str) {
    egui::Area::new(egui::Id::new("toast"))
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -90.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgb(70, 24, 40))
                .stroke(Stroke::new(1.0_f32, DANGER))
                .rounding(Rounding::same(16.0))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.set_max_width(320.0);
                    ui.label(RichText::new(message).small());
                });
        });
}
