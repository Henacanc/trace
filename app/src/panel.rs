use egui::{Color32, FontId, RichText, Ui};

use crate::{graph, SynapseApp};

// ── Filter bar (top header) ────────────────────────────────────────────────

pub fn filter_bar(ui: &mut Ui, app: &mut SynapseApp) {
    // opacity: filter_t lerps 0→1; multiply into every alpha so the whole
    // bar fades in/out without height changes
    let opacity = app.filter_t;

    let Some(graph) = app.graph.as_ref() else {
        ui.horizontal_centered(|ui| {
            let a = (opacity * 0xee as f32) as u8;
            ui.label(RichText::new("SYNAPSE").monospace().size(12.0).strong()
                .color(Color32::from_rgba_unmultiplied(a, a, a, a)));
        });
        return;
    };

    let node_count  = graph.nodes.len();
    let edge_count: usize = graph.nodes.values().map(|n| n.connects.len()).sum();
    let claudes     = graph.meta.claudes.clone();
    let project     = graph.meta.project.clone();
    let _ = graph;

    ui.horizontal_centered(|ui| {
        // Title — fades with opacity
        let title_a = (opacity * 0xee as f32) as u8;
        let dim_a   = (opacity * 100.0)       as u8;
        ui.label(RichText::new("SYNAPSE").monospace().size(12.0).strong()
            .color(Color32::from_rgba_unmultiplied(title_a, title_a, title_a, title_a)));
        ui.label(RichText::new(&project).monospace().size(10.0)
            .color(Color32::from_rgba_unmultiplied(dim_a, dim_a, dim_a, dim_a)));
        ui.separator();

        // Stats
        ui.label(RichText::new(format!("{node_count} nodes  {edge_count} edges"))
            .monospace().size(10.0)
            .color(Color32::from_rgba_unmultiplied(dim_a, dim_a, dim_a, dim_a)));
        ui.separator();

        // ── Type filter chips ─────────────────────────────────────────────
        // Pure painter draws — no egui button widget, no strokes, no borders.
        // Luminosity only: white at varying alpha. Active = dot below + brighter.

        // 1px separator between stats and buttons: white at 8% alpha
        {
            let sep_a = (0.08 * opacity * 255.0) as u8;
            let (sep_rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 20.0), egui::Sense::hover());
            ui.painter().rect_filled(sep_rect, 0.0_f32, Color32::from_white_alpha(sep_a));
        }

        let cursor_pos = app.cursor_pos;
        ui.spacing_mut().item_spacing.x = 6.0;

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
            let active = app.active_types.contains(&node_type);

            // Wider button to accommodate the color dot on the left (22px extra)
            let btn_w = label.len() as f32 * 7.0 + 32.0;
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(btn_w, 22.0),
                egui::Sense::click(),
            );

            // Glow: distance [0, 80px] → intensity [1, 0]
            let glow = cursor_pos.map(|cp| {
                (1.0_f32 - cp.distance(rect.center()) / 80.0).clamp(0.0, 1.0)
            }).unwrap_or(0.0);

            // 20% resting bg, 80% resting text; glow adds up to +10% each
            let bg_a   = (0.20 + glow * 0.10).min(0.30) * opacity;
            let text_a = (0.80 + glow * 0.10).min(0.90) * opacity;

            let bg_color   = Color32::from_white_alpha((bg_a   * 255.0) as u8);
            let text_color = Color32::from_white_alpha((text_a * 255.0) as u8);

            let painter = ui.painter();
            painter.rect_filled(rect, 6.0_f32, bg_color);

            // Color dot: 4px radius, type palette color at 90% alpha
            let dot_center = egui::pos2(rect.left() + 10.0, rect.center().y);
            let dot_color = Color32::from_rgba_unmultiplied(
                color.r(), color.g(), color.b(),
                (0.90 * opacity * 255.0) as u8,
            );
            painter.circle_filled(dot_center, 4.0_f32, dot_color);

            // Active state: white ring around dot
            if active {
                painter.circle_stroke(
                    dot_center,
                    4.0_f32,
                    egui::Stroke::new(1.0_f32, Color32::from_white_alpha((0.60 * opacity * 255.0) as u8)),
                );
            }

            // Label text: left-aligned, starting at left + 22px
            painter.text(
                egui::pos2(rect.left() + 22.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label.to_uppercase(),
                FontId::proportional(10.5),
                text_color,
            );

            if resp.clicked() {
                if active { app.active_types.remove(&node_type); }
                else      { app.active_types.insert(node_type); }
            }
        }

        // Unconditional repaint — glow must track cursor on every frame
        ui.ctx().request_repaint();

        if !app.active_types.is_empty() {
            ui.separator();
            let clear_a = (opacity * 100.0) as u8;
            if ui.add(egui::Button::new(
                RichText::new("clear").monospace().size(9.0)
                    .color(Color32::from_rgba_unmultiplied(clear_a, clear_a, clear_a, clear_a))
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
