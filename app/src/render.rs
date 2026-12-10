use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};

use crate::{graph, SynapseApp};

// ── Coordinate transforms ──────────────────────────────────────────────────
// Transform: screen = rect.center() + world * zoom + pan
//            world  = (screen - rect.center() - pan) / zoom

pub fn world_to_screen(world: Vec2, pan: Vec2, zoom: f32, rect: Rect) -> Pos2 {
    rect.center() + world * zoom + pan
}

pub fn screen_to_world(screen: Pos2, pan: Vec2, zoom: f32, rect: Rect) -> Vec2 {
    (screen - rect.center() - pan) / zoom
}

// ── Hit test ───────────────────────────────────────────────────────────────

fn hit_test(pos: Pos2, app: &SynapseApp, rect: Rect) -> Option<String> {
    let graph = app.graph.as_ref()?;
    // Build hidden set: direct children of collapsed nodes
    let hidden: std::collections::HashSet<&str> = graph.nodes.values()
        .filter(|n| app.collapsed.contains(&n.id))
        .flat_map(|n| n.connects.iter().map(|c| c.as_str()))
        .filter(|id| graph.nodes.contains_key(*id))
        .collect();
    for n in app.sim.nodes.iter().rev() {
        if hidden.contains(n.id.as_str()) { continue; }
        let sp = world_to_screen(n.pos, app.pan, app.zoom, rect);
        let r = graph::node_radius(&n.id, graph, &app.back_links) * app.zoom;
        if sp.distance(pos) <= r {
            return Some(n.id.clone());
        }
    }
    None
}

// ── Main canvas ────────────────────────────────────────────────────────────

pub fn paint_canvas(ui: &mut egui::Ui, app: &mut SynapseApp) {
    let (response, painter) =
        ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
    let rect = response.rect;

    // Snapshot input state before any borrows (avoids re-borrow issues)
    let scroll      = ui.input(|i| i.smooth_scroll_delta.y);
    let hover_pos   = response.hover_pos();
    let click_pos   = if response.clicked()      { response.interact_pointer_pos() } else { None };
    let ds_pos      = if response.drag_started() { response.interact_pointer_pos() } else { None };
    let drag_delta  = response.drag_delta();
    let drag_cur    = if response.dragged()       { response.interact_pointer_pos() } else { None };
    let drag_going  = response.dragged();
    let drag_done   = response.drag_stopped();

    // Pan: canvas drag (not on a node)
    if drag_going && app.drag_node.is_none() {
        app.pan += drag_delta;
    }

    // Zoom: scroll wheel, centred on cursor
    if scroll != 0.0 {
        if let Some(hp) = hover_pos {
            let world = screen_to_world(hp, app.pan, app.zoom, rect);
            app.zoom = (app.zoom * 1.1_f32.powf(scroll / 50.0)).clamp(0.05, 12.0);
            app.pan = hp - rect.center() - world * app.zoom;
        }
    }

    // Hit tests (each call borrows app immutably, releases on return)
    let hover_id    = hover_pos.and_then(|p| hit_test(p, app, rect));
    let clicked_id  = click_pos.and_then(|p| hit_test(p, app, rect));
    let drag_start  = ds_pos.and_then(|p| hit_test(p, app, rect));

    // Apply events
    app.hover = hover_id;
    if response.clicked() {
        // Click = select (or deselect when clicking empty canvas)
        app.selected = clicked_id;
    }
    if response.drag_started() { app.drag_node = drag_start; }
    if drag_done {
        // Zero velocity so the node doesn't fly away after release
        if let Some(ref id) = app.drag_node {
            if let Some(n) = app.sim.nodes.iter_mut().find(|n| &n.id == id) {
                n.vel   = Vec2::ZERO;
                n.fixed = false;
            }
        }
        app.drag_node = None;
    }

    // Node drag: lerp node toward cursor at 0.3/frame, cap delta at 20px
    if drag_going {
        if let (Some(id), Some(pos)) = (app.drag_node.clone(), drag_cur) {
            let target = screen_to_world(pos, app.pan, app.zoom, rect);
            if let Some(n) = app.sim.nodes.iter_mut().find(|n| n.id == id) {
                n.fixed = true;
                let raw_delta = (target - n.pos) * 0.3_f32;
                let capped = if raw_delta.length() > 20.0 {
                    raw_delta.normalized() * 20.0
                } else {
                    raw_delta
                };
                n.pos += capped;
            }
        }
    }

    // --- Rendering ------------------------------------------------------------

    let Some(graph) = app.graph.as_ref() else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No graph found — run `synapse init` then `synapse push`",
            egui::FontId::monospace(13.0),
            Color32::from_gray(50),
        );
        return;
    };

    let bl        = &app.back_links;
    let pan       = app.pan;
    let zoom      = app.zoom;
    let sel       = app.selected.as_deref();
    let hover     = app.hover.as_deref();
    let claudes   = &graph.meta.claudes;
    let at        = &app.active_types;
    let ac        = &app.active_claudes;
    let ast       = &app.active_statuses;
    let collapsed = &app.collapsed;

    let is_vis = |n: &graph::Node| -> bool {
        (at.is_empty()  || at.contains(&n.node_type))
        && (ac.is_empty()  || ac.contains(&n.created_by))
        && (ast.is_empty() || ast.contains(&n.status))
    };

    // Nodes hidden because their parent is collapsed
    let hidden: std::collections::HashSet<&str> = graph.nodes.values()
        .filter(|n| collapsed.contains(&n.id))
        .flat_map(|n| n.connects.iter().map(|c| c.as_str()))
        .filter(|id| graph.nodes.contains_key(*id))
        .collect();

    // Build a quick pos lookup: node_id → screen Pos2 (only non-hidden)
    let pos_map: HashMap<&str, Pos2> = app.sim.nodes.iter()
        .filter(|n| !hidden.contains(n.id.as_str()))
        .map(|n| (n.id.as_str(), world_to_screen(n.pos, pan, zoom, rect)))
        .collect();

    // Edges
    for sim_node in &app.sim.nodes {
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        for tgt_id in &node.connects {
            let Some(tgt_node) = graph.nodes.get(tgt_id) else { continue };
            let Some(&src_sp)  = pos_map.get(sim_node.id.as_str()) else { continue };
            let Some(&tgt_sp)  = pos_map.get(tgt_id.as_str())      else { continue };
            let alpha = if is_vis(node) && is_vis(tgt_node) { 0.50 } else { 0.05 };
            let color = graph::node_color(node, claudes).gamma_multiply(alpha);
            painter.line_segment([src_sp, tgt_sp], Stroke::new(1.5_f32, color));
        }
    }

    // Nodes
    for sim_node in &app.sim.nodes {
        if hidden.contains(sim_node.id.as_str()) { continue; }
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        let Some(&sp)  = pos_map.get(sim_node.id.as_str()) else { continue };

        let is_root = sim_node.id.starts_with("root_");
        let is_sel  = sel == Some(sim_node.id.as_str());
        let base    = graph::node_color(node, claudes);

        if is_root {
            // Root node: 20px, rounded square, always full opacity
            let r = 20.0_f32 * zoom;
            let sq = egui::Rect::from_center_size(sp, Vec2::splat(r * 2.0));
            painter.rect_filled(sq, 6.0_f32 * zoom, base);
            let ring_a = if is_sel { 230u8 } else { 102u8 }; // 90% or 40%
            painter.rect_stroke(sq, 6.0_f32 * zoom,
                Stroke::new(2.0_f32, Color32::from_white_alpha(ring_a)));
            // Always-visible agent name label below
            let agent_name = sim_node.id.trim_start_matches("root_");
            painter.text(
                egui::pos2(sp.x, sp.y + r + 6.0),
                egui::Align2::CENTER_TOP,
                agent_name,
                egui::FontId::proportional(11.0),
                Color32::from_white_alpha(178), // 70%
            );
        } else {
            let r       = graph::node_radius(&sim_node.id, graph, bl) * zoom;
            let visible = is_vis(node);
            let opacity = if visible { graph::node_opacity(node) } else { 0.05 };

            painter.circle_filled(sp, r, base.gamma_multiply(opacity));
            let border_alpha = if is_sel { 1.0_f32 } else { 0.60_f32 };
            let border_w     = if is_sel { 2.0_f32  } else { 1.0_f32  };
            painter.circle_stroke(sp, r, Stroke::new(border_w, base.gamma_multiply(border_alpha)));

            // Collapse badge
            if collapsed.contains(&sim_node.id) {
                let child_count = node.connects.iter()
                    .filter(|c| graph.nodes.contains_key(c.as_str()))
                    .count();
                if child_count > 0 {
                    let badge_pos = sp + Vec2::new(r + 2.0_f32, -(r + 2.0_f32));
                    painter.circle_filled(badge_pos, 7.0_f32,
                        Color32::from_rgb(0x2a, 0x2a, 0x40));
                    painter.text(badge_pos, egui::Align2::CENTER_CENTER,
                        &format!("{child_count}"), egui::FontId::monospace(8.0), base);
                }
            }
        }
    }

    // Hover tooltip
    if let Some(hid) = hover {
        if let Some(node) = graph.nodes.get(hid) {
            let summary = node.summary.clone();
            let tip_id = egui::Id::new("node_tip");
            egui::show_tooltip_at_pointer(
                ui.ctx(),
                egui::LayerId::new(egui::Order::Tooltip, tip_id),
                tip_id,
                |ui: &mut egui::Ui| {
                    ui.label(
                        egui::RichText::new(&summary)
                            .monospace()
                            .size(11.0)
                            .color(Color32::from_rgb(0xcc, 0xcc, 0xcc)),
                    );
                },
            );
        }
    }
}
