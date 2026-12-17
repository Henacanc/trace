use egui::{Color32, FontId};

// ── Canvas layers ─────────────────────────────────────────────────────────────
pub const SURFACE:  Color32 = Color32::from_rgb(0x0f, 0x0f, 0x11); // panel / topbar surface
pub const CANVAS:   Color32 = Color32::from_rgb(0x02, 0x02, 0x04); // graph canvas
pub const BORDER:   Color32 = Color32::from_rgb(0x1e, 0x1e, 0x24); // visible divider

// ── Text ──────────────────────────────────────────────────────────────────────
pub const T1: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf5); // primary — zinc-100
pub const T2: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x97); // subdued
pub const T3: Color32 = Color32::from_rgb(0x4b, 0x4b, 0x56); // muted — zinc-600

// ── Accent palette ────────────────────────────────────────────────────────────
pub const ACCENT:  Color32 = Color32::from_rgb(0x63, 0x66, 0xf1); // indigo-500
pub const DANGER:  Color32 = Color32::from_rgb(0xf8, 0x71, 0x71); // red-400

// ── Chrome: black / white / red ──────────────────────────────────────────────
// One neutral ramp (no blue cast) so the chrome reads as part of the graph
// canvas. White is the accent; red is reserved for safeguards and danger.
pub const BG:      Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0a); // page
pub const RAISED:  Color32 = Color32::from_rgb(0x11, 0x11, 0x11); // cards, panels, menus
pub const HOVER:   Color32 = Color32::from_rgb(0x18, 0x18, 0x18); // hovered row / card
pub const ACTIVE:  Color32 = Color32::from_rgb(0x20, 0x20, 0x20); // selected row, inputs
pub const LINE:    Color32 = Color32::from_rgb(0x22, 0x22, 0x22); // dividers, borders
pub const LINE_HI: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a); // hovered borders
pub const TX1: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5); // headings, primary
pub const TX2: Color32 = Color32::from_rgb(0xa3, 0xa3, 0xa3); // body
pub const TX3: Color32 = Color32::from_rgb(0x6b, 0x6b, 0x6b); // secondary, labels
pub const TX4: Color32 = Color32::from_rgb(0x4a, 0x4a, 0x4a); // faint
pub const RED: Color32 = Color32::from_rgb(0xef, 0x44, 0x44); // safeguards, danger

// Transitional aliases: screens still on the old names render neutral until moved.
pub const D_DEEP:   Color32 = ACTIVE;
pub const D_SIDE:   Color32 = RAISED;
pub const D_MAIN:   Color32 = BG;
pub const D_HOVER:  Color32 = HOVER;
pub const D_ACTIVE: Color32 = ACTIVE;
pub const D_FLOAT:  Color32 = RAISED;
pub const D_LINE:   Color32 = LINE;
pub const D_T1: Color32 = TX1;
pub const D_T2: Color32 = TX2;
pub const D_T3: Color32 = TX3;
pub const D_T4: Color32 = TX4;
pub const BLURPLE: Color32 = LINE_HI;
pub const BLURPLE_HOVER: Color32 = Color32::from_rgb(0x50, 0x50, 0x50);
pub const D_GREEN: Color32 = TX1;
pub const D_RED:   Color32 = RED;

/// Inter SemiBold (falls back to the proportional stack for missing glyphs).
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("semibold".into()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("inter".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.otf")));
    fonts.font_data.insert("inter-semibold".into(),
        egui::FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.otf")));
    let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    prop.insert(0, "inter".into());
    let mut semi = vec!["inter-semibold".to_string()];
    semi.extend(prop.iter().skip(1).cloned());
    fonts.families.insert(egui::FontFamily::Name("semibold".into()), semi);
    ctx.set_fonts(fonts);
}

// ── 4-stop type scale ─────────────────────────────────────────────────────────
// SM  — timestamps, section labels, metadata tags
// MD  — row body text, secondary info
// LG  — primary row labels, field names
// XL  — page headers, large stat values
pub const F_SM: f32 = 10.0;
pub const F_MD: f32 = 12.0;
pub const F_LG: f32 = 14.0;
pub const F_XL: f32 = 18.0;

pub fn font_sm()      -> FontId { FontId::proportional(F_SM) }
pub fn font_md()      -> FontId { FontId::proportional(F_MD) }
pub fn font_lg()      -> FontId { FontId::proportional(F_LG) }
pub fn font_xl()      -> FontId { FontId::proportional(F_XL) }
pub fn font_mono_sm() -> FontId { FontId::monospace(F_SM) }
pub fn font_mono_md() -> FontId { FontId::monospace(F_MD) }

// ── Animation helpers ─────────────────────────────────────────────────────────
// Lerp coefficients for per-frame spring: t += (target - t) * K each frame
pub const SPRING_FAST: f32 = 0.26; // menus, tooltips
pub const SPRING_MED:  f32 = 0.22; // panels, overlays
pub const SPRING_SLOW: f32 = 0.14; // hover highlights

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

// ── Color utilities ───────────────────────────────────────────────────────────
pub fn fade(c: Color32, t: f32) -> Color32 {
    let [r, g, b, a] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * t.clamp(0.0, 1.0)) as u8)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}
