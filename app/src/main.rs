mod add_project;
mod design;
mod graph;
mod home;
mod keymap;
mod account;
mod icons;
mod panel;
mod render;
mod settings;
mod skills_page;
mod sim;
mod token;
mod files;
#[cfg(test)]
mod ui_test;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use egui::Color32;
use serde::{Deserialize, Serialize};

// Aliases for files that import these names directly from crate root
pub const BG_PANEL:  Color32 = design::SURFACE;
pub const BG_CANVAS: Color32 = design::CANVAS;
pub const BG_BORDER: Color32 = design::BORDER;
/// Width reserved at the top-right of every view for the settings cog.
pub const GEAR_SLOT_W: f32 = 52.0;

// ── View state ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Default)]
pub enum AppView {
    #[default]
    Home,
    Project,
}

#[derive(Serialize, Deserialize)]
struct CanvasViewState {
    pan_x: f32,
    pan_y: f32,
    zoom:  f32,
}

/// A project's folder name, from its graph path (…/name/.trace/graph.json).
fn skill_project_name(graph: &std::path::Path) -> String {
    let dir = graph.parent().map(|d| if d.ends_with(".trace") { d.parent().unwrap_or(d) } else { d });
    dir.and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "this project".into())
}

fn view_state_path(graph_path: &str) -> Option<PathBuf> {
    // Hash the graph path to get a stable short key
    let hash = graph_path.bytes().fold(0u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
    Some(files::trace_home()?.join(format!("{hash:016x}")).join("view.json"))
}

/// Best effort: a view that isn't saved just opens centred next time. Failures are logged.
fn save_view_state(graph_path: &str, pan: egui::Vec2, zoom: f32) {
    let Some(path) = view_state_path(graph_path) else { return };
    let state = CanvasViewState { pan_x: pan.x, pan_y: pan.y, zoom };
    let res = path.parent().map_or(Ok(()), |p| files::create_private_dir(p).map_err(|e| e.to_string()))
        .and_then(|_| serde_json::to_string(&state).map_err(|e| e.to_string()))
        .and_then(|json| files::write_atomic(&path, json.as_bytes(), None));
    if let Err(e) = res { eprintln!("[trace-app] view state: {e}"); }
}

fn load_view_state(graph_path: &str) -> Option<(egui::Vec2, f32)> {
    let path = view_state_path(graph_path)?;
    let json = std::fs::read_to_string(&path).ok()?;
    let state: CanvasViewState = serde_json::from_str(&json).ok()?;
    Some((egui::Vec2::new(state.pan_x, state.pan_y), state.zoom))
}


// ── Project registry ────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProjectEntry {
    pub name: String,
    pub path: String,
    pub graph: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub last_active: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn registry_path() -> Option<PathBuf> { Some(files::trace_home()?.join("projects.json")) }

fn load_registry() -> Vec<ProjectEntry> {
    let Some(path) = registry_path() else { return vec![] };
    if !path.exists() { return vec![]; }
    let s = match std::fs::read_to_string(&path) { Ok(s) => s, Err(_) => return vec![] };
    let v: serde_json::Value = match serde_json::from_str(&s) { Ok(v) => v, Err(_) => return vec![] };
    serde_json::from_value(v.get("projects").cloned().unwrap_or_default()).unwrap_or_default()
}


pub fn time_ago(ts: &str) -> String {
    let secs = time_ago_secs(ts);
    if secs < 60   { return "just now".to_string(); }
    let m = secs / 60;
    if m < 60      { return format!("{m}m ago"); }
    let h = m / 60;
    if h < 24      { return format!("{h}h ago"); }
    format!("{}d ago", h / 24)
}

pub fn time_ago_hours(ts: &str) -> i64 {
    time_ago_secs(ts) / 3600
}

fn time_ago_secs(ts: &str) -> i64 {
    use chrono::{DateTime, Utc};
    let now = Utc::now();
    DateTime::parse_from_rfc3339(ts)
        .map(|d| (now - d.with_timezone(&Utc)).num_seconds().max(0))
        .unwrap_or(i64::MAX)
}

// ── Recent node helper ──────────────────────────────────────────────────────

#[derive(Clone)]
pub struct RecentNode {
    pub project_graph: String,
    pub project_name:  String,
    pub node_id:       String,
    pub summary:       String,
    pub agent:         String,
    pub timestamp:     String,
}

// ── App state ──────────────────────────────────────────────────────────────

pub struct TraceApp {
    // Canvas state (selected project)
    pub graph:       Option<graph::Graph>,
    pub back_links:  HashMap<String, Vec<String>>,
    pub graph_path:  PathBuf,
    pub last_mtime:  Option<SystemTime>,
    pub next_check:  Instant,
    pub last_reload: Instant,
    pub sim: sim::ForceSimulation,
    // View
    pub pan:  egui::Vec2,
    pub zoom: f32,
    // Filters
    pub active_types:    HashSet<graph::NodeType>,
    pub active_claudes:  HashSet<String>,
    pub active_statuses: HashSet<graph::NodeStatus>,
    // Interaction
    pub selected:  Option<String>,
    pub hover:     Option<String>,
    pub drag_node: Option<String>,
    pub collapsed: HashSet<String>,
    // Panel animations
    pub panel_t:      f32,
    pub filter_bar_t: f32,
    pub sidebar_t:    f32,
    pub cursor_pos:   Option<egui::Pos2>,
    // Tooltip hover timing: node_id → Instant when hover started
    pub hover_since:   HashMap<String, Instant>,
    // Per-node hover animation (0.0=idle, 1.0=fully hovered)
    pub node_hover_t:  HashMap<String, f32>,
    // Double-click target for zoom-to-node
    pub zoom_to_node: Option<String>,
    // Fit all nodes into view on next frame
    pub needs_zoom_fit: bool,
    // Multi-project
    pub projects:          Vec<ProjectEntry>,
    pub selected_project:  usize,
    pub project_graphs:    HashMap<String, graph::Graph>,
    pub project_mtimes:    HashMap<String, SystemTime>,
    pub active_projects:   HashSet<String>,
    pub search_query:      String,
    pub registry_check:    Instant,
    pub registry_mtime:    Option<SystemTime>,
    // View / home screen
    pub view:              AppView,
    pub transition_t:      f32,
    pub transition_target: f32,
    pub home_state:        home::HomeState,
    // Settings
    pub config:        settings::AppConfig,
    pub show_settings: bool,
    pub prev_view:     AppView,
    // Sidebar section collapse state
    pub sidebar_collapsed: std::collections::HashSet<&'static str>,
    // Time (ctx.input time) when cursor last left the sidebar bounds; None = cursor inside
    sidebar_leave_time:    Option<f64>,
    filter_bar_leave_time: Option<f64>,
    // Gear icon spin animation (spring physics)
    gear_angle: f32,
    gear_target: f32,
    gear_was_hovered: bool,
    // Tray (feature-gated)
    #[cfg(feature = "tray")]
    tray:        Option<tray_icon::TrayIcon>,
    #[cfg(feature = "tray")]
    open_id:     Option<tray_icon::menu::MenuId>,
    #[cfg(feature = "tray")]
    quit_id:     Option<tray_icon::menu::MenuId>,
    #[cfg(feature = "tray")]
    should_quit: bool,
    /// A background token refresh started at launch; applied on the UI thread when it lands.
    refresh: Option<std::sync::mpsc::Receiver<Result<String, account::RefreshError>>>,
    /// Sign-outs being sent to the server; answers the tokens that ended.
    logouts: Option<std::sync::mpsc::Receiver<Vec<String>>>,
}

impl TraceApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut config = settings::load_config();
        // The session token lives in the system keyring; read it once, here.
        if account::load_token(&mut config) {
            // drop a token older versions left in config.json
            if let Err(e) = settings::save_config(&config) { eprintln!("[trace-app] settings: {e}"); }
        }
        // TRACE_GRAPH → ./.trace in cwd → configured default → (registry fallback below)
        let cwd_graph = "./.trace/graph.json".to_string();
        let raw = std::env::var("TRACE_GRAPH").unwrap_or_else(|_| {
            if !PathBuf::from(&cwd_graph).exists() && !config.graph_path.is_empty() {
                config.graph_path.clone()
            } else {
                cwd_graph
            }
        });
        let graph_path = std::fs::canonicalize(&raw).unwrap_or_else(|_| PathBuf::from(&raw));

        design::install_fonts(&cc.egui_ctx);
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_CANVAS;
        cc.egui_ctx.set_visuals(visuals);

        #[cfg(feature = "tray")]
        let (tray, open_id, quit_id) = build_tray();

        let mut app = Self {
            graph: None,
            back_links: HashMap::new(),
            graph_path: graph_path.clone(),
            last_mtime: None,
            next_check: Instant::now(),
            last_reload: Instant::now(),
            sim: sim::ForceSimulation::new(&[], &[]),
            pan:  egui::Vec2::ZERO,
            zoom: 1.0,
            active_types:    HashSet::new(),
            active_claudes:  HashSet::new(),
            active_statuses: HashSet::new(),
            selected:  None,
            hover:     None,
            drag_node: None,
            collapsed: HashSet::new(),
            panel_t:      0.0,
            filter_bar_t: 0.0,
            sidebar_t:    0.0,
            cursor_pos:   None,
            hover_since:   HashMap::new(),
            node_hover_t:  HashMap::new(),
            zoom_to_node:  None,
            needs_zoom_fit: false,
            projects:         vec![],
            selected_project: 0,
            project_graphs:   HashMap::new(),
            project_mtimes:   HashMap::new(),
            active_projects:  HashSet::new(),
            search_query:     String::new(),
            registry_check:   Instant::now(),
            registry_mtime:   None,
            view:              AppView::Home,
            transition_t:      0.0,
            transition_target: 0.0,
            home_state:        home::HomeState::default(),
            config,
            show_settings: false,
            prev_view:     AppView::Home,
            sidebar_collapsed: std::collections::HashSet::new(),
            sidebar_leave_time:    None,
            filter_bar_leave_time: None,
            gear_angle:       0.0,
            gear_target:      0.0,
            gear_was_hovered: false,
            #[cfg(feature = "tray")]
            tray,
            #[cfg(feature = "tray")]
            open_id,
            #[cfg(feature = "tray")]
            quit_id,
            #[cfg(feature = "tray")]
            should_quit: false,
            refresh: None,
            logouts: None,
        };
        app.start_account_check(&cc.egui_ctx);
        app.start_logouts(&cc.egui_ctx);

        app.reload_graph();
        if let Ok(meta) = std::fs::metadata(&app.graph_path) {
            if let Ok(mtime) = meta.modified() {
                app.last_mtime = Some(mtime);
            }
        }

        // Load multi-project state
        let projects = load_registry();
        let gp_str = graph_path.to_string_lossy().to_string();
        app.selected_project = projects.iter().position(|p| p.graph == gp_str).unwrap_or(0);
        app.projects = projects;
        // Launched outside a project folder: fall back to the registry's project
        if app.graph.is_none() && !app.projects.is_empty() {
            app.switch_project(app.selected_project);
        }
        // Debug builds: open straight into a view, for screenshot-driven design checks
        #[cfg(debug_assertions)]
        match std::env::var("TRACE_DEV_OPEN").as_deref() {
            Ok("settings") => app.show_settings = true,
            Ok("project")  => app.view = AppView::Project,
            Ok("add")      => app.home_state.open_add(std::env::var("TRACE_DEV_ADD_FOLDER").ok().map(PathBuf::from)),
            Ok("drop")     => app.home_state.dev_drop = true,
            _ => {}
        }
        #[cfg(debug_assertions)]
        if let Ok(id) = std::env::var("TRACE_DEV_SELECT") { app.selected = Some(id); }
        app.reload_all_projects();
        app.refresh_active_files();

        app
    }

    pub fn reload_graph(&mut self) {
        let mut new_graph = match graph::load(&self.graph_path) {
            Err(e) => { eprintln!("[trace-app] load error: {e}"); return; }
            Ok(g)  => g,
        };
        if graph::ensure_root_nodes(&mut new_graph) {
            match graph::update(&self.graph_path, |g| { graph::ensure_root_nodes(g); }) {
                Ok(saved) => new_graph = saved,
                Err(e) => eprintln!("[trace-app] save error: {e}"),
            }
        }
        let bl = graph::back_links(&new_graph);
        let edge_pairs: Vec<(String, String)> = new_graph.nodes.values()
            .flat_map(|n| n.connects.iter().map(|t| (n.id.clone(), t.clone())))
            .collect();
        let is_initial = self.graph.is_none();
        if is_initial {
            let all_ids: Vec<String> = new_graph.nodes.keys().cloned().collect();
            self.sim = sim::ForceSimulation::new(&all_ids, &edge_pairs);
            set_radial_positions(&mut self.sim.nodes, &new_graph);
        } else {
            let existing: HashSet<&str> = self.sim.nodes.iter().map(|n| n.id.as_str()).collect();
            let new_ids: Vec<String> = new_graph.nodes.keys()
                .filter(|id| !existing.contains(id.as_str()))
                .cloned().collect();
            if !new_ids.is_empty() {
                self.sim.add_nodes(&new_ids);
                self.sim.alpha = 0.4;
            }
            self.sim.rebuild_edges(&edge_pairs);
        }
        self.back_links = bl;
        self.graph = Some(new_graph);
        self.last_reload = Instant::now();
        self.update_radii();
    }

    /// At launch: sign out if the stored token has expired; swap it for a fresh one (with
    /// the current plan) once it is a week old. Offline never changes the plan.
    fn start_account_check(&mut self, ctx: &egui::Context) {
        let now = chrono::Utc::now().timestamp();
        match account::launch_action(&self.config, now) {
            account::Launch::Nothing => {}
            account::Launch::SignOut => {
                // Expired or unreadable: the server refuses it already, nothing to end there.
                account::forget_session(&mut self.config);
                if let Err(e) = settings::save_config(&self.config) { eprintln!("[trace-app] settings: {e}"); }
            }
            account::Launch::Refresh => {
                let Some(token) = account::token(&self.config).map(str::to_string) else { return };
                let api = account::Api::new(&account::token_server(&self.config));
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(api.refresh(&token));
                    ctx.request_repaint();
                });
                self.refresh = Some(rx);
            }
        }
    }

    /// Sends queued sign-outs to their servers off the UI thread. Ones that don't go
    /// through (offline, a server error) stay queued for the next launch.
    fn start_logouts(&mut self, ctx: &egui::Context) {
        self.config.session.flush_requested = false;
        if self.logouts.is_some() { self.config.session.flush_requested = true; return; } // after this run
        let now = chrono::Utc::now().timestamp();
        let list = account::pending_logouts(&self.config, now);
        if list.is_empty() {
            if account::drop_ended(&mut self.config, &[], now) {
                if let Err(e) = settings::save_config(&self.config) { eprintln!("[trace-app] settings: {e}"); }
            }
            return;
        }
        let store = self.config.session.pending.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(account::end_logouts(store.as_ref(), &list, now));
            ctx.request_repaint();
        });
        self.logouts = Some(rx);
    }

    fn finish_logouts(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.logouts {
            let Ok(ended) = rx.try_recv() else { return };
            self.logouts = None;
            if account::drop_ended(&mut self.config, &ended, chrono::Utc::now().timestamp()) {
                if let Err(e) = settings::save_config(&self.config) { eprintln!("[trace-app] settings: {e}"); }
            }
        }
        if self.config.session.flush_requested { self.start_logouts(ctx); }
    }

    fn finish_account_check(&mut self) {
        let Some(rx) = &self.refresh else { return };
        let Ok(result) = rx.try_recv() else { return };
        self.refresh = None;
        if account::apply_refresh(&mut self.config, result) {
            if let Err(e) = settings::save_config(&self.config) { eprintln!("[trace-app] settings: {e}"); }
        }
    }

    fn update_radii(&mut self) {
        if let Some(ref graph) = self.graph {
            for sn in &mut self.sim.nodes {
                sn.radius = if sn.id.starts_with("root_") { 20.0 }
                            else { graph::node_radius(&sn.id, graph, &self.back_links) };
            }
        }
    }

    pub fn is_visible(&self, node: &graph::Node) -> bool {
        (self.active_types.is_empty()    || self.active_types.contains(&node.node_type))
        && (self.active_claudes.is_empty()  || self.active_claudes.contains(&node.created_by))
        && (self.active_statuses.is_empty() || self.active_statuses.contains(&node.status))
    }

    /// Reload graphs for all registered projects (mtime-gated).
    pub fn reload_all_projects(&mut self) {
        for p in &self.projects {
            let path = PathBuf::from(&p.graph);
            if let Ok(meta) = std::fs::metadata(&path) {
                if let Ok(mtime) = meta.modified() {
                    let changed = self.project_mtimes.get(&p.graph)
                        .map(|&m| m != mtime).unwrap_or(true);
                    if changed {
                        if let Ok(g) = graph::load(&path) {
                            self.project_graphs.insert(p.graph.clone(), g);
                            self.project_mtimes.insert(p.graph.clone(), mtime);
                        }
                    }
                }
            }
        }
    }

    /// Check which projects have an active session (.trace/active file).
    pub fn refresh_active_files(&mut self) {
        self.active_projects.clear();
        for p in &self.projects {
            let dir = PathBuf::from(&p.graph).parent()
                .map(|d| d.to_path_buf()).unwrap_or_default();
            if dir.join("active").exists() {
                self.active_projects.insert(p.graph.clone());
            }
        }
    }

    /// Switch the canvas to a different project by index.
    pub fn switch_project(&mut self, idx: usize) {
        if idx >= self.projects.len() { return; }
        // Save current view state before switching
        if !self.graph_path.as_os_str().is_empty() {
            save_view_state(&self.graph_path.to_string_lossy(), self.pan, self.zoom);
        }
        self.selected_project = idx;
        self.graph_path = PathBuf::from(&self.projects[idx].graph);
        self.graph    = None;
        self.selected = None;
        self.hover    = None;
        self.drag_node = None;
        // Restore saved view state, or use defaults
        if let Some((pan, zoom)) = load_view_state(&self.projects[idx].graph) {
            self.pan  = pan;
            self.zoom = zoom;
        } else {
            self.pan  = egui::Vec2::ZERO;
            self.zoom = 1.0;
            self.needs_zoom_fit = true;
        }
        self.active_types.clear();
        self.active_claudes.clear();
        self.reload_graph();
        if let Ok(meta) = std::fs::metadata(&self.graph_path) {
            if let Ok(mtime) = meta.modified() { self.last_mtime = Some(mtime); }
        }
    }

    /// Settings cog, pinned top-right. Turns one quarter on each hover-enter, then settles.
    fn paint_gear(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let center = egui::pos2(screen.max.x - GEAR_SLOT_W / 2.0, screen.min.y + 24.0);
        let hit = egui::Rect::from_center_size(center, egui::vec2(32.0, 32.0));
        let mut resp_opt = None;
        egui::Area::new(egui::Id::new("gear_area"))
            .fixed_pos(hit.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(hit.size(), egui::Sense::click());
                resp_opt = Some(resp);
            });
        let Some(resp) = resp_opt else { return };
        let hovered = resp.hovered();

        if hovered && !self.gear_was_hovered {
            self.gear_target += std::f32::consts::FRAC_PI_2;
        }
        self.gear_was_hovered = hovered;
        let diff = self.gear_target - self.gear_angle;
        if diff.abs() > 0.002 {
            self.gear_angle += diff * 0.16;
            ctx.request_repaint();
        } else {
            self.gear_angle = self.gear_target;
        }

        if resp.clicked() {
            self.prev_view = self.view.clone();
            self.show_settings = true;
        }

        let hover_t = ctx.animate_bool_with_time(resp.id.with("h"), hovered, 0.12);
        let press_t = ctx.animate_bool_with_time(resp.id.with("p"), resp.is_pointer_button_down_on(), 0.07);
        let scale = 1.0 + press_t * 0.08;
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("gear_area")));
        if hover_t > 0.0 {
            p.circle_filled(center, 16.0 * scale, Color32::from_white_alpha((hover_t * 10.0) as u8));
        }
        let col = design::lerp_color(design::T2, design::T1, hover_t);
        let st = egui::Stroke::new(1.5_f32, col);

        // 8 flat-topped teeth: root → tip → tip → root per tooth
        let (r_tip, r_root, r_bore) = (9.0 * scale, 6.8 * scale, 2.8 * scale);
        let mut pts = Vec::with_capacity(32);
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4 + self.gear_angle;
            for (da, r) in [(-0.30, r_root), (-0.19, r_tip), (0.19, r_tip), (0.30, r_root)] {
                let ang = a + da;
                pts.push(egui::pos2(center.x + r * ang.cos(), center.y + r * ang.sin()));
            }
        }
        p.add(egui::Shape::closed_line(pts, st));
        p.circle_stroke(center, r_bore, st);
    }

    /// Switch to the project owning `graph`, reloading if its graph isn't the one loaded.
    pub fn open_project(&mut self, graph: &str) {
        let Some(idx) = self.projects.iter().position(|p| p.graph == graph) else { return };
        if idx != self.selected_project || self.graph.is_none() || self.graph_path != *graph {
            self.switch_project(idx);
        }
    }

    /// Recent nodes across all loaded projects, sorted by timestamp desc, up to 8.
    pub fn recent_nodes(&self) -> Vec<RecentNode> {
        let mut all: Vec<RecentNode> = self.project_graphs.iter()
            .flat_map(|(gp, g)| {
                let proj_name = self.projects.iter()
                    .find(|p| &p.graph == gp)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                g.nodes.values()
                    .filter(|n| !n.id.starts_with("root_"))
                    .map(move |n| RecentNode {
                        project_graph: gp.clone(),
                        project_name:  proj_name.clone(),
                        node_id:   n.id.clone(),
                        summary:   n.summary.clone(),
                        agent:     n.created_by.clone(),
                        timestamp: n.timestamp.clone(),
                    })
            })
            .collect();
        all.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        all.truncate(8);
        all
    }
}

// ── eframe impl ────────────────────────────────────────────────────────────

impl eframe::App for TraceApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.finish_account_check();
        self.finish_logouts(ctx);
        // Debug-only: TRACE_DEV_SHOT=<file.ppm> grabs the rendered frame after ~3 s and exits.
        // Works with the monitor asleep, unlike grabbing the X window.
        #[cfg(debug_assertions)]
        if let Ok(path) = std::env::var("TRACE_DEV_SHOT") {
            let t = ctx.input(|i| i.time);
            let shot = ctx.input(|i| i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            }));
            if let Some(img) = shot {
                let mut out = format!("P6\n{} {}\n255\n", img.size[0], img.size[1]).into_bytes();
                for px in &img.pixels { out.extend_from_slice(&[px.r(), px.g(), px.b()]); }
                let _ = std::fs::write(&path, out);
                std::process::exit(0);
            }
            if t > 3.0 && ctx.data(|d| d.get_temp::<bool>(egui::Id::new("dev_shot_sent")).is_none()) {
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("dev_shot_sent"), true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            ctx.request_repaint();
        }
        let now = Instant::now();

        // Every 2s: poll registry, all project graphs, active files, and selected project mtime
        if now >= self.registry_check {
            self.registry_check = now + Duration::from_secs(2);

            let new_rm = registry_path().and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok());
            if new_rm != self.registry_mtime {
                self.registry_mtime = new_rm;
                self.projects = load_registry();
            }

            self.reload_all_projects();
            self.refresh_active_files();

            if let Ok(meta) = std::fs::metadata(&self.graph_path) {
                if let Ok(mtime) = meta.modified() {
                    if Some(mtime) != self.last_mtime {
                        self.last_mtime = Some(mtime);
                        self.reload_graph();
                    }
                }
            }
        }

        // Drag-and-drop a folder (or a file inside it) anywhere → add-project form
        let (dragging, dropped) = ctx.input(|i| (
            !i.raw.hovered_files.is_empty(),
            i.raw.dropped_files.iter().find_map(|f| f.path.clone()),
        ));
        if let Some(path) = dropped {
            self.view = AppView::Home;
            self.show_settings = false;
            self.home_state.open_add(Some(add_project::drop_target(&path)));
        }
        if dragging || self.home_state.dev_drop {
            home::paint_drop_overlay(ctx);
        }

        // Only simulate (and request repaints) when the window is focused
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused {
            for _ in 0..5 { self.sim.step(); }
            ctx.request_repaint_after(Duration::from_millis(50));
        } else {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }

        // ── Keyboard shortcuts (rebindable, see keymap.rs) ─────────────────────
        // Quiet while typing in a field or while Settings is recording a new shortcut.
        let quiet = ctx.wants_keyboard_input() || keymap::is_capturing(ctx);
        if !keymap::is_capturing(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_settings {
                self.show_settings = false;
            } else {
                self.selected = None;
            }
        }
        if !quiet {
            use keymap::Action;
            let fired: Vec<Action> = ctx.input(|i| Action::ALL.into_iter()
                .filter(|a| keymap::binding(&self.config.keymap, *a).is_some_and(|b| keymap::pressed(i, b)))
                .collect());
            for action in fired {
                let in_project = self.view == AppView::Project;
                match action {
                    Action::OpenSettings => if !self.show_settings {
                        self.prev_view = self.view.clone();
                        self.show_settings = true;
                    },
                    // The canvas does the fit itself, where it knows its real size.
                    Action::FitGraph => if in_project { self.needs_zoom_fit = true; },
                    Action::ResetView => if in_project {
                        self.zoom = 1.0;
                        self.pan  = egui::Vec2::ZERO;
                    },
                    filter if in_project => {
                        use graph::NodeType;
                        let nt = match filter {
                            Action::FilterCode      => NodeType::Code,
                            Action::FilterDecision  => NodeType::Decision,
                            Action::FilterResearch  => NodeType::Research,
                            Action::FilterError     => NodeType::Error,
                            Action::FilterDiscovery => NodeType::Discovery,
                            Action::FilterPlan      => NodeType::Plan,
                            _                       => NodeType::Handoff,
                        };
                        if !self.active_types.remove(&nt) { self.active_types.insert(nt); }
                    }
                    _ => {}
                }
            }
        }

        #[cfg(feature = "tray")]
        {
            use tray_icon::menu::MenuEvent;
            if let Ok(ev) = MenuEvent::receiver().try_recv() {
                if self.quit_id.as_ref() == Some(&ev.id) {
                    self.should_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else if self.open_id.as_ref() == Some(&ev.id) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                if !self.should_quit {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
        }

        self.cursor_pos = ctx.input(|i| i.pointer.hover_pos());

        if !self.show_settings { self.paint_gear(ctx); }

        // ── Settings overlay (and a sign-in that finishes after it closed) ───
        let project_name = self.projects.iter().find(|p| std::path::Path::new(&p.graph) == self.graph_path)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| crate::skill_project_name(&self.graph_path));
        let project = (self.view == AppView::Project)
            .then_some(settings::ProjectRef { name: &project_name, graph: &self.graph_path })
            .filter(|p| !p.graph.as_os_str().is_empty());
        settings::frame(ctx, &mut self.config, &mut self.show_settings, self.projects.len(), project);
        if self.show_settings { ctx.request_repaint(); }

        // Zoom-to-node: smooth lerp pan toward target node
        if let Some(ref nid) = self.zoom_to_node.clone() {
            if let Some(sn) = self.sim.nodes.iter().find(|n| &n.id == nid) {
                let target_pan = egui::Vec2::new(-sn.pos.x * self.zoom, -sn.pos.y * self.zoom);
                self.pan += (target_pan - self.pan) * 0.12;
                if (target_pan - self.pan).length() < 1.0 {
                    self.zoom_to_node = None;
                } else {
                    ctx.request_repaint();
                }
            } else {
                self.zoom_to_node = None;
            }
        }

        // Smoother spring lerp — faster open than close for snappier feel
        const LERP_OPEN:  f32 = 0.18;
        const LERP_CLOSE: f32 = 0.14;
        let detail_target = if self.selected.is_some() { 1.0_f32 } else { 0.0_f32 };
        let lerp = if detail_target > self.panel_t { LERP_OPEN } else { LERP_CLOSE };
        self.panel_t += (detail_target - self.panel_t) * lerp;

        let mouse_held = ctx.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
        let now_time   = ctx.input(|i| i.time);

        // Sidebar: use fixed full-open width for containment check
        const SIDEBAR_OPEN_W: f32 = 262.0;
        let trigger_open   = !mouse_held && self.cursor_pos.map(|p| p.x < 48.0).unwrap_or(false);
        let inside_sidebar = !mouse_held && self.cursor_pos
            .map(|p| p.x < SIDEBAR_OPEN_W)
            .unwrap_or(self.sidebar_t > 0.05);
        if !self.config.sidebar_auto_hide || trigger_open || inside_sidebar {
            self.sidebar_leave_time = None;
            self.sidebar_t = (self.sidebar_t + 0.14).min(1.0);
        } else {
            let leave_start = *self.sidebar_leave_time.get_or_insert(now_time);
            if now_time - leave_start >= 0.5 {
                self.sidebar_t = (self.sidebar_t - 0.12).max(0.0);
                if self.sidebar_t == 0.0 { self.sidebar_leave_time = None; }
            }
        }

        // Filter bar: top edge trigger, but DON'T open when sidebar trigger zone owns the cursor
        // (top-left corner conflict: sidebar takes priority when x < 48)
        let near_top = !mouse_held && self.cursor_pos.map(|p| {
            p.y < 52.0 && (self.sidebar_t < 0.05 || p.x >= SIDEBAR_OPEN_W)
        }).unwrap_or(false);
        if near_top || !self.config.filter_auto_hide {
            self.filter_bar_leave_time = None;
            self.filter_bar_t = (self.filter_bar_t + 0.14).min(1.0);
        } else {
            let leave_start = *self.filter_bar_leave_time.get_or_insert(now_time);
            if now_time - leave_start >= 0.5 {
                self.filter_bar_t = (self.filter_bar_t - 0.12).max(0.0);
                if self.filter_bar_t == 0.0 { self.filter_bar_leave_time = None; }
            }
        }

        let any_animating = (self.panel_t - detail_target).abs() > 0.001
            || (self.filter_bar_t > 0.0 && self.filter_bar_t < 1.0)
            || (self.sidebar_t    > 0.0 && self.sidebar_t    < 1.0)
            || self.sidebar_leave_time.is_some()
            || self.filter_bar_leave_time.is_some();
        if any_animating { ctx.request_repaint(); }

        // ── View transition ───────────────────────────────────────────────────
        let tr_target = match self.view { AppView::Home => 0.0_f32, AppView::Project => 1.0_f32 };
        self.transition_t += (tr_target - self.transition_t) * 0.10;
        if (self.transition_t - tr_target).abs() > 0.001 { ctx.request_repaint(); }

        if self.view == AppView::Home {
            // ── HOME SCREEN ───────────────────────────────────────────────────
            // No sidebar / filter bar in home mode
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(BG_CANVAS))
                .show(ctx, |ui| {
                    let anim_time = ctx.input(|i| i.time as f32);
                    // Collect what we need before borrowing home_state mutably
                    let projects_clone = self.projects.clone();
                    let active_clone   = self.active_projects.clone();
                    let plan = self.config.extra.get("plan").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let env = home::AddEnv { plan: &plan, trace_bin: &self.config.trace_bin };
                    let action = home::paint_home(
                        ui,
                        &projects_clone,
                        &active_clone,
                        &mut self.home_state,
                        anim_time,
                        &env,
                    );
                    match action {
                        home::HomeAction::OpenProject(gp) => {
                            self.open_project(&gp);
                            self.view = AppView::Project;
                        }
                        home::HomeAction::OpenProjectNode(gp, nid) => {
                            self.open_project(&gp);
                            self.selected = Some(nid);
                            self.view = AppView::Project;
                        }
                        home::HomeAction::AddProject => {} // handled inside home
                        home::HomeAction::Created(gp) => {
                            self.projects = load_registry();
                            self.open_project(&gp);
                            self.view = AppView::Project;
                        }
                        home::HomeAction::DeleteProject(gp) => {
                            let res = registry_path().ok_or_else(|| "HOME isn't set".to_string())
                                .and_then(|reg| add_project::delete_from_registry(&reg, &gp));
                            if let Err(e) = res {
                                // Keep showing it: the registry still lists it.
                                eprintln!("[trace-app] remove project: {e}");
                            } else {
                                self.projects.retain(|p| p.graph != gp);
                                self.project_graphs.remove(&gp);
                                if self.selected_project >= self.projects.len() && !self.projects.is_empty() {
                                    self.selected_project = self.projects.len() - 1;
                                }
                            }
                        }
                        home::HomeAction::None => {}
                    }
                });
        } else {
            // ── PROJECT VIEW ──────────────────────────────────────────────────

            // Sidebar — slides in from left based on cursor proximity
            let sidebar_w = 4.0_f32 + 256.0 * self.sidebar_t;
            let sidebar_fill = if self.sidebar_t < 0.05 { Color32::TRANSPARENT } else { BG_PANEL };
            egui::SidePanel::left("sidebar")
                .exact_width(sidebar_w)
                .resizable(false)
                .frame(egui::Frame::none()
                    .fill(sidebar_fill)
                    .stroke(egui::Stroke::new(1.0_f32, BG_BORDER)))
                .show(ctx, |ui| {
                    if self.sidebar_t < 0.05 {
                        // Collapsed: show a slim white strip as a hover hint
                        ui.painter().rect_filled(
                            ui.max_rect(), 0.0_f32,
                            Color32::from_white_alpha(20),
                        );
                    } else {
                        // Breadcrumb — "← All Projects"
                        let (bc_rect, bc_resp) = ui.allocate_exact_size(
                            egui::vec2(260.0, 44.0), egui::Sense::click(),
                        );
                        let hov = bc_resp.hovered();
                        // Hover fill
                        if hov {
                            ui.painter().rect_filled(bc_rect, 0.0_f32, Color32::from_white_alpha(6));
                        }
                        // "‹" chevron
                        ui.painter().text(
                            egui::pos2(bc_rect.min.x + 14.0, bc_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            "‹",
                            egui::FontId::proportional(design::F_XL),
                            design::fade(design::T2, if hov { 1.0 } else { 0.5 }),
                        );
                        // Label
                        ui.painter().text(
                            egui::pos2(bc_rect.min.x + 28.0, bc_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            "All Projects",
                            egui::FontId::proportional(design::F_MD),
                            design::fade(design::T2, if hov { 1.0 } else { 0.6 }),
                        );
                        // Bottom separator
                        ui.painter().line_segment(
                            [egui::pos2(bc_rect.min.x, bc_rect.max.y - 1.0),
                             egui::pos2(bc_rect.max.x, bc_rect.max.y - 1.0)],
                            egui::Stroke::new(1.0_f32, design::BORDER),
                        );
                        if bc_resp.clicked() { self.view = AppView::Home; }

                        panel::sidebar(ui, self);
                    }
                });

            // Filter bar
            let bar_h = 4.0_f32 + 44.0 * self.filter_bar_t;
            egui::TopBottomPanel::top("header")
                .exact_height(bar_h)
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    if self.filter_bar_t < 0.05 {
                        ui.painter().rect_filled(
                            ui.max_rect(), 0.0_f32,
                            Color32::from_white_alpha(20),
                        );
                    } else {
                        panel::filter_bar(ui, self);
                    }
                });

            // Detail panel
            let has_sel = self.selected.is_some();
            egui::SidePanel::right("detail")
                .exact_width(320.0)
                .frame(egui::Frame::none().fill(BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, BG_BORDER))
                    .inner_margin(egui::Margin::same(0.0)))
                .show_animated(ctx, has_sel, |ui| {
                    panel::detail_panel(ui, self);
                });

            // Canvas
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(BG_CANVAS))
                .show(ctx, |ui| {
                    render::paint_canvas(ui, self);
                });
        }
    }
}

// ── Layout helpers ─────────────────────────────────────────────────────────

fn set_radial_positions(sim_nodes: &mut [sim::SimNode], graph: &graph::Graph) {
    let claudes = &graph.meta.claudes;
    let n = claudes.len();
    if n == 0 { return; }

    let mut placed = std::collections::HashSet::<String>::new();

    for (ci, name) in claudes.iter().enumerate() {
        let root_id = format!("root_{name}");
        if !graph.nodes.contains_key(&root_id) { continue; }

        let root_x = if n == 1 { 0.0_f32 }
                     else { (ci as f32 / (n - 1) as f32 - 0.5) * 600.0 };

        if let Some(sn) = sim_nodes.iter_mut().find(|n| n.id == root_id) {
            sn.pos = egui::Vec2::new(root_x, 0.0);
        }
        placed.insert(root_id.clone());

        let mut current_level = vec![root_id.clone()];
        let mut depth = 1u32;
        loop {
            let mut next_level: Vec<String> = Vec::new();
            for parent_id in &current_level {
                if let Some(node) = graph.nodes.get(parent_id) {
                    for child_id in &node.connects {
                        if placed.contains(child_id) || !graph.nodes.contains_key(child_id) { continue; }
                        let same = graph.nodes.get(child_id)
                            .map(|n| &n.created_by == name).unwrap_or(false);
                        if same && !child_id.starts_with("root_") {
                            next_level.push(child_id.clone());
                            placed.insert(child_id.clone());
                        }
                    }
                }
            }
            if next_level.is_empty() { break; }

            let radius = 120.0_f32 + (depth - 1) as f32 * 100.0;
            let count  = next_level.len();
            for (i, node_id) in next_level.iter().enumerate() {
                let angle = if count == 1 { -std::f32::consts::FRAC_PI_2 }
                            else {
                                (i as f32 / count as f32) * std::f32::consts::TAU
                                    - std::f32::consts::FRAC_PI_2
                            };
                if let Some(sn) = sim_nodes.iter_mut().find(|n| n.id == *node_id) {
                    sn.pos = egui::Vec2::new(root_x + radius * angle.cos(), radius * angle.sin());
                }
            }
            current_level = next_level;
            depth += 1;
        }
    }

    let mut idx = 0usize;
    for sn in sim_nodes.iter_mut() {
        if !placed.contains(&sn.id) {
            let col = (idx % 5) as f32;
            let row = (idx / 5) as f32;
            sn.pos = egui::Vec2::new((col - 2.0) * 80.0, 500.0 + row * 80.0);
            idx += 1;
        }
    }
}

// ── Tray helper ────────────────────────────────────────────────────────────

#[cfg(feature = "tray")]
fn build_tray() -> (
    Option<tray_icon::TrayIcon>,
    Option<tray_icon::menu::MenuId>,
    Option<tray_icon::menu::MenuId>,
) {
    use tray_icon::{TrayIconBuilder, menu::{Menu, MenuItem}};

    let mut px = vec![0u8; 32 * 32 * 4];
    for y in 0i32..32 {
        for x in 0i32..32 {
            let i = (y * 32 + x) as usize * 4;
            if (x - 16) * (x - 16) + (y - 16) * (y - 16) < 100 {
                px[i] = 0x4f; px[i+1] = 0xc3; px[i+2] = 0xf7; px[i+3] = 0xff;
            }
        }
    }
    let icon = match tray_icon::Icon::from_rgba(px, 32, 32) {
        Ok(i)  => i,
        Err(e) => { eprintln!("[trace-app] tray icon: {e}"); return (None, None, None); }
    };

    let open_item = MenuItem::new("Open Window", true, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let open_id   = open_item.id().clone();
    let quit_id   = quit_item.id().clone();
    let menu = Menu::new();
    let _ = menu.append(&open_item);
    let _ = menu.append(&quit_item);

    match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip("Trace")
        .build()
    {
        Ok(t)  => (Some(t), Some(open_id), Some(quit_id)),
        Err(e) => { eprintln!("[trace-app] tray: {e}"); (None, None, None) }
    }
}

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Trace")
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Trace",
        options,
        Box::new(|cc| Ok(Box::new(TraceApp::new(cc)))),
    ).unwrap();
}
