use egui::{Color32, FontId, RichText, Ui};

use crate::{graph, SynapseApp};

// ── Sidebar (left panel) ───────────────────────────────────────────────────

pub fn sidebar(ui: &mut Ui, app: &mut SynapseApp) {
    let available_h = ui.available_height();
    let search_h    = 52.0_f32;

    ui.allocate_ui(egui::vec2(220.0, (available_h - search_h).max(0.0)), |ui| {
        egui::ScrollArea::vertical()
            .id_source("sidebar_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.0);

                section_header(ui, "PROJECTS");

                let t = ui.ctx().input(|i| i.time) as f32;
                let mut switch_to: Option<usize> = None;

                if app.projects.is_empty() {
                    let name = app.graph_path.file_stem()
                        .and_then(|s| s.to_str()).unwrap_or("project");
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        dot(ui, Color32::from_gray(80));
                        ui.label(RichText::new(name)
                            .font(FontId::proportional(12.0))
                            .color(Color32::from_gray(220)));
                    });
                } else {
                    for (idx, proj) in app.projects.iter().enumerate() {
                        let is_sel    = idx == app.selected_project;
                        let is_active = app.active_projects.contains(&proj.graph);
                        let hours_ago = crate::time_ago_hours(&proj.last_active);

                        let dot_color = if is_active {
                            let pulse = 0.65 + 0.35 * (t * std::f32::consts::PI * 1.4).sin();
                            Color32::from_rgba_premultiplied(60, 200, 90, (pulse * 220.0) as u8)
                        } else if hours_ago < 8 {
                            Color32::from_rgb(200, 180, 50)
                        } else {
                            Color32::from_gray(70)
                        };

                        let node_count = app.project_graphs.get(&proj.graph)
                            .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
                            .unwrap_or(0);

                        let (row_rect, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 28.0),
                            egui::Sense::click(),
                        );
                        let bg = if is_sel { Color32::from_white_alpha(10) }
                                 else if resp.hovered() { Color32::from_white_alpha(5) }
                                 else { Color32::TRANSPARENT };
                        ui.painter().rect_filled(row_rect, 0.0_f32, bg);

                        ui.painter().circle_filled(
                            egui::pos2(row_rect.min.x + 14.0, row_rect.center().y),
                            3.5_f32, dot_color,
                        );
                        ui.painter().text(
                            egui::pos2(row_rect.min.x + 26.0, row_rect.center().y - 3.0),
                            egui::Align2::LEFT_CENTER,
                            &proj.name,
                            FontId::proportional(12.0),
                            if is_sel { Color32::from_gray(230) } else { Color32::from_gray(170) },
                        );
                        let ago = crate::time_ago(&proj.last_active);
                        ui.painter().text(
                            egui::pos2(row_rect.min.x + 26.0, row_rect.center().y + 8.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{node_count} nodes · {ago}"),
                            FontId::monospace(9.0),
                            Color32::from_gray(85),
                        );

                        if resp.clicked() { switch_to = Some(idx); }
                    }
                }

                if let Some(idx) = switch_to { app.switch_project(idx); }

                section_header(ui, "AGENTS");

                if let Some(ref graph) = app.graph {
                    let claudes = graph.meta.claudes.clone();
                    for name in &claudes {
                        if name.starts_with("root_") { continue; }
                        let root_id = format!("root_{name}");
                        let color   = graph.nodes.get(&root_id)
                            .map(|n| graph::node_color(n, &claudes))
                            .unwrap_or(Color32::from_gray(100));
                        let count = graph.nodes.values()
                            .filter(|n| &n.created_by == name && !n.id.starts_with("root_"))
                            .count();
                        let is_on = app.active_claudes.contains(name);

                        let (row, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 22.0),
                            egui::Sense::click(),
                        );
                        if resp.hovered() || is_on {
                            ui.painter().rect_filled(row, 0.0_f32,
                                Color32::from_white_alpha(if is_on { 12 } else { 5 }));
                        }
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(
                                egui::pos2(row.min.x + 14.0, row.center().y),
                                egui::vec2(8.0, 8.0),
                            ),
                            2.0_f32, color,
                        );
                        ui.painter().text(
                            egui::pos2(row.min.x + 26.0, row.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("{name} · {count}n"),
                            FontId::proportional(11.0),
                            if is_on { Color32::from_gray(220) } else { Color32::from_gray(150) },
                        );
                        if resp.clicked() {
                            if is_on { app.active_claudes.remove(name); }
                            else      { app.active_claudes.insert(name.clone()); }
                        }
                    }
                }

                // ── SAFEGUARDS ───────────────────────────────────────────
                // Only shown if any safeguards exist across all loaded graphs
                let all_safeguards: Vec<(String, String, String, String)> = {
                    let mut sg = vec![];
                    for (gp, g) in &app.project_graphs {
                        for node in g.nodes.values() {
                            if node.node_type == graph::NodeType::Safeguard {
                                sg.push((gp.clone(), node.id.clone(), node.created_by.clone(), node.summary.clone()));
                            }
                        }
                    }
                    sg
                };
                // Also check selected project
                if let Some(ref g) = app.graph {
                    for node in g.nodes.values() {
                        if node.node_type == graph::NodeType::Safeguard {
                            let gp = app.graph_path.to_string_lossy().to_string();
                            if !all_safeguards.iter().any(|(p, id, ..)| p == &gp && id == &node.id) {
                                // won't reach here since project_graphs includes selected, but safety
                            }
                        }
                    }
                }

                if !all_safeguards.is_empty() {
                    ui.add_space(10.0);
                    // Red section header
                    let (hdr_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 14.0), egui::Sense::hover(),
                    );
                    ui.painter().text(
                        egui::pos2(hdr_rect.min.x + 10.0, hdr_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("SAFEGUARDS  {} ⚠", all_safeguards.len()),
                        FontId::monospace(8.5),
                        Color32::from_rgb(0xff, 0x55, 0x55),
                    );
                    ui.add_space(2.0);

                    // Per-agent safeguard counts
                    let mut by_agent: std::collections::HashMap<String, Vec<(String, String, String)>> = std::collections::HashMap::new();
                    for (gp, nid, agent, summary) in &all_safeguards {
                        by_agent.entry(agent.clone()).or_default().push((gp.clone(), nid.clone(), summary.clone()));
                    }

                    let mut sg_jump: Option<(String, String)> = None;
                    for (agent, entries) in &by_agent {
                        let last_summary = entries.last().map(|(_, _, s)| s.as_str()).unwrap_or("");
                        let short = if last_summary.len() > 24 {
                            format!("{}…", &last_summary[..22])
                        } else { last_summary.to_string() };

                        let (row, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 30.0), egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(5));
                        }
                        // Red dot
                        ui.painter().circle_filled(
                            egui::pos2(row.min.x + 14.0, row.center().y),
                            4.0_f32, Color32::from_rgb(0xff, 0x33, 0x33),
                        );
                        ui.painter().text(
                            egui::pos2(row.min.x + 26.0, row.center().y - 4.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{agent}  ·  {}", entries.len()),
                            FontId::proportional(11.0),
                            Color32::from_rgb(0xff, 0xaa, 0xaa),
                        );
                        ui.painter().text(
                            egui::pos2(row.min.x + 26.0, row.center().y + 7.0),
                            egui::Align2::LEFT_CENTER,
                            &short,
                            FontId::monospace(9.0),
                            Color32::from_gray(100),
                        );
                        if resp.clicked() {
                            if let Some((gp, nid, _)) = entries.last() {
                                sg_jump = Some((gp.clone(), nid.clone()));
                            }
                        }
                    }
                    if let Some((gp, nid)) = sg_jump {
                        if let Some(idx) = app.projects.iter().position(|p| p.graph == gp) {
                            if idx != app.selected_project { app.switch_project(idx); }
                        }
                        app.selected = Some(nid);
                    }
                }

                // ── RECENT NODES ─────────────────────────────────────────
                section_header(ui, "RECENT NODES");

                let recents = {
                    let mut r = app.recent_nodes();
                    // Safeguards always at top regardless of timestamp
                    r.sort_by(|a, b| {
                        let a_sg = app.project_graphs.get(&a.project_graph)
                            .and_then(|g| g.nodes.get(&a.node_id))
                            .map(|n| n.node_type == graph::NodeType::Safeguard)
                            .unwrap_or(false);
                        let b_sg = app.project_graphs.get(&b.project_graph)
                            .and_then(|g| g.nodes.get(&b.node_id))
                            .map(|n| n.node_type == graph::NodeType::Safeguard)
                            .unwrap_or(false);
                        b_sg.cmp(&a_sg).then(b.timestamp.cmp(&a.timestamp))
                    });
                    r
                };
                let mut jump: Option<(String, String)> = None;
                for rn in &recents {
                    let is_sg = app.project_graphs.get(&rn.project_graph)
                        .and_then(|g| g.nodes.get(&rn.node_id))
                        .map(|n| n.node_type == graph::NodeType::Safeguard)
                        .unwrap_or(false);
                    let prefix = if is_sg { "⚠ " } else { "" };
                    let short = if rn.summary.len() > 28 {
                        format!("{prefix}{}…", &rn.summary[..26])
                    } else {
                        format!("{prefix}{}", rn.summary)
                    };
                    let ago = crate::time_ago(&rn.timestamp);

                    let (row, resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 30.0),
                        egui::Sense::click(),
                    );
                    if resp.hovered() {
                        ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(5));
                    }
                    ui.painter().text(
                        egui::pos2(row.min.x + 10.0, row.center().y - 4.0),
                        egui::Align2::LEFT_CENTER,
                        &short,
                        FontId::proportional(11.0),
                        if is_sg { Color32::from_rgb(0xff, 0xaa, 0xaa) } else { Color32::from_gray(190) },
                    );
                    ui.painter().text(
                        egui::pos2(row.min.x + 10.0, row.center().y + 7.0),
                        egui::Align2::LEFT_CENTER,
                        format!("{} · {}", rn.agent, ago),
                        FontId::monospace(9.0),
                        Color32::from_gray(85),
                    );
                    if resp.clicked() {
                        jump = Some((rn.project_graph.clone(), rn.node_id.clone()));
                    }
                }

                if let Some((gp, nid)) = jump {
                    if let Some(idx) = app.projects.iter().position(|p| p.graph == gp) {
                        if idx != app.selected_project { app.switch_project(idx); }
                    }
                    app.selected = Some(nid);
                }
            });
    });

    ui.add(egui::Separator::default().spacing(0.0));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.search_query)
                .hint_text("Search…")
                .desired_width(196.0)
                .font(FontId::proportional(11.0)),
        );
    });

    if !app.search_query.is_empty() {
        let query  = app.search_query.to_lowercase();
        let tokens: Vec<&str> = query.split_whitespace().collect();

        let mut results: Vec<(usize, String, String, String)> = vec![];
        for (gp, g) in &app.project_graphs {
            for node in g.nodes.values() {
                if node.id.starts_with("root_") { continue; }
                let hay = format!(
                    "{} {} {}",
                    node.summary.to_lowercase(),
                    graph::node_detail_text(node).to_lowercase(),
                    node.tags.join(" ").to_lowercase(),
                );
                let score = tokens.iter().filter(|&&t| hay.contains(t)).count();
                if score > 0 {
                    results.push((score, gp.clone(), node.id.clone(), node.summary.clone()));
                }
            }
        }
        results.sort_by(|a, b| b.0.cmp(&a.0));
        results.truncate(5);

        let mut jump: Option<(String, String)> = None;
        for (_sc, gp, nid, summary) in &results {
            let short = if summary.len() > 26 { format!("{}…", &summary[..24]) } else { summary.clone() };
            let (row, resp) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 22.0),
                egui::Sense::click(),
            );
            if resp.hovered() {
                ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
            }
            ui.painter().text(
                egui::pos2(row.min.x + 8.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                &short,
                FontId::proportional(10.0),
                Color32::from_gray(180),
            );
            if resp.clicked() {
                jump = Some((gp.clone(), nid.clone()));
                app.search_query.clear();
            }
        }

        if let Some((gp, nid)) = jump {
            if let Some(idx) = app.projects.iter().position(|p| p.graph == gp) {
                if idx != app.selected_project { app.switch_project(idx); }
            }
            app.selected = Some(nid);
        }
    }
}

fn section_header(ui: &mut Ui, label: &str) {
    ui.add_space(10.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 14.0), egui::Sense::hover(),
    );
    ui.painter().text(
        egui::pos2(rect.min.x + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::monospace(8.5),
        Color32::from_gray(90),
    );
    ui.add_space(2.0);
}

fn dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5_f32, color);
}

// ── Filter bar (top header) ────────────────────────────────────────────────

pub fn filter_bar(ui: &mut Ui, app: &mut SynapseApp) {
    let opacity = app.filter_bar_t;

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

            // No box — text brightness only: 50% resting → 95% at full glow
            let text_a = (0.50 + glow * 0.45).min(0.95) * opacity;
            let text_color = Color32::from_white_alpha((text_a * 255.0) as u8);

            let painter = ui.painter();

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

// ── Detail panel ───────────────────────────────────────────────────────────

pub fn detail_panel(ui: &mut Ui, app: &mut SynapseApp) {
    let Some(node_id) = app.selected.clone() else { return; };
    let color  = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| graph::node_color(n, &app.graph.as_ref().unwrap().meta.claudes))
        .unwrap_or(Color32::from_gray(100));
    let radius = app.graph.as_ref()
        .map(|g| graph::node_radius(&node_id, g, &app.back_links))
        .unwrap_or(8.0);
    let op = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(graph::node_opacity)
        .unwrap_or(1.0);

    let type_str = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| format!("{:?}", n.node_type).to_lowercase())
        .unwrap_or_default();
    let created_by = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.created_by.clone())
        .unwrap_or_default();
    let tags_str = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.tags.join(", "))
        .unwrap_or_default();
    let status_str = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| format!("{:?}", n.status).to_lowercase().replace('_', "-"))
        .unwrap_or_default();

    // ── Header ────────────────────────────────────────────────────────────
    egui::Frame::none()
        .fill(color.gamma_multiply(0.15))
        .inner_margin(egui::Margin::symmetric(16.0, 10.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 5.0, color.gamma_multiply(op));
                ui.label(RichText::new(&type_str).monospace().size(9.0)
                    .color(color.gamma_multiply(0.9)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Copy ID button
                    if ui.add(egui::Button::new(
                        RichText::new("⎘").size(10.0).color(Color32::from_gray(120))
                    ).frame(false)).on_hover_text("Copy ID").clicked() {
                        ui.output_mut(|o| o.copied_text = node_id.clone());
                    }
                    ui.label(RichText::new(&node_id[..node_id.len().min(8)])
                        .monospace().size(9.0).color(Color32::from_gray(100)));
                });
            });
        });

    // ── Scroll content ────────────────────────────────────────────────────
    let mut summary_edit: Option<String> = None;
    let mut detail_edit:  bool = false;
    let mut select_node:  Option<String> = None;
    let mut delete_node   = false;

    egui::ScrollArea::vertical()
        .id_source("detail_scroll")
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let pad = egui::Margin::symmetric(16.0, 8.0);

            // Editable summary
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(node) = app.graph.as_mut().and_then(|g| g.nodes.get_mut(&node_id)) {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut node.summary)
                            .font(FontId::proportional(13.0))
                            .text_color(Color32::from_gray(220))
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    if r.changed() {
                        summary_edit = Some(node.summary.clone());
                    }
                }
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Metadata row
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    kv(ui, "by",     &created_by);
                    kv(ui, "size",   &format!("{radius:.0}px"));
                    kv(ui, "status", &status_str);
                    if !tags_str.is_empty() { kv(ui, "tags", &tags_str); }
                });
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Editable detail (editable only for string values; structured types shown read-only)
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                if let Some(node) = app.graph.as_mut().and_then(|g| g.nodes.get_mut(&node_id)) {
                    if let serde_json::Value::String(ref mut s) = node.detail {
                        let r = ui.add(
                            egui::TextEdit::multiline(s)
                                .font(FontId::monospace(10.0))
                                .text_color(Color32::from_gray(170))
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .desired_rows(4),
                        );
                        if r.changed() { detail_edit = true; }
                    } else {
                        let text = serde_json::to_string_pretty(&node.detail).unwrap_or_default();
                        ui.label(RichText::new(&text).monospace().size(10.0)
                            .color(Color32::from_gray(170)));
                    }
                }
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Connections
            let out_links: Vec<String> = app.graph.as_ref()
                .and_then(|g| g.nodes.get(&node_id))
                .map(|n| n.connects.iter()
                    .filter(|id| app.graph.as_ref().map(|g| g.nodes.contains_key(*id)).unwrap_or(false))
                    .cloned().collect())
                .unwrap_or_default();
            let in_links: Vec<String> = app.back_links.get(node_id.as_str())
                .cloned().unwrap_or_default();

            if !out_links.is_empty() || !in_links.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if !out_links.is_empty() {
                        ui.label(RichText::new("CONNECTS TO").monospace().size(8.0)
                            .color(Color32::from_gray(80)));
                        for id in &out_links {
                            if let Some(nid) = link_row_clickable(ui, id, app.graph.as_ref().unwrap()) {
                                select_node = Some(nid);
                            }
                        }
                        ui.add_space(4.0);
                    }
                    if !in_links.is_empty() {
                        ui.label(RichText::new("REFERENCED BY").monospace().size(8.0)
                            .color(Color32::from_gray(80)));
                        for id in &in_links {
                            if let Some(nid) = link_row_clickable(ui, id, app.graph.as_ref().unwrap()) {
                                select_node = Some(nid);
                            }
                        }
                    }
                });
                ui.add(egui::Separator::default().spacing(0.0));
            }

            // Delete button
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // Use a persistent bool for confirm state
                let confirm_id = ui.id().with("del_confirm");
                let confirming: bool = ui.data(|d| d.get_temp(confirm_id).unwrap_or(false));
                if confirming {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Delete this node?").size(11.0)
                            .color(Color32::from_rgb(220, 80, 80)));
                        if ui.button(RichText::new("Yes, delete").size(10.0)
                            .color(Color32::from_rgb(220, 80, 80))).clicked()
                        {
                            delete_node = true;
                            ui.data_mut(|d| d.remove::<bool>(confirm_id));
                        }
                        if ui.button(RichText::new("Cancel").size(10.0)
                            .color(Color32::from_gray(130))).clicked()
                        {
                            ui.data_mut(|d| d.remove::<bool>(confirm_id));
                        }
                    });
                } else if ui.add(egui::Button::new(
                    RichText::new("Delete node").size(10.0).color(Color32::from_gray(100))
                ).frame(false)).clicked() {
                    ui.data_mut(|d| d.insert_temp(confirm_id, true));
                }
            });
        });

    // Apply edits after scroll area releases borrows
    if summary_edit.is_some() || detail_edit {
        // Auto-save to graph file
        if let Some(ref graph) = app.graph {
            if let Err(e) = graph::save(&app.graph_path, graph) {
                eprintln!("[synapse-app] detail save: {e}");
            }
        }
    }
    if let Some(nid) = select_node {
        app.selected = Some(nid);
    }
    if delete_node {
        if let Some(ref mut graph) = app.graph {
            graph.nodes.remove(&node_id);
            // Remove from all connects lists
            for n in graph.nodes.values_mut() {
                n.connects.retain(|id| id != &node_id);
            }
            if let Err(e) = graph::save(&app.graph_path, graph) {
                eprintln!("[synapse-app] delete save: {e}");
            }
        }
        app.selected = None;
        // Remove from sim
        app.sim.nodes.retain(|n| n.id != node_id);
        // Rebuild back_links
        if let Some(ref graph) = app.graph {
            app.back_links = graph::back_links(graph);
        }
    }
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn kv(ui: &mut Ui, key: &str, val: &str) {
    ui.label(RichText::new(key).monospace().size(9.0).color(Color32::from_gray(80)));
    ui.label(RichText::new(val).monospace().size(9.0).color(Color32::from_gray(170)));
    ui.add_space(8.0);
}

fn link_row_clickable(ui: &mut Ui, id: &str, graph: &graph::Graph) -> Option<String> {
    let short_id = &id[..id.len().min(8)];
    if let Some(n) = graph.nodes.get(id) {
        let c = graph::node_color(n, &graph.meta.claudes);
        let resp = ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, c);
            ui.add(egui::Label::new(
                RichText::new(format!("{short_id}  {}", &n.summary))
                    .monospace().size(9.0).color(Color32::from_gray(150))
            ).sense(egui::Sense::click()))
        });
        if resp.inner.clicked() {
            return Some(id.to_string());
        }
    }
    None
}
