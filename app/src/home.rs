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

    // Empty state (Part 1b)
    if projects.is_empty() {
        let center = available.center();
        let painter = ui.painter();
        painter.text(
            egui::pos2(center.x, center.y - 60.0),
            egui::Align2::CENTER_CENTER,
            "⬡",
            FontId::proportional(64.0),
            Color32::from_gray(40),
        );
        painter.text(
            egui::pos2(center.x, center.y),
            egui::Align2::CENTER_CENTER,
            "Synapse",
            FontId::proportional(24.0),
            Color32::from_gray(80),
        );
        painter.text(
            egui::pos2(center.x, center.y + 32.0),
            egui::Align2::CENTER_CENTER,
            "Drop a folder here or click + to add your first project",
            FontId::proportional(12.0),
            Color32::from_gray(60),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .id_source("home_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.add_space(32.0);

            // Header (Part 1d: show project count)
            ui.horizontal(|ui| {
                ui.add_space(start_x - available.min.x);
                ui.label(egui::RichText::new("SYNAPSE")
                    .font(FontId::monospace(18.0))
                    .color(Color32::from_white_alpha(220)));
                ui.add_space(12.0);
                ui.label(egui::RichText::new(format!("{} project{}", projects.len(),
                    if projects.len() == 1 { "" } else { "s" }))
                    .font(FontId::proportional(12.0))
                    .color(Color32::from_gray(100)));
            });
            ui.add_space(20.0);

            // Project grid — top-level projects first, then subprojects indented below their parent
            let top_level: Vec<&ProjectEntry> = projects.iter().filter(|p| p.parent.is_none()).collect();
            let mut row = 0usize;
            let mut col = 0usize;
            let canvas_top = ui.cursor().min.y;

            // We render top-level + inline subprojects in one pass
            let mut proj_idx = 0usize;
            let render_list: Vec<(bool, &ProjectEntry)> = {
                let mut list = vec![];
                for tp in &top_level {
                    list.push((false, *tp));
                    // Subprojects immediately after their parent
                    for sp in projects.iter().filter(|p| p.parent.as_deref() == Some(&tp.graph)) {
                        list.push((true, sp));
                    }
                }
                // Projects without matching parent graph (edge case)
                for p in projects {
                    if p.parent.is_some() && !top_level.iter().any(|tp| p.parent.as_deref() == Some(&tp.graph)) {
                        list.push((false, p));
                    }
                }
                list
            };

            for (is_sub, proj) in &render_list {
                let (this_w, this_h) = if *is_sub { (200.0_f32, 140.0_f32) } else { (card_w, card_h) };
                let indent = if *is_sub { 20.0_f32 } else { 0.0_f32 };
                let x = start_x + indent + col as f32 * (card_w + gap);
                let y = canvas_top + row as f32 * (card_h + gap);
                let card_rect = Rect::from_min_size(egui::pos2(x, y), Vec2::new(this_w, this_h));
                // For subprojects: draw a small connecting line on the left
                if *is_sub {
                    let line_x = start_x + indent - 10.0;
                    ui.painter().line_segment(
                        [egui::pos2(line_x, y), egui::pos2(line_x, y + this_h / 2.0)],
                        Stroke::new(1.0, Color32::from_gray(40)),
                    );
                    ui.painter().line_segment(
                        [egui::pos2(line_x, y + this_h / 2.0), egui::pos2(x, y + this_h / 2.0)],
                        Stroke::new(1.0, Color32::from_gray(40)),
                    );
                }
                let _ = (proj_idx, this_w, this_h);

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
            let total_rows = (render_list.len() + cols - 1) / cols;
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

    // Card background: subtle gradient (dark top → slightly lighter bottom)
    // Approximate with two overlaid fills
    painter.rect_filled(rect, 8.0_f32, BG_PANEL);
    // Bottom gradient wash
    let grad_rect = egui::Rect::from_min_max(
        egui::pos2(rect.min.x, rect.center().y),
        rect.max,
    );
    painter.rect_filled(grad_rect, 0.0_f32, Color32::from_white_alpha(5));

    // Border: red if safeguards, green pulse if active, grey otherwise
    let border_color = if has_safeguards {
        Color32::from_rgb(0xcc, 0x22, 0x22)
    } else if is_active {
        let pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
        Color32::from_rgba_premultiplied(40, 180, 70, (pulse * 180.0) as u8)
    } else {
        BG_BORDER
    };
    painter.rect_stroke(rect, 8.0_f32, Stroke::new(1.5_f32, border_color));

    // Top 55%: minimap
    let mm_h = rect.height() * 0.55;
    let mm_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), mm_h));
    paint_card_minimap(painter, snap, mm_rect, hover_t, anim_time);

    // Type color bar at card bottom (3px tall)
    if let Some(g) = snap.and_then(|s| s.graph.as_ref()) {
        let non_root: Vec<&graph::Node> = g.nodes.values()
            .filter(|n| !n.id.starts_with("root_")).collect();
        let total = non_root.len().max(1);
        let bar_y = rect.max.y - 3.0;
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for n in &non_root {
            *counts.entry(format!("{:?}", n.node_type).to_lowercase()).or_default() += 1;
        }
        let mut x = rect.min.x;
        let bar_w = rect.width();
        for (type_name, count) in &counts {
            let seg_w = (*count as f32 / total as f32) * bar_w;
            let color = graph::type_color_by_name(type_name);
            painter.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, bar_y), Vec2::new(seg_w, 3.0)),
                0.0_f32, color,
            );
            x += seg_w;
        }
    }

    // Separator below minimap
    painter.line_segment(
        [egui::pos2(rect.min.x + 12.0, mm_rect.max.y),
         egui::pos2(rect.max.x - 12.0, mm_rect.max.y)],
        Stroke::new(1.0_f32, BG_BORDER),
    );

    // Bottom area: metadata
    let pad_x = rect.min.x + 12.0;
    let info_top = mm_rect.max.y + 8.0;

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

    // Project icon (if set) + name
    let icon_str = proj.icon.as_deref().unwrap_or("");
    let name_offset = if icon_str.is_empty() { 16.0_f32 } else { 30.0_f32 };
    if !icon_str.is_empty() {
        painter.text(
            egui::pos2(pad_x + 4.0, info_top + 7.0),
            egui::Align2::LEFT_CENTER,
            icon_str,
            FontId::proportional(14.0),
            Color32::WHITE,
        );
    }
    painter.text(
        egui::pos2(pad_x + name_offset, info_top + 7.0),
        egui::Align2::LEFT_CENTER,
        &proj.name,
        FontId::proportional(13.0),
        Color32::from_gray(230),
    );

    // Safeguard badge
    if has_safeguards {
        let sg_count = snap.and_then(|s| s.graph.as_ref())
            .map(|g| graph::safeguard_count(g)).unwrap_or(0);
        painter.text(
            egui::pos2(rect.max.x - 10.0, info_top + 7.0),
            egui::Align2::RIGHT_CENTER,
            format!("{sg_count} ⚠"),
            FontId::monospace(9.0),
            Color32::from_rgb(0xff, 0x55, 0x55),
        );
    }

    // Last node summary (1 line, dim)
    let last_summary = snap.and_then(|s| s.graph.as_ref())
        .and_then(|g| {
            let mut nodes: Vec<&graph::Node> = g.nodes.values()
                .filter(|n| !n.id.starts_with("root_")).collect();
            nodes.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
            nodes.first().map(|n| n.summary.clone())
        })
        .unwrap_or_default();
    if !last_summary.is_empty() {
        let short = if last_summary.len() > 32 { format!("{}…", &last_summary[..30]) } else { last_summary };
        painter.text(
            egui::pos2(pad_x, info_top + 22.0),
            egui::Align2::LEFT_CENTER,
            &short,
            FontId::proportional(9.5),
            Color32::from_gray(100),
        );
    }

    // Node count + last active
    let node_count = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
        .unwrap_or(0);
    let ago = crate::time_ago(&proj.last_active);
    painter.text(
        egui::pos2(pad_x, info_top + 36.0),
        egui::Align2::LEFT_CENTER,
        format!("{node_count} nodes  ·  {ago}"),
        FontId::monospace(8.5),
        Color32::from_gray(80),
    );

    // Agent avatar row: colored squares for each agent
    let agents: Vec<String> = snap.and_then(|s| s.graph.as_ref())
        .map(|g| g.meta.claudes.clone())
        .unwrap_or_default();
    let mut ax = pad_x;
    for (i, agent) in agents.iter().enumerate().take(6) {
        let root_id = format!("root_{agent}");
        let color = snap.and_then(|s| s.graph.as_ref())
            .and_then(|g| g.nodes.get(&root_id))
            .map(|n| graph::node_color(n, &agents))
            .unwrap_or_else(|| {
                // Hash-based color for agent
                let h = agent.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
                let r = (h & 0xff) as u8;
                let gg = ((h >> 8) & 0xff) as u8;
                let b = ((h >> 16) & 0xff) as u8;
                Color32::from_rgb(r.max(80), gg.max(80), b.max(80))
            });
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(ax, info_top + 50.0), Vec2::new(10.0, 10.0)),
            2.0_f32, color,
        );
        ax += 14.0;
        let _ = i;
    }
}

fn paint_card_minimap(
    painter: &egui::Painter,
    snap: Option<&CardSnapshot>,
    rect: Rect,
    _hover_t: f32,
    _anim_time: f32, // renamed but used in skeleton
) {
    // Dark background
    painter.rect_filled(rect, 8.0_f32, BG_CANVAS);

    let Some(snap) = snap else {
        // Skeleton: 6 dim grey dots with pulse
        let positions = [
            (0.3_f32, 0.3_f32), (0.5, 0.2), (0.7, 0.4),
            (0.4, 0.6), (0.6, 0.65), (0.5, 0.5),
        ];
        let pulse = 0.3 + 0.2 * (_anim_time * std::f32::consts::PI * 0.8).sin();
        for (rx, ry) in &positions {
            let pos = egui::pos2(rect.min.x + rx * rect.width(), rect.min.y + ry * rect.height());
            painter.circle_filled(pos, 2.5, Color32::from_gray((pulse * 120.0) as u8));
        }
        return;
    };
    let Some(ref g) = snap.graph else {
        // Skeleton while snap exists but graph not loaded yet
        let positions = [
            (0.3_f32, 0.3_f32), (0.5, 0.2), (0.7, 0.4),
            (0.4, 0.6), (0.6, 0.65), (0.5, 0.5),
        ];
        let pulse = 0.3 + 0.2 * (_anim_time * std::f32::consts::PI * 0.8).sin();
        for (rx, ry) in &positions {
            let pos = egui::pos2(rect.min.x + rx * rect.width(), rect.min.y + ry * rect.height());
            painter.circle_filled(pos, 2.5, Color32::from_gray((pulse * 120.0) as u8));
        }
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
