use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, FontId, Pos2, Rect, Stroke, Vec2};

use crate::{graph, BG_BORDER, BG_CANVAS, BG_PANEL, ProjectEntry};

// ── Card minimap snapshot ──────────────────────────────────────────────────

pub struct CardSnapshot {
    pub project_graph: String,
    pub last_refresh:  Instant,
    pub graph:         Option<graph::Graph>,
}

impl CardSnapshot {
    pub fn new(project_graph: &str) -> Self {
        Self { project_graph: project_graph.to_string(), last_refresh: Instant::now() - Duration::from_secs(20), graph: None }
    }

    pub fn refresh_if_stale(&mut self) {
        if self.last_refresh.elapsed() > Duration::from_secs(10) {
            self.graph = graph::load(&PathBuf::from(&self.project_graph)).ok();
            self.last_refresh = Instant::now();
        }
    }
}

// ── Home screen state (held on SynapseApp) ─────────────────────────────────

pub struct HomeState {
    /// Per-project card minimap snapshots
    pub snapshots: HashMap<String, CardSnapshot>,
    /// Card hover animation state: graph_path → hover_t (0..1)
    pub hover_t: HashMap<String, f32>,
    /// Search query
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
    let cols = ((available.width() / 310.0).floor() as usize).max(1).min(4);
    let card_w = 280.0_f32;
    let card_h = 200.0_f32;
    let gap    = 20.0_f32;
    let start_x = available.min.x + (available.width() - (cols as f32 * (card_w + gap) - gap)) / 2.0;

    egui::ScrollArea::vertical()
        .id_source("home_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.add_space(32.0);

            // Header
            ui.horizontal(|ui| {
                ui.add_space(start_x - available.min.x);
                ui.label(egui::RichText::new("SYNAPSE")
                    .font(FontId::monospace(18.0))
                    .color(Color32::from_white_alpha(220)));
                ui.add_space(12.0);
                ui.label(egui::RichText::new(format!("{} projects", projects.len()))
                    .font(FontId::proportional(12.0))
                    .color(Color32::from_gray(100)));
            });
            ui.add_space(20.0);

            // Project grid
            let mut row = 0usize;
            let mut col = 0usize;
            let canvas_top = ui.cursor().min.y;

            for proj in projects {
                let x = start_x + col as f32 * (card_w + gap);
                let y = canvas_top + row as f32 * (card_h + gap);
                let card_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(card_w, card_h));

                // Hover detection
                let hover_t_prev = state.hover_t.get(&proj.graph).copied().unwrap_or(0.0);
                let hovered = ui.rect_contains_pointer(card_rect);
                let target_t = if hovered { 1.0_f32 } else { 0.0_f32 };
                let new_t = hover_t_prev + (target_t - hover_t_prev) * 0.15;
                state.hover_t.insert(proj.graph.clone(), new_t);
                if (new_t - target_t).abs() > 0.01 { ui.ctx().request_repaint(); }

                // Scale effect: 1.0 → 1.02 on hover
                let scale = 1.0_f32 + new_t * 0.02;
                let scaled_rect = scale_rect(card_rect, scale);

                let snap = state.snapshots.get(&proj.graph);
                let is_active = active_projects.contains(&proj.graph);
                let has_safeguards = snap.and_then(|s| s.graph.as_ref())
                    .map(|g| graph::safeguard_count(g) > 0)
                    .unwrap_or(false);

                let resp = ui.allocate_rect(card_rect, egui::Sense::click());
                paint_card(
                    ui.painter(), proj, snap, scaled_rect,
                    is_active, has_safeguards, new_t, anim_time,
                );

                if resp.clicked() {
                    action = HomeAction::OpenProject(proj.graph.clone());
                }

                col += 1;
                if col >= cols { col = 0; row += 1; }
            }

            // Reserve height for all rows
            let total_rows = (projects.len() + cols - 1) / cols;
            let total_h = total_rows as f32 * (card_h + gap) + card_h + 20.0;
            ui.allocate_space(Vec2::new(available.width(), total_h.max(0.0)));

            // [+ Add Project] card
            ui.add_space(gap);
            let add_x = start_x;
            let add_y = ui.cursor().min.y;
            let add_rect = Rect::from_min_size(egui::pos2(add_x, add_y), Vec2::new(card_w, 48.0));
            let add_resp = ui.allocate_rect(add_rect, egui::Sense::click());
            let add_hov = add_resp.hovered();
            paint_add_card(ui.painter(), add_rect, add_hov);
            if add_resp.clicked() { action = HomeAction::AddProject; }
            ui.add_space(80.0);

            // Global search bar
            ui.horizontal(|ui| {
                ui.add_space(start_x - available.min.x);
                ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .hint_text("Search all projects…")
                        .desired_width(cols as f32 * (card_w + gap) - gap)
                        .font(FontId::proportional(12.0)),
                );
            });

            if !state.search_query.is_empty() {
                // Show results below
                let query = state.search_query.to_lowercase();
                let tokens: Vec<&str> = query.split_whitespace().collect();
                let mut results: Vec<(usize, String, String, String)> = vec![];
                for snap in state.snapshots.values() {
                    if let Some(ref g) = snap.graph {
                        for node in g.nodes.values() {
                            if node.id.starts_with("root_") { continue; }
                            let hay = format!("{} {}", node.summary.to_lowercase(),
                                graph::node_detail_text(node).to_lowercase());
                            let sc = tokens.iter().filter(|&&t| hay.contains(t)).count();
                            if sc > 0 {
                                results.push((sc, snap.project_graph.clone(), node.id.clone(), node.summary.clone()));
                            }
                        }
                    }
                }
                results.sort_by(|a, b| b.0.cmp(&a.0));
                results.truncate(8);
                ui.add_space(8.0);
                for (_sc, gp, nid, summary) in &results {
                    let short = if summary.len() > 60 { format!("{}…", &summary[..58]) } else { summary.clone() };
                    let r = ui.horizontal(|ui| {
                        ui.add_space(start_x - available.min.x);
                        ui.add(egui::Label::new(
                            egui::RichText::new(&short).font(FontId::proportional(11.0))
                                .color(Color32::from_gray(180))
                        ).sense(egui::Sense::click()))
                    });
                    if r.inner.clicked() {
                        action = HomeAction::OpenProjectNode(gp.clone(), nid.clone());
                        state.search_query.clear();
                    }
                }
            }
            ui.add_space(32.0);
        });

    action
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
    // Shadow
    if hover_t > 0.01 {
        let shadow_rect = rect.translate(Vec2::new(0.0, 4.0 * hover_t));
        painter.rect_filled(shadow_rect, 10.0_f32, Color32::from_black_alpha((hover_t * 60.0) as u8));
    }

    // Card background
    painter.rect_filled(rect, 8.0_f32, BG_PANEL);

    // Border color: red tint if safeguards, green pulsing if active, dim otherwise
    let border_color = if has_safeguards {
        Color32::from_rgb(0xcc, 0x22, 0x22)
    } else if is_active {
        let pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
        Color32::from_rgba_premultiplied(40, 180, 70, (pulse * 180.0) as u8)
    } else {
        BG_BORDER
    };
    painter.rect_stroke(rect, 8.0_f32, Stroke::new(1.5_f32, border_color));

    // Top 60%: minimap
    let mm_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() * 0.60));
    paint_card_minimap(painter, snap, mm_rect, hover_t, anim_time);

    // Separator
    painter.line_segment(
        [egui::pos2(rect.min.x + 12.0, mm_rect.max.y),
         egui::pos2(rect.max.x - 12.0, mm_rect.max.y)],
        Stroke::new(1.0_f32, BG_BORDER),
    );

    // Bottom 40%: metadata
    let pad_x = rect.min.x + 12.0;
    let info_top = mm_rect.max.y + 10.0;

    // Health dot
    let dot_color = if has_safeguards {
        Color32::from_rgb(0xff, 0x33, 0x33)
    } else if is_active {
        let p = 0.6 + 0.4 * (anim_time * std::f32::consts::PI * 1.4).sin();
        Color32::from_rgba_premultiplied(50, 200, 80, (p * 220.0) as u8)
    } else {
        Color32::from_gray(70)
    };
    painter.circle_filled(egui::pos2(pad_x + 5.0, info_top + 7.0), 4.0_f32, dot_color);

    // Project name
    painter.text(
        egui::pos2(pad_x + 16.0, info_top + 7.0),
        egui::Align2::LEFT_CENTER,
        &proj.name,
        FontId::proportional(14.0),
        Color32::from_gray(230),
    );

    // Node count + last active
    let node_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
        .unwrap_or(0);
    let ago = crate::time_ago(&proj.last_active);
    painter.text(
        egui::pos2(pad_x, info_top + 24.0),
        egui::Align2::LEFT_CENTER,
        format!("{node_count} nodes  ·  {ago}"),
        FontId::monospace(9.0),
        Color32::from_gray(90),
    );

    // Agent names
    let agents = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.meta.claudes.join(", "))
        .unwrap_or_default();
    if !agents.is_empty() {
        painter.text(
            egui::pos2(pad_x, info_top + 38.0),
            egui::Align2::LEFT_CENTER,
            &agents,
            FontId::proportional(10.0),
            Color32::from_gray(100),
        );
    }

    // Safeguard warning badge
    if has_safeguards {
        let sg_count = snap.and_then(|s| s.graph.as_ref())
            .map(|g| graph::safeguard_count(g)).unwrap_or(0);
        painter.text(
            egui::pos2(rect.max.x - 10.0, info_top + 7.0),
            egui::Align2::RIGHT_CENTER,
            format!("{sg_count} ⚠"),
            FontId::monospace(10.0),
            Color32::from_rgb(0xff, 0x55, 0x55),
        );
    }
}

fn paint_card_minimap(
    painter: &egui::Painter,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    _hover_t: f32,
    _anim_time: f32,
) {
    // Dark background
    painter.rect_filled(rect, 8.0_f32, BG_CANVAS);

    let Some(snap) = snap else { return; };
    let Some(ref g) = snap.graph else {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER,
            "loading…", FontId::monospace(9.0), Color32::from_gray(60));
        return;
    };

    if g.nodes.is_empty() { return; }

    // Compute world bounds (using position hints from node order — no sim here)
    // For the card minimap we arrange nodes in a simple grid pattern for display
    let non_root: Vec<&graph::Node> = g.nodes.values()
        .filter(|n| !n.id.starts_with("root_"))
        .collect();
    if non_root.is_empty() { return; }

    let count = non_root.len();
    let cols = ((count as f32).sqrt().ceil() as usize).max(1);

    for (i, node) in non_root.iter().enumerate() {
        let col = i % cols;
        let row = i / cols;
        let total_rows = (count + cols - 1) / cols;

        let nx = rect.min.x + (col as f32 + 0.5) / cols as f32 * rect.width();
        let ny = rect.min.y + (row as f32 + 0.5) / total_rows as f32 * rect.height();
        let pos = egui::pos2(nx, ny);

        if !rect.contains(pos) { continue; }

        let color = graph::node_color(node, &g.meta.claudes);
        let r = if node.node_type == graph::NodeType::Safeguard { 3.5_f32 } else { 2.0_f32 };
        painter.circle_filled(pos, r, color.gamma_multiply(0.8));
    }
}

fn paint_add_card(painter: &egui::Painter, rect: Rect, hovered: bool) {
    let alpha = if hovered { 40u8 } else { 15u8 };
    painter.rect_filled(rect, 8.0_f32, Color32::from_white_alpha(alpha));

    // Dashed border via alternating segments
    let color = Color32::from_white_alpha(60);
    let stroke = Stroke::new(1.0_f32, color);
    let dash = 8.0_f32;
    let gap  = 6.0_f32;
    let r = 8.0_f32;
    // Top edge
    let mut x = rect.min.x + r;
    while x < rect.max.x - r {
        painter.line_segment([egui::pos2(x, rect.min.y), egui::pos2((x + dash).min(rect.max.x - r), rect.min.y)], stroke);
        x += dash + gap;
    }
    // Bottom edge
    x = rect.min.x + r;
    while x < rect.max.x - r {
        painter.line_segment([egui::pos2(x, rect.max.y), egui::pos2((x + dash).min(rect.max.x - r), rect.max.y)], stroke);
        x += dash + gap;
    }

    // "+" and label
    let center = rect.center();
    painter.text(egui::pos2(center.x - 40.0, center.y), egui::Align2::CENTER_CENTER,
        "+", FontId::proportional(18.0), Color32::from_white_alpha(100));
    painter.text(egui::pos2(center.x + 10.0, center.y), egui::Align2::LEFT_CENTER,
        "Add Project", FontId::proportional(12.0), Color32::from_white_alpha(80));
}

fn scale_rect(rect: Rect, scale: f32) -> Rect {
    let center = rect.center();
    let half = rect.size() * scale / 2.0;
    Rect::from_center_size(center, half * 2.0)
}

// ── Action returned to caller ──────────────────────────────────────────────

#[derive(Debug)]
pub enum HomeAction {
    None,
    OpenProject(String),         // graph path
    OpenProjectNode(String, String), // graph path, node id
    AddProject,
}
