use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Color32, FontId, Painter, Pos2, Rect, Rounding, Sense, Stroke};

use crate::design::{
    lerp_color, semibold, ACTIVE, BG, CANVAS, HOVER, LINE, LINE_HI, RAISED, RED, TX1, TX2, TX3, TX4,
};
use crate::add_project::{self as ap, FolderCheck};
use crate::{graph, icons, ProjectEntry, GEAR_SLOT_W};

const TOPBAR_H: f32 = 48.0;
const PAGE_PAD: f32 = 32.0;
const MAX_CONTENT_W: f32 = 1240.0;
const MIN_CARD_W: f32 = 280.0;
const CARD_H: f32 = 252.0;
const GAP: f32 = 16.0;
const BANNER_H: f32 = 120.0;
const CARD_R: f32 = 6.0;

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
    pub form:            AddForm,
    /// Debug screenshots only: show the drop overlay without a real drag.
    pub dev_drop:        bool,
}

/// The "Add a project" form. Survives close/reopen until a project is created.
pub struct AddForm {
    pub folder:       String,
    pub name:         String,
    name_touched:     bool,
    pub description:  String,
    pub parent:       Option<String>,
    pub claude_rules: bool,
    error:            Option<String>,
    picker:           Option<mpsc::Receiver<Option<PathBuf>>>,
    check:            Option<(String, FolderCheck, f64)>,
    copied_at:        Option<f64>,
}

impl Default for AddForm {
    fn default() -> Self {
        Self { folder: String::new(), name: String::new(), name_touched: false, description: String::new(),
               parent: None, claude_rules: true, error: None, picker: None, check: None, copied_at: None }
    }
}

impl AddForm {
    fn set_folder(&mut self, folder: &Path) {
        // The path goes into projects.json and a `trace init` run; a lossy copy (with U+FFFD
        // in place of bytes) would name a different folder (LOSSYSTR-002).
        let Some(folder) = folder.to_str() else {
            self.folder.clear();
            self.error = Some("That folder's name isn't valid text. Rename it, or choose another folder.".into());
            return;
        };
        self.folder = folder.to_string();
        self.folder_changed();
    }
    fn folder_changed(&mut self) {
        self.error = None;
        if !self.name_touched { self.name = ap::default_name(&ap::expand_tilde(&self.folder)); }
    }
    /// Filesystem check, cached per folder string and refreshed every second.
    fn folder_check(&mut self, projects: &[ProjectEntry], now: f64) -> FolderCheck {
        match &self.check {
            Some((f, c, t)) if *f == self.folder && now - t < 1.0 => c.clone(),
            _ => {
                let c = ap::check_folder(&self.folder, projects);
                self.check = Some((self.folder.clone(), c.clone(), now));
                c
            }
        }
    }
}

impl HomeState {
    /// Open the add form, optionally pre-filled with a folder (drag-and-drop, Browse).
    pub fn open_add(&mut self, folder: Option<PathBuf>) {
        if !self.add_open { self.add_open_t = 0.0; }
        self.add_open = true;
        if let Some(f) = folder { self.form.set_folder(&f); }
    }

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
    /// A project was just created/registered; payload is its graph path.
    Created(String),
    DeleteProject(String),
}

/// What the add form needs from the app.
pub struct AddEnv<'a> {
    pub plan:      &'a str,
    pub trace_bin: &'a str,
}

struct Totals { nodes: usize, agents: usize, live: usize }

// ── Home screen ───────────────────────────────────────────────────────────────

pub fn paint_home(
    ui: &mut egui::Ui,
    projects: &[ProjectEntry],
    active_projects: &HashSet<String>,
    state: &mut HomeState,
    anim_time: f32,
    env: &AddEnv,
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
        paint_empty_state(&mut bui, body, &mut action);
    } else {
        paint_grid(&mut bui, body, projects, active_projects, state, anim_time, &mut action);
    }

    paint_context_menu(ui, state, &mut action);
    paint_detail_panel(ui, projects, active_projects, state, &mut action);
    if matches!(action, HomeAction::AddProject) { state.open_add(None); }
    paint_add_modal(ui, projects, state, env, &mut action);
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

// Drawing needs the card, its data and three animation values; a struct would only rename them.
#[allow(clippy::too_many_arguments)]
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

fn paint_empty_state(ui: &mut egui::Ui, body: Rect, action: &mut HomeAction) {
    let c = body.center() - vec2(0.0, 30.0);
    let p = ui.painter().clone();
    p.circle_stroke(pos2(c.x, c.y - 76.0), 34.0, Stroke::new(1.0_f32, LINE_HI));
    icons::icon_hexagon(&p, pos2(c.x, c.y - 76.0), 26.0, TX3);
    p.text(pos2(c.x, c.y - 14.0), egui::Align2::CENTER_CENTER, "No projects yet", semibold(19.0), TX1);
    p.text(pos2(c.x, c.y + 14.0), egui::Align2::CENTER_CENTER,
        "Point Trace at a folder and its agents' work shows up here.", FontId::proportional(13.5), TX3);
    let btn = Rect::from_center_size(pos2(c.x, c.y + 62.0), vec2(170.0, 38.0));
    let r = ui.interact(btn, egui::Id::new("empty_add"), Sense::click());
    let hov = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered(), 0.12);
    let press = ui.ctx().animate_bool_with_time(r.id.with("p"), r.is_pointer_button_down_on(), 0.07);
    solid_button(&p, btn, "Add a project", hov, press);
    if r.clicked() { *action = HomeAction::AddProject; }
    p.text(pos2(c.x, btn.max.y + 22.0), egui::Align2::CENTER_CENTER,
        "or drop a folder anywhere in this window", FontId::proportional(12.0), TX4);
}

fn paint_add_modal(ui: &mut egui::Ui, projects: &[ProjectEntry], state: &mut HomeState,
                   env: &AddEnv, action: &mut HomeAction) {
    if !state.add_open { return; }
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let f = &mut state.form;

    // Result of a Browse… dialog running on its own thread
    if let Some(rx) = &f.picker {
        match rx.try_recv() {
            Ok(Some(dir)) => { f.set_folder(&dir); f.picker = None; }
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => f.picker = None,
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(150)),
        }
    }

    state.add_open_t += (1.0 - state.add_open_t) * 0.22;
    if state.add_open_t < 0.995 { ctx.request_repaint(); }
    let et = 1.0 - (1.0 - state.add_open_t).powi(3);
    let vp = ctx.screen_rect();
    let size = vec2(560.0_f32.min(vp.width() - 32.0), 760.0_f32.min(vp.height() - 40.0));
    let modal = Rect::from_center_size(vp.center() + vec2(0.0, (1.0 - et) * 10.0), size);
    let popup_open = ctx.memory(|m| m.any_popup_open());
    let mut close = !popup_open && ctx.input(|i| i.key_pressed(egui::Key::Escape));

    let check = f.folder_check(projects, now);
    let blocked = ap::free_plan_blocks(env.plan, projects.len());
    let folder_ok = matches!(check, FolderCheck::Fresh | FolderCheck::HasGraph { .. });
    // `trace init` refuses a folder that already has a graph, so only fresh folders get a command.
    let can_copy = check == FolderCheck::Fresh && !f.name.trim().is_empty();
    let has_graph = matches!(check, FolderCheck::HasGraph { .. });
    let can_create = folder_ok && !f.name.trim().is_empty() && !blocked;
    let command = ap::init_command(&ap::expand_tilde(&f.folder).to_string_lossy(), &f.name);
    let mut create = false;

    egui::Area::new(egui::Id::new("add_project_modal"))
        .fixed_pos(vp.min)
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            let backdrop = ui.allocate_rect(vp, Sense::click());
            let p = ui.painter().clone();
            p.rect_filled(vp, 0.0, Color32::from_black_alpha((190.0 * et) as u8));
            ui.multiply_opacity(et);
            p.add(egui::epaint::Shadow { offset: vec2(0.0, 12.0), blur: 40.0, spread: 0.0,
                color: Color32::from_black_alpha(160) }.as_shape(modal, 8.0));
            let modal_resp = ui.interact(modal, egui::Id::new("add_modal_body"), Sense::click());
            p.rect_filled(modal, 8.0, RAISED);
            p.rect_stroke(modal, 8.0, Stroke::new(1.0_f32, LINE_HI));
            if backdrop.clicked() && !modal_resp.hovered() && !popup_open { close = true; }

            // Header
            let pad = 28.0;
            p.text(pos2(modal.min.x + pad, modal.min.y + 26.0), egui::Align2::LEFT_TOP,
                "Add a project", semibold(18.0), TX1);
            p.text(pos2(modal.min.x + pad, modal.min.y + 52.0), egui::Align2::LEFT_TOP,
                "Trace keeps the graph in a .trace folder inside it.", FontId::proportional(12.5), TX3);
            let x_rect = Rect::from_center_size(pos2(modal.max.x - 26.0, modal.min.y + 30.0), vec2(28.0, 28.0));
            let xr = ui.interact(x_rect, egui::Id::new("add_modal_close"), Sense::click());
            if xr.hovered() { p.rect_filled(x_rect, 4.0, ACTIVE); }
            icons::icon_x(&p, x_rect.center(), 11.0, if xr.hovered() { TX1 } else { TX3 });
            if xr.clicked() { close = true; }

            // Footer
            let foot = Rect::from_min_max(pos2(modal.min.x, modal.max.y - 68.0), modal.max);
            p.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0_f32, LINE));
            let create_btn = Rect::from_min_size(pos2(foot.max.x - pad - 140.0, foot.center().y - 18.0), vec2(140.0, 36.0));
            let copy_btn = Rect::from_min_size(pos2(create_btn.min.x - 12.0 - 136.0, create_btn.min.y), vec2(136.0, 36.0));
            let cr = ui.interact(create_btn, egui::Id::new("add_create"), if can_create { Sense::click() } else { Sense::hover() });
            let ch = ctx.animate_bool_with_time(cr.id.with("h"), cr.hovered() && can_create, 0.12);
            let cp = ctx.animate_bool_with_time(cr.id.with("p"), cr.is_pointer_button_down_on() && can_create, 0.07);
            if can_create { solid_button(&p, create_btn, "Create project", ch, cp); }
            else { disabled_button(&p, create_btn, "Create project"); }
            if cr.clicked() { create = true; }

            let copied = f.copied_at.map(|t| now - t < 1.6).unwrap_or(false);
            if copied { ctx.request_repaint(); }
            let kr = ui.interact(copy_btn, egui::Id::new("add_copy"), if can_copy { Sense::click() } else { Sense::hover() });
            let kh = ctx.animate_bool_with_time(kr.id.with("h"), kr.hovered() && can_copy, 0.12);
            let kp = ctx.animate_bool_with_time(kr.id.with("p"), kr.is_pointer_button_down_on() && can_copy, 0.07);
            if can_copy {
                outline_button(&p, copy_btn, if copied { "Copied" } else { "Copy command" }, false, if copied { 1.0 } else { kh }, kp);
            } else { disabled_button(&p, copy_btn, "Copy command"); }
            if kr.clicked() {
                ctx.output_mut(|o| o.copied_text = command.clone());
                f.copied_at = Some(now);
            }

            // Body (scrolls when the window is short)
            // Fields span exactly the footer's inset; the scrollbar lives in the right gutter.
            let body = Rect::from_min_max(pos2(modal.min.x + pad, modal.min.y + 88.0), pos2(modal.max.x - 10.0, foot.min.y));
            let mut bui = ui.child_ui(body, egui::Layout::top_down(egui::Align::Min), None);
            bui.set_clip_rect(body.expand2(vec2(4.0, 0.0)));
            style_form(&mut bui);
            let scroll_out = egui::ScrollArea::vertical()
                .id_source("add_form_scroll")
                .auto_shrink([false; 2])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(&mut bui, |ui| {
                    let w = modal.width() - pad * 2.0;
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing.y = 6.0;

                    if blocked {
                        notice(ui, w, ap::FREE_PLAN_MSG, Some(("See plans", "https://usetrace.dev/pricing")));
                        ui.add_space(14.0);
                    }

                    field_label(ui, "Folder", None);
                    ui.horizontal(|ui| {
                        let te = ui.add(egui::TextEdit::singleline(&mut f.folder)
                            .hint_text("/path/to/your/project")
                            .font(FontId::proportional(13.5))
                            .margin(vec2(10.0, 8.0))
                            .text_color(TX1)
                            .min_size(vec2(0.0, 34.0))
                            .desired_width(w - 112.0 - 20.0));
                        if te.changed() { f.folder_changed(); }
                        if !te.has_focus() && !f.folder.is_empty() {
                            let font = FontId::proportional(13.5);
                            // response rect is the text area; the frame extends by the margin
                            let inner = te.rect;
                            let full = ui.painter().layout_no_wrap(f.folder.clone(), font.clone(), TX1);
                            if full.size().x > inner.width() {
                                let chars: Vec<char> = f.folder.chars().collect();
                                let mut k = 0;
                                while k < chars.len() {
                                    let tail: String = std::iter::once('…').chain(chars[k..].iter().copied()).collect();
                                    if ui.painter().layout_no_wrap(tail, font.clone(), TX1).size().x <= inner.width() { break; }
                                    k += 1;
                                }
                                let tail: String = std::iter::once('…').chain(chars[k..].iter().copied()).collect();
                                ui.painter().rect_filled(te.rect.expand2(vec2(9.0, 7.0)), 4.0, BG);
                                ui.painter().text(pos2(inner.min.x, te.rect.center().y), egui::Align2::LEFT_CENTER, tail, font, TX1);
                            }
                        }
                        let (r, resp) = ui.allocate_exact_size(vec2(104.0, 34.0), Sense::click());
                        let h = ctx.animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                        let pr = ctx.animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
                        outline_button(ui.painter(), r, if f.picker.is_some() { "Choosing…" } else { "Browse…" }, false, h, pr);
                        if resp.clicked() && f.picker.is_none() {
                            let (tx, rx) = mpsc::channel();
                            let start = ap::expand_tilde(&f.folder);
                            let repaint = ctx.clone();
                            std::thread::spawn(move || {
                                let mut dlg = rfd::FileDialog::new().set_title("Choose a project folder");
                                if start.is_dir() { dlg = dlg.set_directory(&start); }
                                let _ = tx.send(dlg.pick_folder());
                                repaint.request_repaint();
                            });
                            f.picker = Some(rx);
                        }
                    });
                    let (msg, col) = match &check {
                        FolderCheck::Empty => ("Type a path, click Browse…, or drop a folder on the window.".to_string(), TX4),
                        FolderCheck::Missing => ("Folder doesn't exist".to_string(), RED),
                        FolderCheck::NotDir => ("That's a file, not a folder".to_string(), RED),
                        FolderCheck::AlreadyAdded => ("Already added".to_string(), RED),
                        FolderCheck::Fresh => ("A new graph will be created in .trace/".to_string(), TX3),
                        FolderCheck::HasGraph { nodes } => (format!("Graph exists, will be added without resetting ({})", plural(*nodes, "node")), TX2),
                    };
                    ui.label(egui::RichText::new(msg).font(FontId::proportional(12.0)).color(col));
                    if let FolderCheck::HasGraph { nodes } = check {
                        if nodes > ap::FREE_NODE_LIMIT && (env.plan.trim().is_empty() || env.plan.eq_ignore_ascii_case("free")) {
                            ui.label(egui::RichText::new(format!("Over the Free plan's {}-node limit", ap::FREE_NODE_LIMIT))
                                .font(FontId::proportional(12.0)).color(RED));
                        }
                    }
                    ui.add_space(6.0);

                    field_label(ui, "Name", None);
                    let te = ui.add(egui::TextEdit::singleline(&mut f.name)
                        .hint_text("my-project")
                        .font(FontId::proportional(13.5))
                        .margin(vec2(10.0, 8.0))
                        .text_color(TX1)
                        .min_size(vec2(0.0, 34.0))
                        .desired_width(w - 20.0));
                    if te.changed() { f.name_touched = !f.name.is_empty(); f.error = None; }
                    ui.add_space(6.0);

                    field_label(ui, "Description", Some("optional"));
                    ui.add(egui::TextEdit::singleline(&mut f.description)
                        .hint_text("What this project is")
                        .font(FontId::proportional(13.5))
                        .margin(vec2(10.0, 8.0))
                        .text_color(TX1)
                        .min_size(vec2(0.0, 34.0))
                        .desired_width(w - 20.0));
                    ui.add_space(6.0);

                    field_label(ui, "Parent project", Some("optional"));
                    let parent_name = f.parent.as_ref()
                        .and_then(|pp| projects.iter().find(|p| &p.path == pp).map(|p| p.name.clone()))
                        .unwrap_or_else(|| "None".to_string());
                    egui::ComboBox::from_id_source("add_parent")
                        .width(w)
                        .selected_text(egui::RichText::new(parent_name).font(FontId::proportional(13.5)).color(TX1))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut f.parent, None, "None");
                            for p in projects.iter().filter(|p| p.parent.is_none()) {
                                ui.selectable_value(&mut f.parent, Some(p.path.clone()), p.name.as_str());
                            }
                        });
                    ui.add_space(10.0);

                    checkbox_row(ui, &mut f.claude_rules, "Add Trace rules to this folder's CLAUDE.md",
                        "Agents working there will log what they do to this graph.", w);
                    ui.add_space(8.0);

                    field_label(ui, "Command", Some("run it yourself, or let Create project do it"));
                    let shown = if can_copy { command.clone() }
                        else if has_graph { "No command needed: this folder already has a graph. Create project adds it to your list.".to_string() }
                        else { "cd \"…\" && trace init --project \"…\"".to_string() };
                    let mut job = egui::text::LayoutJob::single_section(shown, egui::TextFormat {
                        font_id: if has_graph { FontId::proportional(12.5) } else { FontId::monospace(12.0) },
                        color: if can_copy { TX1 } else if has_graph { TX2 } else { TX4 }, ..Default::default() });
                    job.wrap = egui::text::TextWrapping { max_width: w - 24.0, max_rows: 4, break_anywhere: !has_graph, ..Default::default() };
                    let gal = ui.painter().layout_job(job);
                    let (cmd_rect, _) = ui.allocate_exact_size(vec2(w, gal.size().y + 22.0), Sense::hover());
                    let pp = ui.painter();
                    pp.rect_filled(cmd_rect, 5.0, BG);
                    pp.rect_stroke(cmd_rect, 5.0, Stroke::new(1.0_f32, LINE));
                    pp.galley(pos2(cmd_rect.min.x + 12.0, cmd_rect.min.y + 11.0), gal, TX1);

                    if let Some(err) = &f.error {
                        ui.add_space(12.0);
                        notice(ui, w, err, None);
                    }
                    ui.add_space(16.0);
                });
            // Fade the bottom edge while there is more to scroll, so nothing looks cut off.
            let hidden = scroll_out.content_size.y - scroll_out.state.offset.y - scroll_out.inner_rect.height();
            if hidden > 1.0 {
                let a = (hidden / 24.0).clamp(0.0, 1.0);
                let fade_h = 36.0;
                let r = Rect::from_min_max(pos2(modal.min.x + 1.0, foot.min.y - fade_h), pos2(modal.max.x - 16.0, foot.min.y));
                let mut mesh = egui::Mesh::default();
                let clear = Color32::from_rgba_unmultiplied(0x11, 0x11, 0x11, 0);
                let solid = Color32::from_rgba_unmultiplied(0x11, 0x11, 0x11, (a * 255.0) as u8);
                mesh.colored_vertex(r.left_top(), clear); mesh.colored_vertex(r.right_top(), clear);
                mesh.colored_vertex(r.right_bottom(), solid); mesh.colored_vertex(r.left_bottom(), solid);
                mesh.add_triangle(0, 1, 2); mesh.add_triangle(0, 2, 3);
                ui.painter().add(egui::Shape::mesh(mesh));
            }
        });

    if create {
        let req = ap::CreateRequest {
            folder: f.folder.clone(), name: f.name.clone(), description: f.description.clone(),
            parent: f.parent.clone(), claude_rules: f.claude_rules,
        };
        let bin = ap::find_trace_bin(env.trace_bin);
        match crate::registry_path().ok_or_else(|| "HOME isn't set, so the project can't be listed".to_string())
            .and_then(|reg| ap::create_project(&req, projects, env.plan, &bin, &reg)) {
            Ok(graph) => {
                *action = HomeAction::Created(graph);
                state.form = AddForm::default();
                close = true;
            }
            Err(e) => { f.error = Some(e); f.check = None; }
        }
    }
    if close { state.add_open = false; }
}

fn field_label(ui: &mut egui::Ui, label: &str, hint: Option<&str>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new(label).font(semibold(12.5)).color(TX2));
        if let Some(h) = hint { ui.label(egui::RichText::new(h).font(FontId::proportional(12.0)).color(TX4)); }
    });
}

fn checkbox_row(ui: &mut egui::Ui, on: &mut bool, label: &str, sub: &str, w: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 40.0), Sense::click());
    if resp.clicked() { *on = !*on; }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
    let p = ui.painter();
    let bx = Rect::from_center_size(pos2(rect.min.x + 9.0, rect.min.y + 10.0), vec2(18.0, 18.0) * (1.0 + press * 0.1));
    p.rect_filled(bx, 4.0, lerp_color(BG, TX1, t));
    p.rect_stroke(bx, 4.0, Stroke::new(1.0_f32, lerp_color(if resp.hovered() { TX3 } else { LINE_HI }, TX1, t)));
    if t > 0.05 {
        let c = bx.center();
        p.add(egui::Shape::line(vec![c + vec2(-4.5, 0.2), c + vec2(-1.2, 3.4), c + vec2(4.6, -3.4)],
            Stroke::new(2.0_f32, Color32::from_black_alpha((t * 255.0) as u8))));
    }
    p.text(pos2(rect.min.x + 30.0, rect.min.y + 10.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.5), TX1);
    p.text(pos2(rect.min.x + 30.0, rect.min.y + 30.0), egui::Align2::LEFT_CENTER, sub, FontId::proportional(12.0), TX3);
}

/// Red outlined message with an optional link.
fn notice(ui: &mut egui::Ui, w: f32, text: &str, link: Option<(&str, &str)>) {
    let gal = ui.painter().layout(text.to_string(), FontId::proportional(12.5), RED, w - 28.0 - if link.is_some() { 90.0 } else { 0.0 });
    let (rect, _) = ui.allocate_exact_size(vec2(w, gal.size().y + 20.0), Sense::hover());
    let p = ui.painter().clone();
    p.rect_filled(rect, 5.0, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 14));
    p.rect_stroke(rect, 5.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(RED.r(), RED.g(), RED.b(), 120)));
    p.galley(pos2(rect.min.x + 14.0, rect.min.y + 10.0), gal, RED);
    if let Some((label, url)) = link {
        let lr = Rect::from_min_size(pos2(rect.max.x - 94.0, rect.center().y - 12.0), vec2(82.0, 24.0));
        let resp = ui.interact(lr, egui::Id::new(("notice_link", url)), Sense::click());
        p.text(lr.center(), egui::Align2::CENTER_CENTER, label, semibold(12.5), if resp.hovered() { TX1 } else { TX2 });
        if resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        if resp.clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(url)); }
    }
}

fn disabled_button(p: &Painter, rect: Rect, label: &str) {
    p.rect_filled(rect, 5.0, ACTIVE);
    p.text(rect.center(), egui::Align2::CENTER_CENTER, label, semibold(13.0), TX4);
}

/// Inputs and popups inside the form: dark wells, white focus ring.
fn style_form(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.extreme_bg_color = BG;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TX2);
    v.selection.bg_fill = Color32::from_white_alpha(40);
    v.selection.stroke = Stroke::new(1.0_f32, TX1);
    v.window_fill = RAISED;
    v.window_stroke = Stroke::new(1.0_f32, LINE_HI);
    v.panel_fill = RAISED;
    for (wv, stroke) in [(&mut v.widgets.inactive, LINE), (&mut v.widgets.hovered, LINE_HI),
                         (&mut v.widgets.active, TX3), (&mut v.widgets.open, LINE_HI)] {
        wv.bg_fill = BG;
        wv.weak_bg_fill = BG;
        wv.bg_stroke = Stroke::new(1.0_f32, stroke);
        wv.rounding = Rounding::same(5.0);
        wv.fg_stroke = Stroke::new(1.0_f32, TX1);
        wv.expansion = 0.0;
    }
    ui.spacing_mut().button_padding = vec2(10.0, 8.0);
    ui.spacing_mut().interact_size.y = 34.0;
}

/// Full-window target shown while files are dragged over the app.
pub fn paint_drop_overlay(ctx: &egui::Context) {
    let vp = ctx.screen_rect();
    egui::Area::new(egui::Id::new("drop_overlay"))
        .fixed_pos(vp.min)
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(vp, 0.0, Color32::from_black_alpha(215));
            let r = vp.shrink(24.0);
            let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            p.extend(egui::Shape::dashed_line(&c, Stroke::new(1.5_f32, TX1), 10.0, 8.0));
            let mid = vp.center();
            p.circle_stroke(pos2(mid.x, mid.y - 44.0), 26.0, Stroke::new(1.5_f32, TX1));
            icons::icon_plus(p, pos2(mid.x, mid.y - 44.0), 16.0, TX1);
            p.text(pos2(mid.x, mid.y + 6.0), egui::Align2::CENTER_CENTER, "Drop folder to add project", semibold(20.0), TX1);
            p.text(pos2(mid.x, mid.y + 34.0), egui::Align2::CENTER_CENTER,
                "A file works too: its folder is used", FontId::proportional(13.0), TX3);
        });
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
        let mid = (lo + hi).div_ceil(2);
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




#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_folder_name_that_is_not_utf8_is_refused_not_mangled() {
        use std::os::unix::ffi::OsStrExt;
        let mut form = AddForm::default();
        form.set_folder(Path::new(std::ffi::OsStr::from_bytes(b"/tmp/caf\xe9")));
        assert!(form.folder.is_empty(), "stored a lossy path: {}", form.folder);
        assert!(form.error.is_some());
    }
}
