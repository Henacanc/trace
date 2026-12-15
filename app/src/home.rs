use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, FontId, Rect, Stroke, Vec2};

use crate::{graph, ProjectEntry};

// ── Design system ─────────────────────────────────────────────────────────────
// Zinc-dark world — Linear/Raycast inspired.

// Canvas layers
const BG:       Color32 = Color32::from_rgb(0x09, 0x09, 0x0b);
const SURFACE:  Color32 = Color32::from_rgb(0x0f, 0x0f, 0x11);
const CARD_BG:  Color32 = Color32::from_rgb(0x14, 0x14, 0x17);
const CARD_HOV: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x21);
const MM_BG:    Color32 = Color32::from_rgb(0x0c, 0x0c, 0x0e); // minimap inner bg

// Text
const T1:  Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf5); // zinc-100 — primary
const T2:  Color32 = Color32::from_rgb(0x8b, 0x8b, 0x97); // subdued
const T3:  Color32 = Color32::from_rgb(0x4b, 0x4b, 0x56); // zinc-600 — muted

// Accent palette
const ACCENT:  Color32 = Color32::from_rgb(0x63, 0x66, 0xf1); // indigo-500
const DANGER:  Color32 = Color32::from_rgb(0xf8, 0x71, 0x71); // red-400
const SUCCESS: Color32 = Color32::from_rgb(0x34, 0xd3, 0x99); // emerald-400

// Layout
const TOPBAR_H:  f32 = 48.0;
const CARD_W:    f32 = 300.0;
const CARD_H:    f32 = 268.0;
const CARD_GAP:  f32 = 20.0;
const CARD_R:    f32 = 8.0;

// Card internal zones (all in local card-relative Y)
const HEADER_H:  f32 = 50.0;
const MM_H:      f32 = 128.0; // minimap zone height
const TBAR_H:    f32 = 2.0;   // type bar
const RECENT_H:  f32 = 30.0;  // recent activity strip
const FOOTER_H:  f32 = CARD_H - HEADER_H - MM_H - RECENT_H - TBAR_H; // ~58px

// ── Card minimap snapshot ─────────────────────────────────────────────────────

pub struct CardSnapshot {
    pub project_graph: String,
    pub last_refresh:  Instant,
    pub graph:         Option<graph::Graph>,
}

impl CardSnapshot {
    pub fn new(project_graph: &str) -> Self {
        Self {
            project_graph: project_graph.to_string(),
            last_refresh:  Instant::now() - Duration::from_secs(20),
            graph:         None,
        }
    }

    pub fn refresh_if_stale(&mut self) {
        if self.last_refresh.elapsed() > Duration::from_secs(10) {
            self.graph = graph::load(&PathBuf::from(&self.project_graph)).ok();
            self.last_refresh = Instant::now();
        }
    }
}

// ── Home screen state ─────────────────────────────────────────────────────────

pub struct HomeState {
    pub snapshots:    HashMap<String, CardSnapshot>,
    pub hover_t:      HashMap<String, f32>,
    pub search_query: String,
    // Right-click context menu
    pub menu_proj:       Option<(String, egui::Pos2)>,
    pub menu_open_t:     f32,
    pub menu_skip_close: bool,
    // Full-screen project detail panel
    pub detail_proj:     Option<String>, // graph path of open detail panel
    pub detail_open_t:   f32,            // 0 → 1 slide-in animation
    pub detail_scroll:   f32,            // scroll offset inside detail panel
}

impl Default for HomeState {
    fn default() -> Self {
        Self {
            snapshots:       HashMap::new(),
            hover_t:         HashMap::new(),
            search_query:    String::new(),
            menu_proj:       None,
            menu_open_t:     0.0,
            menu_skip_close: false,
            detail_proj:     None,
            detail_open_t:   0.0,
            detail_scroll:   0.0,
        }
    }
}

impl HomeState {
    pub fn ensure_snapshot(&mut self, graph: &str) {
        self.snapshots.entry(graph.to_string()).or_insert_with(|| CardSnapshot::new(graph));
    }
}

// ── Home screen render ────────────────────────────────────────────────────────

pub fn paint_home(
    ui: &mut egui::Ui,
    projects: &[ProjectEntry],
    active_projects: &std::collections::HashSet<String>,
    state: &mut HomeState,
    anim_time: f32,
) -> HomeAction {
    let mut action = HomeAction::None;

    for p in projects {
        state.ensure_snapshot(&p.graph);
        if let Some(snap) = state.snapshots.get_mut(&p.graph) {
            snap.refresh_if_stale();
        }
    }

    let available = ui.available_rect_before_wrap();

    // Canvas fill
    ui.painter().rect_filled(available, 0.0_f32, BG);

    // Global stats from cached snapshots
    let total_nodes: usize = state.snapshots.values()
        .filter_map(|s| s.graph.as_ref())
        .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
        .sum();
    let total_agents: usize = state.snapshots.values()
        .filter_map(|s| s.graph.as_ref())
        .map(|g| g.meta.claudes.len())
        .sum();
    let active_count = active_projects.len();

    // Top bar
    let topbar_rect = Rect::from_min_size(available.min, Vec2::new(available.width(), TOPBAR_H));
    ui.allocate_rect(topbar_rect, egui::Sense::hover());
    paint_topbar(ui, topbar_rect, projects.len(), total_nodes, total_agents, active_count, &mut action);

    // Empty state
    if projects.is_empty() {
        let p = ui.painter();
        let cx = available.center().x;
        let cy = available.center().y + 20.0;
        crate::icons::icon_hexagon(p, egui::pos2(cx, cy - 44.0), 42.0, T3);
        p.text(egui::pos2(cx, cy + 4.0), egui::Align2::CENTER_CENTER,
            "No projects yet", FontId::proportional(15.0), T2);
        p.text(egui::pos2(cx, cy + 26.0), egui::Align2::CENTER_CENTER,
            "Run synapse init in a project folder to get started",
            FontId::proportional(11.0), T3);
        return action;
    }

    let display_projects: Vec<&ProjectEntry> = projects.iter()
        .filter(|p| p.parent.is_none())
        .collect();

    let cols = ((available.width() / (CARD_W + CARD_GAP)).floor() as usize).max(1).min(5);
    let grid_w = cols as f32 * (CARD_W + CARD_GAP) - CARD_GAP;
    let grid_x = available.min.x + (available.width() - grid_w) / 2.0;

    egui::ScrollArea::vertical()
        .id_source("home_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.add_space(28.0);
            let grid_start_y = ui.cursor().min.y;

            for (i, proj) in display_projects.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let x = grid_x + col as f32 * (CARD_W + CARD_GAP);
                let y = grid_start_y + row as f32 * (CARD_H + CARD_GAP);
                let card_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(CARD_W, CARD_H));

                // Hover spring (smooth lerp)
                let prev_t = state.hover_t.get(&proj.graph).copied().unwrap_or(0.0);
                let hovered = ui.rect_contains_pointer(card_rect);
                let target  = if hovered { 1.0_f32 } else { 0.0_f32 };
                let new_t   = prev_t + (target - prev_t) * 0.14;
                state.hover_t.insert(proj.graph.clone(), new_t);
                if (new_t - target).abs() > 0.005 { ui.ctx().request_repaint(); }

                let snap = state.snapshots.get(&proj.graph);
                let is_active = active_projects.contains(&proj.graph);
                let has_sg = snap.and_then(|s| s.graph.as_ref())
                    .map(|g| graph::safeguard_count(g) > 0).unwrap_or(false);

                let resp = ui.allocate_rect(card_rect, egui::Sense::click_and_drag());
                let menu_open  = state.menu_proj.as_ref().map(|(g, _)| g.as_str()) == Some(proj.graph.as_str());
                let detail_open = state.detail_proj.as_deref() == Some(&proj.graph);
                paint_card(ui.painter(), proj, snap, card_rect, is_active, has_sg, new_t, anim_time, menu_open || detail_open);

                // Left-click → full detail panel
                if resp.clicked() {
                    if state.detail_proj.as_deref() == Some(&proj.graph) {
                        state.detail_proj = None;  // toggle off
                        state.detail_open_t = 0.0;
                    } else {
                        state.detail_proj = Some(proj.graph.clone());
                        state.detail_open_t = 0.0;
                        state.menu_proj = None; // close right-click menu if open
                    }
                }
                // Right-click → small context menu
                if resp.secondary_clicked() {
                    let click_pos = ui.ctx().input(|i| i.pointer.interact_pos().unwrap_or(card_rect.center()));
                    state.menu_proj = Some((proj.graph.clone(), click_pos));
                    state.menu_open_t = 0.0;
                    state.menu_skip_close = true;
                }
            }

            let rows = (display_projects.len() + cols - 1) / cols;
            let content_h = rows as f32 * (CARD_H + CARD_GAP) + 48.0;
            let already_used = ui.cursor().min.y - grid_start_y;
            ui.allocate_space(Vec2::new(available.width(), (content_h - already_used).max(0.0)));
        });

    // ── Context menu (floating, animated) ────────────────────────────────────
    if let Some((menu_graph, menu_pos)) = state.menu_proj.clone() {
        let menu_w = 172.0_f32;
        let item_h = 34.0_f32;
        let menu_h  = item_h * 3.0 + 10.0;

        // Advance animation — ease-out cubic (snappy open, smooth settle)
        state.menu_open_t = (state.menu_open_t + (1.0 - state.menu_open_t) * 0.26).min(1.0);
        let t = state.menu_open_t;
        if t < 0.999 { ui.ctx().request_repaint(); }

        // ease-out cubic: fast start, smooth settle
        let et = 1.0 - (1.0 - t).powi(3);

        // Keep menu on screen
        let vp = ui.ctx().screen_rect();
        let mx = menu_pos.x.min(vp.max.x - menu_w - 6.0);
        let my = menu_pos.y.min(vp.max.y - menu_h - 6.0);

        // Animated visual rect: starts small (shrink + Y shift up), grows to full
        let shrink   = (1.0 - et) * 10.0;
        let y_offset = (1.0 - et) * -8.0;
        let _full_rect    = egui::Rect::from_min_size(egui::pos2(mx, my), egui::vec2(menu_w, menu_h));
        let visual_rect  = egui::Rect::from_min_size(
            egui::pos2(mx + shrink * 0.5, my + shrink * 0.5 + y_offset),
            egui::vec2((menu_w - shrink).max(4.0), (menu_h - shrink).max(4.0)),
        );

        // Alpha scales with easing
        let alpha = |base: u8| -> u8 { ((base as f32) * et.sqrt()) as u8 };
        let col = |r: u8, g: u8, b: u8, a: u8| -> Color32 {
            Color32::from_rgba_unmultiplied(r, g, b, alpha(a))
        };

        let menu_resp = egui::Area::new(egui::Id::new("proj_ctx_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(mx, my))
            .show(ui.ctx(), |ui| {
                ui.set_min_size(egui::vec2(menu_w, menu_h));

                // Allocate interaction rects at full size (always interactive)
                let iy = my + 5.0;
                let enter_rect    = egui::Rect::from_min_size(egui::pos2(mx, iy),              egui::vec2(menu_w, item_h));
                let settings_rect = egui::Rect::from_min_size(egui::pos2(mx, iy + item_h),     egui::vec2(menu_w, item_h));
                let del_rect      = egui::Rect::from_min_size(egui::pos2(mx, iy + item_h*2.0), egui::vec2(menu_w, item_h));

                // Disable interaction while animating in (< 60% open)
                let sense = if et > 0.6 { egui::Sense::click() } else { egui::Sense::hover() };
                let enter_resp    = ui.allocate_rect(enter_rect,    sense);
                let settings_resp = ui.allocate_rect(settings_rect, sense);
                let del_resp      = ui.allocate_rect(del_rect,      sense);

                // Paint — use visual_rect for background chrome, full rects for items
                let p = ui.painter();

                // Drop shadow (scales with animation)
                let shadow_alpha = (50.0 * et) as u8;
                p.rect_filled(
                    visual_rect.translate(egui::vec2(0.0, 4.0)),
                    8.0_f32, Color32::from_black_alpha(shadow_alpha),
                );

                // Panel background + border
                p.rect_filled(visual_rect, 8.0_f32, col(0x18, 0x18, 0x1e, 255));
                p.rect_stroke(visual_rect, 8.0_f32,
                    Stroke::new(1.0_f32, col(0xff, 0xff, 0xff, 22)));

                // ── Enter
                if enter_resp.hovered() && et > 0.9 {
                    p.rect_filled(enter_rect.shrink(3.0), 6.0_f32,
                        Color32::from_rgba_unmultiplied(0x63, 0x66, 0xf1, 28));
                }
                let enter_icon_col = col(0xc4, 0xc4, 0xcf, 255);
                let enter_text_col = col(0xf4, 0xf4, 0xf5, 255);
                crate::icons::icon_enter(p, egui::pos2(mx + 20.0, iy + item_h / 2.0), 13.0, enter_icon_col);
                p.text(egui::pos2(mx + 36.0, iy + item_h / 2.0),
                    egui::Align2::LEFT_CENTER, "Enter",
                    FontId::proportional(12.5), enter_text_col);
                if enter_resp.hovered() && et > 0.9 {
                    p.text(egui::pos2(mx + menu_w - 12.0, iy + item_h / 2.0),
                        egui::Align2::RIGHT_CENTER, "↵",
                        FontId::proportional(11.0), col(0x52, 0x52, 0x62, 255));
                }

                // ── Settings
                if settings_resp.hovered() && et > 0.9 {
                    p.rect_filled(settings_rect.shrink(3.0), 6.0_f32, Color32::from_white_alpha(8));
                }
                crate::icons::icon_settings(p, egui::pos2(mx + 20.0, iy + item_h * 1.5), 13.0,
                    col(0x50, 0x50, 0x60, 255));
                p.text(egui::pos2(mx + 36.0, iy + item_h * 1.5),
                    egui::Align2::LEFT_CENTER, "Settings",
                    FontId::proportional(12.5), col(0x60, 0x60, 0x70, 255));

                // Divider before delete
                p.line_segment(
                    [egui::pos2(mx + 10.0, iy + item_h * 2.0 - 1.0),
                     egui::pos2(mx + menu_w - 10.0, iy + item_h * 2.0 - 1.0)],
                    Stroke::new(1.0_f32, col(0xff, 0xff, 0xff, 10)),
                );

                // ── Delete
                if del_resp.hovered() && et > 0.9 {
                    p.rect_filled(del_rect.shrink(3.0), 6.0_f32,
                        Color32::from_rgba_unmultiplied(0xf8, 0x71, 0x71, 18));
                }
                crate::icons::icon_trash(p, egui::pos2(mx + 20.0, iy + item_h * 2.5), 13.0,
                    col(DANGER.r(), DANGER.g(), DANGER.b(), 220));
                p.text(egui::pos2(mx + 36.0, iy + item_h * 2.5),
                    egui::Align2::LEFT_CENTER, "Delete",
                    FontId::proportional(12.5), col(DANGER.r(), DANGER.g(), DANGER.b(), 220));

                // Actions
                if enter_resp.clicked() {
                    action = HomeAction::OpenProject(menu_graph.clone());
                    state.menu_proj = None;
                    state.menu_open_t = 0.0;
                }
                if settings_resp.clicked() {
                    state.menu_proj = None;
                    state.menu_open_t = 0.0;
                }
                if del_resp.clicked() {
                    action = HomeAction::DeleteProject(menu_graph.clone());
                    state.menu_proj = None;
                    state.menu_open_t = 0.0;
                }
            });

        // Close on click outside — skip on the frame the menu was opened to prevent same-frame close
        if state.menu_skip_close {
            state.menu_skip_close = false;
        } else {
            let any_click = ui.ctx().input(|i| i.pointer.any_click());
            if any_click {
                let hover_pos = ui.ctx().input(|i| i.pointer.interact_pos().unwrap_or(egui::Pos2::ZERO));
                if !menu_resp.response.rect.contains(hover_pos) {
                    state.menu_proj = None;
                    state.menu_open_t = 0.0;
                }
            }
            if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
                state.menu_proj = None;
                state.menu_open_t = 0.0;
            }
        }
    }

    // ── Project detail panel (full-height right slide-in) ─────────────────────
    if let Some(detail_graph) = state.detail_proj.clone() {
        // Advance animation — ease-out cubic
        state.detail_open_t = (state.detail_open_t + (1.0 - state.detail_open_t) * 0.22).min(1.0);
        let t  = state.detail_open_t;
        let et = 1.0 - (1.0 - t).powi(3); // ease-out cubic
        if t < 0.999 { ui.ctx().request_repaint(); }

        let vp       = ui.ctx().screen_rect();
        let panel_w  = 440.0_f32;
        let panel_x  = vp.max.x - panel_w * et;

        // Backdrop
        let backdrop_a = (120.0 * et) as u8;
        ui.painter().rect_filled(vp, 0.0_f32, Color32::from_black_alpha(backdrop_a));

        // Click backdrop to close
        let backdrop_resp = ui.allocate_rect(
            egui::Rect::from_min_max(vp.min, egui::pos2(panel_x, vp.max.y)),
            egui::Sense::click(),
        );
        if backdrop_resp.clicked() {
            state.detail_proj = None;
            state.detail_open_t = 0.0;
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            state.detail_proj = None;
            state.detail_open_t = 0.0;
        }

        // Look up project data
        let proj_entry = projects.iter().find(|p| p.graph == detail_graph);
        let snap = state.snapshots.get(&detail_graph);
        let graph = snap.and_then(|s| s.graph.as_ref());

        let node_count  = graph.map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count()).unwrap_or(0);
        let agents: Vec<String> = graph.map(|g| g.meta.claudes.clone()).unwrap_or_default();
        let is_active  = active_projects.contains(&detail_graph);

        // Slide in from right
        let panel_rect = egui::Rect::from_min_max(
            egui::pos2(panel_x, vp.min.y),
            egui::pos2(vp.max.x, vp.max.y),
        );

        // ── Pre-compute all layout positions & rects (needed before the Area closure) ──
        let pad    = 28.0_f32;
        let btn_w  = panel_w - pad * 2.0;
        let btn_h  = 42.0_f32;
        let del_h  = 36.0_f32;

        // Pre-collect data needed for layout
        let recent_nodes: Vec<&graph::Node> = graph.map(|g| {
            let mut v: Vec<_> = g.nodes.values()
                .filter(|n| !n.id.starts_with("root_"))
                .collect();
            v.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
            v.truncate(8);
            v
        }).unwrap_or_default();
        let agent_rows: Vec<(&str, usize)> = agents.iter()
            .filter(|a| !a.starts_with("root_"))
            .map(|a| {
                let cnt = graph.map(|g|
                    g.nodes.values().filter(|n| &n.created_by == a && !n.id.starts_with("root_")).count()
                ).unwrap_or(0);
                (a.as_str(), cnt)
            })
            .collect();

        // Compute Y offsets
        let y0 = vp.min.y + 20.0;
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(panel_x + 22.0, y0 + 10.0), egui::vec2(28.0, 28.0));
        let mut layout_y = y0 + 44.0;
        layout_y += 30.0 + 24.0; // name + path
        if is_active { layout_y += 20.0; }
        layout_y += 8.0 + 1.0 + 20.0; // divider
        layout_y += 50.0 + 1.0 + 20.0; // stats + divider
        let btn_rect = egui::Rect::from_min_size(egui::pos2(panel_x + pad, layout_y), egui::vec2(btn_w, btn_h));
        layout_y += btn_h + 20.0;
        if !agent_rows.is_empty() {
            layout_y += 18.0 + agent_rows.len() as f32 * 36.0 + 8.0;
        }
        if !recent_nodes.is_empty() {
            layout_y += 17.0 + 18.0 + recent_nodes.len() as f32 * 36.0 + 4.0;
        }
        let del_btn_rect = egui::Rect::from_min_size(
            egui::pos2(panel_x + pad, (layout_y + 8.0).max(vp.max.y - 60.0)),
            egui::vec2(btn_w, del_h));

        // Pre-compute display strings
        let name_str    = proj_entry.map(|e| e.name.as_str()).unwrap_or("Project");
        let icon_str    = proj_entry.and_then(|e| e.icon.as_deref()).unwrap_or("");
        let display_name = if icon_str.is_empty() { name_str.to_string() }
                           else { format!("{icon_str} {name_str}") };
        let path_short  = proj_entry.map(|e| {
            std::path::Path::new(&e.graph)
                .parent().and_then(|p| p.to_str()).unwrap_or(&e.graph).to_string()
        }).unwrap_or_default();
        let last_active_str = proj_entry.map(|e| crate::time_ago(&e.last_active)).unwrap_or_default();

        egui::Area::new(egui::Id::new("proj_detail_panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(panel_x, vp.min.y))
            .show(ui.ctx(), |ui| {
                ui.set_min_size(egui::vec2(panel_w, vp.height()));

                // ── Allocate all interactive rects first (mutable borrows of ui) ──────
                let close_resp = ui.allocate_rect(close_rect,  egui::Sense::click());
                let btn_resp   = ui.allocate_rect(btn_rect,    egui::Sense::click());
                let del_resp   = ui.allocate_rect(del_btn_rect, egui::Sense::click());

                // ── Now paint (immutable borrow) ──────────────────────────────────────
                let p = ui.painter();

                // Panel bg + left border
                p.rect_filled(panel_rect, 0.0_f32, Color32::from_rgb(0x10, 0x10, 0x14));
                p.line_segment(
                    [egui::pos2(panel_x, vp.min.y), egui::pos2(panel_x, vp.max.y)],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(16)));

                // Close button
                if close_resp.hovered() {
                    p.rect_filled(close_rect, 6.0_f32, Color32::from_white_alpha(10));
                }
                crate::icons::icon_x(p, close_rect.center(), 10.0, Color32::from_rgb(0x70, 0x70, 0x80));

                let mut y = y0 + 44.0;

                // Project name + path
                p.text(egui::pos2(panel_x + pad, y), egui::Align2::LEFT_TOP, &display_name, FontId::proportional(22.0), T1);
                y += 30.0;
                p.text(egui::pos2(panel_x + pad, y), egui::Align2::LEFT_TOP, &path_short, FontId::proportional(11.0), T3);
                y += 24.0;

                // Active badge
                if is_active {
                    crate::icons::icon_active(p, egui::pos2(panel_x + pad + 6.0, y + 7.0), 11.0, SUCCESS, 0.0);
                    p.text(egui::pos2(panel_x + pad + 16.0, y + 7.0), egui::Align2::LEFT_CENTER,
                        "Active session", FontId::proportional(11.0), SUCCESS);
                    y += 20.0;
                }

                y += 8.0;
                p.line_segment([egui::pos2(panel_x + pad, y), egui::pos2(panel_x + panel_w - pad, y)],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
                y += 20.0;

                // Stats row
                let stat_w = (panel_w - pad * 2.0) / 3.0;
                let stat_data = [(node_count.to_string(), "nodes"),
                                 (agents.len().to_string(), "agents"),
                                 (last_active_str.clone(), "last active")];
                for (i, (val, label)) in stat_data.iter().enumerate() {
                    let sx = panel_x + pad + i as f32 * stat_w;
                    p.text(egui::pos2(sx, y), egui::Align2::LEFT_TOP, val, FontId::proportional(18.0), T1);
                    p.text(egui::pos2(sx, y + 22.0), egui::Align2::LEFT_TOP, *label, FontId::proportional(10.5), T3);
                }
                y += 50.0;

                p.line_segment([egui::pos2(panel_x + pad, y), egui::pos2(panel_x + panel_w - pad, y)],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
                y += 20.0;

                // Enter Project button
                let btn_col = if btn_resp.hovered() { Color32::from_rgb(0x50, 0x52, 0xd4) }
                              else                   { Color32::from_rgb(0x44, 0x47, 0xc4) };
                p.rect_filled(btn_rect, 8.0_f32, btn_col);
                crate::icons::icon_enter(p, egui::pos2(panel_x + pad + 20.0, y + btn_h / 2.0), 14.0, T1);
                p.text(egui::pos2(btn_rect.center().x + 6.0, y + btn_h / 2.0),
                    egui::Align2::CENTER_CENTER, "Enter Project", FontId::proportional(13.5), T1);
                y += btn_h + 20.0;

                // Agents
                if !agent_rows.is_empty() {
                    p.text(egui::pos2(panel_x + pad, y), egui::Align2::LEFT_TOP, "AGENTS", FontId::proportional(10.0), T3);
                    y += 18.0;
                    for (agent, cnt) in &agent_rows {
                        crate::icons::icon_agents(p, egui::pos2(panel_x + pad + 8.0, y + 10.0), 14.0, T2);
                        p.text(egui::pos2(panel_x + pad + 24.0, y + 4.0), egui::Align2::LEFT_TOP, *agent, FontId::proportional(12.0), T1);
                        p.text(egui::pos2(panel_x + pad + 24.0, y + 18.0), egui::Align2::LEFT_TOP,
                            format!("{cnt} nodes"), FontId::proportional(10.0), T3);
                        y += 36.0;
                    }
                    y += 8.0;
                }

                // Recent nodes
                if !recent_nodes.is_empty() {
                    p.line_segment([egui::pos2(panel_x + pad, y), egui::pos2(panel_x + panel_w - pad, y)],
                        Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
                    y += 16.0;
                    p.text(egui::pos2(panel_x + pad, y), egui::Align2::LEFT_TOP, "RECENT", FontId::proportional(10.0), T3);
                    y += 18.0;
                    for node in &recent_nodes {
                        let ts  = node.node_type.to_string();
                        let base = graph::type_color(&node.node_type);
                        let tc = Color32::from_rgb(
                            ((base.r() as u16 * 160 / 100).min(255)) as u8,
                            ((base.g() as u16 * 160 / 100).min(255)) as u8,
                            ((base.b() as u16 * 160 / 100).min(255)) as u8,
                        );
                        crate::icons::icon_node_type(p, egui::pos2(panel_x + pad + 8.0, y + 10.0), 11.0, tc, &ts);
                        let short = {
                            let s = &node.summary;
                            if s.chars().count() > 50 {
                                let cut: String = s.chars().take(48).collect();
                                format!("{cut}…")
                            } else { s.clone() }
                        };
                        p.text(egui::pos2(panel_x + pad + 24.0, y + 4.0), egui::Align2::LEFT_TOP, &short, FontId::proportional(11.5), T1);
                        p.text(egui::pos2(panel_x + pad + 24.0, y + 18.0), egui::Align2::LEFT_TOP,
                            format!("{}  ·  {}", node.created_by, crate::time_ago(&node.timestamp)),
                            FontId::proportional(9.5), T3);
                        y += 36.0;
                    }
                }

                // Delete button
                if del_resp.hovered() {
                    p.rect_filled(del_btn_rect, 6.0_f32, Color32::from_rgba_unmultiplied(0xf8, 0x71, 0x71, 14));
                    p.rect_stroke(del_btn_rect, 6.0_f32, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xf8, 0x71, 0x71, 50)));
                } else {
                    p.rect_stroke(del_btn_rect, 6.0_f32, Stroke::new(1.0_f32, Color32::from_white_alpha(10)));
                }
                crate::icons::icon_trash(p, egui::pos2(del_btn_rect.min.x + 18.0, del_btn_rect.center().y), 12.0, DANGER);
                p.text(egui::pos2(del_btn_rect.center().x + 6.0, del_btn_rect.center().y),
                    egui::Align2::CENTER_CENTER, "Remove from list", FontId::proportional(12.0), DANGER);

                // ── Handle clicks ────────────────────────────────────────────────────
                if close_resp.clicked() {
                    state.detail_proj = None; state.detail_open_t = 0.0;
                }
                if btn_resp.clicked() {
                    action = HomeAction::OpenProject(detail_graph.clone());
                    state.detail_proj = None; state.detail_open_t = 0.0;
                }
                if del_resp.clicked() {
                    action = HomeAction::DeleteProject(detail_graph.clone());
                    state.detail_proj = None; state.detail_open_t = 0.0;
                }
            });
    }

    action
}

// ── Topbar ────────────────────────────────────────────────────────────────────

fn paint_topbar(
    ui: &mut egui::Ui,
    rect: Rect,
    project_count: usize,
    total_nodes: usize,
    total_agents: usize,
    active_count: usize,
    action: &mut HomeAction,
) {
    let mid_y  = rect.center().y;
    let left_x = rect.min.x + 20.0;

    // Right-side buttons — allocate first for interaction state
    let btn_w = 80.0_f32;
    let btn_h = 28.0_f32;
    let btn_rect = Rect::from_min_size(
        egui::pos2(rect.max.x - 20.0 - btn_w, mid_y - btn_h / 2.0),
        Vec2::new(btn_w, btn_h),
    );
    let btn_resp    = ui.allocate_rect(btn_rect, egui::Sense::click());
    let btn_hov     = btn_resp.hovered();
    let btn_clicked = btn_resp.clicked();

    let p = ui.painter();

    // Surface fill
    p.rect_filled(rect, 0.0_f32, SURFACE);

    // Bottom border
    p.line_segment(
        [egui::pos2(rect.min.x, rect.max.y - 1.0),
         egui::pos2(rect.max.x, rect.max.y - 1.0)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(10)),
    );

    // Brand dot + wordmark
    p.circle_filled(egui::pos2(left_x + 5.0, mid_y - 3.0), 3.0_f32, ACCENT);
    p.text(
        egui::pos2(left_x + 16.0, mid_y - 3.0),
        egui::Align2::LEFT_CENTER,
        "Synapse",
        FontId::proportional(13.5),
        T1,
    );
    p.text(
        egui::pos2(left_x + 4.0, mid_y + 10.0),
        egui::Align2::LEFT_CENTER,
        "Knowledge Graph",
        FontId::proportional(9.0),
        T3,
    );

    // Project count chip
    if project_count > 0 {
        let chip_x = left_x + 108.0;
        let label = format!("{project_count} projects");
        let chip_w = label.len() as f32 * 5.8 + 14.0;
        let chip_rect = Rect::from_center_size(
            egui::pos2(chip_x + chip_w / 2.0 - 8.0, mid_y),
            Vec2::new(chip_w, 18.0),
        );
        p.rect_filled(chip_rect, 9.0_f32, Color32::from_white_alpha(7));
        p.text(egui::pos2(chip_rect.center().x, mid_y),
            egui::Align2::CENTER_CENTER,
            &label, FontId::proportional(9.5), T3);
    }

    // Center stats group — painted icons + text labels
    if total_nodes > 0 || total_agents > 0 {
        let stat_col = Color32::from_rgb(0x60, 0x60, 0x70);
        let icon_sz  = 11.0_f32;
        let gap      = 6.0_f32;   // icon → text gap
        let sep      = 22.0_f32;  // between stat items

        // Measure text widths to center the whole group
        // Approximate: 5.5px per char at 10.5pt
        let char_w = 5.5_f32;
        let nodes_text  = format!("{total_nodes} nodes");
        let agents_text = format!("{total_agents} agents");
        let active_text = format!("{active_count} active");
        let mut items: Vec<(bool, &str)> = vec![];
        if total_nodes  > 0 { items.push((false, &nodes_text)); }
        if total_agents > 0 { items.push((false, &agents_text)); }
        if active_count > 0 { items.push((false, &active_text)); }
        let n = items.len() as f32;
        // total group width = n*(icon_sz + gap + avg_text_w) + (n-1)*sep
        let avg_text_w = items.iter().map(|(_, t)| t.len() as f32 * char_w).sum::<f32>() / n.max(1.0);
        let group_w = n * (icon_sz + gap + avg_text_w) + (n - 1.0) * sep;
        let mut x = rect.center().x - group_w / 2.0;

        if total_nodes > 0 {
            crate::icons::icon_nodes(ui.painter(), egui::pos2(x + icon_sz / 2.0, mid_y), icon_sz, stat_col);
            p.text(egui::pos2(x + icon_sz + gap, mid_y), egui::Align2::LEFT_CENTER, &nodes_text, FontId::proportional(10.5), stat_col);
            x += icon_sz + gap + nodes_text.len() as f32 * char_w + sep;
        }
        if total_agents > 0 {
            crate::icons::icon_agents(ui.painter(), egui::pos2(x + icon_sz / 2.0, mid_y), icon_sz, stat_col);
            p.text(egui::pos2(x + icon_sz + gap, mid_y), egui::Align2::LEFT_CENTER, &agents_text, FontId::proportional(10.5), stat_col);
            x += icon_sz + gap + agents_text.len() as f32 * char_w + sep;
        }
        if active_count > 0 {
            let pulse = 0.0_f32; // static in topbar (not animated per-frame via painter variable)
            let green = Color32::from_rgb(0x34, 0xd3, 0x99);
            crate::icons::icon_active(ui.painter(), egui::pos2(x + icon_sz / 2.0, mid_y), icon_sz, green, pulse);
            p.text(egui::pos2(x + icon_sz + gap, mid_y), egui::Align2::LEFT_CENTER, &active_text, FontId::proportional(10.5), stat_col);
        }
    }

    // "+ Project" button
    let btn_col = if btn_hov { Color32::from_rgba_premultiplied(99, 102, 241, 40) }
                  else       { Color32::from_white_alpha(8) };
    let btn_border = if btn_hov { Color32::from_rgb(0x63, 0x66, 0xf1).gamma_multiply(0.5) }
                     else       { Color32::from_white_alpha(16) };
    p.rect_filled(btn_rect, 6.0_f32, btn_col);
    p.rect_stroke(btn_rect, 6.0_f32, Stroke::new(1.0_f32, btn_border));
    p.text(btn_rect.center(), egui::Align2::CENTER_CENTER,
        "+ Project", FontId::proportional(11.0),
        if btn_hov { T1 } else { T2 });
    if btn_clicked { *action = HomeAction::AddProject; }
}

// ── Card painter ──────────────────────────────────────────────────────────────

fn project_accent(proj: &ProjectEntry, is_active: bool, has_sg: bool) -> Color32 {
    if has_sg { return DANGER; }
    if is_active { return SUCCESS; }
    // Parse hex color if provided
    if let Some(ref hex) = proj.color {
        let h = hex.trim_start_matches('#');
        if h.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&h[0..2], 16),
                u8::from_str_radix(&h[2..4], 16),
                u8::from_str_radix(&h[4..6], 16),
            ) {
                return Color32::from_rgb(r, g, b);
            }
        }
    }
    ACCENT
}

fn paint_card(
    painter: &egui::Painter,
    proj: &ProjectEntry,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    is_active: bool,
    has_sg: bool,
    hover_t: f32,
    anim_time: f32,
    menu_open: bool,
) {
    let accent = project_accent(proj, is_active, has_sg);

    // ── Background
    let bg = lerp_color(CARD_BG, CARD_HOV, hover_t);
    painter.rect_filled(rect, CARD_R, bg);

    // ── Outer border (1px, brightens on hover; indigo when menu is open)
    let border_col = if menu_open {
        Color32::from_rgb(0x63, 0x66, 0xf1).gamma_multiply(0.6)
    } else {
        let border_a = 10u8 + (hover_t * 16.0) as u8;
        Color32::from_white_alpha(border_a)
    };
    painter.rect_stroke(rect, CARD_R, Stroke::new(1.0_f32, border_col));

    // ── Left accent strip (3px, full height)
    let strip_rect = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
    let strip_a = 180u8 + (hover_t * 50.0) as u8;
    painter.rect_filled(strip_rect, CARD_R, accent.gamma_multiply(strip_a as f32 / 255.0));

    // ── Zone rects
    let header_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), HEADER_H));
    let mm_rect     = Rect::from_min_size(
        egui::pos2(rect.min.x, rect.min.y + HEADER_H),
        Vec2::new(rect.width(), MM_H),
    );
    let recent_rect = Rect::from_min_size(
        egui::pos2(rect.min.x, rect.min.y + HEADER_H + MM_H),
        Vec2::new(rect.width(), RECENT_H),
    );
    let tbar_rect   = Rect::from_min_size(
        egui::pos2(rect.min.x, rect.min.y + HEADER_H + MM_H + RECENT_H),
        Vec2::new(rect.width(), TBAR_H),
    );
    let footer_rect = Rect::from_min_size(
        egui::pos2(rect.min.x, rect.min.y + HEADER_H + MM_H + RECENT_H + TBAR_H),
        Vec2::new(rect.width(), FOOTER_H),
    );

    // ── Header
    paint_card_header(painter, proj, snap, header_rect, accent, is_active, has_sg, hover_t, anim_time);

    // ── Header/minimap separator
    painter.line_segment(
        [egui::pos2(rect.min.x, mm_rect.min.y),
         egui::pos2(rect.max.x, mm_rect.min.y)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(8)),
    );

    // ── Minimap
    paint_minimap(painter, snap, mm_rect, hover_t, anim_time);

    // ── Recent activity strip
    paint_card_recent(painter, snap, recent_rect, hover_t);

    // ── Type bar
    if let Some(g) = snap.and_then(|s| s.graph.as_ref()) {
        paint_type_bar(painter, g, tbar_rect);
    }

    // ── Footer
    paint_card_footer(painter, proj, snap, footer_rect, is_active, has_sg, anim_time);
}

fn paint_card_header(
    painter: &egui::Painter,
    proj: &ProjectEntry,
    _snap: Option<&CardSnapshot>,
    rect: Rect,
    accent: Color32,
    _is_active: bool,
    has_sg: bool,
    hover_t: f32,
    _anim_time: f32,
) {
    // Header background — very subtle accent tint on hover
    let tint_a = (hover_t * 12.0) as u8;
    if tint_a > 0 {
        painter.rect_filled(
            Rect::from_min_max(
                egui::pos2(rect.min.x + 3.0, rect.min.y), // skip over left accent strip
                rect.max,
            ),
            egui::Rounding { nw: CARD_R, ne: CARD_R, sw: 0.0, se: 0.0 },
            accent.gamma_multiply(tint_a as f32 / 255.0),
        );
    }

    // Project name — start after the 3px accent strip with 14px padding
    let text_x = rect.min.x + 3.0 + 14.0;
    let mid_y  = rect.center().y;

    let icon = proj.icon.as_deref().unwrap_or("");
    let display_name = if icon.is_empty() {
        proj.name.clone()
    } else {
        format!("{icon}  {}", proj.name)
    };

    // Clip header text so long names don't overflow into safeguard area
    let text_clip = painter.with_clip_rect(Rect::from_min_max(
        egui::pos2(text_x, rect.min.y),
        egui::pos2(rect.max.x - 48.0, rect.max.y),
    ));
    text_clip.text(
        egui::pos2(text_x, mid_y),
        egui::Align2::LEFT_CENTER,
        &display_name,
        FontId::proportional(13.0),
        T1,
    );

    // Right side: safeguard badge
    if has_sg {
        crate::icons::icon_warning(painter, egui::pos2(rect.max.x - 14.0, mid_y), 12.0, DANGER);
    }
}

fn paint_card_footer(
    painter: &egui::Painter,
    proj: &ProjectEntry,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    is_active: bool,
    has_sg: bool,
    anim_time: f32,
) {
    let pad_x = 3.0 + 14.0;
    let left_x = rect.min.x + pad_x;

    let node_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
        .unwrap_or(0);
    let agent_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.meta.claudes.len()).unwrap_or(0);
    let accent = project_accent(proj, is_active, has_sg);

    // Top section of footer: node count + time
    let top_y = rect.min.y + 14.0;
    painter.text(
        egui::pos2(left_x, top_y),
        egui::Align2::LEFT_CENTER,
        &format!("{node_count} nodes"),
        FontId::proportional(10.5),
        T2,
    );
    let ago = crate::time_ago(&proj.last_active);
    painter.text(
        egui::pos2(rect.max.x - 14.0, top_y),
        egui::Align2::RIGHT_CENTER,
        &ago,
        FontId::proportional(10.0),
        T3,
    );

    // Node density bar
    let bar_y = rect.min.y + 28.0;
    let bar_w = rect.width() - pad_x - 14.0;
    let bar_rect = Rect::from_min_size(egui::pos2(left_x, bar_y), Vec2::new(bar_w, 2.0));
    painter.rect_filled(bar_rect, 1.0_f32, Color32::from_white_alpha(8));
    if node_count > 0 {
        let fill_pct = (node_count as f32 / 60.0).clamp(0.0, 1.0);
        painter.rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * fill_pct, 2.0)),
            1.0_f32, accent.gamma_multiply(0.55),
        );
    }

    // Agent dots row
    if agent_count > 0 {
        let dot_y = rect.min.y + 42.0;
        let n = agent_count.min(6);
        for i in 0..n {
            painter.circle_filled(
                egui::pos2(left_x + i as f32 * 9.0, dot_y),
                2.5, Color32::from_white_alpha(55),
            );
        }
        if agent_count > 6 {
            painter.text(
                egui::pos2(left_x + 6.0 * 9.0 + 2.0, dot_y),
                egui::Align2::LEFT_CENTER,
                &format!("+{}", agent_count - 6),
                FontId::proportional(8.5),
                T3,
            );
        }
        painter.text(
            egui::pos2(left_x + n as f32 * 9.0 + 6.0, dot_y),
            egui::Align2::LEFT_CENTER,
            &format!("{agent_count} agent{}", if agent_count == 1 { "" } else { "s" }),
            FontId::proportional(9.0),
            T3,
        );
    }

    // Active / safeguard pulse dot (top-right corner)
    if is_active || has_sg {
        let dot_color = if has_sg {
            let pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
            Color32::from_rgba_premultiplied(248, 113, 113, (pulse * 220.0) as u8)
        } else {
            let pulse = 0.6 + 0.4 * (anim_time * std::f32::consts::PI * 1.4).sin();
            Color32::from_rgba_premultiplied(52, 211, 153, (pulse * 200.0) as u8)
        };
        painter.circle_filled(
            egui::pos2(rect.max.x - 14.0, rect.min.y + 42.0),
            3.0, dot_color,
        );
    }
}

// ── Minimap ───────────────────────────────────────────────────────────────────

fn paint_minimap(
    painter: &egui::Painter,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    hover_t: f32,
    anim_time: f32,
) {
    // Minimap background — full bleed, no radius
    painter.rect_filled(rect, 0.0_f32, MM_BG);

    // Subtle vignette: slightly darker at the edges
    // (approximated by drawing semi-transparent edges)
    let vignette_a = 20u8;
    let vw = 20.0_f32;
    // Left edge
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(vw, rect.height())),
        0.0_f32, Color32::from_black_alpha(vignette_a),
    );
    // Right edge
    painter.rect_filled(
        Rect::from_min_size(egui::pos2(rect.max.x - vw, rect.min.y), Vec2::new(vw, rect.height())),
        0.0_f32, Color32::from_black_alpha(vignette_a),
    );
    // Top edge
    painter.rect_filled(
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), 12.0)),
        0.0_f32, Color32::from_black_alpha(vignette_a),
    );
    // Bottom edge
    painter.rect_filled(
        Rect::from_min_size(egui::pos2(rect.min.x, rect.max.y - 12.0), Vec2::new(rect.width(), 12.0)),
        0.0_f32, Color32::from_black_alpha(vignette_a),
    );

    let Some(snap) = snap else {
        paint_skeleton(painter, rect, anim_time);
        return;
    };
    let Some(ref g) = snap.graph else {
        paint_skeleton(painter, rect, anim_time);
        return;
    };

    let mut non_root: Vec<&graph::Node> = g.nodes.values()
        .filter(|n| !n.id.starts_with("root_")).collect();
    non_root.sort_by_key(|n| n.id.as_str());
    if non_root.is_empty() { return; }

    let count = non_root.len();
    let pad   = 16.0_f32;
    let inner = Rect::from_min_max(
        egui::pos2(rect.min.x + pad, rect.min.y + pad),
        egui::pos2(rect.max.x - pad, rect.max.y - pad),
    );
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    let cx     = inner.center().x;
    let cy     = inner.center().y;
    let max_r  = (inner.width().min(inner.height()) / 2.0) * 0.86;
    let aspect = (inner.height() / inner.width()).min(1.0);

    // Build positions first so we can draw connections
    let positions: Vec<(String, egui::Pos2)> = non_root.iter().enumerate().map(|(i, node)| {
        let t      = i as f32 / count.max(1) as f32;
        let angle  = i as f32 * golden;
        let radius = max_r * t.sqrt();
        let bx     = cx + radius * angle.cos();
        let by     = cy + radius * angle.sin() * aspect;
        let drift  = 1.0_f32 + hover_t * 0.04_f32;
        let pos    = egui::pos2(
            (bx + (bx - cx) * (drift - 1.0)).clamp(rect.min.x + 4.0, rect.max.x - 4.0),
            (by + (by - cy) * (drift - 1.0)).clamp(rect.min.y + 4.0, rect.max.y - 4.0),
        );
        (node.id.clone(), pos)
    }).collect();

    // Connection lines (faint white) — behind nodes
    for (i, node) in non_root.iter().enumerate() {
        let from = positions[i].1;
        for tgt_id in &node.connects {
            if let Some(tgt) = positions.iter().find(|(id, _)| id == tgt_id).map(|(_, p)| *p) {
                painter.line_segment([from, tgt],
                    Stroke::new(0.5_f32, Color32::from_white_alpha(14)));
            }
        }
    }

    // Node dots — white, no type colors
    for (i, node) in non_root.iter().enumerate() {
        let pos   = positions[i].1;
        let is_sg = node.node_type == graph::NodeType::Safeguard;
        let (r, col) = if is_sg {
            (3.0_f32, Color32::from_rgb(0xf8, 0x71, 0x71))
        } else {
            (1.8_f32, Color32::from_white_alpha(155))
        };
        if is_sg {
            let glow = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
            painter.circle_filled(pos, r + 2.0,
                Color32::from_rgba_premultiplied(248, 71, 71, (glow * 45.0) as u8));
        }
        painter.circle_filled(pos, r, col);
    }
}

fn paint_card_recent(
    painter: &egui::Painter,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    hover_t: f32,
) {
    // Thin top separator
    painter.line_segment(
        [egui::pos2(rect.min.x + 17.0, rect.min.y),
         egui::pos2(rect.max.x - 10.0, rect.min.y)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(7)),
    );

    let pad_x = 17.0_f32;
    let mid_y = rect.center().y;

    let recent = snap.and_then(|s| s.graph.as_ref()).and_then(|g| {
        let mut nodes: Vec<&graph::Node> = g.nodes.values()
            .filter(|n| !n.id.starts_with("root_"))
            .collect();
        nodes.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        nodes.first().map(|n| (n.summary.clone(), n.created_by.clone(), n.node_type == graph::NodeType::Safeguard))
    });

    if let Some((summary, agent, is_sg)) = recent {
        // Bullet indicator
        let dot_col = if is_sg {
            Color32::from_rgb(0xf8, 0x71, 0x71)
        } else {
            Color32::from_white_alpha((28.0 + hover_t * 24.0) as u8)
        };
        painter.circle_filled(egui::pos2(rect.min.x + pad_x - 7.0, mid_y), 1.5, dot_col);

        // Truncate to fit card width
        let max_chars = 34;
        let display = if summary.chars().count() > max_chars {
            format!("{}…", summary.chars().take(max_chars).collect::<String>())
        } else {
            summary
        };

        let text_a = (38.0 + hover_t * 32.0) as u8;
        painter.text(
            egui::pos2(rect.min.x + pad_x, mid_y - 4.0),
            egui::Align2::LEFT_CENTER,
            &display,
            FontId::proportional(9.5),
            Color32::from_white_alpha(text_a),
        );
        painter.text(
            egui::pos2(rect.min.x + pad_x, mid_y + 6.0),
            egui::Align2::LEFT_CENTER,
            &agent,
            FontId::proportional(8.5),
            Color32::from_rgb(0x44, 0x44, 0x54),
        );
    } else {
        painter.text(
            egui::pos2(rect.min.x + pad_x, mid_y),
            egui::Align2::LEFT_CENTER,
            "No activity yet",
            FontId::proportional(9.5),
            T3,
        );
    }
}

fn paint_skeleton(painter: &egui::Painter, rect: Rect, anim_time: f32) {
    let pulse = 0.2 + 0.12 * (anim_time * std::f32::consts::PI * 0.6).sin();
    let positions = [
        (0.28_f32, 0.30_f32), (0.55, 0.22), (0.74, 0.44),
        (0.38, 0.64), (0.64, 0.70), (0.50, 0.46),
    ];
    for (rx, ry) in &positions {
        let pos = egui::pos2(rect.min.x + rx * rect.width(), rect.min.y + ry * rect.height());
        painter.circle_filled(pos, 2.0, Color32::from_gray((pulse * 70.0) as u8));
    }
}

// ── Type bar ──────────────────────────────────────────────────────────────────

fn paint_type_bar(painter: &egui::Painter, g: &graph::Graph, rect: Rect) {
    // Simple white opacity fill — no type colors needed
    let has_sg = graph::safeguard_count(g) > 0;
    let bar_col = if has_sg {
        Color32::from_rgb(0xf8, 0x71, 0x71).gamma_multiply(0.4)
    } else {
        Color32::from_white_alpha(20)
    };
    painter.rect_filled(rect, 0.0_f32, bar_col);
}

// ── Utilities ─────────────────────────────────────────────────────────────────

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

// ── Action ────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum HomeAction {
    None,
    OpenProject(String),
    #[allow(dead_code)]
    OpenProjectNode(String, String),
    AddProject,
    DeleteProject(String),
}
