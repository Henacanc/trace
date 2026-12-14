use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, FontId, Rect, Stroke, Vec2};

use crate::{graph, ProjectEntry};

// ── Palette ────────────────────────────────────────────────────────────────

const CANVAS_BG:    Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0f);
const CARD_BG:      Color32 = Color32::from_rgb(0x10, 0x10, 0x1a);
const CARD_BG_HOV:  Color32 = Color32::from_rgb(0x17, 0x17, 0x27);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xea, 0xea, 0xf2);
const TEXT_SECOND:  Color32 = Color32::from_rgb(0x78, 0x78, 0x96);
const TEXT_MUTED:   Color32 = Color32::from_rgb(0x3a, 0x3a, 0x54);
const TOPBAR_H:     f32     = 52.0;
const CARD_W:       f32     = 300.0;
const CARD_H:       f32     = 240.0;
const CARD_GAP:     f32     = 24.0;
const CARD_RADIUS:  f32     = 10.0;

// ── Card minimap snapshot ──────────────────────────────────────────────────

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

// ── Home screen state ──────────────────────────────────────────────────────

pub struct HomeState {
    pub snapshots:    HashMap<String, CardSnapshot>,
    pub hover_t:      HashMap<String, f32>,
    pub search_query: String,
}

impl Default for HomeState {
    fn default() -> Self {
        Self { snapshots: HashMap::new(), hover_t: HashMap::new(), search_query: String::new() }
    }
}

impl HomeState {
    pub fn ensure_snapshot(&mut self, graph: &str) {
        self.snapshots.entry(graph.to_string()).or_insert_with(|| CardSnapshot::new(graph));
    }
}

// ── Home screen render ─────────────────────────────────────────────────────

pub fn paint_home(
    ui: &mut egui::Ui,
    projects: &[ProjectEntry],
    active_projects: &std::collections::HashSet<String>,
    state: &mut HomeState,
    anim_time: f32,
) -> HomeAction {
    let mut action = HomeAction::None;

    // Refresh snapshots
    for p in projects {
        state.ensure_snapshot(&p.graph);
        if let Some(snap) = state.snapshots.get_mut(&p.graph) {
            snap.refresh_if_stale();
        }
    }

    let available = ui.available_rect_before_wrap();

    // Fill canvas
    ui.painter().rect_filled(available, 0.0_f32, CANVAS_BG);

    // ── Top bar (allocated outside scroll area so it stays fixed) ──────────
    let topbar_rect = Rect::from_min_size(available.min, Vec2::new(available.width(), TOPBAR_H));
    ui.allocate_rect(topbar_rect, egui::Sense::hover()); // reserve space
    paint_topbar(ui.painter(), topbar_rect, projects.len(), anim_time);

    // [+] button at top-right
    let plus_size = 28.0_f32;
    let plus_rect = Rect::from_min_size(
        egui::pos2(available.max.x - 16.0 - plus_size, available.min.y + (TOPBAR_H - plus_size) / 2.0),
        Vec2::splat(plus_size),
    );
    let plus_resp = ui.allocate_rect(plus_rect, egui::Sense::click());
    let plus_hov = plus_resp.hovered();
    paint_plus_button(ui.painter(), plus_rect, plus_hov);
    if plus_resp.clicked() { action = HomeAction::AddProject; }

    // ── Empty state ────────────────────────────────────────────────────────
    if projects.is_empty() {
        let center = egui::pos2(available.center().x, available.center().y + 20.0);
        let p = ui.painter();
        p.text(egui::pos2(center.x, center.y - 48.0), egui::Align2::CENTER_CENTER,
            "⬡", FontId::proportional(56.0), Color32::from_rgb(0x22, 0x22, 0x36));
        p.text(egui::pos2(center.x, center.y), egui::Align2::CENTER_CENTER,
            "No projects yet", FontId::proportional(16.0), TEXT_SECOND);
        p.text(egui::pos2(center.x, center.y + 26.0), egui::Align2::CENTER_CENTER,
            "Run synapse init in a project folder to get started", FontId::proportional(11.0), TEXT_MUTED);
        return action;
    }

    // ── Card grid ──────────────────────────────────────────────────────────
    // Only top-level projects on home screen (subprojects inside their parent card)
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
            ui.add_space(32.0);

            let grid_start_y = ui.cursor().min.y;

            for (i, proj) in display_projects.iter().enumerate() {
                let col = i % cols;
                let row = i / cols;
                let x = grid_x + col as f32 * (CARD_W + CARD_GAP);
                let y = grid_start_y + row as f32 * (CARD_H + CARD_GAP);
                let card_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(CARD_W, CARD_H));

                // Hover animation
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

                let resp = ui.allocate_rect(card_rect, egui::Sense::click());
                paint_card(ui.painter(), proj, snap, card_rect, is_active, has_sg, new_t, anim_time);

                if resp.clicked() {
                    action = HomeAction::OpenProject(proj.graph.clone());
                }
            }

            // Reserve full height so scroll works
            let rows = (display_projects.len() + cols - 1) / cols;
            let content_h = rows as f32 * (CARD_H + CARD_GAP) + 48.0;
            let already_used = ui.cursor().min.y - grid_start_y;
            ui.allocate_space(Vec2::new(available.width(), (content_h - already_used).max(0.0)));
        });

    action
}

// ── Top bar ────────────────────────────────────────────────────────────────

fn paint_topbar(painter: &egui::Painter, rect: Rect, project_count: usize, _t: f32) {
    // Full-width separator at bottom
    painter.line_segment(
        [egui::pos2(rect.min.x, rect.max.y - 1.0),
         egui::pos2(rect.max.x, rect.max.y - 1.0)],
        Stroke::new(1.0_f32, Color32::from_white_alpha(12)),
    );

    let left_x = rect.min.x + 24.0;
    let mid_y  = rect.center().y;

    // Wordmark — proportional, sharper hierarchy
    painter.text(
        egui::pos2(left_x, mid_y),
        egui::Align2::LEFT_CENTER,
        "SYNAPSE",
        FontId::proportional(14.0),
        TEXT_PRIMARY,
    );

    // project count badge
    if project_count > 0 {
        let badge_x = left_x + 76.0;
        // Badge pill background
        let badge_text = format!("{project_count}");
        let bw = badge_text.len() as f32 * 7.0 + 12.0;
        let bh = 16.0_f32;
        let br = Rect::from_center_size(
            egui::pos2(badge_x + bw / 2.0 - 6.0, mid_y),
            Vec2::new(bw, bh),
        );
        painter.rect_filled(br, 4.0_f32, Color32::from_white_alpha(10));
        painter.text(
            egui::pos2(badge_x, mid_y),
            egui::Align2::LEFT_CENTER,
            &badge_text,
            FontId::proportional(10.5),
            TEXT_SECOND,
        );
    }
}

fn paint_plus_button(painter: &egui::Painter, rect: Rect, hovered: bool) {
    let alpha = if hovered { 50u8 } else { 20u8 };
    painter.rect_filled(rect, 6.0_f32, Color32::from_white_alpha(alpha));
    let c = rect.center();
    let arm = 7.0_f32;
    let col = Color32::from_white_alpha(if hovered { 220 } else { 100 });
    painter.line_segment([egui::pos2(c.x - arm, c.y), egui::pos2(c.x + arm, c.y)], Stroke::new(1.5_f32, col));
    painter.line_segment([egui::pos2(c.x, c.y - arm), egui::pos2(c.x, c.y + arm)], Stroke::new(1.5_f32, col));
}

// ── Card painter ───────────────────────────────────────────────────────────

fn paint_card(
    painter: &egui::Painter,
    proj: &ProjectEntry,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    is_active: bool,
    has_safeguards: bool,
    hover_t: f32,
    anim_time: f32,
) {
    // Card background — lerp between resting and hover color
    let bg = lerp_color(CARD_BG, CARD_BG_HOV, hover_t);
    painter.rect_filled(rect, CARD_RADIUS, bg);

    // Always-on subtle border — 1px white at low alpha, brightens on hover
    let border_alpha = 8u8 + (hover_t * 18.0) as u8;
    let border_color = if has_safeguards {
        Color32::from_rgba_premultiplied(180, 40, 40, border_alpha.saturating_add(8))
    } else if is_active {
        Color32::from_rgba_premultiplied(40, 180, 90, border_alpha.saturating_add(4))
    } else {
        Color32::from_white_alpha(border_alpha)
    };
    painter.rect_stroke(rect, CARD_RADIUS, Stroke::new(1.0_f32, border_color));

    // Minimap area: top 55% — leaves more room for 3-line info
    let mm_h    = rect.height() * 0.55;
    let mm_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), mm_h));
    // Clip minimap to card top corners
    paint_minimap(painter, snap, mm_rect, hover_t, anim_time, rect);

    // Thin type-color bar at the minimap/info boundary
    if let Some(g) = snap.and_then(|s| s.graph.as_ref()) {
        paint_type_bar(painter, g, Rect::from_min_size(
            egui::pos2(rect.min.x, mm_rect.max.y - 2.0),
            Vec2::new(rect.width(), 2.0),
        ));
    }

    // ── Info section — clip to card so long names can't overflow ────────────
    let info_rect = Rect::from_min_max(
        egui::pos2(rect.min.x, mm_rect.max.y),
        rect.max,
    );
    let painter = painter.with_clip_rect(info_rect);
    let info_x = rect.min.x + 16.0;
    let info_y = mm_rect.max.y + 16.0;

    // Line 1 — project name (primary, largest)
    let icon = proj.icon.as_deref().unwrap_or("");
    let display_name = if icon.is_empty() {
        proj.name.clone()
    } else {
        format!("{icon}  {}", proj.name)
    };
    painter.text(
        egui::pos2(info_x, info_y),
        egui::Align2::LEFT_TOP,
        &display_name,
        FontId::proportional(13.0),
        TEXT_PRIMARY,
    );

    let node_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
        .unwrap_or(0);
    let agent_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.meta.claudes.len()).unwrap_or(0);
    let ago = crate::time_ago(&proj.last_active);

    // Line 2 — node + agent counts (secondary)
    let stats_line = if agent_count > 0 {
        let n_word = if node_count == 1 { "node" } else { "nodes" };
        let a_word = if agent_count == 1 { "agent" } else { "agents" };
        format!("{node_count} {n_word}  ·  {agent_count} {a_word}")
    } else {
        let n_word = if node_count == 1 { "node" } else { "nodes" };
        format!("{node_count} {n_word}")
    };
    painter.text(
        egui::pos2(info_x, info_y + 20.0),
        egui::Align2::LEFT_TOP,
        &stats_line,
        FontId::proportional(11.0),
        TEXT_SECOND,
    );

    // Line 3 — time ago (muted, smallest)
    painter.text(
        egui::pos2(info_x, info_y + 36.0),
        egui::Align2::LEFT_TOP,
        &ago,
        FontId::proportional(10.0),
        TEXT_MUTED,
    );

    // Safeguard indicator (top-right of info section)
    if has_safeguards {
        let sg_count = snap.and_then(|s| s.graph.as_ref())
            .map(|g| graph::safeguard_count(g)).unwrap_or(0);
        painter.text(
            egui::pos2(rect.max.x - 14.0, info_y + 2.0),
            egui::Align2::RIGHT_TOP,
            format!("⚠ {sg_count}"),
            FontId::proportional(9.5),
            Color32::from_rgb(0xff, 0x55, 0x55),
        );
    }

    // Active pulse dot (bottom-right, tiny)
    if is_active {
        let pulse = 0.55 + 0.45 * (anim_time * std::f32::consts::PI * 1.4).sin();
        let dot_col = Color32::from_rgba_premultiplied(50, 200, 90, (pulse * 220.0) as u8);
        painter.circle_filled(
            egui::pos2(rect.max.x - 14.0, rect.max.y - 14.0),
            3.5, dot_col,
        );
    }
}

fn paint_minimap(
    painter: &egui::Painter,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    hover_t: f32,
    anim_time: f32,
    card_rect: Rect,
) {
    // Dark minimap bg, clipped to top corners of the card
    // We draw a clip-less rounded rect for the bg
    let mm_bg = Color32::from_rgb(0x08, 0x08, 0x0e);
    // Top-rounded rect for minimap area
    painter.rect_filled(
        Rect::from_min_max(card_rect.min, egui::pos2(card_rect.max.x, rect.max.y + CARD_RADIUS)),
        CARD_RADIUS,
        mm_bg,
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
    // Sort by ID so the golden-angle spiral is frame-stable (HashMap order is not)
    non_root.sort_by_key(|n| n.id.as_str());
    if non_root.is_empty() { return; }

    // Layout: organic scatter using golden-angle spiral placement
    // This avoids grid rigidity while remaining deterministic
    let count  = non_root.len();
    let pad    = 14.0_f32;
    let inner  = Rect::from_min_max(
        egui::pos2(rect.min.x + pad, rect.min.y + pad),
        egui::pos2(rect.max.x - pad, rect.max.y - pad),
    );
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt()); // ~137.5°
    let cx = inner.center().x;
    let cy = inner.center().y;
    let max_r = (inner.width().min(inner.height()) / 2.0) * 0.88;

    for (i, node) in non_root.iter().enumerate() {
        let t = i as f32 / count.max(1) as f32;
        let angle = i as f32 * golden;
        let radius = max_r * t.sqrt();
        let bx = cx + radius * angle.cos();
        let by = cy + radius * angle.sin() * (inner.height() / inner.width()).min(1.0);

        // On hover: nodes drift slightly outward from center
        let drift_scale = 1.0 + hover_t * 0.05;
        let dx = (bx - cx) * (drift_scale - 1.0);
        let dy = (by - cy) * (drift_scale - 1.0);

        let pos = egui::pos2((bx + dx).clamp(rect.min.x + 4.0, rect.max.x - 4.0),
                              (by + dy).clamp(rect.min.y + 4.0, rect.max.y - 4.0));

        let color = graph::node_color(node, &g.meta.claudes);
        let r = if node.node_type == graph::NodeType::Safeguard { 4.0_f32 } else { 2.5_f32 };

        // Safeguard nodes glow
        if node.node_type == graph::NodeType::Safeguard {
            let glow_pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
            painter.circle_filled(pos, r + 2.0, Color32::from_rgba_premultiplied(200, 30, 30, (glow_pulse * 40.0) as u8));
        }

        painter.circle_filled(pos, r, color);
        let _ = i;
    }
}

fn paint_skeleton(painter: &egui::Painter, rect: Rect, anim_time: f32) {
    let pulse = 0.25 + 0.15 * (anim_time * std::f32::consts::PI * 0.7).sin();
    let positions = [
        (0.28_f32, 0.28_f32), (0.55, 0.20), (0.75, 0.42),
        (0.38, 0.62), (0.65, 0.68), (0.50, 0.44),
    ];
    for (rx, ry) in &positions {
        let pos = egui::pos2(rect.min.x + rx * rect.width(), rect.min.y + ry * rect.height());
        painter.circle_filled(pos, 2.0, Color32::from_gray((pulse * 90.0) as u8));
    }
}

fn paint_type_bar(painter: &egui::Painter, g: &graph::Graph, rect: Rect) {
    let non_root: Vec<&graph::Node> = g.nodes.values()
        .filter(|n| !n.id.starts_with("root_")).collect();
    if non_root.is_empty() { return; }
    let total = non_root.len() as f32;
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for n in &non_root {
        let key = format!("{}", n.node_type);
        *counts.entry(key).or_default() += 1;
    }
    // Sort by count desc, then by name asc as tiebreaker — must be stable across frames
    let mut entries: Vec<(String, usize)> = counts.into_iter().collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    let mut x = rect.min.x;
    for (type_name, count) in &entries {
        let seg_w = (*count as f32 / total) * rect.width();
        let color = graph::type_color_by_name(type_name);
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(x, rect.min.y), Vec2::new(seg_w, rect.height())),
            0.0_f32, color.gamma_multiply(0.7),
        );
        x += seg_w;
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}

// ── Action returned to caller ──────────────────────────────────────────────

#[derive(Debug)]
pub enum HomeAction {
    None,
    OpenProject(String),
    #[allow(dead_code)]
    OpenProjectNode(String, String),
    AddProject,
}
