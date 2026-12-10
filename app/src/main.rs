mod graph;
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
    pub selected:  Option<String>,
    pub hover:     Option<String>,
    pub drag_node: Option<String>,
}

impl SynapseApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let raw = std::env::var("SYNAPSE_GRAPH").unwrap_or_else(|_| "./graph.json".to_string());
        let graph_path = std::fs::canonicalize(&raw).unwrap_or_else(|_| PathBuf::from(&raw));

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_CANVAS;
        cc.egui_ctx.set_visuals(visuals);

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
        let new_graph = match graph::load(&self.graph_path) {
            Err(e) => { eprintln!("[synapse-app] load error: {e}"); return; }
            Ok(g) => g,
        };
        let bl = graph::back_links(&new_graph);
        let edge_pairs: Vec<(String, String)> = new_graph.nodes.values()
            .flat_map(|n| n.connects.iter().map(|t| (n.id.clone(), t.clone())))
            .collect();

        if self.graph.is_none() {
            // Initial load: build sim from scratch
            let all_ids: Vec<String> = new_graph.nodes.keys().cloned().collect();
            self.sim = sim::ForceSimulation::new(&all_ids, &edge_pairs);
        } else {
            // Subsequent reload: add new nodes, keep existing positions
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

        // Advance simulation while unsettled
        if self.sim.alpha >= 0.001 {
            for _ in 0..5 { self.sim.step(); }
            ctx.request_repaint();
        }

        // Escape: deselect
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.selected = None;
        }

        // Panels
        let panel_frame = |border_side: &str| {
            let stroke = match border_side {
                "bottom" => egui::Stroke::new(1.0, BG_BORDER),
                "top"    => egui::Stroke::new(1.0, BG_BORDER),
                "left"   => egui::Stroke::new(1.0, BG_BORDER),
                _        => egui::Stroke::NONE,
            };
            egui::Frame::none().fill(BG_PANEL).stroke(stroke)
                .inner_margin(egui::Margin::symmetric(16.0, 0.0))
        };

        egui::TopBottomPanel::top("header")
            .exact_height(48.0)
            .frame(panel_frame("bottom"))
            .show(ctx, |ui| {
                // Filled by Task 6 (panel.rs)
                ui.horizontal_centered(|ui| {
                    ui.label(egui::RichText::new("SYNAPSE").monospace().size(12.0)
                        .strong().color(Color32::from_rgb(0xee, 0xee, 0xee)));
                });
            });

        egui::TopBottomPanel::bottom("legend")
            .exact_height(32.0)
            .frame(panel_frame("top"))
            .show(ctx, |_ui| {
                // Filled by Task 7 (panel.rs)
            });

        let has_sel = self.selected.is_some();
        egui::SidePanel::right("detail")
            .exact_width(320.0)
            .frame(egui::Frame::none().fill(BG_PANEL)
                .stroke(egui::Stroke::new(1.0, BG_BORDER))
                .inner_margin(egui::Margin::same(0.0)))
            .show_animated(ctx, has_sel, |ui| {
                // Filled by Task 7 (panel.rs)
                ui.label("detail");
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG_CANVAS))
            .show(ctx, |ui| {
                // Filled by Task 5 (render.rs)
                ui.label(egui::RichText::new("canvas placeholder")
                    .color(Color32::from_gray(40)));
            });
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
