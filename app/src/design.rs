use egui::{Color32, FontId};

// ── Canvas layers ─────────────────────────────────────────────────────────────
pub const BG:       Color32 = Color32::from_rgb(0x09, 0x09, 0x0b); // near-black outer canvas
pub const SURFACE:  Color32 = Color32::from_rgb(0x0f, 0x0f, 0x11); // panel / topbar surface
pub const CANVAS:   Color32 = Color32::from_rgb(0x02, 0x02, 0x04); // graph canvas
pub const BORDER:   Color32 = Color32::from_rgb(0x1e, 0x1e, 0x24); // visible divider
pub const CARD_BG:  Color32 = Color32::from_rgb(0x14, 0x14, 0x17); // card resting
pub const CARD_HOV: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x21); // card hovered
pub const MM_BG:    Color32 = Color32::from_rgb(0x0c, 0x0c, 0x0e); // minimap inner

// ── Text ──────────────────────────────────────────────────────────────────────
pub const T1: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf5); // primary — zinc-100
pub const T2: Color32 = Color32::from_rgb(0x8b, 0x8b, 0x97); // subdued
pub const T3: Color32 = Color32::from_rgb(0x4b, 0x4b, 0x56); // muted — zinc-600

// ── Accent palette ────────────────────────────────────────────────────────────
pub const ACCENT:  Color32 = Color32::from_rgb(0x63, 0x66, 0xf1); // indigo-500
pub const DANGER:  Color32 = Color32::from_rgb(0xf8, 0x71, 0x71); // red-400
pub const SUCCESS: Color32 = Color32::from_rgb(0x34, 0xd3, 0x99); // emerald-400

// ── Chrome surfaces (Discord-style layering: deeper = further back) ───────────
// Used by home + settings. The graph canvas and minimaps keep the black palette.
pub const D_DEEP:   Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22); // inputs, top bar, recessed wells
pub const D_SIDE:   Color32 = Color32::from_rgb(0x2b, 0x2d, 0x31); // nav column, cards
pub const D_MAIN:   Color32 = Color32::from_rgb(0x31, 0x33, 0x38); // page background
pub const D_HOVER:  Color32 = Color32::from_rgb(0x35, 0x37, 0x3c); // hovered row
pub const D_ACTIVE: Color32 = Color32::from_rgb(0x40, 0x42, 0x49); // selected row
pub const D_FLOAT:  Color32 = Color32::from_rgb(0x11, 0x12, 0x14); // menus, tooltips
pub const D_LINE:   Color32 = Color32::from_rgb(0x3f, 0x41, 0x47); // dividers
pub const D_T1: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf5); // headings
pub const D_T2: Color32 = Color32::from_rgb(0xb5, 0xba, 0xc1); // body, interactive
pub const D_T3: Color32 = Color32::from_rgb(0x94, 0x9b, 0xa4); // secondary
pub const D_T4: Color32 = Color32::from_rgb(0x80, 0x84, 0x8e); // faint, off toggles
pub const BLURPLE: Color32 = Color32::from_rgb(0x58, 0x65, 0xf2);
pub const BLURPLE_HOVER: Color32 = Color32::from_rgb(0x47, 0x52, 0xc4);
pub const D_GREEN: Color32 = Color32::from_rgb(0x23, 0xa5, 0x5a);
pub const D_RED:   Color32 = Color32::from_rgb(0xf2, 0x3f, 0x43);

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
