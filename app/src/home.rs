use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Color32, FontId, Painter, Pos2, Rect, Rounding, Sense, Stroke};

use crate::design::{
    lerp_color, semibold, ACTIVE, BG, CANVAS, HOVER, LINE, LINE_HI, RAISED, RED, TX1, TX2, TX3, TX4,
};
use crate::{graph, icons, ProjectEntry, GEAR_SLOT_W};

const TOPBAR_H: f32 = 48.0;
const PAGE_PAD: f32 = 32.0;
const MAX_CONTENT_W: f32 = 1240.0;
const MIN_CARD_W: f32 = 280.0;
const CARD_H: f32 = 252.0;
const GAP: f32 = 16.0;
const BANNER_H: f32 = 120.0;
const CARD_R: f32 = 6.0;
const INIT_CMD: &str = "trace init --project \"$(basename \"$PWD\")\"";

// ── Card preview: a miniature of the real graph layout ────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Dot { Agent, Node, Safeguard }

pub struct Preview {
    pts:    Vec<(Pos2, Dot)>,
    edges:  Vec<(usize, usize)>,
    bounds: Rect,
}

/// Runs the canvas's own simulation (same seeding) for a fixed number of steps.
fn build_preview(g: &graph::Graph) -> Preview {
    let mut g = g.clone();
    graph::ensure_root_nodes(&mut g);
    let mut ids: Vec<String> = g.nodes.keys().cloned().collect();
    ids.sort();
    let edge_pairs: Vec<(String, String)> = g.nodes.values()
        .flat_map(|n| n.connects.iter().map(move |t| (n.id.clone(), t.clone())))
        .collect();
    let mut sim = crate::sim::ForceSimulation::new(&ids, &edge_pairs);
    crate::set_radial_positions(&mut sim.nodes, &g);
    let steps = if ids.len() < 250 { 240 } else { 90 };
    for _ in 0..steps { sim.step(); }

    let index: HashMap<&str, usize> = sim.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let pts: Vec<(Pos2, Dot)> = sim.nodes.iter().map(|sn| {
        let kind = if sn.id.starts_with("root_") { Dot::Agent }
            else if g.nodes.get(&sn.id).map(graph::is_safeguard).unwrap_or(false) { Dot::Safeguard }
            else { Dot::Node };
        (pos2(sn.pos.x, sn.pos.y), kind)
    }).collect();
    let edges = edge_pairs.iter()
        .filter_map(|(a, b)| Some((*index.get(a.as_str())?, *index.get(b.as_str())?)))
        .collect();
    let bounds = Rect::from_points(&pts.iter().map(|(p, _)| *p).collect::<Vec<_>>());
    Preview { pts, edges, bounds }
}

pub struct CardSnapshot {
    pub last_refresh: Instant,
    pub graph:        Option<graph::Graph>,
    preview:          Option<Preview>,
    preview_key:      (usize, usize, usize),
    project_graph:    String,
}

impl CardSnapshot {
    pub fn new(project_graph: &str) -> Self {
        Self {
            last_refresh:  Instant::now() - Duration::from_secs(60),
            graph:         None,
            preview:       None,
            preview_key:   (usize::MAX, 0, 0),
            project_graph: project_graph.to_string(),
        }
    }

    pub fn refresh_if_stale(&mut self) {
        if self.last_refresh.elapsed() < Duration::from_secs(10) { return; }
        self.last_refresh = Instant::now();
        self.graph = graph::load(&PathBuf::from(&self.project_graph)).ok();
        if let Some(g) = &self.graph {
            let key = (g.nodes.len(), g.nodes.values().map(|n| n.connects.len()).sum(), g.meta.claudes.len());
            if key != self.preview_key {
                self.preview = Some(build_preview(g));
                self.preview_key = key;
            }
        }
    }
}

// ── State ─────────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct HomeState {
    pub snapshots:       HashMap<String, CardSnapshot>,
    pub hover_t:         HashMap<String, f32>,
    pub search_query:    String,
    pub menu_proj:       Option<(String, Pos2)>,
    pub menu_open_t:     f32,
    pub menu_skip_close: bool,
    pub detail_proj:     Option<String>,
    pub detail_open_t:   f32,
    pub add_open:        bool,
    pub add_open_t:      f32,
    copied_at:           Option<f64>,
}

impl HomeState {
    pub fn ensure_snapshot(&mut self, graph: &str) {
        self.snapshots.entry(graph.to_string()).or_insert_with(|| CardSnapshot::new(graph));
    }
}

#[derive(Debug)]
pub enum HomeAction {
    None,
    OpenProject(String),
    #[allow(dead_code)]
    OpenProjectNode(String, String),
    AddProject,
    DeleteProject(String),
}

struct Totals { nodes: usize, agents: usize, live: usize }

// ── Home screen ───────────────────────────────────────────────────────────────

pub fn paint_home(
    ui: &mut egui::Ui,
    projects: &[ProjectEntry],
    active_projects: &HashSet<String>,
    state: &mut HomeState,
    anim_time: f32,
) -> HomeAction {
    let mut action = HomeAction::None;
    for p in projects {
        state.ensure_snapshot(&p.graph);
        if let Some(s) = state.snapshots.get_mut(&p.graph) { s.refresh_if_stale(); }
    }

    let full = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full, 0.0, BG);

    let graphs = || projects.iter().filter_map(|p| state.snapshots.get(&p.graph)?.graph.as_ref());
    let totals = Totals {
        nodes:  graphs().map(|g| g.nodes.keys().filter(|id| !id.starts_with("root_")).count()).sum(),
        agents: graphs().map(|g| g.meta.claudes.len()).sum(),
        live:   projects.iter().filter(|p| active_projects.contains(&p.graph)).count(),
    };

    let top = Rect::from_min_size(full.min, vec2(full.width(), TOPBAR_H));
    paint_topbar(ui, top, projects.len(), &totals, state, &mut action);

    let body = Rect::from_min_max(pos2(full.min.x, top.max.y), full.max);
    let mut bui = ui.child_ui(body, egui::Layout::top_down(egui::Align::Min), None);
    bui.set_clip_rect(body);

    if projects.is_empty() {
        paint_empty_state(&mut bui, body, state);
    } else {
        paint_grid(&mut bui, body, projects, active_projects, state, anim_time, &mut action);
    }

    paint_context_menu(ui, state, &mut action);
    paint_detail_panel(ui, projects, active_projects, state, &mut action);
    paint_add_modal(ui, state);

    if matches!(action, HomeAction::AddProject) {
        state.add_open = true;
        state.add_open_t = 0.0;
    }
    action
}

// ── Top bar ───────────────────────────────────────────────────────────────────

fn paint_topbar(ui: &mut egui::Ui, rect: Rect, project_count: usize, totals: &Totals,
                state: &mut HomeState, action: &mut HomeAction) {
    let mid = rect.center().y;
    let right = rect.max.x - GEAR_SLOT_W;
    {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, BG);
        p.line_segment([pos2(rect.min.x, rect.max.y - 0.5), pos2(rect.max.x, rect.max.y - 0.5)], Stroke::new(1.0_f32, LINE));
    }

    // New project button
    let label_w = ui.painter().layout_no_wrap("New project".into(), semibold(13.0), TX1).size().x;
    let btn = Rect::from_min_size(pos2(right - 8.0 - (label_w + 42.0), mid - 15.0), vec2(label_w + 42.0, 30.0));
    let btn_resp = ui.interact(btn, egui::Id::new("home_new_project"), Sense::click());
    if btn_resp.clicked() { *action = HomeAction::AddProject; }

    // Search (only once there's something to search through)
    if project_count > 3 {
        let search = Rect::from_min_size(pos2(btn.min.x - 12.0 - 200.0, mid - 15.0), vec2(200.0, 30.0));
        ui.painter().rect_filled(search, 4.0, RAISED);
        ui.painter().rect_stroke(search, 4.0, Stroke::new(1.0_f32, LINE));
        let mut sui = ui.child_ui(search.shrink2(vec2(10.0, 4.0)), egui::Layout::left_to_right(egui::Align::Center), None);
        sui.style_mut().visuals.extreme_bg_color = RAISED;
        sui.add(egui::TextEdit::singleline(&mut state.search_query)
            .frame(false)
            .hint_text("Search projects")
            .font(FontId::proportional(13.0))
            .text_color(TX1)
            .desired_width(search.width() - 36.0));
        icons::icon_search(ui.painter(), pos2(search.max.x - 15.0, mid), 12.0, TX3);
    }

    let p = ui.painter().clone();

    // Wordmark — same letter-spaced TRACE as the project view
    let wm = spaced_galley(&p, "TRACE", semibold(13.0), TX1, 2.6);
    let wm_w = wm.size().x;
    p.galley(pos2(rect.min.x + PAGE_PAD, mid - wm.size().y / 2.0), wm, TX1);
    let sep_x = rect.min.x + PAGE_PAD + wm_w + 16.0;
    p.line_segment([pos2(sep_x, mid - 9.0), pos2(sep_x, mid + 9.0)], Stroke::new(1.0_f32, LINE_HI));

    let mut parts = vec![plural(totals.nodes, "node"), plural(totals.agents, "agent")];
    if totals.live > 0 { parts.push(format!("{} live", totals.live)); }
    p.text(pos2(sep_x + 16.0, mid), egui::Align2::LEFT_CENTER, parts.join("  ·  "), FontId::proportional(12.5), TX3);

    let hov = ui.ctx().animate_bool_with_time(btn_resp.id.with("h"), btn_resp.hovered(), 0.12);
    let press = ui.ctx().animate_bool_with_time(btn_resp.id.with("p"), btn_resp.is_pointer_button_down_on(), 0.07);
    outline_button(&p, btn, "New project", true, hov, press);
}

// ── Grid ──────────────────────────────────────────────────────────────────────

fn paint_grid(ui: &mut egui::Ui, body: Rect, projects: &[ProjectEntry], active: &HashSet<String>,
              state: &mut HomeState, anim_time: f32, action: &mut HomeAction) {
    let q = state.search_query.trim().to_lowercase();
    let shown: Vec<&ProjectEntry> = projects.iter()
        .filter(|p| p.parent.is_none())
        .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q) || p.path.to_lowercase().contains(&q))
        .collect();

    let content_w = (body.width() - PAGE_PAD * 2.0).min(MAX_CONTENT_W);
    let x0 = body.min.x + (body.width() - content_w) / 2.0;
    let cols = (((content_w + GAP) / (MIN_CARD_W + GAP)).floor() as usize).clamp(1, 4);
    let card_w = (content_w - (cols - 1) as f32 * GAP) / cols as f32;

    egui::ScrollArea::vertical()
        .id_source("home_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            let top = ui.cursor().min.y + 28.0;
            let heading = if q.is_empty() { format!("PROJECTS  ·  {}", shown.len()) }
                          else { format!("RESULTS  ·  {}", shown.len()) };
            spaced_text(ui.painter(), pos2(x0, top), &heading, semibold(11.0), TX3, 1.4);
            let grid_y = top + 28.0;

            if shown.is_empty() {
                ui.painter().text(pos2(x0, grid_y + 8.0), egui::Align2::LEFT_TOP,
                    format!("No project matches \u{201c}{}\u{201d}.", state.search_query.trim()),
                    FontId::proportional(14.0), TX3);
            }

            for (i, proj) in shown.iter().enumerate() {
                let (col, row) = (i % cols, i / cols);
                let rect = Rect::from_min_size(
                    pos2(x0 + col as f32 * (card_w + GAP), grid_y + row as f32 * (CARD_H + GAP)),
                    vec2(card_w, CARD_H));
                let resp = ui.interact(rect, egui::Id::new(("proj_card", &proj.graph)), Sense::click());

                let prev = state.hover_t.get(&proj.graph).copied().unwrap_or(0.0);
                let target = if resp.hovered() { 1.0 } else { 0.0 };
                let ht = prev + (target - prev) * 0.2;
                if (ht - target).abs() > 0.003 { ui.ctx().request_repaint(); }
                state.hover_t.insert(proj.graph.clone(), ht);
                let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);

                let highlighted = state.menu_proj.as_ref().map(|(g, _)| g == &proj.graph).unwrap_or(false)
                    || state.detail_proj.as_deref() == Some(proj.graph.as_str());
                paint_card(ui.painter(), rect, proj, state.snapshots.get(&proj.graph),
                    active.contains(&proj.graph), ht.max(if highlighted { 1.0 } else { 0.0 }), press, anim_time);

                if resp.clicked() { *action = HomeAction::OpenProject(proj.graph.clone()); }
                if resp.secondary_clicked() {
                    let at = ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or(rect.center());
                    state.menu_proj = Some((proj.graph.clone(), at));
                    state.menu_open_t = 0.0;
                    state.menu_skip_close = true;
                }
            }

            // "Add a project" ghost card closes the grid (not while searching)
            let slots = if q.is_empty() { shown.len() + 1 } else { shown.len() };
            if q.is_empty() {
                let i = shown.len();
                let rect = Rect::from_min_size(
                    pos2(x0 + (i % cols) as f32 * (card_w + GAP), grid_y + (i / cols) as f32 * (CARD_H + GAP)),
                    vec2(card_w, CARD_H));
                let resp = ui.interact(rect, egui::Id::new("add_card"), Sense::click());
                let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
                paint_add_card(ui.painter(), rect, hov, press);
                if resp.clicked() { *action = HomeAction::AddProject; }
            }

            let rows = slots.div_ceil(cols).max(1);
            let used = grid_y + rows as f32 * (CARD_H + GAP) + 40.0 - ui.cursor().min.y;
            ui.allocate_space(vec2(body.width(), used.max(0.0)));
        });
}

fn paint_card(p: &Painter, rect: Rect, proj: &ProjectEntry, snap: Option<&CardSnapshot>,
              live: bool, hover_t: f32, press: f32, anim_time: f32) {
    let r = rect.expand(press * 2.0);
    let g = snap.and_then(|s| s.graph.as_ref());
    let safeguards = g.map(graph::safeguard_count).unwrap_or(0);

    p.rect_filled(r, CARD_R, lerp_color(RAISED, HOVER, hover_t));

    // Banner: black stage with the graph miniature (white / red, like the canvas)
    let banner = Rect::from_min_size(r.min, vec2(r.width(), BANNER_H));
    p.rect_filled(banner, Rounding { nw: CARD_R, ne: CARD_R, sw: 0.0, se: 0.0 }, CANVAS);
    match snap.and_then(|s| s.preview.as_ref()) {
        Some(pv) => paint_preview(p, banner.shrink2(vec2(18.0, 16.0)), pv, hover_t, anim_time),
        None => paint_skeleton(p, banner, anim_time),
    }
    p.line_segment([pos2(r.min.x, banner.max.y), pos2(r.max.x, banner.max.y)], Stroke::new(1.0_f32, LINE));
    p.rect_stroke(r, CARD_R, Stroke::new(1.0_f32, lerp_color(LINE, LINE_HI, hover_t)));

    let x = r.min.x + 16.0;
    let text_w = r.width() - 32.0;

    // Name row: name, live dot, safeguard badge on the right
    let name_y = banner.max.y + 26.0;
    let badge_left = if safeguards > 0 {
        badge(p, r.max.x - 16.0, name_y, &plural(safeguards, "safeguard"))
    } else { r.max.x - 16.0 };
    let name_room = badge_left - x - if live { 26.0 } else { 8.0 };
    let name = elide(p, &proj.name, semibold(15.0), name_room);
    let name_gal = p.layout_no_wrap(name, semibold(15.0), TX1);
    let name_w = name_gal.size().x;
    p.galley(pos2(x, name_y - name_gal.size().y / 2.0), name_gal, TX1);
    if live { live_dot(p, pos2(x + name_w + 12.0, name_y), anim_time); }

    // Description, or the path when there isn't one
    let (sub, sub_col) = match proj.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => (d.to_string(), TX2),
        None => (tilde(&proj.path), TX3),
    };
    p.text(pos2(x, name_y + 14.0), egui::Align2::LEFT_TOP,
        elide(p, &sub, FontId::proportional(12.5), text_w), FontId::proportional(12.5), sub_col);

    // Latest activity
    let latest = g.and_then(|g| g.nodes.values()
        .filter(|n| !n.id.starts_with("root_"))
        .max_by(|a, b| a.timestamp.cmp(&b.timestamp)));
    let (line, col) = match latest {
        Some(n) => (format!("{}: {}", n.created_by, n.summary), TX2),
        None => ("No activity yet".to_string(), TX4),
    };
    p.text(pos2(x, name_y + 38.0), egui::Align2::LEFT_TOP,
        elide(p, &line, FontId::proportional(12.5), text_w), FontId::proportional(12.5), col);

    // Footer
    let cy = r.max.y - 20.0;
    if let Some(g) = g {
        let nodes = g.nodes.keys().filter(|id| !id.starts_with("root_")).count();
        p.text(pos2(x, cy), egui::Align2::LEFT_CENTER,
            format!("{}  ·  {}", plural(nodes, "node"), plural(g.meta.claudes.len(), "agent")),
            FontId::proportional(12.0), TX3);
    }
    p.text(pos2(r.max.x - 16.0, cy), egui::Align2::RIGHT_CENTER,
        crate::time_ago(&proj.last_active), FontId::proportional(12.0), TX4);
}

/// Softly pulsing white dot: the project has an agent connected right now.
fn live_dot(p: &Painter, c: Pos2, anim_time: f32) {
    let pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 0.9).sin();
    p.circle_filled(c, 3.5 + pulse * 3.5, Color32::from_white_alpha((28.0 * (1.0 - pulse)) as u8 + 6));
    p.circle_filled(c, 3.5, TX1);
}

/// Bordered button. `primary` fills white with black text on hover.
fn outline_button(p: &Painter, rect: Rect, label: &str, plus: bool, hov: f32, press: f32) {
    let r = rect.expand(press * 1.5);
    let fill = Color32::from_white_alpha((hov * 255.0) as u8);
    let fg = lerp_color(TX1, Color32::BLACK, hov);
    p.rect_filled(r, 5.0, fill);
    p.rect_stroke(r, 5.0, Stroke::new(1.0_f32, lerp_color(LINE_HI, TX1, hov)));
    let gal = p.layout_no_wrap(label.to_string(), semibold(13.0), fg);
    let total = gal.size().x + if plus { 18.0 } else { 0.0 };
    let x0 = r.center().x - total / 2.0;
    if plus { icons::icon_plus(p, pos2(x0 + 5.0, r.center().y), 10.0, fg); }
    p.galley(pos2(x0 + if plus { 18.0 } else { 0.0 }, r.center().y - gal.size().y / 2.0), gal, fg);
}

/// Primary action: white fill, black text.
fn solid_button(p: &Painter, rect: Rect, label: &str, hov: f32, press: f32) {
    let r = rect.expand(press * 1.5);
    p.rect_filled(r, 5.0, lerp_color(TX1, Color32::from_gray(0xd4), hov));
    p.text(r.center(), egui::Align2::CENTER_CENTER, label, semibold(13.5), Color32::BLACK);
}

fn paint_add_card(p: &Painter, rect: Rect, hov: f32, press: f32) {
    let r = rect.expand(press * 2.0);
    let border = lerp_color(LINE_HI, TX3, hov);
    let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
    p.extend(egui::Shape::dashed_line(&c, Stroke::new(1.0_f32, border), 6.0, 5.0));
    if hov > 0.01 {
        p.rect_filled(r, CARD_R, Color32::from_white_alpha((hov * 5.0) as u8));
    }
    let center = pos2(r.center().x, r.center().y - 22.0);
    p.circle_stroke(center, 22.0 + press * 2.0, Stroke::new(1.0_f32, lerp_color(LINE_HI, TX2, hov)));
    icons::icon_plus(p, center, 14.0, lerp_color(TX3, TX1, hov));
    p.text(pos2(center.x, center.y + 40.0), egui::Align2::CENTER_CENTER, "Add a project",
        semibold(14.0), lerp_color(TX2, TX1, hov));
    p.text(pos2(center.x, center.y + 60.0), egui::Align2::CENTER_CENTER, "Or drop a folder anywhere here",
        FontId::proportional(12.0), TX4);
}

fn paint_preview(p: &Painter, area: Rect, pv: &Preview, hover_t: f32, anim_time: f32) {
    if pv.pts.is_empty() { return; }
    let b = pv.bounds;
    let scale = (area.width() / b.width().max(1.0)).min(area.height() / b.height().max(1.0)).min(2.5);
    let off = area.center() - b.center().to_vec2() * scale;
    let map = |q: Pos2| pos2(off.x + q.x * scale, off.y + q.y * scale);

    for &(a, c) in &pv.edges {
        p.line_segment([map(pv.pts[a].0), map(pv.pts[c].0)],
            Stroke::new(0.6_f32, Color32::from_white_alpha(12 + (hover_t * 8.0) as u8)));
    }
    let node_a = 150 + (hover_t * 60.0) as u8;
    for &(q, kind) in &pv.pts {
        let s = map(q);
        match kind {
            Dot::Agent => {
                p.circle_stroke(s, 3.0, Stroke::new(1.0_f32, Color32::from_white_alpha(170)));
                p.circle_filled(s, 1.2, Color32::from_white_alpha(220));
            }
            Dot::Node => { p.circle_filled(s, 1.7, Color32::from_white_alpha(node_a)); }
            Dot::Safeguard => {
                let pulse = 0.5 + 0.5 * (anim_time * std::f32::consts::PI * 1.2).sin();
                p.circle_filled(s, 5.0, Color32::from_rgba_unmultiplied(0xf8, 0x71, 0x71, (pulse * 50.0) as u8));
                p.circle_filled(s, 2.4, Color32::from_rgb(0xf8, 0x71, 0x71));
            }
        }
    }
}

fn paint_skeleton(p: &Painter, rect: Rect, anim_time: f32) {
    let pulse = 0.2 + 0.12 * (anim_time * std::f32::consts::PI * 0.6).sin();
    for (rx, ry) in [(0.30_f32, 0.35_f32), (0.52, 0.28), (0.70, 0.48), (0.42, 0.66), (0.62, 0.70), (0.50, 0.48)] {
        p.circle_filled(pos2(rect.min.x + rx * rect.width(), rect.min.y + ry * rect.height()),
            2.0, Color32::from_gray((pulse * 90.0) as u8));
    }
}

/// Red outlined safeguard badge ending at `right`, vertically centred on `cy`; returns its left edge.
fn badge(p: &Painter, right: f32, cy: f32, text: &str) -> f32 {
    let gal = p.layout_no_wrap(text.to_string(), semibold(11.0), RED);
    let w = gal.size().x + 30.0;
    let r = Rect::from_min_size(pos2(right - w, cy - 10.0), vec2(w, 20.0));
    p.rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 14));
    p.rect_stroke(r, 4.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 150)));
    icons::icon_warning(p, pos2(r.min.x + 12.0, cy), 10.0, RED);
    p.galley(pos2(r.min.x + 22.0, cy - gal.size().y / 2.0), gal, RED);
    r.min.x
}

// ── Empty state + add-project modal ───────────────────────────────────────────

fn paint_empty_state(ui: &mut egui::Ui, body: Rect, state: &mut HomeState) {
    let c = body.center() - vec2(0.0, 40.0);
    let p = ui.painter().clone();
    p.circle_filled(pos2(c.x, c.y - 70.0), 44.0, RAISED);
    icons::icon_hexagon(&p, pos2(c.x, c.y - 70.0), 36.0, TX3);
    p.text(pos2(c.x, c.y), egui::Align2::CENTER_CENTER, "No projects yet", semibold(20.0), TX1);
    let body_text = p.layout("Trace lists a project once it has a graph. Run this in the folder you want to track:".into(),
        FontId::proportional(14.0), TX3, 380.0);
    let bh = body_text.size().y;
    p.galley(pos2(c.x - body_text.size().x / 2.0, c.y + 22.0), body_text, TX3);
    let cmd = Rect::from_center_size(pos2(c.x, c.y + 22.0 + bh + 34.0), vec2(440.0, 44.0));
    command_box(ui, cmd, state);
    p.text(pos2(c.x, cmd.max.y + 18.0), egui::Align2::CENTER_TOP,
        "It appears here within a few seconds.", FontId::proportional(12.5), TX4);
}

fn paint_add_modal(ui: &mut egui::Ui, state: &mut HomeState) {
    if !state.add_open { return; }
    let ctx = ui.ctx().clone();
    state.add_open_t += (1.0 - state.add_open_t) * 0.22;
    if state.add_open_t < 0.995 { ctx.request_repaint(); }
    let t = state.add_open_t;
    let et = 1.0 - (1.0 - t).powi(3);
    let vp = ctx.screen_rect();
    let size = vec2(480.0, 268.0) * (0.94 + 0.06 * et);
    let modal = Rect::from_center_size(vp.center(), size);
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));

    egui::Area::new(egui::Id::new("add_project_modal"))
        .fixed_pos(vp.min)
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            let backdrop = ui.allocate_rect(vp, Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(vp, 0.0, Color32::from_black_alpha((170.0 * et) as u8));
            ui.multiply_opacity(et);
            p.add(egui::epaint::Shadow { offset: vec2(0.0, 8.0), blur: 32.0, spread: 0.0,
                color: Color32::from_black_alpha(120) }.as_shape(modal, 8.0));
            let modal_resp = ui.interact(modal, egui::Id::new("add_modal_body"), Sense::click());
            p.rect_filled(modal, 8.0, RAISED);
            if backdrop.clicked() && !modal_resp.hovered() { close = true; }

            p.text(pos2(modal.center().x, modal.min.y + 32.0), egui::Align2::CENTER_TOP,
                "Add a project", semibold(22.0), TX1);
            let body = p.layout("Projects are created from the terminal. Run this inside the folder you want Trace to track:".into(),
                FontId::proportional(14.0), TX3, modal.width() - 64.0);
            let body_h = body.size().y;
            p.galley(pos2(modal.center().x - body.size().x / 2.0, modal.min.y + 72.0), body, TX3);
            let cmd = Rect::from_center_size(pos2(modal.center().x, modal.min.y + 72.0 + body_h + 42.0),
                vec2(modal.width() - 48.0, 44.0));
            command_box(ui, cmd, state);
            p.text(pos2(modal.center().x, cmd.max.y + 18.0), egui::Align2::CENTER_TOP,
                "The project appears here within a few seconds.", FontId::proportional(12.5), TX4);

            let x_rect = Rect::from_center_size(pos2(modal.max.x - 24.0, modal.min.y + 24.0), vec2(28.0, 28.0));
            let xr = ui.interact(x_rect, egui::Id::new("add_modal_close"), Sense::click());
            icons::icon_x(&p, x_rect.center(), 12.0, if xr.hovered() { TX1 } else { TX3 });
            if xr.clicked() { close = true; }
        });

    if close { state.add_open = false; }
}

fn command_box(ui: &mut egui::Ui, rect: Rect, state: &mut HomeState) {
    let p = ui.painter().clone();
    p.rect_filled(rect, 6.0, ACTIVE);
    let font = FontId::monospace(13.0);
    p.text(pos2(rect.min.x + 14.0, rect.center().y), egui::Align2::LEFT_CENTER,
        elide(&p, INIT_CMD, font.clone(), rect.width() - 100.0), font, TX1);

    let btn = Rect::from_min_size(pos2(rect.max.x - 72.0, rect.center().y - 14.0), vec2(64.0, 28.0));
    let resp = ui.interact(btn, egui::Id::new(("copy_cmd", rect.min.x as i32, rect.min.y as i32)), Sense::click());
    let now = ui.ctx().input(|i| i.time);
    if resp.clicked() {
        ui.ctx().output_mut(|o| o.copied_text = INIT_CMD.to_string());
        state.copied_at = Some(now);
    }
    let copied = state.copied_at.map(|t| now - t < 1.6).unwrap_or(false);
    if copied { ui.ctx().request_repaint(); }
    let hov = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.1);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    outline_button(&p, btn, if copied { "Copied" } else { "Copy" }, false, if copied { 1.0 } else { hov }, press);
}

// ── Context menu ──────────────────────────────────────────────────────────────

fn paint_context_menu(ui: &mut egui::Ui, state: &mut HomeState, action: &mut HomeAction) {
    let Some((graph_path, at)) = state.menu_proj.clone() else { return };
    let ctx = ui.ctx().clone();
    state.menu_open_t = (state.menu_open_t + (1.0 - state.menu_open_t) * 0.3).min(1.0);
    if state.menu_open_t < 0.999 { ctx.request_repaint(); }
    let et = 1.0 - (1.0 - state.menu_open_t).powi(3);

    let (w, item_h) = (200.0_f32, 32.0_f32);
    let h = item_h * 3.0 + 8.0 + 9.0;
    let vp = ctx.screen_rect();
    let origin = pos2(at.x.min(vp.max.x - w - 8.0), at.y.min(vp.max.y - h - 8.0));
    let full = Rect::from_min_size(origin, vec2(w, h));
    let visual = Rect::from_min_size(origin + vec2(0.0, (1.0 - et) * -6.0), vec2(w, h));

    let mut close = false;
    let area = egui::Area::new(egui::Id::new("proj_ctx_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .show(&ctx, |ui| {
            ui.set_min_size(full.size());
            ui.multiply_opacity(et);
            let p = ui.painter().clone();
            p.add(egui::epaint::Shadow { offset: vec2(0.0, 8.0), blur: 16.0, spread: 0.0,
                color: Color32::from_black_alpha(110) }.as_shape(visual, 6.0));
            p.rect_filled(visual, 6.0, RAISED);
            p.rect_stroke(visual, 6.0, Stroke::new(1.0_f32, LINE_HI));

            let mut y = visual.min.y + 4.0;
            let items: [(&str, bool); 3] = [("Open project", false), ("Project details", false), ("Remove from list", true)];
            for (i, (label, danger)) in items.iter().enumerate() {
                if i == 2 {
                    p.line_segment([pos2(visual.min.x + 10.0, y + 4.0), pos2(visual.max.x - 10.0, y + 4.0)],
                        Stroke::new(1.0_f32, LINE));
                    y += 9.0;
                }
                let row = Rect::from_min_size(pos2(visual.min.x + 6.0, y), vec2(w - 12.0, item_h));
                let resp = ui.interact(row, egui::Id::new(("ctx_item", i)),
                    if et > 0.6 { Sense::click() } else { Sense::hover() });
                let hov = resp.hovered();
                if hov {
                    p.rect_filled(row, 4.0, if *danger { Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 26) } else { ACTIVE });
                }
                let col = if *danger { RED } else if hov { TX1 } else { TX2 };
                p.text(pos2(row.min.x + 10.0, row.center().y), egui::Align2::LEFT_CENTER, *label,
                    FontId::proportional(14.0), col);
                if resp.clicked() {
                    match i {
                        0 => *action = HomeAction::OpenProject(graph_path.clone()),
                        1 => { state.detail_proj = Some(graph_path.clone()); state.detail_open_t = 0.0; }
                        _ => *action = HomeAction::DeleteProject(graph_path.clone()),
                    }
                    close = true;
                }
                y += item_h;
            }
        });

    if state.menu_skip_close {
        state.menu_skip_close = false;
    } else {
        let clicked_outside = ctx.input(|i| i.pointer.any_click()
            && i.pointer.interact_pos().map(|p| !area.response.rect.contains(p)).unwrap_or(true));
        if clicked_outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { close = true; }
    }
    if close { state.menu_proj = None; state.menu_open_t = 0.0; }
}

// ── Detail panel (right slide-in) ─────────────────────────────────────────────

fn paint_detail_panel(ui: &mut egui::Ui, projects: &[ProjectEntry], active: &HashSet<String>,
                      state: &mut HomeState, action: &mut HomeAction) {
    let Some(gp) = state.detail_proj.clone() else { return };
    let ctx = ui.ctx().clone();
    state.detail_open_t = (state.detail_open_t + (1.0 - state.detail_open_t) * 0.22).min(1.0);
    if state.detail_open_t < 0.999 { ctx.request_repaint(); }
    let et = 1.0 - (1.0 - state.detail_open_t).powi(3);

    let vp = ctx.screen_rect();
    let panel_w = 420.0_f32.min(vp.width());
    let px = vp.max.x - panel_w * et;
    let panel = Rect::from_min_max(pos2(px, vp.min.y), vp.max);
    let pad = 28.0;

    let entry = projects.iter().find(|p| p.graph == gp);
    let g = state.snapshots.get(&gp).and_then(|s| s.graph.as_ref());
    let nodes = g.map(|g| g.nodes.keys().filter(|id| !id.starts_with("root_")).count()).unwrap_or(0);
    let agents: Vec<(String, usize)> = g.map(|g| g.meta.claudes.iter().map(|a| {
        (a.clone(), g.nodes.values().filter(|n| &n.created_by == a && !n.id.starts_with("root_")).count())
    }).collect()).unwrap_or_default();
    let mut recent: Vec<&graph::Node> = g.map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).collect())
        .unwrap_or_default();
    recent.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    recent.truncate(5);

    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut open = false;
    let mut remove = false;

    egui::Area::new(egui::Id::new("proj_detail_panel"))
        .order(egui::Order::Foreground)
        .fixed_pos(vp.min)
        .show(&ctx, |ui| {
            let backdrop = ui.allocate_rect(Rect::from_min_max(vp.min, pos2(px, vp.max.y)), Sense::click());
            if backdrop.clicked() { close = true; }
            let p = ui.painter().clone();
            p.rect_filled(Rect::from_min_max(vp.min, pos2(px, vp.max.y)), 0.0, Color32::from_black_alpha((140.0 * et) as u8));
            ui.interact(panel, egui::Id::new("detail_body"), Sense::click());
            p.rect_filled(panel, 0.0, RAISED);
            p.line_segment([panel.left_top(), panel.left_bottom()], Stroke::new(1.0_f32, LINE));

            let x_rect = Rect::from_center_size(pos2(panel.max.x - 28.0, panel.min.y + 30.0), vec2(28.0, 28.0));
            let xr = ui.interact(x_rect, egui::Id::new("detail_close"), Sense::click());
            icons::icon_x(&p, x_rect.center(), 12.0, if xr.hovered() { TX1 } else { TX3 });
            if xr.clicked() { close = true; }

            let x = px + pad;
            let inner_w = panel_w - pad * 2.0;
            let mut y = vp.min.y + 64.0;
            if let Some(e) = entry {
                p.text(pos2(x, y), egui::Align2::LEFT_TOP, elide(&p, &e.name, semibold(22.0), inner_w), semibold(22.0), TX1);
                y += 32.0;
                p.text(pos2(x, y), egui::Align2::LEFT_TOP, elide(&p, &tilde(&e.path), FontId::proportional(13.0), inner_w),
                    FontId::proportional(13.0), TX3);
                y += 26.0;
                if active.contains(&gp) {
                    live_dot(&p, pos2(x + 4.0, y + 8.0), ctx.input(|i| i.time) as f32);
                    p.text(pos2(x + 16.0, y + 8.0), egui::Align2::LEFT_CENTER, "Agent connected now",
                        FontId::proportional(12.5), TX2);
                    ctx.request_repaint();
                    y += 26.0;
                }
            }
            y += 8.0;
            p.line_segment([pos2(x, y), pos2(x + inner_w, y)], Stroke::new(1.0_f32, LINE));
            y += 20.0;

            let last = entry.map(|e| crate::time_ago(&e.last_active)).unwrap_or_default();
            let stat_w = inner_w / 3.0;
            for (i, (v, l)) in [(nodes.to_string(), "nodes"), (agents.len().to_string(), "agents"), (last, "last active")].iter().enumerate() {
                let sx = x + i as f32 * stat_w;
                p.text(pos2(sx, y), egui::Align2::LEFT_TOP, v, semibold(18.0), TX1);
                p.text(pos2(sx, y + 26.0), egui::Align2::LEFT_TOP, *l, FontId::proportional(12.0), TX3);
            }
            y += 64.0;

            let btn = Rect::from_min_size(pos2(x, y), vec2(inner_w, 40.0));
            let br = ui.interact(btn, egui::Id::new("detail_open"), Sense::click());
            let bh = ctx.animate_bool_with_time(br.id.with("h"), br.hovered(), 0.1);
            let bp = ctx.animate_bool_with_time(br.id.with("p"), br.is_pointer_button_down_on(), 0.07);
            solid_button(&p, btn, "Open project", bh, bp);
            if br.clicked() { open = true; }
            y += 64.0;

            let section = |p: &Painter, y: f32, t: &str| spaced_text(p, pos2(x, y), t, semibold(11.0), TX3, 1.4);
            if !agents.is_empty() {
                section(&p, y, &format!("AGENTS  ·  {}", agents.len()));
                y += 26.0;
                for (name, cnt) in agents.iter().take(5) {
                    p.circle_stroke(pos2(x + 5.0, y + 14.0), 4.0, Stroke::new(1.0_f32, TX3));
                    p.text(pos2(x + 20.0, y + 14.0), egui::Align2::LEFT_CENTER,
                        elide(&p, name, FontId::proportional(14.0), inner_w - 120.0), FontId::proportional(14.0), TX2);
                    p.text(pos2(x + inner_w, y + 14.0), egui::Align2::RIGHT_CENTER,
                        plural(*cnt, "node"), FontId::proportional(12.0), TX4);
                    y += 32.0;
                }
                if agents.len() > 5 {
                    p.text(pos2(x, y + 4.0), egui::Align2::LEFT_TOP, format!("and {} more", agents.len() - 5),
                        FontId::proportional(12.0), TX4);
                    y += 22.0;
                }
                y += 14.0;
            }
            if !recent.is_empty() {
                section(&p, y, "RECENT ACTIVITY");
                y += 26.0;
                for n in &recent {
                    let sg = graph::is_safeguard(n);
                    p.circle_filled(pos2(x + 4.0, y + 9.0), 3.0, if sg { RED } else { TX4 });
                    p.text(pos2(x + 16.0, y), egui::Align2::LEFT_TOP,
                        elide(&p, &n.summary, FontId::proportional(13.5), inner_w - 16.0), FontId::proportional(13.5), TX2);
                    p.text(pos2(x + 16.0, y + 19.0), egui::Align2::LEFT_TOP,
                        format!("{}  ·  {}", n.created_by, crate::time_ago(&n.timestamp)), FontId::proportional(12.0), TX4);
                    y += 42.0;
                }
            }

            let del = Rect::from_min_size(pos2(x, (y + 12.0).max(vp.max.y - 64.0)), vec2(inner_w, 36.0));
            let dr = ui.interact(del, egui::Id::new("detail_remove"), Sense::click());
            let dh = ctx.animate_bool_with_time(dr.id.with("h"), dr.hovered(), 0.1);
            p.rect_filled(del, 5.0, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), (dh * 30.0) as u8));
            p.rect_stroke(del, 5.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 90 + (dh * 120.0) as u8)));
            p.text(del.center(), egui::Align2::CENTER_CENTER, "Remove from list", FontId::proportional(13.5), RED);
            if dr.clicked() { remove = true; }
        });

    if open { *action = HomeAction::OpenProject(gp.clone()); close = true; }
    if remove { *action = HomeAction::DeleteProject(gp.clone()); close = true; }
    if close { state.detail_proj = None; state.detail_open_t = 0.0; }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn plural(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && path.starts_with(&h) => format!("~{}", &path[h.len()..]),
        _ => path.to_string(),
    }
}

/// Truncate with an ellipsis so the text fits `max_w` at the given font.
fn elide(p: &Painter, text: &str, font: FontId, max_w: f32) -> String {
    let fits = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x <= max_w;
    if fits(text) { return text.to_string(); }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let cand: String = chars[..mid].iter().collect::<String>() + "…";
        if fits(&cand) { lo = mid } else { hi = mid - 1 }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
}

fn spaced_galley(p: &Painter, text: &str, font: FontId, color: Color32, spacing: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    p.layout_job(job)
}

fn spaced_text(p: &Painter, pos: Pos2, text: &str, font: FontId, color: Color32, spacing: f32) {
    p.galley(pos, spaced_galley(p, text, font, color, spacing), color);
}



