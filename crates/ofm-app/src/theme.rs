//! Colours and spacing.

use eframe::egui::{
    Color32, Context, CornerRadius, FontId, Response, Stroke, TextStyle, Theme, Ui, vec2,
};
use ofm_view::view::Tone;

pub const BACK: Color32 = Color32::from_rgb(0x15, 0x18, 0x1d);
pub const PANEL: Color32 = Color32::from_rgb(0x1c, 0x20, 0x27);
pub const RAISED: Color32 = Color32::from_rgb(0x28, 0x2e, 0x37);
pub const LINE: Color32 = Color32::from_rgb(0x35, 0x3c, 0x47);
pub const TEXT: Color32 = Color32::from_rgb(0xe4, 0xe7, 0xeb);
pub const MUTED: Color32 = Color32::from_rgb(0x9a, 0xa3, 0xaf);
pub const ACCENT: Color32 = Color32::from_rgb(0x7c, 0xc4, 0xe8);
pub const GOOD: Color32 = Color32::from_rgb(0x79, 0xc9, 0x8f);
pub const FAIR: Color32 = Color32::from_rgb(0xe3, 0xb8, 0x5c);
pub const BAD: Color32 = Color32::from_rgb(0xec, 0x86, 0x7a);
pub const GRASS: Color32 = Color32::from_rgb(0x2b, 0x52, 0x3b);
pub const CHALK: Color32 = Color32::from_rgb(0x7f, 0xa3, 0x8c);

pub fn tone(tone: Tone) -> Color32 {
    match tone {
        Tone::Plain => TEXT,
        Tone::Good => GOOD,
        Tone::Fair => FAIR,
        Tone::Bad => BAD,
        Tone::Muted => MUTED,
        Tone::Accent => ACCENT,
    }
}

/// A box to tick, with an edge that shows on the background.
pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let ticked = ui.scope(|ui| {
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, MUTED);
        ui.checkbox(on, text)
    });
    ticked.inner
}

pub fn apply(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, FontId::proportional(24.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        let v = &mut style.visuals;
        v.panel_fill = BACK;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(0x10, 0x12, 0x16);
        v.faint_bg_color = PANEL;
        v.hyperlink_color = ACCENT;
        v.selection.bg_fill = Color32::from_rgb(0x2c, 0x4f, 0x63);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.override_text_color = None;
        let w = &mut v.widgets;
        for (state, fill, text) in [
            (&mut w.noninteractive, PANEL, TEXT),
            (&mut w.inactive, RAISED, TEXT),
            (&mut w.hovered, LINE, Color32::WHITE),
            (&mut w.active, LINE, Color32::WHITE),
            (&mut w.open, RAISED, TEXT),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = CornerRadius::same(4);
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.hovered.bg_stroke = Stroke::new(1.0, MUTED);
        // whoever moves with the keyboard sees where he is
        w.active.bg_stroke = Stroke::new(2.0, ACCENT);
    });
}
