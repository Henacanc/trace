use std::path::PathBuf;

use egui::{pos2, vec2, Align, Color32, FontId, Layout, Painter, Pos2, Rect, RichText, Rounding, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};

use crate::keymap;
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
    /// Account server for sign-in; empty means production. `TRACE_API_URL` overrides it.
    #[serde(default)]
    pub account_api: String,
    /// Shortcut overrides only (action id -> "Ctrl+K", "" = unbound); see keymap.rs.
    #[serde(default)]
    pub keymap: std::collections::BTreeMap<String, String>,
    /// Keys owned by other tools (e.g. `plan`, read by trace-mcp); kept intact on save.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
    /// The session token, kept in the system keyring (never serialized); see token.rs.
    #[serde(skip)]
    pub session: crate::token::Slot,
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
            account_api:         String::new(),
            keymap:              Default::default(),
            extra:               serde_json::Map::new(),
            session:             Default::default(),
        }
    }
}

/// ~/.trace/config.json; None when HOME isn't an absolute path. In tests it is only
/// ever the path a test set, so no test can write the real file.
#[cfg(not(test))]
pub fn config_path() -> Option<PathBuf> {
    Some(crate::files::trace_home()?.join("config.json"))
}

#[cfg(test)]
pub fn config_path() -> Option<PathBuf> {
    TEST_CONFIG_PATH.with(|c| c.borrow().clone())
}

#[cfg(test)]
thread_local! {
    /// Where this test thread's Settings panel saves; unset, nothing is saved.
    pub static TEST_CONFIG_PATH: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn load_config() -> AppConfig {
    match config_path() { Some(path) => load_config_from(&path), None => AppConfig::default() }
}

/// Missing means defaults. A file that exists but can't be read as settings is renamed to
/// config.json.unreadable-<time> first: the defaults the app then saves must not silently
/// replace the user's plan, shortcuts, or (with no keyring) sign-in.
pub fn load_config_from(path: &std::path::Path) -> AppConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return AppConfig::default(),
        Err(e) => { eprintln!("[trace-app] settings: cannot read {}: {e}", path.display()); String::new() }
    };
    match serde_json::from_str(&text) {
        Ok(cfg) => cfg,
        Err(e) => {
            let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S");
            let aside = path.with_file_name(format!("config.json.unreadable-{stamp}"));
            match std::fs::rename(path, &aside) {
                Ok(()) => eprintln!("[trace-app] settings: {} was unreadable ({e}); kept as {}", path.display(), aside.display()),
                Err(re) => eprintln!("[trace-app] settings: {} is unreadable ({e}) and couldn't be kept aside: {re}", path.display()),
            }
            AppConfig::default()
        }
    }
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let path = config_path().ok_or("HOME isn't set, so settings can't be saved")?;
    save_config_to(&path, config)
}

/// Writes atomically (temp file + rename), readable by its owner only on Unix: with no
/// system keyring it holds the session token.
pub fn save_config_to(path: &std::path::Path, config: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        crate::files::create_private_dir(parent).map_err(|e| format!("Couldn't create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    crate::files::write_atomic(path, json.as_bytes(), Some(0o600))
}

// ── UI state (kept in egui temp memory) ───────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Page { General, Keyboard, Skills, About }

impl Page {
    const ALL: [Page; 4] = [Page::General, Page::Keyboard, Page::Skills, Page::About];
    fn label(self) -> &'static str {
        match self { Page::General => "General", Page::Keyboard => "Keyboard", Page::Skills => "Skills", Page::About => "About" }
    }
}

/// The project open in the app, for pages that act on it (Skills).
pub struct ProjectRef<'a> {
    pub name: &'a str,
    pub graph: &'a std::path::Path,
}

#[derive(Clone)]
struct UiState { page: Page, open_t: f32, last_frame: u64, tab_x: f32, tab_w: f32 }

const PANEL_W: f32 = 720.0;
const PANEL_H: f32 = 480.0;
const PAD: f32 = 32.0;

/// Settings as a centered panel over the dimmed app. Returns true when the user asks to close it.
pub fn paint_settings(ctx: &egui::Context, config: &mut AppConfig, projects: usize, project: Option<ProjectRef>) -> bool {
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
                p.galley_with_override_text_color(pos2(r.min.x, r.center().y - gal.size().y / 2.0), gal, col);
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
                                Page::Keyboard => page_keyboard(ui, config),
                                Page::Skills   => crate::skills_page::page(ui, config, project.as_ref()),
                                Page::About    => page_about(ui, config, projects),
                            }
                            let err_id = egui::Id::new("settings_save_error");
                            if serde_json::to_string(&*config).unwrap_or_default() != before {
                                let res = save_config(config);
                                ui.ctx().data_mut(|d| match res {
                                    Ok(()) => { d.remove::<String>(err_id); }
                                    Err(e) => d.insert_temp(err_id, e),
                                });
                            }
                            if let Some(e) = ui.ctx().data(|d| d.get_temp::<String>(err_id)) {
                                ui.add_space(8.0);
                                ui.colored_label(egui::Color32::from_rgb(0xe5, 0x48, 0x4d), e);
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
        Ok("skills")   => return Page::Skills,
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

// ── Keyboard ──────────────────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct KeyState {
    /// Action waiting for a new shortcut.
    capturing: Option<keymap::Action>,
    /// (action that took the shortcut, action that lost it, time) — shown under the row briefly.
    moved: Option<(keymap::Action, keymap::Action, f64)>,
}

fn page_keyboard(ui: &mut Ui, config: &mut AppConfig) {
    use keymap::Action;
    let ctx = ui.ctx().clone();
    let id = egui::Id::new("settings_keys");
    let mut ks: KeyState = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let now = ctx.input(|i| i.time);

    // A key press while recording becomes the new shortcut.
    if let Some(action) = ks.capturing {
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            if let egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } = e {
                let mods = keymap::Mods::from_egui(modifiers);
                if keymap::is_reserved(key) {
                    ks.capturing = None;
                } else if matches!(key, egui::Key::Backspace | egui::Key::Delete) && !mods.any() {
                    keymap::set(&mut config.keymap, action, None);
                    ks.capturing = None;
                } else {
                    // Nothing else this frame should react to the key just recorded
                    // (e.g. Space or Enter "clicking" a focused button).
                    ctx.input_mut(|i| i.consume_key(modifiers, key));
                    let taken = keymap::assign(&mut config.keymap, action, keymap::Binding { key, mods });
                    ks.moved = taken.map(|from| (action, from, now));
                    ks.capturing = None;
                }
                break;
            }
        }
    }

    let any_custom = Action::ALL.iter().any(|a| !keymap::is_default(&config.keymap, *a));
    ui.horizontal(|ui| {
        let w = ui.available_width();
        ui.allocate_ui_with_layout(vec2(w - 150.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
            help(ui, "Click a shortcut, then press the keys you want. Shortcuts only work in the graph view, never while you type.");
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_button(ui, "Reset all to default", any_custom).clicked() {
                config.keymap.clear();
                ks.capturing = None;
                ks.moved = None;
            }
        });
    });

    let mut clicked_row = false;
    for (title, filters) in [("Graph", false), ("Filters", true)] {
        divider(ui);
        section_label(ui, title);
        if filters {
            ui.add_space(6.0);
            help(ui, "Show or hide one node type. Same order as the filter bar.");
        }
        ui.add_space(4.0);
        for action in Action::ALL.into_iter().filter(|a| a.is_filter() == filters) {
            clicked_row |= shortcut_row(ui, config, &mut ks, action, now);
        }
    }

    divider(ui);
    section_label(ui, "Always");
    ui.add_space(4.0);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Close settings and dialogs, or clear the selected node").font(FontId::proportional(14.5)).color(TX2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0); // line up with the keycaps inside the shortcut buttons above
            keycap(ui, "Esc");
            ui.add_space(8.0);
            ui.label(RichText::new("Can't be changed").font(FontId::proportional(12.0)).color(TX4));
        });
    });

    // Clicking anywhere else stops recording.
    if ks.capturing.is_some() && !clicked_row && ctx.input(|i| i.pointer.any_pressed()) {
        ks.capturing = None;
    }
    if ks.capturing.is_some() {
        keymap::set_capturing(&ctx, true);
        ctx.request_repaint();
    }
    if let Some((_, _, t)) = ks.moved { if now - t > 5.0 { ks.moved = None; } else { ctx.request_repaint(); } }
    ctx.data_mut(|d| d.insert_temp(id, ks));
}

/// One action: label on the left, its shortcut (click to change) and a reset button on the right.
/// Returns true when the shortcut button itself was pressed this frame.
fn shortcut_row(ui: &mut Ui, config: &mut AppConfig, ks: &mut KeyState, action: keymap::Action, now: f64) -> bool {
    let capturing = ks.capturing == Some(action);
    let current = keymap::binding(&config.keymap, action);
    let is_default = keymap::is_default(&config.keymap, action);
    let mut pressed_here = false;

    ui.add_space(9.0);
    ui.horizontal(|ui| {
        ui.set_min_height(28.0);
        ui.label(RichText::new(action.label()).font(FontId::proportional(14.5)).color(TX2));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let resp = binding_button(ui, action, current, capturing);
            if resp.is_pointer_button_down_on() || resp.clicked() { pressed_here = true; }
            if resp.clicked() {
                ks.capturing = if capturing { None } else { Some(action) };
                ks.moved = None;
            }
            ui.add_space(6.0);
            // Reset appears only when this shortcut differs from the default.
            let def = action.default_binding().parts().join(" + ");
            let r = reset_button(ui, !is_default && !capturing)
                .on_hover_text(format!("Reset to default ({def})"));
            if r.clicked() {
                keymap::reset(&mut config.keymap, action);
                ks.moved = None;
            }
        });
    });

    let note = if capturing {
        Some(("Press the new shortcut. Esc cancels, Backspace leaves it unset.".to_string(), TX3))
    } else if let Some((to, from, t)) = ks.moved {
        (to == action && now - t <= 5.0).then(|| (format!("Moved from “{}”, which now has no shortcut.", from.label()), TX3))
    } else { None };
    if let Some((text, col)) = note {
        ui.add_space(2.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            ui.label(RichText::new(text).font(FontId::proportional(12.0)).color(col));
        });
    }
    ui.add_space(9.0);
    pressed_here
}

fn binding_button_id(action: keymap::Action) -> egui::Id { egui::Id::new(("settings_binding", action.id())) }

fn binding_button(ui: &mut Ui, action: keymap::Action, current: Option<keymap::Binding>, capturing: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let parts: Vec<String> = if capturing {
        let held = keymap::Mods::from_egui(ctx.input(|i| i.modifiers)).labels();
        if held.is_empty() { vec![] } else { held.into_iter().map(|s| format!("{s} +")).collect() }
    } else {
        current.map(|b| b.parts()).unwrap_or_default()
    };
    let font = semibold(12.0);
    let caps: Vec<(String, f32)> = parts.iter()
        .map(|p| { let w = ui.painter().layout_no_wrap(p.clone(), font.clone(), TX1).size().x; (p.clone(), (w + 16.0).max(26.0)) })
        .collect();
    let caps_w: f32 = caps.iter().map(|c| c.1).sum::<f32>() + 4.0 * caps.len().saturating_sub(1) as f32;
    let empty_label = if capturing { "Press keys…" } else { "Not set" };
    let empty_w = ui.painter().layout_no_wrap(empty_label.into(), FontId::proportional(12.5), TX3).size().x + 20.0;
    let inner_w = if caps.is_empty() { empty_w } else { caps_w + if capturing { empty_w } else { 0.0 } };
    let (rect, _) = ui.allocate_exact_size(vec2(inner_w + 12.0, 32.0), Sense::hover());
    let resp = ui.interact(rect, binding_button_id(action), Sense::click());
    let resp = resp.on_hover_text(if capturing { "Recording…".to_string() } else { format!("Change shortcut for “{}”", action.label()) });

    let hov = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered() || capturing, 0.12);
    let press = ctx.animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let r = rect.expand(press * 1.5);
    let p = ui.painter();
    // At rest only the keycaps show; the field appears on hover and while recording.
    if hov > 0.01 {
        p.rect_filled(r, 6.0, lerp_color(RAISED, HOVER, hov));
        let border = if capturing {
            let pulse = 0.55 + 0.45 * ((ctx.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5);
            Color32::from_white_alpha((pulse * 230.0) as u8)
        } else { lerp_color(RAISED, LINE_HI, hov) };
        p.rect_stroke(r, 6.0, Stroke::new(1.0_f32, border));
    }

    let mut x = rect.min.x + 6.0;
    for (label, w) in &caps {
        let cap = Rect::from_min_size(pos2(x, rect.center().y - 12.0), vec2(*w, 24.0));
        paint_keycap(p, cap, label);
        x += w + 4.0;
    }
    if caps.is_empty() || capturing {
        let tx = if caps.is_empty() { rect.center().x } else { x + (empty_w - 4.0) / 2.0 };
        p.text(pos2(tx, rect.center().y), egui::Align2::CENTER_CENTER, empty_label,
            FontId::proportional(12.5), if capturing { TX2 } else { TX4 });
    }
    resp
}

/// Circular-arrow "reset to default" button. Takes no space-shifting when hidden, so rows stay aligned.
fn reset_button(ui: &mut Ui, visible: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), if visible { Sense::click() } else { Sense::hover() });
    let ctx = ui.ctx().clone();
    let vis = ctx.animate_bool_with_time(resp.id.with("v"), visible, 0.15);
    if vis < 0.01 { return resp; }
    let hov = ctx.animate_bool_with_time(resp.id.with("h"), visible && resp.hovered(), 0.1);
    let press = ctx.animate_bool_with_time(resp.id.with("p"), visible && resp.is_pointer_button_down_on(), 0.07);
    let p = ui.painter();
    if hov > 0.01 { p.rect_filled(rect.expand(press * 1.5), 6.0, lerp_color(RAISED, ACTIVE, hov).gamma_multiply(vis)); }
    let c = rect.center();
    let col = lerp_color(TX3, TX1, hov).gamma_multiply(vis);
    let rad = 6.0 * (1.0 + press * 0.08);
    // 300° arc with an arrowhead at its open end
    let pts: Vec<Pos2> = (0..=24).map(|i| {
        let a = -1.2 + (i as f32 / 24.0) * 5.25;
        c + vec2(a.cos(), a.sin()) * rad
    }).collect();
    p.add(egui::Shape::line(pts.clone(), Stroke::new(1.5_f32, col)));
    let tip = pts[0];
    p.line_segment([tip, tip + vec2(-0.5, -4.0)], Stroke::new(1.5_f32, col));
    p.line_segment([tip, tip + vec2(3.8, -1.2)], Stroke::new(1.5_f32, col));
    resp
}

// ── About ─────────────────────────────────────────────────────────────────────

fn page_about(ui: &mut Ui, config: &mut AppConfig, projects: usize) {
    let raw_plan = config.extra.get("plan").and_then(|v| v.as_str()).unwrap_or("").trim().to_lowercase();
    let is_free = raw_plan.is_empty() || raw_plan == "free";
    let plan_name = if is_free { "Free".to_string() } else {
        let mut c = raw_plan.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    };

    // Identity line: wordmark, version, plan
    ui.horizontal(|ui| {
        ui.label(RichText::new("TRACE").font(semibold(15.0)).color(TX1).extra_letter_spacing(3.0));
        ui.add_space(10.0);
        ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).font(FontId::monospace(12.5)).color(TX3));
    });
    ui.add_space(6.0);
    help(ui, "A shared memory for your coding agents: every decision, error and handoff, as a graph.");

    divider(ui);
    section_label(ui, "Plan");
    ui.add_space(12.0);
    let (headline, detail) = if is_free {
        (format!("Free — {projects} of {} project{} used", crate::add_project::FREE_PROJECT_LIMIT,
            if crate::add_project::FREE_PROJECT_LIMIT == 1 { "" } else { "s" }),
         format!("Up to {} nodes per graph, and 10 in each trace context. Pro removes both limits and returns 25, for $9 a month.", crate::add_project::FREE_NODE_LIMIT))
    } else {
        (format!("{plan_name} — {projects} project{}", if projects == 1 { "" } else { "s" }),
         "Unlimited projects and nodes, and 25 nodes in each trace context.".to_string())
    };
    if action_row(ui, &headline, &detail, if is_free { "See plans" } else { "Manage plan" }, None) {
        ui.ctx().open_url(egui::OpenUrl::new_tab("https://usetrace.dev/pricing"));
    }

    divider(ui);
    section_label(ui, "Account");
    ui.add_space(12.0);
    account_section(ui, config);

    divider(ui);
    section_label(ui, "Your data");
    ui.add_space(12.0);
    let data_dir = config_path().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    if action_row(ui, "Stays on this computer",
        &format!("Each graph lives in its project's .trace folder. App settings and the project list are in {}. Nothing is uploaded.",
            tilde(&data_dir.display().to_string())),
        "Open folder", None) { open_path(&data_dir); }

    divider(ui);
    section_label(ui, "Help");
    ui.add_space(12.0);
    if action_row(ui, "Questions, bugs or ideas",
        "Write to hello@usetrace.dev — a person reads every message.",
        "Copy email", Some("Copied")) {
        ui.ctx().output_mut(|o| o.copied_text = "hello@usetrace.dev".into());
    }
    ui.add_space(18.0);
    if action_row(ui, "Diagnostics",
        "Version, system and plan, with no paths or project names. Paste it into a bug report.",
        "Copy", Some("Copied")) {
        let text = diagnostics(&plan_name, projects);
        ui.ctx().output_mut(|o| o.copied_text = text);
    }
}

// ── Account (sign-in) ─────────────────────────────────────────────────────────

/// A finished call to the account server, waiting to be applied on the UI thread.
#[derive(Clone, Debug, PartialEq)]
enum Reply {
    CodeSent(Result<(), String>),
    Token(Result<String, String>),
}

type Slot = std::sync::Arc<std::sync::Mutex<Option<Reply>>>;

/// The sign-in form between frames (egui temp memory, id "settings_sign_in").
#[derive(Clone, Default)]
struct SignIn {
    email: String,
    code: String,
    code_sent: bool,
    /// A second code was asked for from the code step.
    resent: bool,
    error: Option<String>,
    /// Shown once, after signing out.
    notice: Option<String>,
    /// Move the keyboard focus to the field on the next frame.
    focus: bool,
    /// A call in flight; its thread fills the slot. `checking` says it is the code check.
    pending: Option<Slot>,
    checking: bool,
}

/// Digits only, at most six: pasting "123 456" or "123-456" works.
fn clean_code(raw: &str) -> String { raw.chars().filter(char::is_ascii_digit).take(6).collect() }

/// Applies a server reply to the form and, for a token, to the config. True when the
/// config changed (signed in).
fn absorb(st: &mut SignIn, config: &mut AppConfig, reply: Reply) -> bool {
    st.pending = None;
    match reply {
        Reply::CodeSent(Ok(())) => {
            st.resent = st.code_sent;
            st.code_sent = true;
            st.code.clear();
            st.error = None;
            st.focus = true;
        }
        Reply::CodeSent(Err(m)) | Reply::Token(Err(m)) => { st.code.clear(); st.error = Some(m); st.focus = true; }
        Reply::Token(Ok(token)) => match crate::account::sign_in_with(config, &token) {
            Ok(_) => { *st = SignIn::default(); return true; }
            Err(m) => st.error = Some(m),
        },
    }
    false
}

const SIGN_IN_ID: &str = "settings_sign_in";

/// Settings' part of every app frame: a sign-in answered while Settings was closed (or on
/// another page) still signs in and is saved, then the panel is drawn if `open`. A click
/// on its close control sets `open` to false.
pub fn frame(ctx: &egui::Context, config: &mut AppConfig, open: &mut bool, projects: usize, project: Option<ProjectRef>) {
    if finish_sign_in(ctx, config) {
        if let Err(e) = save_config(config) { eprintln!("[trace-app] settings: {e}"); }
    }
    if *open && paint_settings(ctx, config, projects, project) { *open = false; }
}

/// Applies a sign-in reply that is waiting, whether or not the form is drawn. True when
/// the config changed and should be saved.
fn finish_sign_in(ctx: &egui::Context, config: &mut AppConfig) -> bool {
    let id = egui::Id::new(SIGN_IN_ID);
    let Some(mut st) = ctx.data(|d| d.get_temp::<SignIn>(id)) else { return false };
    let Some(reply) = st.pending.as_ref().and_then(|s| s.lock().ok().and_then(|mut g| g.take())) else { return false };
    let changed = absorb(&mut st, config, reply);
    ctx.data_mut(|d| d.insert_temp(id, st));
    changed
}

/// Runs `call` on a thread; its reply lands in the returned slot and wakes the UI.
fn spawn_call(ctx: &egui::Context, call: impl FnOnce() -> Reply + Send + 'static) -> Slot {
    let slot: Slot = Default::default();
    let (out, ctx) = (slot.clone(), ctx.clone());
    std::thread::spawn(move || {
        let reply = call();
        if let Ok(mut s) = out.lock() { *s = Some(reply); }
        ctx.request_repaint();
    });
    slot
}

fn account_section(ui: &mut Ui, config: &mut AppConfig) {
    let api = crate::account::api_base(config);
    account_section_with(ui, config, &api);
}

fn account_section_with(ui: &mut Ui, config: &mut AppConfig, api: &str) {
    let id = egui::Id::new(SIGN_IN_ID);
    let mut st: SignIn = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();

    if let Some(note) = config.session.note() {
        help(ui, note);
        ui.add_space(12.0);
    }
    if let Some(who) = crate::account::signed_in(config) {
        let plan = match who.plan.as_str() { "pro" => "Pro", "enterprise" => "Enterprise", _ => "Free" };
        if action_row(ui, &format!("Signed in as {}", who.email),
            &format!("On the {plan} plan. Plan changes on the website reach this app within a week, or right away if you sign out and back in."),
            "Sign out", None)
        {
            // Queued and sent by the app; a logout that doesn't go through is retried.
            crate::account::sign_out(config);
            st = SignIn { email: who.email, notice: Some("Signed out. This computer is on Free now.".into()), ..Default::default() };
            ui.ctx().data_mut(|d| d.insert_temp(id, st));
        }
        return;
    }

    if let Some(reply) = st.pending.as_ref().and_then(|s| s.lock().ok().and_then(|mut g| g.take())) {
        absorb(&mut st, config, reply);
    }
    let busy = st.pending.is_some();
    if busy { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }

    ui.label(RichText::new("Sign in").font(FontId::proportional(15.0)).color(TX1));
    ui.add_space(4.0);
    if let Some(n) = st.notice.as_deref().filter(|_| !st.code_sent) {
        help(ui, &format!("{n} Sign in again with the email you paid with to turn Pro back on."));
    } else if st.resent {
        help(ui, &format!("We sent a new code to {}. Use the newest one; it works for 10 minutes.", st.email));
    } else if st.code_sent {
        help(ui, &format!("Enter the 6-digit code we sent to {}. It works for 10 minutes.", st.email));
    } else {
        help(ui, "Bought Pro? Sign in with the email you paid with and Pro turns on here.");
    }
    ui.add_space(12.0);

    let w = ui.available_width();
    let mut submit = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let field = if st.code_sent {
            let mut code = st.code.clone();
            let r = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut code)
                .id(egui::Id::new("settings_sign_in_code"))
                .hint_text("123456").font(FontId::monospace(16.0)).char_limit(16)
                .desired_width(120.0).margin(vec2(12.0, 7.0)));
            st.code = clean_code(&code);
            r
        } else {
            ui.add_enabled(!busy, egui::TextEdit::singleline(&mut st.email)
                .id(egui::Id::new("settings_sign_in_email"))
                .hint_text("you@company.com").char_limit(254)
                .desired_width((w - 140.0).clamp(160.0, 320.0)).margin(vec2(12.0, 8.0)))
        };
        if st.focus && !busy { field.request_focus(); st.focus = false; }
        if field.changed() { st.notice = None; }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let (label, ready) = if st.code_sent {
            (if busy && st.checking { "Checking…" } else if busy { "Sending…" } else { "Sign in" }, st.code.len() == 6)
        } else {
            (if busy { "Sending…" } else { "Send code" }, st.email.trim().contains('@'))
        };
        if primary_button(ui, label, ready && !busy, field.rect.height()).clicked() || (enter && ready && !busy) { submit = true; }
    });

    let mut resend = false;
    if submit {
        st.error = None;
        st.notice = None;
        st.checking = st.code_sent;
    }
    if let Some(err) = &st.error {
        ui.add_space(10.0);
        ui.add(egui::Label::new(RichText::new(err).font(FontId::proportional(13.0)).color(crate::design::RED))
            .wrap_mode(egui::TextWrapMode::Wrap));
    }
    if st.code_sent && !busy {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            if text_link(ui, "Send a new code").clicked() { resend = true; }
            if text_link(ui, "Use a different email").clicked() {
                st = SignIn { email: st.email.clone(), focus: true, ..Default::default() };
            }
        });
    }

    if submit || resend {
        let client = crate::account::Api::new(api);
        let email = st.email.trim().to_string();
        st.error = None;
        st.pending = Some(if submit && st.code_sent {
            let code = st.code.clone();
            spawn_call(ui.ctx(), move || Reply::Token(client.verify(&email, &code)))
        } else {
            st.checking = false;
            spawn_call(ui.ctx(), move || Reply::CodeSent(client.request_code(&email)))
        });
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
}

/// The one filled button in a form: white with black text when it can be used, a dim
/// outline when it can't yet (an empty field). Same look as the solid buttons on Home.
fn primary_button(ui: &mut Ui, label: &str, enabled: bool, height: f32) -> egui::Response {
    let font = semibold(13.0);
    let w = ui.painter().layout_no_wrap(label.into(), font.clone(), TX1).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(w + 28.0, height.max(30.0)), if enabled { Sense::click() } else { Sense::hover() });
    let ctx = ui.ctx().clone();
    let hov = ctx.animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.1);
    let press = ctx.animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.07);
    let on = ctx.animate_bool_with_time(resp.id.with("on"), enabled, 0.12);
    let r = rect.shrink(press * 0.75);
    let p = ui.painter();
    p.rect_filled(r, 6.0, lerp_color(RAISED, lerp_color(TX1, Color32::from_gray(0xd4), hov), on));
    p.rect_stroke(r, 6.0, Stroke::new(1.0_f32, lerp_color(LINE, TX1, on)));
    p.text(r.center(), egui::Align2::CENTER_CENTER, label, font, lerp_color(TX4, Color32::BLACK, on));
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Quiet text action: secondary grey, white on hover.
fn text_link(ui: &mut Ui, label: &str) -> egui::Response {
    let font = FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.into(), font, TX3);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    ui.painter().galley_with_override_text_color(rect.min, galley, lerp_color(TX3, TX1, hov));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn diagnostics(plan: &str, projects: usize) -> String {
    format!("Trace v{}\nOS: {} {}\nPlan: {plan}\nProjects: {projects}",
        env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH)
}

fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && path.starts_with(&h) => format!("~{}", &path[h.len()..]),
        _ => path.to_string(),
    }
}

fn open_path(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(target_os = "macos")]   let cmd = "open";
    #[cfg(target_os = "windows")] let cmd = "explorer";
    #[cfg(not(any(target_os = "macos", target_os = "windows")))] let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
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

pub(crate) fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(semibold(11.0)).color(TX3)
        .extra_letter_spacing(1.4));
}

pub(crate) fn help(ui: &mut Ui, text: &str) {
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
    let w = ui.painter().layout_no_wrap(key.into(), semibold(12.0), TX1).size().x;
    let (r, _) = ui.allocate_exact_size(vec2((w + 16.0).max(28.0), 26.0), Sense::hover());
    paint_keycap(ui.painter(), r, key);
}

fn paint_keycap(p: &Painter, r: Rect, key: &str) {
    let galley = p.layout_no_wrap(key.into(), semibold(12.0), TX1);
    p.rect_filled(r, 5.0, BG);
    p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, LINE_HI));
    p.line_segment([pos2(r.min.x + 4.0, r.max.y - 0.5), pos2(r.max.x - 4.0, r.max.y - 0.5)], Stroke::new(1.0_f32, TX4));
    p.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, TX1);
}

/// Outlined button that grows a little while held. Disabled buttons are dimmed and ignore clicks.
pub(crate) fn small_button(ui: &mut Ui, label: &str, enabled: bool) -> egui::Response {
    let font = FontId::proportional(13.0);
    let w = ui.painter().layout_no_wrap(label.into(), font.clone(), TX1).size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(w + 24.0, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    let ctx = ui.ctx().clone();
    let hov = ctx.animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.1);
    let press = ctx.animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.07);
    let r = rect.expand(press * 1.5);
    let p = ui.painter();
    p.rect_filled(r, 6.0, lerp_color(RAISED, HOVER, hov));
    p.rect_stroke(r, 6.0, Stroke::new(1.0_f32, if enabled { lerp_color(LINE_HI, TX3, hov) } else { LINE }));
    p.text(r.center(), egui::Align2::CENTER_CENTER, label, font, if enabled { lerp_color(TX2, TX1, hov) } else { TX4 });
    resp
}

/// Title + description on the left, one button on the right. Returns true when the button is clicked.
/// With `feedback`, the button briefly shows that text after a click (e.g. "Copied").
pub(crate) fn action_row(ui: &mut Ui, title: &str, detail: &str, button: &str, feedback: Option<&str>) -> bool {
    let id = egui::Id::new(("settings_action", title));
    let now = ui.input(|i| i.time);
    let last: f64 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(f64::NEG_INFINITY);
    let showing = feedback.filter(|_| now - last < 1.6);
    if showing.is_some() { ui.ctx().request_repaint(); }
    let w = ui.available_width();
    let mut clicked = false;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(w - 140.0);
            ui.label(RichText::new(title).font(FontId::proportional(15.0)).color(TX1));
            ui.add_space(4.0);
            help(ui, detail);
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if small_button(ui, showing.unwrap_or(button), true).clicked() {
                clicked = true;
                ui.ctx().data_mut(|d| d.insert_temp(id, now));
            }
        });
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the Keyboard page for one frame with the given key events, starting from `ks`.
    fn keyboard_frame(ctx: &egui::Context, config: &mut AppConfig, events: Vec<egui::Event>) {
        let input = egui::RawInput { events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| page_keyboard(ui, config));
        });
    }

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::design::install_fonts(&ctx);
        ctx
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    fn start_recording(ctx: &egui::Context, action: keymap::Action) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("settings_keys"),
            KeyState { capturing: Some(action), moved: None }));
    }

    fn recording(ctx: &egui::Context) -> Option<keymap::Action> {
        ctx.data(|d| d.get_temp::<KeyState>(egui::Id::new("settings_keys"))).and_then(|k| k.capturing)
    }

    const GO_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJlbWFpbCI6ImFkYUBleGFtcGxlLmNvbSIsInBsYW4iOiJwcm8iLCJ1c2VyX2lkIjoiNmYxYzJkM2UtMDAwMC00MDAwLTgwMDAtMDAwMDAwMDAwMDAxIiwiaXNzIjoidHJhY2UiLCJzdWIiOiI2ZjFjMmQzZS0wMDAwLTQwMDAtODAwMC0wMDAwMDAwMDAwMDEiLCJleHAiOjE3Njg1OTIwMDAsImlhdCI6MTc2NjAwMDAwMCwianRpIjoiajEifQ.45YbW7x_UVPeTEB7dpixcmJ_sy4ujx6CR_65dD5JD5s";

    #[test]
    fn server_replies_move_the_sign_in_along() {
        let mut cfg = AppConfig::default();
        let mut st = SignIn { email: "ada@example.com".into(), ..Default::default() };

        absorb(&mut st, &mut cfg, Reply::CodeSent(Err("Enter an email address like you@company.com.".into())));
        assert!(!st.code_sent && st.error.as_deref() == Some("Enter an email address like you@company.com."));

        absorb(&mut st, &mut cfg, Reply::CodeSent(Ok(())));
        assert!(st.code_sent && st.error.is_none());

        st.code = "000000".into();
        absorb(&mut st, &mut cfg, Reply::Token(Err("That code isn't right. Check the email and try again.".into())));
        assert!(st.code.is_empty() && st.error.is_some() && st.code_sent, "wrong code: clear it, stay on the code step");
        assert!(!cfg.extra.contains_key("plan"));

        absorb(&mut st, &mut cfg, Reply::Token(Ok(GO_TOKEN.into())));
        assert_eq!(cfg.extra["plan"], "pro");
        assert_eq!(crate::account::signed_in(&cfg).unwrap().email, "ada@example.com");
        assert!(!st.code_sent && st.email.is_empty(), "signed in: the form starts over");
    }

    #[test]
    fn code_field_keeps_six_digits() {
        assert_eq!(clean_code(" 12-34 56 7"), "123456");
        assert_eq!(clean_code("abc"), "");
    }

    #[test]
    fn account_rows_draw_in_every_state() {
        let ctx = test_ctx();
        let mut cfg = AppConfig::default();
        let frame = |ctx: &egui::Context, cfg: &mut AppConfig| {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| account_section_with(ui, cfg, "http://127.0.0.1:9"));
            });
        };
        frame(&ctx, &mut cfg); // email step
        let id = egui::Id::new("settings_sign_in");
        ctx.data_mut(|d| d.insert_temp(id, SignIn { email: "ada@example.com".into(), code_sent: true, error: Some("x".into()), ..Default::default() }));
        frame(&ctx, &mut cfg); // code step with an error
        crate::account::sign_in_with(&mut cfg, GO_TOKEN).unwrap();
        frame(&ctx, &mut cfg); // signed in
        assert_eq!(cfg.extra["plan"], "pro", "drawing changes nothing");
    }

    #[test]
    fn a_config_that_cannot_be_read_is_kept_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("trace-cfg-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"plan":"pro","agent_name": 5}"#).unwrap(); // wrong type
        let cfg = load_config_from(&path);
        assert_eq!(cfg.agent_name, "", "defaults to work with");
        save_config_to(&path, &cfg).unwrap();
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("config.json.unreadable"))
            .map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kept, vec![r#"{"plan":"pro","agent_name": 5}"#.to_string()], "the user's file was lost");
    }

    #[test]
    fn a_failed_save_is_reported() {
        let file = std::env::temp_dir().join(format!("trace-cfg-file-{}", std::process::id()));
        std::fs::write(&file, "a file, not a folder").unwrap();
        let res = save_config_to(&file.join("config.json"), &AppConfig::default());
        std::fs::remove_file(&file).ok();
        assert!(res.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn saved_config_is_private_because_it_holds_the_session_token() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("trace-cfg-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.extra.insert("auth_token".into(), "secret".into());
        save_config_to(&path, &cfg).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let back: AppConfig = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).ok();
        std::fs::remove_dir(&dir).ok();
        assert_eq!(mode, 0o600, "config.json is {mode:o}");
        assert_eq!(back.extra["auth_token"], "secret");
    }

    #[test]
    fn recording_saves_a_combo_and_stops() {
        let ctx = test_ctx();
        let mut cfg = AppConfig::default();
        start_recording(&ctx, keymap::Action::FitGraph);
        keyboard_frame(&ctx, &mut cfg, vec![]);
        assert!(keymap::is_capturing(&ctx), "app shortcuts must be quiet while recording");
        keyboard_frame(&ctx, &mut cfg, vec![key(egui::Key::K, egui::Modifiers::CTRL | egui::Modifiers::SHIFT)]);
        assert_eq!(cfg.keymap.get("fit_graph").map(String::as_str), Some("Ctrl+Shift+K"));
        assert_eq!(recording(&ctx), None);
        keyboard_frame(&ctx, &mut cfg, vec![]);
        keyboard_frame(&ctx, &mut cfg, vec![]);
        assert!(!keymap::is_capturing(&ctx), "shortcuts come back once recording ends");
    }

    #[test]
    fn clicking_then_pressing_space_binds_space_once() {
        for (k, name) in [(egui::Key::Space, "Space"), (egui::Key::Enter, "Enter")] {
            click_then_press(k, name);
        }
    }

    fn click_then_press(pressed_key: egui::Key, expect: &str) {
        let ctx = test_ctx();
        let mut cfg = AppConfig::default();
        keyboard_frame(&ctx, &mut cfg, vec![]);
        let id = binding_button_id(keymap::Action::OpenSettings);
        let rect = ctx.read_response(id).expect("binding button drawn").rect;
        let at = rect.center();
        let click = |pressed| egui::Event::PointerButton {
            pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        keyboard_frame(&ctx, &mut cfg, vec![egui::Event::PointerMoved(at)]);
        keyboard_frame(&ctx, &mut cfg, vec![click(true)]);
        keyboard_frame(&ctx, &mut cfg, vec![click(false)]);
        assert_eq!(recording(&ctx), Some(keymap::Action::OpenSettings), "click starts recording");
        keyboard_frame(&ctx, &mut cfg, vec![key(pressed_key, egui::Modifiers::NONE)]);
        keyboard_frame(&ctx, &mut cfg, vec![]);
        assert_eq!(cfg.keymap.get("open_settings").map(String::as_str), Some(expect));
        assert_eq!(recording(&ctx), None, "{expect} must not also re-click the focused button");
    }

    #[test]
    fn escape_cancels_and_backspace_unsets() {
        let ctx = test_ctx();
        let mut cfg = AppConfig::default();
        start_recording(&ctx, keymap::Action::OpenSettings);
        keyboard_frame(&ctx, &mut cfg, vec![key(egui::Key::Escape, egui::Modifiers::NONE)]);
        assert!(cfg.keymap.is_empty(), "Esc changes nothing");
        assert_eq!(recording(&ctx), None);

        start_recording(&ctx, keymap::Action::OpenSettings);
        keyboard_frame(&ctx, &mut cfg, vec![key(egui::Key::Backspace, egui::Modifiers::NONE)]);
        assert_eq!(keymap::binding(&cfg.keymap, keymap::Action::OpenSettings), None);
    }

    #[test]
    fn closing_settings_mid_recording_restores_shortcuts() {
        let ctx = test_ctx();
        let mut cfg = AppConfig::default();
        start_recording(&ctx, keymap::Action::FitGraph);
        keyboard_frame(&ctx, &mut cfg, vec![]);
        // Settings closed: the page is no longer drawn.
        for _ in 0..2 { let _ = ctx.run(Default::default(), |_| {}); }
        assert!(!keymap::is_capturing(&ctx));
    }

    #[test]
    fn keymap_survives_save_and_load() {
        let mut cfg = AppConfig::default();
        keymap::assign(&mut cfg.keymap, keymap::Action::FilterPlan, keymap::Binding::parse("Alt+P").unwrap());
        let back: AppConfig = serde_json::from_str(&serde_json::to_string(&cfg).unwrap()).unwrap();
        assert_eq!(keymap::binding(&back.keymap, keymap::Action::FilterPlan), keymap::Binding::parse("Alt+P"));
        assert!(back.extra.get("keymap").is_none(), "keymap is a real field, not swept into extra");
    }

    #[test]
    fn diagnostics_has_no_paths() {
        let d = diagnostics("Free", 2);
        assert!(d.contains("Projects: 2") && !d.contains('/'), "{d}");
    }

    #[test]
    fn save_keeps_keys_owned_by_other_tools() {
        let cfg: AppConfig = serde_json::from_str(r#"{"plan":"pro","sidebar_auto_hide":false}"#).unwrap();
        assert!(!cfg.sidebar_auto_hide);
        let out: serde_json::Value = serde_json::to_value(&cfg).unwrap();
        assert_eq!(out["plan"], "pro");
    }
}
