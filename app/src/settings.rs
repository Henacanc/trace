use std::path::PathBuf;

use egui::{pos2, vec2, Align, Color32, FontId, Layout, Rect, RichText, Rounding, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};

use crate::design::{lerp_color, semibold, ACTIVE, BG, HOVER, LINE, LINE_HI, RAISED, TX1, TX2, TX3, TX4};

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
struct UiState { page: Page, open_t: f32, last_frame: u64, tab_x: f32, tab_w: f32 }

const PANEL_W: f32 = 720.0;
const PANEL_H: f32 = 560.0;
const PAD: f32 = 32.0;

/// Settings as a centered panel over the dimmed app. Returns true when the user asks to close it.
pub fn paint_settings(ctx: &egui::Context, config: &mut AppConfig) -> bool {
    let state_id = egui::Id::new("settings_ui_state");
    let frame = ctx.frame_nr();
    let mut st = ctx.data(|d| d.get_temp::<UiState>(state_id))
        .unwrap_or(UiState { page: initial_page(), open_t: 0.0, last_frame: 0, tab_x: -1.0, tab_w: 0.0 });
    if frame > st.last_frame + 1 { st.open_t = 0.0; } // reopened after being hidden
    st.last_frame = frame;
    st.open_t += (1.0 - st.open_t) * 0.22;
    if st.open_t > 0.995 { st.open_t = 1.0 } else { ctx.request_repaint(); }
    let t = st.open_t;
    let et = 1.0 - (1.0 - t).powi(3);

    let screen = ctx.screen_rect();
    let size = vec2(PANEL_W.min(screen.width() - 32.0), PANEL_H.min(screen.height() - 32.0));
    let panel = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - et) * 10.0), size * (0.97 + 0.03 * et));
    let pad = if size.x < 520.0 { 20.0 } else { PAD };
    let mut close = false;

    egui::Area::new(egui::Id::new("settings_overlay"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Backdrop swallows clicks meant for whatever is behind; clicking it closes.
            let backdrop = ui.allocate_rect(screen, Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(screen, 0.0, Color32::from_black_alpha((160.0 * et) as u8));
            ui.multiply_opacity(et);
            p.add(egui::epaint::Shadow { offset: vec2(0.0, 14.0), blur: 44.0, spread: 0.0,
                color: Color32::from_black_alpha(170) }.as_shape(panel, 8.0));
            let body_resp = ui.interact(panel, egui::Id::new("settings_panel"), Sense::click());
            p.rect_filled(panel, 8.0, RAISED);
            p.rect_stroke(panel, 8.0, Stroke::new(1.0_f32, LINE_HI));
            if backdrop.clicked() && !body_resp.hovered() { close = true; }

            // Header
            p.text(pos2(panel.min.x + pad, panel.min.y + 26.0), egui::Align2::LEFT_TOP, "Settings", semibold(17.0), TX1);
            let x_rect = Rect::from_center_size(pos2(panel.max.x - pad + 4.0, panel.min.y + 36.0), vec2(30.0, 30.0));
            let xr = ui.interact(x_rect, egui::Id::new("settings_close"), Sense::click());
            let xh = ctx.animate_bool_with_time(xr.id.with("h"), xr.hovered(), 0.1);
            let xp = ctx.animate_bool_with_time(xr.id.with("p"), xr.is_pointer_button_down_on(), 0.07);
            if xh > 0.01 { p.rect_filled(x_rect.expand(xp * 1.5), 5.0, lerp_color(RAISED, ACTIVE, xh)); }
            let xc = lerp_color(TX3, TX1, xh);
            let k = 5.0;
            p.line_segment([x_rect.center() + vec2(-k, -k), x_rect.center() + vec2(k, k)], Stroke::new(1.5_f32, xc));
            p.line_segment([x_rect.center() + vec2(-k, k), x_rect.center() + vec2(k, -k)], Stroke::new(1.5_f32, xc));
            if xr.clicked() { close = true; }

            // Tabs with a sliding white underline
            let tabs_y = panel.min.y + 64.0;
            let mut x = panel.min.x + pad;
            let mut sel_rect = None;
            for page in Page::ALL {
                let gal = p.layout_no_wrap(page.label().into(), FontId::proportional(14.0), TX1);
                let r = Rect::from_min_size(pos2(x, tabs_y), vec2(gal.size().x, 36.0));
                let resp = ui.interact(r.expand2(vec2(8.0, 0.0)), egui::Id::new(("settings_tab", page.label())), Sense::click());
                if resp.clicked() { st.page = page; }
                let hov = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
                let sel = st.page == page;
                let col = if sel { TX1 } else { lerp_color(TX3, TX2, hov) };
                p.galley(pos2(r.min.x, r.center().y - gal.size().y / 2.0), gal, col);
                if sel { sel_rect = Some(r); }
                x = r.max.x + 26.0;
            }
            let line_y = tabs_y + 36.0;
            p.line_segment([pos2(panel.min.x, line_y), pos2(panel.max.x, line_y)], Stroke::new(1.0_f32, LINE));
            if let Some(r) = sel_rect {
                if st.tab_x < 0.0 { st.tab_x = r.min.x; st.tab_w = r.width(); }
                st.tab_x += (r.min.x - st.tab_x) * 0.3;
                st.tab_w += (r.width() - st.tab_w) * 0.3;
                if (st.tab_x - r.min.x).abs() > 0.3 { ctx.request_repaint(); }
                p.rect_filled(Rect::from_min_size(pos2(st.tab_x, line_y - 1.5), vec2(st.tab_w, 2.0)), 1.0, TX1);
            }

            // Content (scrolls inside the panel)
            let content = Rect::from_min_max(pos2(panel.min.x + 1.0, line_y + 1.0), pos2(panel.max.x - 1.0, panel.max.y - 8.0));
            let mut cui = ui.child_ui(content, Layout::top_down(Align::Min), None);
            cui.set_clip_rect(content);
            style_inputs(&mut cui);
            egui::ScrollArea::vertical()
                .id_source("settings_scroll")
                .auto_shrink([false; 2])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(&mut cui, |ui| {
                    ui.add_space(26.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad - 1.0);
                        ui.vertical(|ui| {
                            ui.set_width(content.width() - pad * 2.0);
                            let before = serde_json::to_string(&*config).unwrap_or_default();
                            match st.page {
                                Page::General  => page_general(ui, config),
                                Page::Keyboard => page_keyboard(ui),
                                Page::About    => page_about(ui, config),
                            }
                            if serde_json::to_string(&*config).unwrap_or_default() != before {
                                save_config(config);
                            }
                            ui.add_space(24.0);
                        });
                    });
                });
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
    section_label(ui, "Graph");
    ui.add_space(8.0);
    ui.add(egui::TextEdit::singleline(&mut config.graph_path)
        .hint_text("Detect from the folder Trace is opened in")
        .desired_width(f32::INFINITY)
        .margin(egui::Margin::symmetric(10.0, 10.0))
        .font(FontId::proportional(14.0))
        .text_color(TX1));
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
            ui.label(RichText::new(*action).font(FontId::proportional(14.5)).color(TX2));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (j, k) in keys.iter().rev().enumerate() {
                    if j > 0 { ui.label(RichText::new("to").font(FontId::proportional(12.0)).color(TX4)); }
                    keycap(ui, k);
                }
            });
        });
        ui.add_space(14.0);
    }
}

fn page_about(ui: &mut Ui, config: &AppConfig) {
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
                ui.label(RichText::new(*k).font(FontId::proportional(14.0)).color(TX3));
            });
            ui.add(egui::Label::new(RichText::new(v).font(FontId::proportional(14.0)).color(TX1))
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
    v.extreme_bg_color = BG;
    for (w, stroke) in [(&mut v.widgets.inactive, LINE), (&mut v.widgets.hovered, LINE_HI), (&mut v.widgets.active, TX3)] {
        w.bg_stroke = Stroke::new(1.0_f32, stroke);
        w.rounding = Rounding::same(5.0);
    }
    v.selection.stroke = Stroke::new(1.0_f32, TX1);
    v.selection.bg_fill = Color32::from_white_alpha(40);
    v.override_text_color = None;
}

fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(semibold(11.0)).color(TX3)
        .extra_letter_spacing(1.4));
}

fn help(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).font(FontId::proportional(13.0)).color(TX3))
        .wrap_mode(egui::TextWrapMode::Wrap));
}

fn line(ui: &mut Ui, margin: f32) {
    ui.add_space(margin);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, LINE);
    ui.add_space(margin);
}

fn divider(ui: &mut Ui) { line(ui, 28.0); }

fn toggle_row(ui: &mut Ui, label: &str, desc: &str, value: &mut bool) {
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w - 64.0);
            ui.label(RichText::new(label).font(FontId::proportional(15.0)).color(TX1));
            ui.add_space(4.0);
            help(ui, desc);
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| toggle(ui, value));
    });
}

/// Switch: white track with a black knob when on, dark grey when off.
fn toggle(ui: &mut Ui, on: &mut bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if resp.clicked() { *on = !*on; }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let off_track = lerp_color(ACTIVE, HOVER, hov);
    let p = ui.painter();
    p.rect_filled(rect, 11.0, lerp_color(off_track, TX1, t));
    p.rect_stroke(rect, 11.0, Stroke::new(1.0_f32, lerp_color(LINE_HI, TX1, t)));
    let knob = pos2(rect.left() + 11.0 + t * 16.0, rect.center().y);
    let kw = 7.5 * (1.0 + press * 0.15);
    p.circle_filled(knob, kw, lerp_color(TX3, Color32::BLACK, t));
}

fn keycap(ui: &mut Ui, key: &str) {
    let galley = ui.painter().layout_no_wrap(key.into(), semibold(12.0), TX1);
    let size = vec2((galley.size().x + 16.0).max(28.0), 26.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 5.0, BG);
    p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, LINE_HI));
    p.line_segment([pos2(r.min.x + 4.0, r.max.y - 0.5), pos2(r.max.x - 4.0, r.max.y - 0.5)], Stroke::new(1.0_f32, TX4));
    p.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, TX1);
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
