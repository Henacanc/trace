use std::path::PathBuf;

use egui::{pos2, vec2, Align, Color32, FontId, Layout, Rect, RichText, Rounding, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};

use crate::design::{
    lerp_color, semibold, BLURPLE, D_ACTIVE, D_DEEP, D_GREEN, D_HOVER, D_LINE, D_MAIN, D_SIDE,
    D_T1, D_T2, D_T3, D_T4,
};

// ── Config ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub agent_name: String,
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub trace_bin: String,
    #[serde(default)]
    pub graph_path: String,
    #[serde(default = "default_api_port")]
    pub api_port: u16,
    #[serde(default)]
    pub start_api_on_launch: bool,
    #[serde(default = "default_true")]
    pub sidebar_auto_hide: bool,
    #[serde(default = "default_true")]
    pub filter_auto_hide: bool,
    /// Keys owned by other tools (e.g. `plan`, read by trace-mcp); kept intact on save.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_provider()  -> String { "Anthropic".to_string() }
fn default_api_port()  -> u16   { 7384 }
fn default_true()      -> bool  { true }

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            agent_name:          String::new(),
            model:               String::new(),
            provider:            default_provider(),
            trace_bin:           String::new(),
            graph_path:          String::new(),
            api_port:            default_api_port(),
            start_api_on_launch: false,
            sidebar_auto_hide:   true,
            filter_auto_hide:    true,
            extra:               serde_json::Map::new(),
        }
    }
}

pub fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".trace").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(config: &AppConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(config) {
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

// ── UI state (kept in egui temp memory) ───────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Page { General, Keyboard, About }

impl Page {
    const ALL: [Page; 3] = [Page::General, Page::Keyboard, Page::About];
    fn label(self) -> &'static str {
        match self { Page::General => "General", Page::Keyboard => "Keyboard", Page::About => "About" }
    }
}

#[derive(Clone)]
struct UiState { page: Page, open_t: f32, last_frame: u64 }

const NAV_ITEM_W: f32 = 196.0;
const CONTENT_MAX_W: f32 = 640.0;
const TOP_PAD: f32 = 60.0;

/// Full-window settings layer. Returns true when the user asks to close it.
pub fn paint_settings(ctx: &egui::Context, config: &mut AppConfig) -> bool {
    let state_id = egui::Id::new("settings_ui_state");
    let frame = ctx.frame_nr();
    let mut st = ctx.data(|d| d.get_temp::<UiState>(state_id))
        .unwrap_or(UiState { page: initial_page(), open_t: 0.0, last_frame: 0 });
    if frame > st.last_frame + 1 { st.open_t = 0.0; } // reopened after being hidden
    st.last_frame = frame;
    st.open_t += (1.0 - st.open_t) * 0.2;
    if st.open_t > 0.995 { st.open_t = 1.0 } else { ctx.request_repaint(); }
    let t = st.open_t;

    let screen = ctx.screen_rect();
    let compact = screen.width() < 760.0;
    let nav_region_w = if compact { 0.0 } else { ((screen.width() - CONTENT_MAX_W) / 2.0 - 40.0).clamp(232.0, 440.0) };
    let content_x = screen.min.x + nav_region_w + if compact { 20.0 } else { 40.0 };
    let close_slot = 76.0;
    let content_w = (screen.max.x - content_x - close_slot - 16.0).clamp(220.0, CONTENT_MAX_W);
    let slide = (1.0 - t) * 14.0;

    let mut close = false;

    egui::Area::new(egui::Id::new("settings_overlay"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.multiply_opacity(t);
            // Backdrop also swallows clicks meant for whatever is behind.
            ui.allocate_rect(screen, Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(screen, 0.0, D_MAIN);

            // ── Navigation column ────────────────────────────────────────────
            if !compact {
                let nav_rect = Rect::from_min_max(screen.min, pos2(screen.min.x + nav_region_w, screen.max.y));
                p.rect_filled(nav_rect, 0.0, D_SIDE);
                let nav_x = nav_rect.max.x - 8.0 - NAV_ITEM_W;
                let mut y = screen.min.y + TOP_PAD + slide;
                p.text(pos2(nav_x + 10.0, y), egui::Align2::LEFT_TOP,
                    "TRACE SETTINGS", semibold(11.5), D_T3);
                y += 26.0;
                for page in Page::ALL {
                    if page == Page::About {
                        p.line_segment([pos2(nav_x + 10.0, y + 4.0), pos2(nav_x + NAV_ITEM_W - 10.0, y + 4.0)],
                            Stroke::new(1.0_f32, D_LINE));
                        y += 12.0;
                    }
                    let r = Rect::from_min_size(pos2(nav_x, y), vec2(NAV_ITEM_W, 34.0));
                    let resp = ui.interact(r, egui::Id::new(("settings_nav", page.label())), Sense::click());
                    if resp.clicked() { st.page = page; }
                    nav_item(ui, &p, r, &resp, page.label(), st.page == page);
                    y += 36.0;
                }
            }

            // ── Content column (scrolls) ─────────────────────────────────────
            let scroll_rect = Rect::from_min_max(pos2(screen.min.x + nav_region_w, screen.min.y), screen.max);
            let mut cui = ui.child_ui(scroll_rect, Layout::top_down(Align::Min), None);
            cui.set_clip_rect(scroll_rect);
            style_inputs(&mut cui);
            egui::ScrollArea::vertical()
                .id_source("settings_scroll")
                .auto_shrink([false; 2])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(&mut cui, |ui| {
                    ui.add_space(TOP_PAD + slide);
                    ui.horizontal_top(|ui| {
                        ui.add_space(content_x - scroll_rect.min.x);
                        ui.vertical(|ui| {
                            ui.set_width(content_w);
                            if compact { compact_tabs(ui, &mut st.page); }
                            let before = serde_json::to_string(&*config).unwrap_or_default();
                            match st.page {
                                Page::General  => page_general(ui, config),
                                Page::Keyboard => page_keyboard(ui),
                                Page::About    => page_about(ui, config),
                            }
                            if serde_json::to_string(&*config).unwrap_or_default() != before {
                                save_config(config);
                            }
                            ui.add_space(80.0);
                        });
                    });
                });

            // ── Close button + ESC caption ───────────────────────────────────
            let cx = if compact { content_x + content_w - 18.0 } else { (content_x + content_w + 40.0).min(screen.max.x - 30.0) };
            let center = pos2(cx, screen.min.y + TOP_PAD + 18.0 + slide);
            let hit = Rect::from_center_size(pos2(center.x, center.y + 10.0), vec2(48.0, 60.0));
            let resp = ui.interact(hit, egui::Id::new("settings_close"), Sense::click());
            if resp.clicked() { close = true; }
            let hov = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
            let press = ctx.animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
            let r = 18.0 * (1.0 + press * 0.08);
            let col = lerp_color(D_T3, D_T1, hov);
            if hov > 0.0 { p.circle_filled(center, r, Color32::from_white_alpha((hov * 14.0) as u8)); }
            p.circle_stroke(center, r, Stroke::new(2.0_f32, col));
            let k = 5.0;
            p.line_segment([center + vec2(-k, -k), center + vec2(k, k)], Stroke::new(2.0_f32, col));
            p.line_segment([center + vec2(-k, k), center + vec2(k, -k)], Stroke::new(2.0_f32, col));
            if !compact {
                p.text(pos2(center.x, center.y + r + 10.0), egui::Align2::CENTER_TOP, "ESC", semibold(12.0), col);
            }
        });

    ctx.data_mut(|d| d.insert_temp(state_id, st));
    close
}

fn initial_page() -> Page {
    #[cfg(debug_assertions)]
    match std::env::var("TRACE_DEV_PAGE").as_deref() {
        Ok("keyboard") => return Page::Keyboard,
        Ok("about")    => return Page::About,
        _ => {}
    }
    Page::General
}

// ── Pages ─────────────────────────────────────────────────────────────────────

fn page_general(ui: &mut Ui, config: &mut AppConfig) {
    page_title(ui, "General");

    section_label(ui, "Graph");
    ui.add_space(8.0);
    ui.add(egui::TextEdit::singleline(&mut config.graph_path)
        .hint_text("Detect from the folder Trace is opened in")
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(10.0, 10.0))
        .font(FontId::proportional(14.0))
        .text_color(D_T1));
    ui.add_space(8.0);
    help(ui, "Opened when Trace starts outside a project folder. TRACE_GRAPH, if set, takes priority.");

    divider(ui);
    section_label(ui, "Interface");
    ui.add_space(14.0);
    toggle_row(ui, "Auto-hide sidebar",
        "Keep the project sidebar tucked away until the cursor reaches the left edge.",
        &mut config.sidebar_auto_hide);
    ui.add_space(20.0);
    toggle_row(ui, "Auto-hide filter bar",
        "Show type filters only when the cursor reaches the top edge.",
        &mut config.filter_auto_hide);
}

fn page_keyboard(ui: &mut Ui) {
    page_title(ui, "Keyboard");
    help(ui, "Shortcuts work in the graph view whenever a text field isn't focused.");
    ui.add_space(20.0);
    let rows: [(&[&str], &str); 5] = [
        (&["Esc"],      "Close settings, or clear the selected node"),
        (&["G"],        "Open settings"),
        (&["F"],        "Fit the whole graph into view"),
        (&["Space"],    "Reset zoom and centre the graph"),
        (&["1", "7"],   "Toggle node type filters, in filter-bar order"),
    ];
    for (i, (keys, action)) in rows.iter().enumerate() {
        if i > 0 { line(ui, 0.0); }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(*action).font(FontId::proportional(14.5)).color(D_T2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (j, k) in keys.iter().rev().enumerate() {
                    if j > 0 { ui.label(RichText::new("to").font(FontId::proportional(12.0)).color(D_T4)); }
                    keycap(ui, k);
                }
            });
        });
        ui.add_space(14.0);
    }
}

fn page_about(ui: &mut Ui, config: &AppConfig) {
    page_title(ui, "About");
    let raw_plan = config.extra.get("plan").and_then(|v| v.as_str()).unwrap_or("free");
    let mut chars = raw_plan.chars();
    let plan = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Free".to_string(),
    };
    let rows = [
        ("Version", format!("v{}", env!("CARGO_PKG_VERSION"))),
        ("Plan",    plan),
        ("License", "Elastic License 2.0".to_string()),
        ("Source",  "github.com/henacanc/trace".to_string()),
        ("Config",  config_path().display().to_string()),
    ];
    for (i, (k, v)) in rows.iter().enumerate() {
        if i > 0 { line(ui, 0.0); }
        ui.add_space(12.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(120.0, 18.0), Layout::left_to_right(Align::Min), |ui| {
                ui.set_width(120.0);
                ui.label(RichText::new(*k).font(FontId::proportional(14.0)).color(D_T3));
            });
            ui.add(egui::Label::new(RichText::new(v).font(FontId::proportional(14.0)).color(D_T1))
                .wrap_mode(egui::TextWrapMode::Wrap));
        });
        ui.add_space(12.0);
    }
    ui.add_space(16.0);
    help(ui, "Need more projects or team features? Write to hello@usetrace.dev.");
}

// ── Building blocks ───────────────────────────────────────────────────────────

fn style_inputs(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.extreme_bg_color = D_DEEP;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_stroke = Stroke::NONE;
        w.rounding = Rounding::same(4.0);
    }
    v.selection.stroke = Stroke::new(1.0_f32, BLURPLE);
    v.selection.bg_fill = BLURPLE.gamma_multiply(0.45);
    v.override_text_color = None;
}

fn nav_item(ui: &Ui, p: &egui::Painter, r: Rect, resp: &egui::Response, label: &str, selected: bool) {
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let bg = if selected { D_ACTIVE } else { lerp_color(D_SIDE, D_HOVER, hov) };
    let draw = r.expand(press * 1.5);
    if selected || hov > 0.01 { p.rect_filled(draw, 4.0, bg); }
    let col = if selected { D_T1 } else { lerp_color(D_T3, D_T2, hov) };
    p.text(pos2(draw.min.x + 10.0, draw.center().y), egui::Align2::LEFT_CENTER,
        label, FontId::proportional(15.0 + press * 0.5), col);
}

fn compact_tabs(ui: &mut Ui, page: &mut Page) {
    ui.horizontal(|ui| {
        for pg in Page::ALL {
            let sel = *page == pg;
            let galley = ui.painter().layout_no_wrap(pg.label().into(), FontId::proportional(14.0), D_T1);
            let (r, resp) = ui.allocate_exact_size(galley.size() + vec2(20.0, 12.0), Sense::click());
            let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
            if sel || hov > 0.01 {
                ui.painter().rect_filled(r, 4.0, if sel { D_ACTIVE } else { D_HOVER });
            }
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, pg.label(),
                FontId::proportional(14.0), if sel { D_T1 } else { lerp_color(D_T3, D_T2, hov) });
            if resp.clicked() { *page = pg; }
        }
    });
    ui.add_space(24.0);
}

fn page_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).font(semibold(20.0)).color(D_T1));
    ui.add_space(20.0);
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(semibold(11.5)).color(D_T3)
        .extra_letter_spacing(0.6));
}

fn help(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(FontId::proportional(13.0)).color(D_T3))
        .wrap_mode(egui::TextWrapMode::Wrap));
}

fn line(ui: &mut Ui, margin: f32) {
    ui.add_space(margin);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, D_LINE);
    ui.add_space(margin);
}

fn divider(ui: &mut Ui) { line(ui, 28.0); }

fn toggle_row(ui: &mut Ui, label: &str, desc: &str, value: &mut bool) {
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w - 64.0);
            ui.label(RichText::new(label).font(FontId::proportional(15.0)).color(D_T1));
            ui.add_space(4.0);
            help(ui, desc);
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| toggle(ui, value));
    });
}

/// Pill switch: green with a check when on, grey with a cross when off.
fn toggle(ui: &mut Ui, on: &mut bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    if resp.clicked() { *on = !*on; }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let track = lerp_color(D_T4, D_GREEN, t);
    let track = lerp_color(track, Color32::WHITE, hov * 0.06);
    let p = ui.painter();
    p.rect_filled(rect, 12.0, track);
    let knob = pos2(rect.left() + 12.0 + t * 16.0, rect.center().y);
    let kr = 9.0 * (1.0 + press * 0.12);
    p.circle_filled(knob, kr, Color32::WHITE);
    let s = Stroke::new(1.8_f32, track);
    if t > 0.5 {
        p.line_segment([knob + vec2(-3.5, 0.2), knob + vec2(-1.0, 2.8)], s);
        p.line_segment([knob + vec2(-1.0, 2.8), knob + vec2(3.6, -2.6)], s);
    } else {
        p.line_segment([knob + vec2(-2.8, -2.8), knob + vec2(2.8, 2.8)], s);
        p.line_segment([knob + vec2(-2.8, 2.8), knob + vec2(2.8, -2.8)], s);
    }
}

fn keycap(ui: &mut Ui, key: &str) {
    let galley = ui.painter().layout_no_wrap(key.into(), semibold(12.5), D_T1);
    let size = vec2((galley.size().x + 16.0).max(28.0), 26.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(r.translate(vec2(0.0, 2.0)), 5.0, D_DEEP);
    p.rect_filled(r, 5.0, D_ACTIVE);
    p.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, D_T1);
}

#[cfg(test)]
mod tests {
    use super::AppConfig;

    #[test]
    fn save_keeps_keys_owned_by_other_tools() {
        let cfg: AppConfig = serde_json::from_str(r#"{"plan":"pro","sidebar_auto_hide":false}"#).unwrap();
        assert!(!cfg.sidebar_auto_hide);
        let out: serde_json::Value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(out["plan"], "pro");
    }
}
