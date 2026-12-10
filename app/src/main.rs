mod graph;
mod panel;
mod render;
mod sim;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use egui::Color32;

pub const BG_PANEL: Color32  = Color32::from_rgb(0x0d, 0x0d, 0x1a);
pub const BG_CANVAS: Color32 = Color32::from_rgb(0x0a, 0x0a, 0x0f);
pub const BG_BORDER: Color32 = Color32::from_rgb(0x1c, 0x1c, 0x30);

// ── App state ──────────────────────────────────────────────────────────────

pub struct SynapseApp {
    pub graph: Option<graph::Graph>,
    pub back_links: HashMap<String, Vec<String>>,
    pub graph_path: PathBuf,
    pub last_mtime: Option<SystemTime>,
    pub next_check: Instant,
    pub last_reload: Instant,
    pub sim: sim::ForceSimulation,
    // View
    pub pan: egui::Vec2,
    pub zoom: f32,
    // Filters (empty set = show all)
    pub active_types:    HashSet<graph::NodeType>,
    pub active_claudes:  HashSet<String>,
    pub active_statuses: HashSet<graph::NodeStatus>,
    // Interaction
    pub selected:   Option<String>,
    pub hover:      Option<String>,
    pub drag_node:  Option<String>,
    pub collapsed:  HashSet<String>, // node ids that are collapsed (children hidden)
    // Panel animation [0,1]: 0=hidden, 1=visible
    pub panel_t:    f32, // detail panel (right side)
    pub filter_t:   f32, // filter bar (top)
    // Last known cursor position (updated every frame)
    pub cursor_pos: Option<egui::Pos2>,
    // Tray (feature-gated; libayatana-appindicator3-dev required on Linux)
    #[cfg(feature = "tray")]
    tray:     Option<tray_icon::TrayIcon>,
    #[cfg(feature = "tray")]
    open_id:  Option<tray_icon::menu::MenuId>,
    #[cfg(feature = "tray")]
    quit_id:  Option<tray_icon::menu::MenuId>,
    #[cfg(feature = "tray")]
    should_quit: bool,
}

impl SynapseApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let raw = std::env::var("SYNAPSE_GRAPH").unwrap_or_else(|_| "./graph.json".to_string());
        let graph_path = std::fs::canonicalize(&raw).unwrap_or_else(|_| PathBuf::from(&raw));

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_CANVAS;
        cc.egui_ctx.set_visuals(visuals);

        #[cfg(feature = "tray")]
        let (tray, open_id, quit_id) = build_tray();

        let mut app = Self {
            graph: None,
            back_links: HashMap::new(),
            graph_path,
            last_mtime: None,
            next_check: Instant::now(),
            last_reload: Instant::now(),
            sim: sim::ForceSimulation::new(&[], &[]),
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            active_types: HashSet::new(),
            active_claudes: HashSet::new(),
            active_statuses: HashSet::new(),
            selected: None,
            hover: None,
            drag_node: None,
            collapsed: HashSet::new(),
            panel_t:   0.0,
            filter_t:  1.0,
            cursor_pos: None,
            #[cfg(feature = "tray")]
            tray,
            #[cfg(feature = "tray")]
            open_id,
            #[cfg(feature = "tray")]
            quit_id,
            #[cfg(feature = "tray")]
            should_quit: false,
        };
        app.reload_graph();
        // Snapshot mtime so first 2s poll doesn't re-reload
        if let Ok(meta) = std::fs::metadata(&app.graph_path) {
            if let Ok(mtime) = meta.modified() {
                app.last_mtime = Some(mtime);
            }
        }
        app
    }

    pub fn reload_graph(&mut self) {
        let mut new_graph = match graph::load(&self.graph_path) {
            Err(e) => { eprintln!("[synapse-app] load error: {e}"); return; }
            Ok(g) => g,
        };

        // Auto-create root nodes for each claude and wire edges
        if graph::ensure_root_nodes(&mut new_graph) {
            if let Err(e) = graph::save(&self.graph_path, &new_graph) {
                eprintln!("[synapse-app] save error: {e}");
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

    fn update_radii(&mut self) {
        if let Some(ref graph) = self.graph {
            for sn in &mut self.sim.nodes {
                sn.radius = if sn.id.starts_with("root_") {
                    20.0
                } else {
                    graph::node_radius(&sn.id, graph, &self.back_links)
                };
            }
        }
    }

    pub fn is_visible(&self, node: &graph::Node) -> bool {
        (self.active_types.is_empty()    || self.active_types.contains(&node.node_type))
        && (self.active_claudes.is_empty()  || self.active_claudes.contains(&node.created_by))
        && (self.active_statuses.is_empty() || self.active_statuses.contains(&node.status))
    }
}

// ── eframe impl ────────────────────────────────────────────────────────────

impl eframe::App for SynapseApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // File-watch: poll every 2 s
        let now = Instant::now();
        if now >= self.next_check {
            self.next_check = now + Duration::from_secs(2);
            if let Ok(meta) = std::fs::metadata(&self.graph_path) {
                if let Ok(mtime) = meta.modified() {
                    if Some(mtime) != self.last_mtime {
                        self.last_mtime = Some(mtime);
                        self.reload_graph();
                    }
                }
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        // Advance simulation every frame (runs continuously for alive feel)
        for _ in 0..5 { self.sim.step(); }
        ctx.request_repaint();

        // Escape: deselect
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
        }

        // Tray events + hide-on-close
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
                if self.should_quit {
                    // let the close proceed
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            }
        }

        // ── Cursor tracking ──────────────────────────────────────────────────
        self.cursor_pos = ctx.input(|i| i.pointer.hover_pos());

        // ── Panel animation ──────────────────────────────────────────────────
        // Lerp factor ~0.12/frame → reaches ~0.9 in ~18 frames ≈ 150ms at 60fps
        const LERP: f32 = 0.12;

        // Detail panel: open when something is selected
        let detail_target = if self.selected.is_some() { 1.0_f32 } else { 0.0_f32 };
        self.panel_t += (detail_target - self.panel_t) * LERP;

        // Filter bar: check cursor proximity to top edge of window
        let cursor_y = self.cursor_pos.map(|p| p.y).unwrap_or(1000.0);
        let filter_target = if cursor_y < 52.0 { 1.0_f32 } else { 0.0_f32 };
        self.filter_t += (filter_target - self.filter_t) * LERP;

        if (self.panel_t - detail_target).abs() > 0.001
            || (self.filter_t - filter_target).abs() > 0.001
        {
            ctx.request_repaint();
        }

        // ── Panels ───────────────────────────────────────────────────────────
        let panel_frame = |border_side: &str| {
            let stroke = match border_side {
                "bottom" => egui::Stroke::new(1.0_f32, BG_BORDER),
                "top"    => egui::Stroke::new(1.0_f32, BG_BORDER),
                "left"   => egui::Stroke::new(1.0_f32, BG_BORDER),
                _        => egui::Stroke::NONE,
            };
            egui::Frame::none().fill(BG_PANEL).stroke(stroke)
                .inner_margin(egui::Margin::symmetric(16.0, 0.0))
        };

        // Filter bar: fixed 48px, content fades via filter_t opacity lerp
        egui::TopBottomPanel::top("header")
            .exact_height(48.0)
            .frame(egui::Frame::none()
                .fill(Color32::from_rgb(10, 10, 15))
                .stroke(egui::Stroke::new(1.0_f32, BG_BORDER))
                .inner_margin(egui::Margin::symmetric(16.0, 0.0)))
            .show(ctx, |ui| {
                panel::filter_bar(ui, self);
            });

        egui::TopBottomPanel::bottom("legend")
            .exact_height(32.0)
            .frame(panel_frame("top"))
            .show(ctx, |ui| {
                panel::stats_bar(ui, self);
            });

        // Detail panel: slides in from right
        let has_sel = self.selected.is_some();
        egui::SidePanel::right("detail")
            .exact_width(320.0)
            .frame(egui::Frame::none().fill(BG_PANEL)
                .stroke(egui::Stroke::new(1.0_f32, BG_BORDER))
                .inner_margin(egui::Margin::same(0.0)))
            .show_animated(ctx, has_sel, |ui| {
                panel::detail_panel(ui, self);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_CANVAS))
            .show(ctx, |ui| {
                render::paint_canvas(ui, self);
            });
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

        // Even horizontal spread: [-300, +300] for two claudes
        let root_x = if n == 1 { 0.0_f32 }
                     else { (ci as f32 / (n - 1) as f32 - 0.5) * 600.0 };

        if let Some(sn) = sim_nodes.iter_mut().find(|n| n.id == root_id) {
            sn.pos = egui::Vec2::new(root_x, 0.0);
        }
        placed.insert(root_id.clone());

        // BFS: same-claude nodes only, to keep clusters separate
        let mut current_level = vec![root_id.clone()];
        let mut depth = 1u32;
        loop {
            let mut next_level: Vec<String> = Vec::new();
            for parent_id in &current_level {
                if let Some(node) = graph.nodes.get(parent_id) {
                    for child_id in &node.connects {
                        if placed.contains(child_id) || !graph.nodes.contains_key(child_id) { continue; }
                        let same_claude = graph.nodes.get(child_id)
                            .map(|n| &n.created_by == name)
                            .unwrap_or(false);
                        if same_claude && !child_id.starts_with("root_") {
                            next_level.push(child_id.clone());
                            placed.insert(child_id.clone());
                        }
                    }
                }
            }
            if next_level.is_empty() { break; }

            let radius = 120.0_f32 + (depth - 1) as f32 * 100.0;
            let count = next_level.len();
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

    // Unplaced nodes → loose cluster at bottom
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

    // 32×32 RGBA circle in the brand accent colour
    let mut px = vec![0u8; 32 * 32 * 4];
    for y in 0i32..32 {
        for x in 0i32..32 {
            let i = (y * 32 + x) as usize * 4;
            if (x - 16) * (x - 16) + (y - 16) * (y - 16) < 100 {
                px[i]     = 0x4f; // R
                px[i + 1] = 0xc3; // G
                px[i + 2] = 0xf7; // B
                px[i + 3] = 0xff; // A
            }
        }
    }
    let icon = match tray_icon::Icon::from_rgba(px, 32, 32) {
        Ok(i) => i,
        Err(e) => { eprintln!("[synapse-app] tray icon error: {e}"); return (None, None, None); }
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
        .with_tooltip("Synapse")
        .build()
    {
        Ok(t) => (Some(t), Some(open_id), Some(quit_id)),
        Err(e) => { eprintln!("[synapse-app] tray build error: {e}"); (None, None, None) }
    }
}

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Synapse")
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Synapse",
        options,
        Box::new(|cc| Ok(Box::new(SynapseApp::new(cc)))),
    ).unwrap();
}
