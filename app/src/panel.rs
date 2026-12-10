use egui::{Color32, RichText, Ui};

use crate::{graph, SynapseApp};

// ── Filter bar (top header) ────────────────────────────────────────────────

pub fn filter_bar(ui: &mut Ui, app: &mut SynapseApp) {
    let Some(graph) = app.graph.as_ref() else {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("SYNAPSE").monospace().size(12.0).strong().color(Color32::WHITE));
        });
        return;
    };

    let node_count  = graph.nodes.len();
    let edge_count: usize = graph.nodes.values().map(|n| n.connects.len()).sum();
    let claudes     = graph.meta.claudes.clone();
    let project     = graph.meta.project.clone();
    let _ = graph; // release immutable field borrow before mutable access below

    ui.horizontal_centered(|ui| {
        // Title
        ui.label(RichText::new("SYNAPSE").monospace().size(12.0).strong()
            .color(Color32::from_rgb(0xee, 0xee, 0xee)));
        ui.label(RichText::new(&project).monospace().size(10.0)
            .color(Color32::from_gray(100)));
        ui.separator();

        // Stats
        ui.label(RichText::new(format!("{node_count} nodes  {edge_count} edges"))
            .monospace().size(10.0).color(Color32::from_gray(120)));
        ui.separator();

        // Type filter chips — dark glass style with lantern glow
        let cursor_pos = app.cursor_pos;
        let mut any_glow = false;

        for (label, color) in graph::palette_entries() {
            let node_type: graph::NodeType = match label {
                "code"      => graph::NodeType::Code,
                "decision"  => graph::NodeType::Decision,
                "research"  => graph::NodeType::Research,
                "error"     => graph::NodeType::Error,
                "discovery" => graph::NodeType::Discovery,
                "plan"      => graph::NodeType::Plan,
                "handoff"   => graph::NodeType::Handoff,
                _           => continue,
            };
            // color is consumed only by the click handler (node_type match) — not used for button drawing
            let _ = color;
            let active = app.active_types.contains(&node_type);

            // Estimate button center for glow (cursor position before widget is placed)
            let top_left = ui.cursor().left_top();
            let est_w = label.len() as f32 * 5.5 + 14.0;
            let est_h = 20.0_f32;
            let est_center = top_left + egui::vec2(est_w / 2.0, est_h / 2.0);
            let glow = cursor_pos.map(|cp| {
                (1.0_f32 - cp.distance(est_center) / 80.0).clamp(0.0, 1.0)
            }).unwrap_or(0.0);

            // All white, varying alpha only — dark glass lantern style
            let fill_a   = if active { 0.14_f32 } else { 0.06_f32 } + glow * 0.12;
            let border_a = if active { 0.35_f32 } else { 0.15_f32 } + glow * 0.25;
            let text_a   = if active { 0.90_f32 } else { 0.55_f32 } + glow * 0.35;
            let fill_color   = Color32::from_white_alpha((fill_a.min(1.0)   * 255.0) as u8);
            let border_color = Color32::from_white_alpha((border_a.min(1.0) * 255.0) as u8);
            let text_color   = Color32::from_white_alpha((text_a.min(1.0)   * 255.0) as u8);

            let resp = ui.add(
                egui::Button::new(RichText::new(label).monospace().size(9.0).color(text_color))
                    .small()
                    .fill(fill_color)
                    .stroke(egui::Stroke::new(1.0_f32, border_color))
            );

            // Outer ring: white at glow × 20% alpha
            if glow > 0.01 {
                any_glow = true;
                let ring_color = Color32::from_white_alpha((glow * 0.20 * 255.0) as u8);
                let rounding = ui.style().visuals.widgets.inactive.rounding;
                ui.painter().rect_stroke(
                    resp.rect.expand(2.0),
                    rounding,
                    egui::Stroke::new(1.0_f32, ring_color),
                );
            }

            if resp.clicked() {
                if active { app.active_types.remove(&node_type); }
                else      { app.active_types.insert(node_type); }
            }
        }

        if any_glow { ui.ctx().request_repaint(); }

        if !app.active_types.is_empty() {
            ui.separator();
            if ui.add(egui::Button::new(
                RichText::new("clear").monospace().size(9.0).color(Color32::from_gray(100))
            ).small().frame(false)).clicked() {
                app.active_types.clear();
            }
        }

        // Claude filter
        if claudes.len() > 1 {
            ui.separator();
            for claude in &claudes {
                let short = claude.chars().take(8).collect::<String>();
                let active = app.active_claudes.contains(claude);
                let c = if active { Color32::from_rgb(0xce, 0x93, 0xd8) } else { Color32::from_gray(60) };
                if ui.add(egui::Button::new(
                    RichText::new(&short).monospace().size(9.0).color(c)
                ).small().frame(active)).clicked() {
                    if active { app.active_claudes.remove(claude); }
                    else      { app.active_claudes.insert(claude.clone()); }
                }
            }
        }
    });
}

// ── Stats bar (bottom legend) ──────────────────────────────────────────────

pub fn stats_bar(ui: &mut Ui, app: &SynapseApp) {
    ui.horizontal_centered(|ui| {
        for (label, color) in graph::palette_entries() {
            let dot = RichText::new("●").size(8.0).color(color);
            let txt = RichText::new(label).monospace().size(9.0).color(Color32::from_gray(130));
            ui.label(dot);
            ui.label(txt);
            ui.add_space(6.0);
        }
        if let Some(graph) = app.graph.as_ref() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let schema = &graph.meta.schema_version;
                ui.label(RichText::new(format!("schema {schema}")).monospace().size(9.0)
                    .color(Color32::from_gray(60)));
            });
        }
    });
}

// ── Detail panel ───────────────────────────────────────────────────────────

pub fn detail_panel(ui: &mut Ui, app: &SynapseApp) {
    let Some(node_id) = app.selected.as_ref() else { return; };
    let Some(graph)   = app.graph.as_ref() else { return; };
    let Some(node)    = graph.nodes.get(node_id) else { return; };

    let bl     = &app.back_links;
    let color  = graph::node_color(node, &graph.meta.claudes);
    let radius = graph::node_radius(node_id, graph, bl);
    let op     = graph::node_opacity(node);

    // Header strip with node colour
    egui::Frame::none()
        .fill(color.gamma_multiply(0.15))
        .inner_margin(egui::Margin::symmetric(16.0, 10.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // Colour dot
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(10.0, 10.0), egui::Sense::hover(),
                );
                ui.painter().circle_filled(rect.center(), 5.0, color.gamma_multiply(op));
                // Type + id
                let type_str = format!("{:?}", node.node_type).to_lowercase();
                ui.label(RichText::new(&type_str).monospace().size(9.0)
                    .color(color.gamma_multiply(0.9)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(
                        RichText::new("✕").size(10.0).color(Color32::from_gray(120))
                    ).frame(false)).clicked() {
                        // Can't mutate app here (immutable ref). ESC or click-away handles deselect.
                    }
                    ui.label(RichText::new(&node_id[..node_id.len().min(8)])
                        .monospace().size(9.0).color(Color32::from_gray(100)));
                });
            });
        });

    egui::ScrollArea::vertical()
        .id_source("detail_scroll")
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            let pad = egui::Margin::symmetric(16.0, 8.0);

            // Summary
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(RichText::new(&node.summary).size(13.0).strong()
                    .color(Color32::from_gray(220)));
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Metadata row
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    kv(ui, "by",     &node.created_by);
                    kv(ui, "size",   &format!("{radius:.0}px"));
                    kv(ui, "status", &format!("{:?}", node.status).to_lowercase().replace('_', "-"));
                    if !node.tags.is_empty() {
                        kv(ui, "tags", &node.tags.join(", "));
                    }
                });
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Detail text
            if !node.detail.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(&node.detail).monospace().size(10.0)
                        .color(Color32::from_gray(170)));
                });
                ui.add(egui::Separator::default().spacing(0.0));
            }

            // Connections
            let out_links: Vec<&String> = node.connects.iter()
                .filter(|id| graph.nodes.contains_key(*id)).collect();
            let in_links: Vec<&String> = bl.get(node_id.as_str())
                .map(|v| v.iter().collect()).unwrap_or_default();

            if !out_links.is_empty() || !in_links.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if !out_links.is_empty() {
                        ui.label(RichText::new("CONNECTS TO").monospace().size(8.0)
                            .color(Color32::from_gray(80)));
                        for id in &out_links {
                            link_row(ui, id, graph);
                        }
                        ui.add_space(4.0);
                    }
                    if !in_links.is_empty() {
                        ui.label(RichText::new("REFERENCED BY").monospace().size(8.0)
                            .color(Color32::from_gray(80)));
                        for id in &in_links {
                            link_row(ui, id, graph);
                        }
                    }
                });
            }
        });
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn kv(ui: &mut Ui, key: &str, val: &str) {
    ui.label(RichText::new(key).monospace().size(9.0).color(Color32::from_gray(80)));
    ui.label(RichText::new(val).monospace().size(9.0).color(Color32::from_gray(170)));
    ui.add_space(8.0);
}

fn link_row(ui: &mut Ui, id: &str, graph: &graph::Graph) {
    let short_id = &id[..id.len().min(8)];
    if let Some(n) = graph.nodes.get(id) {
        let c = graph::node_color(n, &graph.meta.claudes);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, c);
            ui.label(RichText::new(format!("{short_id}  {}", &n.summary))
                .monospace().size(9.0).color(Color32::from_gray(150)));
        });
    }
}
