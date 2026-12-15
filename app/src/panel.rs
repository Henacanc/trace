use egui::{Color32, FontId, Label, RichText, TextWrapMode, Ui};

use crate::{graph, SynapseApp};

fn fade(c: Color32, t: f32) -> Color32 {
    let [r, g, b, a] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * t.clamp(0.0, 1.0)) as u8)
}

// ── Sidebar (left panel) ───────────────────────────────────────────────────

pub fn sidebar(ui: &mut Ui, app: &mut SynapseApp) {
    let available_h = ui.available_height();
    let search_h    = 52.0_f32;

    ui.allocate_ui(egui::vec2(260.0, (available_h - search_h).max(0.0)), |ui| {
        egui::ScrollArea::vertical()
            .id_source("sidebar_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.0);

                let _ = collapsible_section(ui, app, "PROJECTS"); // always expanded for now — keep visible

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

                        let has_safeguards = app.project_graphs.get(&proj.graph)
                            .map(|g| graph::safeguard_count(g) > 0)
                            .unwrap_or(false);
                        let dot_color = if has_safeguards {
                            Color32::from_rgb(0xff, 0x33, 0x33)
                        } else if is_active {
                            let pulse = 0.65 + 0.35 * (t * std::f32::consts::PI * 1.4).sin();
                            Color32::from_rgba_premultiplied(60, 200, 90, (pulse * 220.0) as u8)
                        } else if hours_ago < 2 {
                            let pulse = 0.6 + 0.4 * (t * std::f32::consts::PI * 1.2).sin();
                            Color32::from_rgba_premultiplied(60, 200, 90, (pulse * 180.0) as u8)
                        } else if hours_ago < 8 {
                            Color32::from_rgb(200, 180, 50)
                        } else {
                            Color32::from_gray(70)
                        };

                        let node_count = app.project_graphs.get(&proj.graph)
                            .map(|g| g.nodes.values().filter(|n| !n.id.starts_with("root_")).count())
                            .unwrap_or(0);

                        let name_prefix = if proj.parent.is_some() { "  └ " } else { "" };
                        let icon = proj.icon.as_deref().unwrap_or("");
                        let display_name = format!("{name_prefix}{icon}{}{}", if icon.is_empty() { "" } else { " " }, proj.name);
                        let ago = crate::time_ago(&proj.last_active);
                        let t = app.sidebar_t;

                        let sidebar_max_x = ui.available_rect_before_wrap().max.x;
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(28.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add_space(7.0);
                                    // T1 selected, T2 unselected
                                    let name_col = if is_sel {
                                        Color32::from_rgb(0xf4, 0xf4, 0xf5)
                                    } else {
                                        Color32::from_rgb(0xa0, 0xa0, 0xac)
                                    };
                                    ui.add(Label::new(RichText::new(&display_name)
                                        .font(FontId::proportional(12.0))
                                        .color(fade(name_col, t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(format!("{node_count} nodes  ·  {ago}"))
                                        .font(FontId::proportional(10.0))
                                        .color(fade(Color32::from_rgb(0x52, 0x52, 0x62), t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(7.0);
                                });
                            });
                        });
                        let mut row_rect = inner.response.rect;
                        row_rect.max.x = sidebar_max_x;
                        let resp = ui.interact(row_rect, ui.id().with(("proj", idx)), egui::Sense::click());
                        if is_sel {
                            // Indigo tint fill — brighter for clear selection
                            ui.painter().rect_filled(row_rect, 0.0_f32,
                                Color32::from_rgba_premultiplied(99, 102, 241, 32));
                            // 2px left accent strip
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(row_rect.min, egui::vec2(2.0, row_rect.height())),
                                0.0_f32, Color32::from_rgb(0x63, 0x66, 0xf1),
                            );
                        } else if resp.hovered() {
                            ui.painter().rect_filled(row_rect, 0.0_f32, Color32::from_white_alpha(8));
                        }
                        // Status dot (small)
                        ui.painter().circle_filled(
                            egui::pos2(row_rect.min.x + 6.0, row_rect.center().y),
                            2.5_f32, dot_color,
                        );
                        // Folder icon
                        let folder_col = if is_sel {
                            Color32::from_rgb(0x63, 0x66, 0xf1)
                        } else {
                            Color32::from_rgb(0x50, 0x50, 0x60)
                        };
                        crate::icons::icon_folder(
                            ui.painter(),
                            egui::pos2(row_rect.min.x + 17.0, row_rect.center().y),
                            12.0, folder_col,
                        );

                        if resp.clicked() { switch_to = Some(idx); }
                    }
                }

                if let Some(idx) = switch_to { app.switch_project(idx); }

                if collapsible_section(ui, app, "AGENTS") {
                    if let Some(ref graph) = app.graph {
                        let claudes = graph.meta.claudes.clone();
                        for name in &claudes {
                            if name.starts_with("root_") { continue; }
                            let count = graph.nodes.values()
                                .filter(|n| &n.created_by == name && !n.id.starts_with("root_"))
                                .count();
                            let is_on = app.active_claudes.contains(name);

                            let ctx_info: Option<(u64, u64)> = graph.nodes.values()
                                .filter(|n| &n.created_by == name)
                                .find_map(|n| {
                                    if let serde_json::Value::Object(ref m) = n.detail {
                                        let used = m.get("context_used").and_then(|v| v.as_u64())?;
                                        let max  = m.get("context_max").and_then(|v| v.as_u64())?;
                                        Some((used, max))
                                    } else { None }
                                });

                            let agents_max_x = ui.available_rect_before_wrap().max.x;
                            let t = app.sidebar_t;
                            let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.add_space(26.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add_space(5.0);
                                        let name_col = if is_on {
                                            Color32::from_rgb(0xf4, 0xf4, 0xf5)
                                        } else {
                                            Color32::from_rgb(0xa0, 0xa0, 0xac)
                                        };
                                        ui.add(Label::new(RichText::new(format!("{name}"))
                                            .font(FontId::proportional(11.5))
                                            .color(fade(name_col, t)))
                                            .wrap_mode(TextWrapMode::Wrap));
                                        ui.add(Label::new(RichText::new(format!("{count} nodes"))
                                            .font(FontId::proportional(10.0))
                                            .color(fade(Color32::from_rgb(0x52, 0x52, 0x62), t)))
                                            .wrap_mode(TextWrapMode::Wrap));
                                        if let Some((ctx_used, ctx_max)) = ctx_info {
                                            let pct = (ctx_used as f32 / ctx_max.max(1) as f32).clamp(0.0, 1.0);
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(ui.available_width() - 10.0, 2.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(bar_rect, 1.0_f32, Color32::from_white_alpha(12));
                                            let bar_fill = if pct >= 0.90 {
                                                Color32::from_rgb(0xf8, 0x71, 0x71)
                                            } else {
                                                Color32::from_white_alpha(90)
                                            };
                                            ui.painter().rect_filled(
                                                egui::Rect::from_min_size(bar_rect.min, egui::vec2(bar_rect.width() * pct, 2.0)),
                                                1.0_f32, bar_fill,
                                            );
                                        }
                                        ui.add_space(5.0);
                                    });
                                });
                            });
                            let mut row = inner.response.rect;
                            row.max.x = agents_max_x;
                            let resp = ui.interact(row, ui.id().with(("agent", name.as_str())), egui::Sense::click());
                            if is_on {
                                ui.painter().rect_filled(row, 0.0_f32,
                                    Color32::from_rgba_premultiplied(99, 102, 241, 24));
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(row.min, egui::vec2(2.0, row.height())),
                                    0.0_f32, Color32::from_rgb(0x63, 0x66, 0xf1),
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
                            }
                            // White circle indicator
                            let dot_a = if is_on { 200u8 } else { 60u8 };
                            ui.painter().circle_filled(
                                egui::pos2(row.min.x + 14.0, row.center().y),
                                3.5_f32, Color32::from_white_alpha(dot_a),
                            );
                            if resp.clicked() {
                                if is_on { app.active_claudes.remove(name); }
                                else      { app.active_claudes.insert(name.clone()); }
                            }
                        }
                    }
                }

                // ── SAFEGUARDS ───────────────────────────────────────────
                // Only shown if any safeguards exist across all loaded graphs
                let all_safeguards: Vec<(String, String, String, String)> = {
                    let mut sg = vec![];
                    // Sort project paths for deterministic order
                    let mut proj_keys: Vec<&String> = app.project_graphs.keys().collect();
                    proj_keys.sort();
                    for gp in proj_keys {
                        let g = &app.project_graphs[gp];
                        // Sort nodes by ID for deterministic order
                        let mut nodes: Vec<&graph::Node> = g.nodes.values()
                            .filter(|n| n.node_type == graph::NodeType::Safeguard)
                            .collect();
                        nodes.sort_by_key(|n| n.id.as_str());
                        for node in nodes {
                            sg.push((gp.clone(), node.id.clone(), node.created_by.clone(), node.summary.clone()));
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
                    ui.add_space(12.0);
                    // Red section header
                    let (hdr_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 20.0), egui::Sense::hover(),
                    );
                    let sg_col = Color32::from_rgb(0xdd, 0x44, 0x44);
                    crate::icons::icon_warning(ui.painter(), egui::pos2(hdr_rect.min.x + 10.0, hdr_rect.center().y), 11.0, sg_col);
                    ui.painter().text(
                        egui::pos2(hdr_rect.min.x + 22.0, hdr_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("SAFEGUARDS  {}", all_safeguards.len()),
                        FontId::proportional(10.0),
                        sg_col,
                    );
                    ui.add_space(2.0);

                    // Per-agent safeguard counts
                    let mut by_agent: std::collections::HashMap<String, Vec<(String, String, String)>> = std::collections::HashMap::new();
                    for (gp, nid, agent, summary) in &all_safeguards {
                        by_agent.entry(agent.clone()).or_default().push((gp.clone(), nid.clone(), summary.clone()));
                    }

                    let mut sg_jump: Option<(String, String)> = None;
                    let mut by_agent_sorted: Vec<(&String, &Vec<(String, String, String)>)> =
                        by_agent.iter().collect();
                    by_agent_sorted.sort_by_key(|(k, _)| k.as_str());
                    for (agent, entries) in by_agent_sorted {
                        let last_summary = entries.last().map(|(_, _, s)| s.as_str()).unwrap_or("");
                        let short = if last_summary.chars().count() > 24 {
                            let cut: String = last_summary.chars().take(22).collect();
                            format!("{cut}…")
                        } else { last_summary.to_string() };

                        let sg_max_x = ui.available_rect_before_wrap().max.x;
                        let t = app.sidebar_t;
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(26.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.add_space(3.0);
                                    ui.add(Label::new(RichText::new(format!("{agent}  ·  {}", entries.len()))
                                        .font(FontId::proportional(11.0))
                                        .color(fade(Color32::from_rgb(0xff, 0xaa, 0xaa), t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(&short)
                                        .font(FontId::proportional(10.0))
                                        .color(fade(Color32::from_gray(110), t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(3.0);
                                });
                            });
                        });
                        let mut row = inner.response.rect;
                        row.max.x = sg_max_x;
                        let resp = ui.interact(row, ui.id().with(("sg", agent.as_str())), egui::Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
                        }
                        ui.painter().circle_filled(
                            egui::pos2(row.min.x + 14.0, row.center().y),
                            4.0_f32, Color32::from_rgb(0xff, 0x33, 0x33),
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

                // ── RECENT NODES (12 entries, time-grouped) ───────────────
                if collapsible_section(ui, app, "RECENT NODES") {
                    let recents = {
                        let mut r: Vec<crate::RecentNode> = app.project_graphs.iter()
                            .flat_map(|(gp, g)| {
                                let proj_name = app.projects.iter()
                                    .find(|p| &p.graph == gp)
                                    .map(|p| p.name.clone())
                                    .unwrap_or_default();
                                g.nodes.values()
                                    .filter(|n| !n.id.starts_with("root_"))
                                    .map(move |n| crate::RecentNode {
                                        project_graph: gp.clone(),
                                        project_name:  proj_name.clone(),
                                        node_id:   n.id.clone(),
                                        summary:   n.summary.clone(),
                                        agent:     n.created_by.clone(),
                                        timestamp: n.timestamp.clone(),
                                    })
                            })
                            .collect();
                        // Safeguards at top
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
                        r.truncate(12);
                        r
                    };

                    let mut jump: Option<(String, String)> = None;
                    let mut last_group = "";
                    for rn in &recents {
                        let secs = crate::time_ago_hours(&rn.timestamp);
                        let group = if secs == 0 { "just now" }
                            else if secs < 24    { "today" }
                            else if secs < 48    { "yesterday" }
                            else                 { "earlier" };

                        if group != last_group {
                            last_group = group;
                            ui.add_space(6.0);
                            let (gr, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
                            ui.painter().text(
                                egui::pos2(gr.min.x + 10.0, gr.center().y),
                                egui::Align2::LEFT_CENTER,
                                group.to_uppercase(),
                                FontId::proportional(9.5),
                                Color32::from_gray(55),
                            );
                        }

                        let is_sg = app.project_graphs.get(&rn.project_graph)
                            .and_then(|g| g.nodes.get(&rn.node_id))
                            .map(|n| n.node_type == graph::NodeType::Safeguard)
                            .unwrap_or(false);
                        let display_text = rn.summary.clone();
                        let ago = crate::time_ago(&rn.timestamp);

                        let recents_max_x = ui.available_rect_before_wrap().max.x;
                        let t = app.sidebar_t;
                        let node_type_str = app.project_graphs.get(&rn.project_graph)
                            .and_then(|g| g.nodes.get(&rn.node_id))
                            .map(|n| n.node_type.to_string())
                            .unwrap_or_default();
                        let text_col = if is_sg { Color32::from_rgb(0xff, 0xaa, 0xaa) } else { Color32::from_gray(200) };
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(22.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add_space(3.0);
                                    // Up to 3 lines via word wrap
                                    ui.add(Label::new(RichText::new(&display_text)
                                        .font(FontId::proportional(11.0))
                                        .color(fade(text_col, t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(format!("{} · {ago}", rn.agent))
                                        .font(FontId::proportional(9.5))
                                        .color(fade(Color32::from_gray(95), t)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(3.0);
                                });
                            });
                        });
                        let mut row = inner.response.rect;
                        row.max.x = recents_max_x;
                        let resp = ui.interact(row, ui.id().with(("rn", rn.node_id.as_str())), egui::Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
                        }
                        // Node-type icon on the left (safeguard gets red warning, others get type-specific)
                        let type_icon_col = if is_sg {
                            Color32::from_rgb(0xf8, 0x71, 0x71)
                        } else {
                            Color32::from_gray(85)
                        };
                        crate::icons::icon_node_type(
                            ui.painter(),
                            egui::pos2(row.min.x + 11.0, row.center().y),
                            10.0,
                            type_icon_col,
                            &node_type_str,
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
                .desired_width(236.0)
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
            let short = if summary.chars().count() > 26 {
                let cut: String = summary.chars().take(24).collect();
                format!("{cut}…")
            } else { summary.clone() };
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



fn collapsible_section(ui: &mut Ui, app: &mut SynapseApp, label: &'static str) -> bool {
    ui.add_space(10.0);
    let is_collapsed = app.sidebar_collapsed.contains(label);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 20.0), egui::Sense::click(),
    );
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0_f32, Color32::from_white_alpha(4));
    }
    let icon_col = Color32::from_rgb(0x60, 0x60, 0x70);
    let icon_cx  = rect.min.x + 9.0;
    let icon_cy  = rect.center().y;
    if is_collapsed {
        crate::icons::chevron_right(ui.painter(), egui::pos2(icon_cx, icon_cy), 7.0, icon_col);
    } else {
        crate::icons::chevron_down(ui.painter(), egui::pos2(icon_cx, icon_cy), 7.0, icon_col);
    }
    ui.painter().text(
        egui::pos2(rect.min.x + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(9.5),
        icon_col,
    );
    if resp.clicked() {
        if is_collapsed { app.sidebar_collapsed.remove(label); }
        else            { app.sidebar_collapsed.insert(label); }
    }
    ui.add_space(2.0);
    !is_collapsed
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
            ui.label(RichText::new("SYNAPSE").size(13.0).strong()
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
        ui.label(RichText::new("SYNAPSE").size(13.0).strong()
            .color(Color32::from_rgba_unmultiplied(title_a, title_a, title_a, title_a)));
        ui.label(RichText::new(&project).size(10.5)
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

        for (label, _color) in graph::palette_entries() {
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

            // Text-only chips — no color dot
            let btn_w = label.len() as f32 * 7.0 + 14.0;
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(btn_w, 22.0),
                egui::Sense::click(),
            );

            let glow = cursor_pos.map(|cp| {
                (1.0_f32 - cp.distance(rect.center()) / 90.0).clamp(0.0, 1.0)
            }).unwrap_or(0.0);

            // Active: white underline bar; inactive: text brightness only
            let text_a = if active {
                (0.90 * opacity * 255.0) as u8
            } else {
                ((0.38 + glow * 0.50) * opacity * 255.0) as u8
            };
            let text_color = Color32::from_white_alpha(text_a);

            let painter = ui.painter();
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label.to_uppercase(),
                FontId::proportional(10.5),
                text_color,
            );

            // Active: 1.5px white underline
            if active {
                let uy = rect.max.y - 1.5;
                painter.line_segment(
                    [egui::pos2(rect.min.x + 2.0, uy), egui::pos2(rect.max.x - 2.0, uy)],
                    egui::Stroke::new(1.5_f32, Color32::from_white_alpha((opacity * 180.0) as u8)),
                );
            }

            if resp.clicked() {
                if active { app.active_types.remove(&node_type); }
                else      { app.active_types.insert(node_type); }
            }
        }

        // Unconditional repaint — glow tracks cursor every frame
        ui.ctx().request_repaint();

        if !app.active_types.is_empty() {
            ui.separator();
            let clear_a = (opacity * 90.0) as u8;
            if ui.add(egui::Button::new(
                RichText::new("clear").size(9.5)
                    .color(Color32::from_white_alpha(clear_a))
            ).small().frame(false)).clicked() {
                app.active_types.clear();
            }
        }

        // Agent filter — white text chips, active = slightly brighter
        if claudes.len() > 1 {
            ui.separator();
            for claude in &claudes {
                let short = claude.chars().take(8).collect::<String>();
                let active = app.active_claudes.contains(claude);
                let c = if active {
                    Color32::from_white_alpha((opacity * 200.0) as u8)
                } else {
                    Color32::from_white_alpha((opacity * 70.0) as u8)
                };
                if ui.add(egui::Button::new(
                    RichText::new(&short).size(10.0).color(c)
                ).small().frame(false)).clicked() {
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
    let radius = app.graph.as_ref()
        .map(|g| graph::node_radius(&node_id, g, &app.back_links))
        .unwrap_or(8.0);

    let type_str = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| format!("{:?}", n.node_type).to_lowercase())
        .unwrap_or_default();
    let created_by = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.created_by.clone())
        .unwrap_or_default();
    let tags: Vec<String> = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.tags.clone())
        .unwrap_or_default();
    let status_str = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| format!("{:?}", n.status).to_lowercase().replace('_', "-"))
        .unwrap_or_default();
    let timestamp = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.timestamp.clone())
        .unwrap_or_default();
    let is_safeguard = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .map(|n| n.node_type == graph::NodeType::Safeguard)
        .unwrap_or(false);
    // Agent model/effort from detail JSON if present
    let agent_meta: Option<(String, String)> = app.graph.as_ref()
        .and_then(|g| g.nodes.get(&node_id))
        .and_then(|n| {
            if let serde_json::Value::Object(ref m) = n.detail {
                let model  = m.get("model").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let effort = m.get("effort").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !model.is_empty() { Some((model, effort)) } else { None }
            } else { None }
        });

    // ── Header ────────────────────────────────────────────────────────────
    // Header: clean near-black + subtle bottom line, no type colors
    let header_fill = if is_safeguard {
        Color32::from_rgb(0x14, 0x06, 0x06) // very dark red for safeguard
    } else {
        Color32::from_rgb(0x0c, 0x0c, 0x10)
    };
    egui::Frame::none()
        .fill(header_fill)
        .inner_margin(egui::Margin::symmetric(16.0, 12.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // Type label — white text, uppercase, no dot
                let type_col = if is_safeguard {
                    Color32::from_rgb(0xf8, 0x71, 0x71)
                } else {
                    Color32::from_white_alpha(130)
                };
                let type_display = if is_safeguard { "SAFEGUARD".to_string() } else { type_str.to_uppercase() };
                ui.label(RichText::new(type_display).size(10.0)
                    .color(type_col).monospace());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(
                        RichText::new("⎘").size(10.0).color(Color32::from_white_alpha(70))
                    ).frame(false)).on_hover_text("Copy ID").clicked() {
                        ui.output_mut(|o| o.copied_text = node_id.clone());
                    }
                    let short_id: String = node_id.chars().take(8).collect();
                    ui.label(RichText::new(&short_id)
                        .monospace().size(9.5).color(Color32::from_white_alpha(55)));
                });
            });
            if is_safeguard {
                ui.add_space(2.0);
                ui.label(RichText::new("always visible · cannot be filtered")
                    .size(9.0).color(Color32::from_white_alpha(45)));
            }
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

            // Editable summary + copy button (Part 3e)
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let avail = ui.available_width() - 24.0;
                    if let Some(node) = app.graph.as_mut().and_then(|g| g.nodes.get_mut(&node_id)) {
                        let r = ui.add(
                            egui::TextEdit::multiline(&mut node.summary)
                                .font(FontId::proportional(13.0))
                                .text_color(Color32::from_gray(220))
                                .frame(false)
                                .desired_width(avail)
                                .desired_rows(1),
                        );
                        if r.changed() {
                            summary_edit = Some(node.summary.clone());
                        }
                        // Copy summary button
                        if ui.add(egui::Button::new(
                            RichText::new("⎘").size(10.0).color(Color32::from_gray(100))
                        ).frame(false)).on_hover_text("Copy summary").clicked() {
                            ui.output_mut(|o| o.copied_text = node.summary.clone());
                        }
                    }
                });
            });

            ui.add(egui::Separator::default().spacing(0.0));

            // Metadata row — timestamps as "2h ago", agent info (Parts 3a, 3b)
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    kv(ui, "by",     &created_by);
                    // Agent model/effort if available
                    if let Some((model, effort)) = &agent_meta {
                        kv(ui, "model", model);
                        if !effort.is_empty() { kv(ui, "effort", effort); }
                    }
                    kv(ui, "size",   &format!("{radius:.0}px"));
                    kv(ui, "status", &status_str);
                    // Timestamp as relative time + ISO tooltip (Part 3a)
                    let ago = crate::time_ago(&timestamp);
                    let ts_resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("  {ago}"))
                                .monospace().size(9.0).color(Color32::from_gray(80))
                        ).sense(egui::Sense::hover())
                    );
                    ts_resp.on_hover_text(&timestamp);
                });
            });

            // Safeguard extra info (Part 3d) — show original request + refusal reason
            if is_safeguard {
                egui::Frame::none()
                    .fill(Color32::from_rgb(0x1a, 0x04, 0x04))
                    .inner_margin(pad)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if let Some(node) = app.graph.as_ref().and_then(|g| g.nodes.get(&node_id)) {
                            if let serde_json::Value::Object(ref m) = node.detail {
                                if let Some(text) = m.get("text").and_then(|v| v.as_str()) {
                                    ui.label(RichText::new("Detail").size(9.5).color(Color32::from_gray(70)));
                                    ui.add(egui::Label::new(
                                        RichText::new(text).size(10.0).color(Color32::from_rgb(0xff, 0xaa, 0xaa))
                                    ).wrap_mode(egui::TextWrapMode::Wrap));
                                    ui.add_space(4.0);
                                }
                                if let Some(model) = m.get("model").and_then(|v| v.as_str()) {
                                    ui.horizontal(|ui| {
                                        kv(ui, "model", model);
                                        if let Some(prov) = m.get("provider").and_then(|v| v.as_str()) {
                                            kv(ui, "provider", prov);
                                        }
                                    });
                                }
                                if let (Some(used), Some(max)) = (
                                    m.get("context_used").and_then(|v| v.as_u64()),
                                    m.get("context_max").and_then(|v| v.as_u64()),
                                ) {
                                    let pct = used as f32 / max.max(1) as f32;
                                    ui.label(RichText::new(format!("context  {used}k / {max}k  ({:.0}%)", pct * 100.0))
                                        .monospace().size(9.0).color(Color32::from_gray(100)));
                                }
                            }
                        }
                    });
            }

            ui.add(egui::Separator::default().spacing(0.0));

            // Tags as clickable chips (Part 3c)
            if !tags.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        for tag in &tags {
                            let active = app.active_types.is_empty(); // tags filter via search
                            let chip_color = if active { Color32::from_gray(60) } else { Color32::from_gray(40) };
                            let resp = ui.add(egui::Button::new(
                                RichText::new(format!("#{tag}"))
                                    .monospace().size(9.0).color(Color32::from_gray(170))
                            ).fill(chip_color).small());
                            if resp.clicked() {
                                // Insert tag into sidebar search
                                app.search_query = tag.clone();
                            }
                        }
                    });
                });
                ui.add(egui::Separator::default().spacing(0.0));
            }

            ui.add(egui::Separator::default().spacing(0.0));

            // Editable detail + copy button (Part 3e)
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // Copy detail button at top-right
                let detail_text_copy = app.graph.as_ref()
                    .and_then(|g| g.nodes.get(&node_id))
                    .map(|n| graph::node_detail_text(n))
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("DETAIL").size(9.5).color(Color32::from_gray(70)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(
                            RichText::new("⎘").size(10.0).color(Color32::from_gray(100))
                        ).frame(false)).on_hover_text("Copy detail").clicked() {
                            ui.output_mut(|o| o.copied_text = detail_text_copy);
                        }
                    });
                });
                if let Some(node) = app.graph.as_mut().and_then(|g| g.nodes.get_mut(&node_id)) {
                    if let serde_json::Value::String(ref mut s) = node.detail {
                        let r = ui.add(
                            egui::TextEdit::multiline(s)
                                .font(FontId::monospace(10.0))
                                .text_color(Color32::from_gray(170))
                                .frame(false)
                                .desired_width(ui.available_width())
                                .desired_rows(4),
                        );
                        if r.changed() { detail_edit = true; }
                    } else if !is_safeguard {
                        // For non-safeguard structured JSON, show pretty with wrapping
                        let text = serde_json::to_string_pretty(&node.detail).unwrap_or_default();
                        ui.add(egui::Label::new(
                            RichText::new(&text).monospace().size(10.0).color(Color32::from_gray(170))
                        ).wrap_mode(egui::TextWrapMode::Wrap));
                    }
                    // Safeguard detail is shown in the special block above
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
                        ui.label(RichText::new("CONNECTS TO").size(9.5)
                            .color(Color32::from_gray(70)));
                        for id in &out_links {
                            if let Some(nid) = link_row_clickable(ui, id, app.graph.as_ref().unwrap()) {
                                select_node = Some(nid);
                            }
                        }
                        ui.add_space(4.0);
                    }
                    if !in_links.is_empty() {
                        ui.label(RichText::new("REFERENCED BY").size(9.5)
                            .color(Color32::from_gray(70)));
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
    ui.label(RichText::new(key).size(9.5).color(Color32::from_gray(70)));
    ui.label(RichText::new(val).monospace().size(9.5).color(Color32::from_gray(175)));
    ui.add_space(10.0);
}

fn link_row_clickable(ui: &mut Ui, id: &str, graph: &graph::Graph) -> Option<String> {
    let short_id: String = id.chars().take(8).collect();
    if let Some(n) = graph.nodes.get(id) {
        let resp = ui.horizontal(|ui| {
            // White dot, no type colors
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            let dot_a = if graph::is_safeguard(n) { 180u8 } else { 90u8 };
            let dot_c = if graph::is_safeguard(n) {
                Color32::from_rgb(0xf8, 0x71, 0x71)
            } else {
                Color32::from_white_alpha(dot_a)
            };
            ui.painter().circle_filled(r.center(), 2.5, dot_c);
            ui.add(egui::Label::new(
                RichText::new(format!("{short_id}  {}", &n.summary))
                    .size(10.0).color(Color32::from_white_alpha(130))
            ).sense(egui::Sense::click()))
        });
        if resp.inner.clicked() {
            return Some(id.to_string());
        }
    }
    None
}
