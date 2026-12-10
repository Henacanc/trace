use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};

use crate::{graph, sim, SynapseApp};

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
    for n in app.sim.nodes.iter().rev() {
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
    let drag_done   = response.drag_released();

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
    if response.clicked()      { app.selected  = clicked_id; }
    if response.drag_started() { app.drag_node = drag_start; }
    if drag_done               { app.drag_node = None; }

    // Node drag: move sim node to cursor world position
    if drag_going {
        if let (Some(id), Some(pos)) = (app.drag_node.clone(), drag_cur) {
            let world = screen_to_world(pos, app.pan, app.zoom, rect);
            if let Some(n) = app.sim.nodes.iter_mut().find(|n| n.id == id) {
                n.pos   = world;
                n.fixed = true;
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

    let bl      = &app.back_links;
    let pan     = app.pan;
    let zoom    = app.zoom;
    let sel     = app.selected.as_deref();
    let hover   = app.hover.as_deref();
    let claudes = &graph.meta.claudes;
    let at      = &app.active_types;
    let ac      = &app.active_claudes;
    let ast     = &app.active_statuses;

    let is_vis = |n: &graph::Node| -> bool {
        (at.is_empty()  || at.contains(&n.node_type))
        && (ac.is_empty()  || ac.contains(&n.created_by))
        && (ast.is_empty() || ast.contains(&n.status))
    };

    // Build a quick pos lookup: node_id → screen Pos2
    let pos_map: HashMap<&str, Pos2> = app.sim.nodes.iter()
        .map(|n| (n.id.as_str(), world_to_screen(n.pos, pan, zoom, rect)))
        .collect();

    // Edges
    for sim_node in &app.sim.nodes {
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        for tgt_id in &node.connects {
            let Some(tgt_node) = graph.nodes.get(tgt_id) else { continue };
            let Some(&src_sp)  = pos_map.get(sim_node.id.as_str()) else { continue };
            let Some(&tgt_sp)  = pos_map.get(tgt_id.as_str())      else { continue };
            let alpha = if is_vis(node) && is_vis(tgt_node) { 0.28 } else { 0.05 };
            let color = graph::node_color(node, claudes).gamma_multiply(alpha);
            painter.line_segment([src_sp, tgt_sp], Stroke::new(1.0, color));
        }
    }

    // Nodes
    for sim_node in &app.sim.nodes {
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        let Some(&sp)  = pos_map.get(sim_node.id.as_str()) else { continue };
        let r       = graph::node_radius(&sim_node.id, graph, bl) * zoom;
        let visible = is_vis(node);
        let opacity = if visible { graph::node_opacity(node) } else { 0.05 };
        let base    = graph::node_color(node, claudes);
        // Glow radius grows with zoom but capped so it stays tasteful
        let glow_z  = zoom.min(2.0);

        painter.circle_filled(sp, r + 6.0 * glow_z, base.gamma_multiply(opacity * 0.08));
        painter.circle_filled(sp, r + 3.0 * glow_z, base.gamma_multiply(opacity * 0.15));
        painter.circle_filled(sp, r + 1.0 * glow_z, base.gamma_multiply(opacity * 0.30));
        painter.circle_filled(sp, r,                 base.gamma_multiply(opacity));

        let sw = if sel == Some(sim_node.id.as_str()) { 3.0 } else { 1.5 };
        painter.circle_stroke(sp, r, Stroke::new(sw, base.gamma_multiply(opacity * 0.7)));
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
