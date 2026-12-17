use egui::{Color32, FontId, Label, RichText, TextWrapMode, Ui};

use crate::{
    design::{fade, lerp_color, SURFACE, F_LG, F_MD, F_SM, T1, T2, T3, ACCENT, BORDER, DANGER},
    graph, TraceApp,
};

// ── Visual primitives ──────────────────────────────────────────────────────

fn hsep(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 1.0), egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 0.0_f32, BORDER);
}

fn vsep(ui: &mut Ui, opacity: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0_f32, fade(BORDER, opacity));
}

fn icon_btn(ui: &mut Ui, icon: &str, tooltip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let c = if resp.hovered() { T1 } else { T3 };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER,
        icon, FontId::proportional(F_SM), c);
    if !tooltip.is_empty() { resp.clone().on_hover_text(tooltip); }
    resp.clicked()
}

fn text_btn(ui: &mut Ui, text: &str, col: Color32, font_size: f32) -> egui::Response {
    let w = text.len() as f32 * font_size * 0.60 + 10.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
    let press_t = ui.ctx().animate_bool_with_time(
        resp.id.with("press"), resp.is_pointer_button_down_on(), 0.07);
    let hover_t = ui.ctx().animate_bool_with_time(
        resp.id.with("hover"), resp.hovered(), 0.12);
    let scale = 1.0 + press_t * 0.10;
    let c = lerp_color(col, T1, hover_t.max(press_t));
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER,
        text, FontId::proportional(font_size * scale), c);
    if press_t > 0.001 || hover_t > 0.001 { ui.ctx().request_repaint(); }
    resp
}

// ── Sidebar (left panel) ───────────────────────────────────────────────────

pub fn sidebar(ui: &mut Ui, app: &mut TraceApp) {
    let available_h = ui.available_height();
    let search_h    = 52.0_f32;

    ui.allocate_ui(egui::vec2(260.0, (available_h - search_h).max(0.0)), |ui| {
        egui::ScrollArea::vertical()
            .id_source("sidebar_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.0);

                let _ = collapsible_section(ui, app, "PROJECTS");

                let t = ui.ctx().input(|i| i.time) as f32;
                let mut switch_to: Option<usize> = None;

                if app.projects.is_empty() {
                    let name = app.graph_path.file_stem()
                        .and_then(|s| s.to_str()).unwrap_or("project");
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let (dr, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.5_f32, Color32::from_gray(80));
                        ui.label(RichText::new(name)
                            .font(FontId::proportional(F_MD))
                            .color(T1));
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
                            DANGER
                        } else if is_active {
                            let pulse = 0.65 + 0.35 * (t * std::f32::consts::PI * 1.4).sin();
                            Color32::from_rgba_premultiplied(0x34, 0xd3, 0x99, (pulse * 220.0) as u8)
                        } else if hours_ago < 2 {
                            let pulse = 0.6 + 0.4 * (t * std::f32::consts::PI * 1.2).sin();
                            Color32::from_rgba_premultiplied(0x34, 0xd3, 0x99, (pulse * 180.0) as u8)
                        } else if hours_ago < 8 {
                            Color32::from_rgb(0xc8, 0xb4, 0x32)
                        } else {
                            T3
                        };

                        let node_count = app.project_graphs.get(&proj.graph)
                            .map(|g| g.nodes.values()
                                .filter(|n| !n.id.starts_with("root_")).count())
                            .unwrap_or(0);

                        let name_prefix = if proj.parent.is_some() { "  └ " } else { "" };
                        let icon = proj.icon.as_deref().unwrap_or("");
                        let display_name = format!(
                            "{name_prefix}{icon}{}{}",
                            if icon.is_empty() { "" } else { " " },
                            proj.name,
                        );
                        let ago  = crate::time_ago(&proj.last_active);
                        let anim = app.sidebar_t;

                        let sidebar_max_x = ui.available_rect_before_wrap().max.x;
                        // Reserve a slot so the row background sits under its text.
                        let bg_slot = ui.painter().add(egui::Shape::Noop);
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(28.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add_space(7.0);
                                    let name_col = if is_sel { T1 } else { T2 };
                                    ui.add(Label::new(RichText::new(&display_name)
                                        .font(FontId::proportional(F_MD))
                                        .color(fade(name_col, anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(
                                        format!("{node_count} nodes  ·  {ago}"))
                                        .font(FontId::proportional(F_SM))
                                        .color(fade(T3, anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(7.0);
                                });
                            });
                        });
                        let mut row_rect = inner.response.rect;
                        row_rect.max.x = sidebar_max_x;
                        let resp = ui.interact(
                            row_rect, ui.id().with(("proj", idx)), egui::Sense::click(),
                        );
                        if is_sel {
                            ui.painter().set(bg_slot, egui::Shape::rect_filled(row_rect, 0.0_f32,
                                lerp_color(SURFACE, ACCENT, 0.14)));
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    row_rect.min, egui::vec2(2.0, row_rect.height())),
                                0.0_f32, ACCENT,
                            );
                        } else if resp.hovered() {
                            ui.painter().set(bg_slot, egui::Shape::rect_filled(row_rect, 0.0_f32,
                                Color32::from_white_alpha(8)));
                        }
                        ui.painter().circle_filled(
                            egui::pos2(row_rect.min.x + 6.0, row_rect.center().y),
                            2.5_f32, dot_color,
                        );
                        let folder_col = if is_sel { ACCENT } else { T3 };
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
                                .filter(|n| &n.created_by == name
                                    && !n.id.starts_with("root_"))
                                .count();
                            let is_on = app.active_claudes.contains(name);

                            let ctx_info: Option<(u64, u64)> = graph.nodes.values()
                                .filter(|n| &n.created_by == name)
                                .find_map(|n| {
                                    if let serde_json::Value::Object(ref m) = n.detail {
                                        let used = m.get("context_used")
                                            .and_then(|v| v.as_u64())?;
                                        let max  = m.get("context_max")
                                            .and_then(|v| v.as_u64())?;
                                        Some((used, max))
                                    } else { None }
                                });

                            let agents_max_x = ui.available_rect_before_wrap().max.x;
                            let agent_bg = ui.painter().add(egui::Shape::Noop);
                            let anim = app.sidebar_t;
                            let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.add_space(26.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.add_space(5.0);
                                        let name_col = if is_on { T1 } else { T2 };
                                        ui.add(Label::new(RichText::new(name)
                                            .font(FontId::proportional(F_MD))
                                            .color(fade(name_col, anim)))
                                            .wrap_mode(TextWrapMode::Wrap));
                                        ui.add(Label::new(RichText::new(
                                            format!("{count} nodes"))
                                            .font(FontId::proportional(F_SM))
                                            .color(fade(T3, anim)))
                                            .wrap_mode(TextWrapMode::Wrap));
                                        if let Some((ctx_used, ctx_max)) = ctx_info {
                                            let pct = (ctx_used as f32
                                                / ctx_max.max(1) as f32).clamp(0.0, 1.0);
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(ui.available_width() - 10.0, 2.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect, 1.0_f32,
                                                Color32::from_white_alpha(12),
                                            );
                                            let bar_fill = if pct >= 0.90 { DANGER }
                                                else { Color32::from_white_alpha(90) };
                                            ui.painter().rect_filled(
                                                egui::Rect::from_min_size(
                                                    bar_rect.min,
                                                    egui::vec2(bar_rect.width() * pct, 2.0)),
                                                1.0_f32, bar_fill,
                                            );
                                        }
                                        ui.add_space(5.0);
                                    });
                                });
                            });
                            let mut row = inner.response.rect;
                            row.max.x = agents_max_x;
                            let resp = ui.interact(
                                row, ui.id().with(("agent", name.as_str())), egui::Sense::click(),
                            );
                            if is_on {
                                ui.painter().set(agent_bg, egui::Shape::rect_filled(row, 0.0_f32,
                                    lerp_color(SURFACE, ACCENT, 0.12)));
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(
                                        row.min, egui::vec2(2.0, row.height())),
                                    0.0_f32, ACCENT,
                                );
                            } else if resp.hovered() {
                                ui.painter().set(agent_bg, egui::Shape::rect_filled(row, 0.0_f32,
                                    Color32::from_white_alpha(8)));
                            }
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
                let all_safeguards: Vec<(String, String, String, String)> = {
                    let mut sg = vec![];
                    let mut proj_keys: Vec<&String> = app.project_graphs.keys().collect();
                    proj_keys.sort();
                    for gp in proj_keys {
                        let g = &app.project_graphs[gp];
                        let mut nodes: Vec<&graph::Node> = g.nodes.values()
                            .filter(|n| n.node_type == graph::NodeType::Safeguard)
                            .collect();
                        nodes.sort_by_key(|n| n.id.as_str());
                        for node in nodes {
                            sg.push((
                                gp.clone(), node.id.clone(),
                                node.created_by.clone(), node.summary.clone(),
                            ));
                        }
                    }
                    sg
                };

                if !all_safeguards.is_empty() {
                    ui.add_space(12.0);
                    let (hdr_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 20.0), egui::Sense::hover(),
                    );
                    crate::icons::icon_warning(
                        ui.painter(),
                        egui::pos2(hdr_rect.min.x + 10.0, hdr_rect.center().y),
                        11.0, DANGER,
                    );
                    ui.painter().text(
                        egui::pos2(hdr_rect.min.x + 22.0, hdr_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("SAFEGUARDS  {}", all_safeguards.len()),
                        FontId::proportional(F_SM),
                        DANGER,
                    );
                    ui.add_space(2.0);

                    let mut by_agent: std::collections::HashMap<
                        String, Vec<(String, String, String)>
                    > = std::collections::HashMap::new();
                    for (gp, nid, agent, summary) in &all_safeguards {
                        by_agent.entry(agent.clone())
                            .or_default()
                            .push((gp.clone(), nid.clone(), summary.clone()));
                    }

                    let mut sg_jump: Option<(String, String)> = None;
                    let mut by_agent_sorted: Vec<(&String, &Vec<(String, String, String)>)> =
                        by_agent.iter().collect();
                    by_agent_sorted.sort_by_key(|(k, _)| k.as_str());
                    for (agent, entries) in by_agent_sorted {
                        let last_summary = entries.last()
                            .map(|(_, _, s)| s.as_str()).unwrap_or("");
                        let short = if last_summary.chars().count() > 24 {
                            let cut: String = last_summary.chars().take(22).collect();
                            format!("{cut}…")
                        } else { last_summary.to_string() };

                        let sg_max_x = ui.available_rect_before_wrap().max.x;
                        let anim = app.sidebar_t;
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(26.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.add_space(3.0);
                                    ui.add(Label::new(RichText::new(
                                        format!("{agent}  ·  {}", entries.len()))
                                        .font(FontId::proportional(F_MD))
                                        .color(fade(Color32::from_rgb(0xff, 0xaa, 0xaa), anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(&short)
                                        .font(FontId::proportional(F_SM))
                                        .color(fade(T3, anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(3.0);
                                });
                            });
                        });
                        let mut row = inner.response.rect;
                        row.max.x = sg_max_x;
                        let resp = ui.interact(
                            row, ui.id().with(("sg", agent.as_str())), egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
                        }
                        ui.painter().circle_filled(
                            egui::pos2(row.min.x + 14.0, row.center().y),
                            4.0_f32, DANGER,
                        );
                        if resp.clicked() {
                            if let Some((gp, nid, _)) = entries.last() {
                                sg_jump = Some((gp.clone(), nid.clone()));
                            }
                        }
                    }
                    if let Some((gp, nid)) = sg_jump {
                        app.open_project(&gp);
                        app.selected = Some(nid);
                    }
                }

                // ── RECENT NODES ─────────────────────────────────────────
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
                        let group = if secs == 0  { "just now" }
                            else if secs < 24     { "today" }
                            else if secs < 48     { "yesterday" }
                            else                  { "earlier" };

                        if group != last_group {
                            last_group = group;
                            ui.add_space(6.0);
                            let (gr, _) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 14.0), egui::Sense::hover(),
                            );
                            ui.painter().text(
                                egui::pos2(gr.min.x + 10.0, gr.center().y),
                                egui::Align2::LEFT_CENTER,
                                group.to_uppercase(),
                                FontId::proportional(F_SM),
                                T3,
                            );
                        }

                        let is_sg = app.project_graphs.get(&rn.project_graph)
                            .and_then(|g| g.nodes.get(&rn.node_id))
                            .map(|n| n.node_type == graph::NodeType::Safeguard)
                            .unwrap_or(false);
                        let ago = crate::time_ago(&rn.timestamp);

                        let recents_max_x = ui.available_rect_before_wrap().max.x;
                        let anim = app.sidebar_t;
                        let node_type_str = app.project_graphs.get(&rn.project_graph)
                            .and_then(|g| g.nodes.get(&rn.node_id))
                            .map(|n| n.node_type.to_string())
                            .unwrap_or_default();
                        let text_col = if is_sg {
                            Color32::from_rgb(0xff, 0xaa, 0xaa)
                        } else { T1 };
                        let inner = ui.allocate_ui(egui::vec2(ui.available_width(), 0.0), |ui| {
                            ui.horizontal_top(|ui| {
                                ui.add_space(22.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add_space(3.0);
                                    ui.add(Label::new(RichText::new(&rn.summary)
                                        .font(FontId::proportional(F_MD))
                                        .color(fade(text_col, anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add(Label::new(RichText::new(
                                        format!("{} · {ago}", rn.agent))
                                        .font(FontId::proportional(F_SM))
                                        .color(fade(T3, anim)))
                                        .wrap_mode(TextWrapMode::Wrap));
                                    ui.add_space(3.0);
                                });
                            });
                        });
                        let mut row = inner.response.rect;
                        row.max.x = recents_max_x;
                        let resp = ui.interact(
                            row, ui.id().with(("rn", rn.node_id.as_str())), egui::Sense::click(),
                        );
                        let press_t = ui.ctx().animate_bool_with_time(
                            resp.id.with("press"), resp.is_pointer_button_down_on(), 0.07);
                        if press_t > 0.001 { ui.ctx().request_repaint(); }
                        let bg_a = ((resp.hovered() as u8) * 8).max((press_t * 20.0) as u8);
                        if bg_a > 0 {
                            ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(bg_a));
                        }
                        let type_icon_col = if is_sg { DANGER } else { T3 };
                        crate::icons::icon_node_type(
                            ui.painter(),
                            egui::pos2(row.min.x + 11.0, row.center().y),
                            10.0, type_icon_col, &node_type_str,
                        );
                        if resp.clicked() {
                            jump = Some((rn.project_graph.clone(), rn.node_id.clone()));
                        }
                    }

                    if let Some((gp, nid)) = jump {
                        app.open_project(&gp);
                        app.selected = Some(nid);
                    }
                }
            });
    });

    hsep(ui);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.search_query)
                .hint_text("Search…")
                .desired_width(236.0)
                .font(FontId::proportional(F_MD)),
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
                egui::vec2(ui.available_width(), 22.0), egui::Sense::click(),
            );
            if resp.hovered() {
                ui.painter().rect_filled(row, 0.0_f32, Color32::from_white_alpha(8));
            }
            ui.painter().text(
                egui::pos2(row.min.x + 8.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                &short, FontId::proportional(F_SM), T2,
            );
            if resp.clicked() {
                jump = Some((gp.clone(), nid.clone()));
                app.search_query.clear();
            }
        }

        if let Some((gp, nid)) = jump {
            app.open_project(&gp);
            app.selected = Some(nid);
        }
    }
}


fn collapsible_section(ui: &mut Ui, app: &mut TraceApp, label: &'static str) -> bool {
    ui.add_space(10.0);
    let is_collapsed = app.sidebar_collapsed.contains(label);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 20.0), egui::Sense::click(),
    );
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0_f32, Color32::from_white_alpha(4));
    }
    let icon_cx = rect.min.x + 9.0;
    let icon_cy = rect.center().y;
    if is_collapsed {
        crate::icons::chevron_right(ui.painter(), egui::pos2(icon_cx, icon_cy), 7.0, T3);
    } else {
        crate::icons::chevron_down(ui.painter(), egui::pos2(icon_cx, icon_cy), 7.0, T3);
    }
    ui.painter().text(
        egui::pos2(rect.min.x + 20.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(F_SM),
        T3,
    );
    if resp.clicked() {
        if is_collapsed { app.sidebar_collapsed.remove(label); }
        else            { app.sidebar_collapsed.insert(label); }
    }
    ui.add_space(2.0);
    !is_collapsed
}

// ── Filter bar (top header) ────────────────────────────────────────────────

pub fn filter_bar(ui: &mut Ui, app: &mut TraceApp) {
    let opacity = app.filter_bar_t;

    let Some(graph) = app.graph.as_ref() else {
        ui.horizontal_centered(|ui| {
            let a = (opacity * 0xee as f32) as u8;
            let c = Color32::from_rgba_unmultiplied(a, a, a, a);
            ui.painter().text(
                ui.available_rect_before_wrap().center_top() + egui::vec2(0.0, 11.0),
                egui::Align2::CENTER_TOP,
                "TRACE",
                FontId::proportional(F_LG),
                c,
            );
        });
        return;
    };

    let node_count  = graph.nodes.len();
    let edge_count: usize = graph.nodes.values().map(|n| n.connects.len()).sum();
    let claudes     = graph.meta.claudes.clone();
    let project     = graph.meta.project.clone();
    let _ = graph;

    ui.horizontal_centered(|ui| {
        // Brand + project
        let title_a = (opacity * 0xee as f32) as u8;
        let dim_a   = (opacity * 100.0)       as u8;
        let title_c = Color32::from_rgba_unmultiplied(title_a, title_a, title_a, title_a);
        let dim_c   = Color32::from_rgba_unmultiplied(dim_a,   dim_a,   dim_a,   dim_a);

        // "TRACE" — allocate then center-draw
        let title_w = 46.0_f32;
        let (tr, _) = ui.allocate_exact_size(egui::vec2(title_w, 24.0), egui::Sense::hover());
        ui.painter().text(tr.center(), egui::Align2::CENTER_CENTER,
            "TRACE", FontId::proportional(F_MD), title_c);

        // project name
        let proj_w = (project.len() as f32 * F_SM * 0.62 + 6.0).max(30.0);
        let (pr, _) = ui.allocate_exact_size(egui::vec2(proj_w, 24.0), egui::Sense::hover());
        ui.painter().text(pr.center(), egui::Align2::CENTER_CENTER,
            &project, FontId::proportional(F_SM), dim_c);

        vsep(ui, opacity);

        // Stats
        let stats = format!("{node_count} nodes  {edge_count} edges");
        let stats_w = stats.len() as f32 * F_SM * 0.60 + 6.0;
        let (sr, _) = ui.allocate_exact_size(egui::vec2(stats_w, 24.0), egui::Sense::hover());
        ui.painter().text(sr.center(), egui::Align2::CENTER_CENTER,
            &stats, FontId::monospace(F_SM), dim_c);

        vsep(ui, opacity);

        // Type filter chips
        let cursor_pos = app.cursor_pos;
        ui.spacing_mut().item_spacing.x = 2.0;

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
            let btn_w  = label.len() as f32 * F_SM * 0.65 + 14.0;
            let (rect, resp) = ui.allocate_exact_size(
                egui::vec2(btn_w, 22.0), egui::Sense::click(),
            );

            let glow = cursor_pos.map(|cp| {
                (1.0_f32 - cp.distance(rect.center()) / 90.0).clamp(0.0, 1.0)
            }).unwrap_or(0.0);

            let press_t = ui.ctx().animate_bool_with_time(
                resp.id.with("press"), resp.is_pointer_button_down_on(), 0.07);
            let scale = 1.0 + press_t * 0.10;

            let text_a = if active {
                (0.90 * opacity * 255.0) as u8
            } else {
                ((0.38 + glow * 0.50 + press_t * 0.40) * opacity * 255.0) as u8
            };

            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label.to_uppercase(),
                FontId::proportional(F_SM * scale),
                Color32::from_white_alpha(text_a),
            );

            if active {
                let uy = rect.max.y - 1.5;
                ui.painter().line_segment(
                    [egui::pos2(rect.min.x + 2.0, uy), egui::pos2(rect.max.x - 2.0, uy)],
                    egui::Stroke::new(1.5_f32,
                        Color32::from_white_alpha((opacity * 180.0) as u8)),
                );
            }

            if press_t > 0.001 { ui.ctx().request_repaint(); }

            if resp.clicked() {
                if active { app.active_types.remove(&node_type); }
                else      { app.active_types.insert(node_type); }
            }
        }

        ui.ctx().request_repaint();

        if !app.active_types.is_empty() {
            vsep(ui, opacity);
            if text_btn(ui, "clear",
                Color32::from_white_alpha((opacity * 70.0) as u8), F_SM).clicked()
            {
                app.active_types.clear();
            }
        }

        if claudes.len() > 1 {
            vsep(ui, opacity);
            let reserve = crate::GEAR_SLOT_W + 36.0;
            let mut hidden = 0usize;
            for claude in &claudes {
                let short = claude.chars().take(8).collect::<String>();
                let w = ui.painter().layout_no_wrap(short.clone(), FontId::proportional(F_SM), T1).size().x + 12.0;
                if hidden > 0 || ui.available_width() - w < reserve {
                    hidden += 1;
                    continue;
                }
                let active = app.active_claudes.contains(claude);
                let c = if active {
                    Color32::from_white_alpha((opacity * 200.0) as u8)
                } else {
                    Color32::from_white_alpha((opacity * 70.0) as u8)
                };
                if text_btn(ui, &short, c, F_SM).clicked() {
                    if active { app.active_claudes.remove(claude); }
                    else      { app.active_claudes.insert(claude.clone()); }
                }
            }
            if hidden > 0 {
                ui.label(RichText::new(format!("+{hidden}")).font(FontId::proportional(F_SM))
                    .color(fade(T3, opacity)))
                    .on_hover_text("More agents in the sidebar");
            }
        }
    });
}

// ── Detail panel ───────────────────────────────────────────────────────────

pub fn detail_panel(ui: &mut Ui, app: &mut TraceApp) {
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
    let header_fill = if is_safeguard {
        Color32::from_rgb(0x14, 0x06, 0x06)
    } else {
        Color32::from_rgb(0x0c, 0x0c, 0x10)
    };
    egui::Frame::none()
        .fill(header_fill)
        .inner_margin(egui::Margin::symmetric(16.0, 12.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let type_col = if is_safeguard { DANGER } else { T3 };
                let type_display = if is_safeguard {
                    "SAFEGUARD".to_string()
                } else {
                    type_str.to_uppercase()
                };
                ui.painter().text(
                    ui.cursor().min + egui::vec2(0.0, 7.0),
                    egui::Align2::LEFT_TOP,
                    &type_display,
                    FontId::monospace(F_SM),
                    type_col,
                );
                let tw = type_display.len() as f32 * F_SM * 0.60 + 4.0;
                ui.add_space(tw);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_btn(ui, "⎘", "Copy ID") {
                        ui.output_mut(|o| o.copied_text = node_id.clone());
                    }
                    let short_id: String = node_id.chars().take(8).collect();
                    ui.painter().text(
                        ui.cursor().max - egui::vec2(0.0, 8.0),
                        egui::Align2::RIGHT_BOTTOM,
                        &short_id,
                        FontId::monospace(F_SM),
                        T3,
                    );
                    let id_w = short_id.len() as f32 * F_SM * 0.60 + 4.0;
                    ui.add_space(id_w);
                });
            });
            if is_safeguard {
                ui.add_space(2.0);
                ui.painter().text(
                    ui.cursor().min,
                    egui::Align2::LEFT_TOP,
                    "always visible · cannot be filtered",
                    FontId::proportional(F_SM),
                    Color32::from_white_alpha(45),
                );
                ui.add_space(14.0);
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
            let pad = egui::Margin::symmetric(16.0, 10.0);

            // Editable summary
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let avail = ui.available_width() - 24.0;
                    if let Some(node) = app.graph.as_mut()
                        .and_then(|g| g.nodes.get_mut(&node_id))
                    {
                        let r = ui.add(
                            egui::TextEdit::multiline(&mut node.summary)
                                .font(FontId::proportional(F_LG))
                                .text_color(T1)
                                .frame(false)
                                .desired_width(avail)
                                .desired_rows(1),
                        );
                        if r.changed() { summary_edit = Some(node.summary.clone()); }
                        if icon_btn(ui, "⎘", "Copy summary") {
                            ui.output_mut(|o| o.copied_text = node.summary.clone());
                        }
                    }
                });
            });

            hsep(ui);

            // Metadata row
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    kv(ui, "by",     &created_by);
                    if let Some((model, effort)) = &agent_meta {
                        kv(ui, "model", model);
                        if !effort.is_empty() { kv(ui, "effort", effort); }
                    }
                    kv(ui, "size",   &format!("{radius:.0}px"));
                    kv(ui, "status", &status_str);
                    let ago = crate::time_ago(&timestamp);
                    let ts_resp = ui.add(
                        egui::Label::new(
                            RichText::new(format!("  {ago}"))
                                .monospace().size(F_SM).color(T3)
                        ).sense(egui::Sense::hover())
                    );
                    ts_resp.on_hover_text(&timestamp);
                });
            });

            // Safeguard extra info
            if is_safeguard {
                hsep(ui);
                egui::Frame::none()
                    .fill(Color32::from_rgb(0x1a, 0x04, 0x04))
                    .inner_margin(pad)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        if let Some(node) = app.graph.as_ref()
                            .and_then(|g| g.nodes.get(&node_id))
                        {
                            if let serde_json::Value::Object(ref m) = node.detail {
                                if let Some(text) = m.get("text").and_then(|v| v.as_str()) {
                                    ui.painter().text(
                                        ui.cursor().min,
                                        egui::Align2::LEFT_TOP,
                                        "Detail",
                                        FontId::proportional(F_SM),
                                        T3,
                                    );
                                    ui.add_space(14.0);
                                    ui.add(egui::Label::new(
                                        RichText::new(text).size(F_SM)
                                            .color(Color32::from_rgb(0xff, 0xaa, 0xaa))
                                    ).wrap_mode(egui::TextWrapMode::Wrap));
                                    ui.add_space(4.0);
                                }
                                if let Some(model) = m.get("model").and_then(|v| v.as_str()) {
                                    ui.horizontal(|ui| {
                                        kv(ui, "model", model);
                                        if let Some(prov) = m.get("provider")
                                            .and_then(|v| v.as_str())
                                        {
                                            kv(ui, "provider", prov);
                                        }
                                    });
                                }
                                if let (Some(used), Some(max)) = (
                                    m.get("context_used").and_then(|v| v.as_u64()),
                                    m.get("context_max").and_then(|v| v.as_u64()),
                                ) {
                                    let pct = used as f32 / max.max(1) as f32;
                                    ui.painter().text(
                                        ui.cursor().min,
                                        egui::Align2::LEFT_TOP,
                                        format!("context  {used}k / {max}k  ({:.0}%)", pct * 100.0),
                                        FontId::monospace(F_SM),
                                        T3,
                                    );
                                    ui.add_space(14.0);
                                }
                            }
                        }
                    });
            }

            hsep(ui);

            // Tags as painter-drawn chips
            if !tags.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        for tag in &tags {
                            let chip_text = format!("#{tag}");
                            let chip_w = chip_text.len() as f32 * F_SM * 0.60 + 12.0;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(chip_w, 18.0), egui::Sense::click(),
                            );
                            let bg = if resp.hovered() {
                                Color32::from_white_alpha(16)
                            } else {
                                Color32::from_white_alpha(8)
                            };
                            ui.painter().rect_filled(rect, 2.0_f32, bg);
                            ui.painter().text(
                                rect.center(), egui::Align2::CENTER_CENTER,
                                &chip_text, FontId::monospace(F_SM), T2,
                            );
                            if resp.clicked() { app.search_query = tag.clone(); }
                        }
                    });
                });
            }

            hsep(ui);

            // Detail text (editable or display)
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let detail_text_copy = app.graph.as_ref()
                    .and_then(|g| g.nodes.get(&node_id))
                    .map(|n| graph::node_detail_text(n))
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.painter().text(
                        ui.cursor().min + egui::vec2(0.0, 7.0),
                        egui::Align2::LEFT_TOP,
                        "DETAIL",
                        FontId::proportional(F_SM),
                        T3,
                    );
                    let lw = "DETAIL".len() as f32 * F_SM * 0.65;
                    ui.add_space(lw);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_btn(ui, "⎘", "Copy detail") {
                            ui.output_mut(|o| o.copied_text = detail_text_copy);
                        }
                    });
                });
                ui.add_space(6.0);
                if let Some(node) = app.graph.as_mut()
                    .and_then(|g| g.nodes.get_mut(&node_id))
                {
                    if let serde_json::Value::String(ref mut s) = node.detail {
                        let r = ui.add(
                            egui::TextEdit::multiline(s)
                                .font(FontId::monospace(F_SM))
                                .text_color(T2)
                                .frame(false)
                                .desired_width(ui.available_width())
                                .desired_rows(4),
                        );
                        if r.changed() { detail_edit = true; }
                    } else if !is_safeguard {
                        let text = serde_json::to_string_pretty(&node.detail)
                            .unwrap_or_default();
                        ui.add(egui::Label::new(
                            RichText::new(&text).monospace().size(F_SM).color(T2)
                        ).wrap_mode(egui::TextWrapMode::Wrap));
                    }
                }
            });

            hsep(ui);

            // Connections
            let out_links: Vec<String> = app.graph.as_ref()
                .and_then(|g| g.nodes.get(&node_id))
                .map(|n| n.connects.iter()
                    .filter(|id| app.graph.as_ref()
                        .map(|g| g.nodes.contains_key(*id)).unwrap_or(false))
                    .cloned().collect())
                .unwrap_or_default();
            let in_links: Vec<String> = app.back_links.get(node_id.as_str())
                .cloned().unwrap_or_default();

            if !out_links.is_empty() || !in_links.is_empty() {
                egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if !out_links.is_empty() {
                        section_label(ui, "CONNECTS TO");
                        for id in &out_links {
                            if let Some(nid) = link_row_clickable(ui, id,
                                app.graph.as_ref().unwrap())
                            {
                                select_node = Some(nid);
                            }
                        }
                        ui.add_space(4.0);
                    }
                    if !in_links.is_empty() {
                        section_label(ui, "REFERENCED BY");
                        for id in &in_links {
                            if let Some(nid) = link_row_clickable(ui, id,
                                app.graph.as_ref().unwrap())
                            {
                                select_node = Some(nid);
                            }
                        }
                    }
                });
                hsep(ui);
            }

            // Delete button — painter-drawn
            egui::Frame::none().inner_margin(pad).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let confirm_id = ui.id().with("del_confirm");
                let confirming: bool = ui.data(|d| d.get_temp(confirm_id).unwrap_or(false));
                if confirming {
                    ui.horizontal(|ui| {
                        let (q_rect, _) = ui.allocate_exact_size(
                            egui::vec2(180.0, 20.0), egui::Sense::hover(),
                        );
                        ui.painter().text(
                            q_rect.left_center(),
                            egui::Align2::LEFT_CENTER,
                            "Delete this node?",
                            FontId::proportional(F_MD),
                            DANGER,
                        );
                        if text_btn(ui, "Yes, delete", DANGER, F_SM).clicked() {
                            delete_node = true;
                            ui.data_mut(|d| d.remove::<bool>(confirm_id));
                        }
                        if text_btn(ui, "Cancel", T2, F_SM).clicked() {
                            ui.data_mut(|d| d.remove::<bool>(confirm_id));
                        }
                    });
                } else if text_btn(ui, "Delete node", T2, F_SM).clicked() {
                    ui.data_mut(|d| d.insert_temp(confirm_id, true));
                }
            });
        });

    if summary_edit.is_some() || detail_edit {
        if let Some(ref graph) = app.graph {
            if let Err(e) = graph::save(&app.graph_path, graph) {
                eprintln!("[trace-app] detail save: {e}");
            }
        }
    }
    if let Some(nid) = select_node { app.selected = Some(nid); }
    if delete_node {
        if let Some(ref mut graph) = app.graph {
            graph.nodes.remove(&node_id);
            for n in graph.nodes.values_mut() {
                n.connects.retain(|id| id != &node_id);
            }
            if let Err(e) = graph::save(&app.graph_path, graph) {
                eprintln!("[trace-app] delete save: {e}");
            }
        }
        app.selected = None;
        app.sim.nodes.retain(|n| n.id != node_id);
        if let Some(ref graph) = app.graph {
            app.back_links = graph::back_links(graph);
        }
    }
}

// ── Helpers ────────────────────────────────────────────────────────────────

fn section_label(ui: &mut Ui, text: &str) {
    ui.painter().text(
        ui.cursor().min,
        egui::Align2::LEFT_TOP,
        text,
        FontId::proportional(F_SM),
        T3,
    );
    ui.add_space(16.0);
}

fn kv(ui: &mut Ui, key: &str, val: &str) {
    ui.label(RichText::new(key).size(F_SM).color(T3));
    ui.label(RichText::new(val).monospace().size(F_SM).color(T2));
    ui.add_space(10.0);
}

fn link_row_clickable(ui: &mut Ui, id: &str, graph: &graph::Graph) -> Option<String> {
    let short_id: String = id.chars().take(8).collect();
    if let Some(n) = graph.nodes.get(id) {
        let resp = ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            let dot_a = if graph::is_safeguard(n) { 180u8 } else { 90u8 };
            let dot_c = if graph::is_safeguard(n) { DANGER }
                else { Color32::from_white_alpha(dot_a) };
            ui.painter().circle_filled(r.center(), 2.5, dot_c);
            ui.add(egui::Label::new(
                RichText::new(format!("{short_id}  {}", &n.summary))
                    .size(F_SM).color(T2)
            ).sense(egui::Sense::click()))
        });
        if resp.inner.clicked() { return Some(id.to_string()); }
    }
    None
}
