use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use egui::epaint::{CubicBezierShape, PathStroke};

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

// ── Geometry helpers ───────────────────────────────────────────────────────

fn point_to_segment_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 0.0001 { return p.distance(a); }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

// ── Bézier edge bundle ─────────────────────────────────────────────────────
// Draws a flowing curved edge as a bundle of strands — the neural-fiber look.

fn edge_arc_hash(src_id: &str, tgt_id: &str) -> u32 {
    // Symmetric hash so A→B and B→A get the same arc
    let (a, b) = if src_id <= tgt_id { (src_id, tgt_id) } else { (tgt_id, src_id) };
    a.bytes().chain(b":".iter().copied()).chain(b.bytes())
        .fold(0x811c9dc5u32, |acc, byte| acc.wrapping_mul(0x01000193).wrapping_add(byte as u32))
}

fn bezier_bundle(
    painter: &egui::Painter,
    src: Pos2,
    tgt: Pos2,
    type_color: Color32,
    base_alpha: f32,   // 0–1, full visibility at 1.0
    hovered: bool,
    arc_hash: u32,
) {
    let edge = tgt - src;
    let dist = edge.length();
    if dist < 2.0 { return; }

    // Perpendicular unit vector
    let perp = Vec2::new(-edge.y, edge.x) / dist;

    // Deterministic arc direction and magnitude
    let arc_sign = if arc_hash & 1 == 0 { 1.0_f32 } else { -1.0_f32 };
    let arc_frac = 0.18 + (arc_hash >> 8 & 0xf) as f32 / 0xf as f32 * 0.18; // 0.18–0.36
    let arc_offset = perp * arc_sign * dist * arc_frac;

    // Quadratic-to-cubic: single arc control point lifted to cubic
    let mid = egui::pos2((src.x + tgt.x) / 2.0 + arc_offset.x,
                          (src.y + tgt.y) / 2.0 + arc_offset.y);
    let cp1 = Pos2 {
        x: src.x + 2.0 / 3.0 * (mid.x - src.x),
        y: src.y + 2.0 / 3.0 * (mid.y - src.y),
    };
    let cp2 = Pos2 {
        x: tgt.x + 2.0 / 3.0 * (mid.x - tgt.x),
        y: tgt.y + 2.0 / 3.0 * (mid.y - tgt.y),
    };

    // Main line — white, slightly tinted with type color
    let main_a = if hovered { (base_alpha * 230.0) as u8 } else { (base_alpha * 140.0) as u8 };
    let main_w  = if hovered { 1.8_f32 } else { 1.1_f32 };
    let main_color = if hovered {
        Color32::from_white_alpha(main_a)
    } else {
        // Blend white with the type color slightly
        let tc = type_color;
        Color32::from_rgba_premultiplied(
            ((tc.r() as f32 * 0.3 + 220.0 * 0.7) * base_alpha) as u8,
            ((tc.g() as f32 * 0.3 + 220.0 * 0.7) * base_alpha) as u8,
            ((tc.b() as f32 * 0.3 + 220.0 * 0.7) * base_alpha) as u8,
            main_a,
        )
    };

    painter.add(egui::Shape::CubicBezier(CubicBezierShape {
        points: [src, cp1, cp2, tgt],
        closed: false,
        fill: Color32::TRANSPARENT,
        stroke: PathStroke::new(main_w, main_color),
    }));

    // Fiber strands — white at much lower opacity, offset sideways
    let fiber_alphas = [0.28_f32, 0.14, 0.07];
    let fiber_offsets = [1.0_f32, 2.2, 3.8]; // as multiples of perp * ~12px
    for (i, (&fa, &fo)) in fiber_alphas.iter().zip(fiber_offsets.iter()).enumerate() {
        if base_alpha * fa < 0.03 { continue; }
        let side = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 } * arc_sign;
        let off = perp * side * fo * 10.0;
        let f_cp1 = Pos2 { x: cp1.x + off.x * 0.7, y: cp1.y + off.y * 0.7 };
        let f_cp2 = Pos2 { x: cp2.x + off.x * 0.5, y: cp2.y + off.y * 0.5 };
        let f_a = (base_alpha * fa * 255.0) as u8;
        painter.add(egui::Shape::CubicBezier(CubicBezierShape {
            points: [src, f_cp1, f_cp2, tgt],
            closed: false,
            fill: Color32::TRANSPARENT,
            stroke: PathStroke::new(0.55, Color32::from_white_alpha(f_a)),
        }));
    }
}

// ── Node shape painters ────────────────────────────────────────────────────

fn paint_node_shape(
    painter: &egui::Painter,
    node: &graph::Node,
    sp: Pos2,
    r: f32,
    base: Color32,
    opacity: f32,
    is_sel: bool,
    collapsed: &std::collections::HashSet<String>,
    graph: &graph::Graph,
    zoom: f32,
) {
    use graph::NodeType;
    let border_alpha = if is_sel { 1.0_f32 } else { 0.60_f32 };
    let border_w     = if is_sel { 2.0_f32  } else { 1.0_f32  };
    let fill = base.gamma_multiply(opacity);

    // Nodes render as small square markers with a colored fill dot.
    // The edge lines are the visual hero — nodes stay subtle.
    let sq = r * 0.9;
    let sq_rect = egui::Rect::from_center_size(sp, Vec2::splat(sq * 2.0));

    match node.node_type {
        NodeType::Plan => {
            // Hollow square (plan = structured)
            painter.rect_filled(sq_rect, 1.0_f32, fill.gamma_multiply(0.5));
            painter.rect_stroke(sq_rect, 1.0_f32, Stroke::new(border_w, base.gamma_multiply(border_alpha)));
            if let Some(v) = node.plan_version {
                painter.text(
                    egui::pos2(sp.x + sq + 2.0, sp.y - sq),
                    egui::Align2::LEFT_CENTER,
                    format!("v{v}"),
                    egui::FontId::monospace(7.0),
                    Color32::from_rgb(0x22, 0xd3, 0xee),
                );
            }
        }
        NodeType::Human => {
            paint_diamond(painter, sp, r * 0.85, fill, Stroke::new(border_w, base.gamma_multiply(border_alpha)));
        }
        NodeType::PlanChange => {
            painter.circle_filled(sp, r * 0.7, fill);
            painter.circle_stroke(sp, r * 0.7, Stroke::new(border_w, base.gamma_multiply(border_alpha)));
        }
        _ => {
            // Standard: small filled circle + subtle ring
            painter.circle_filled(sp, r * 0.7, fill);
            if is_sel {
                // Selected: larger white ring
                painter.circle_stroke(sp, r + 2.0,
                    Stroke::new(1.5_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
            } else {
                painter.circle_stroke(sp, r * 0.7, Stroke::new(0.75_f32, base.gamma_multiply(border_alpha * 0.6)));
            }
        }
    }

    // Collapse badge — shows type-colored dots for hidden children
    if collapsed.contains(&node.id) {
        let children: Vec<&graph::Node> = node.connects.iter()
            .filter_map(|c| graph.nodes.get(c.as_str()))
            .collect();
        if !children.is_empty() {
            let badge_pos = sp + Vec2::new(r + 2.0_f32, -(r + 2.0_f32));
            let badge_r = 8.0_f32;
            // Background pill
            painter.circle_filled(badge_pos, badge_r, Color32::from_rgb(0x1a, 0x1a, 0x2e));
            painter.circle_stroke(badge_pos, badge_r,
                egui::Stroke::new(1.0_f32, Color32::from_white_alpha(40)));

            // Up to 5 type-colored dots inside the badge
            let dots: Vec<Color32> = children.iter().take(5)
                .map(|n| graph::type_color(&n.node_type))
                .collect();
            let n_dots = dots.len();
            let dot_r = 2.0_f32;
            let spacing = (badge_r * 2.0 - dot_r * 2.0) / (n_dots.max(1) as f32);
            let start_x = badge_pos.x - (badge_r - dot_r - 1.0);
            for (i, color) in dots.iter().enumerate() {
                let dx = start_x + i as f32 * spacing + dot_r;
                painter.circle_filled(egui::pos2(dx, badge_pos.y), dot_r, *color);
            }

            // If more than 5, show overflow count at top-right
            if children.len() > 5 {
                let overflow = children.len() - 5;
                painter.text(
                    badge_pos + egui::vec2(badge_r - 1.0, -(badge_r - 1.0)),
                    egui::Align2::RIGHT_TOP,
                    &format!("+{overflow}"),
                    egui::FontId::monospace(6.0),
                    Color32::from_white_alpha(160),
                );
            }
        }
    }
    let _ = zoom;
}

fn paint_hexagon(painter: &egui::Painter, center: Pos2, r: f32, fill: Color32, stroke: Stroke) {
    use std::f32::consts::PI;
    let pts: Vec<Pos2> = (0..6).map(|i| {
        let a = PI / 6.0 + i as f32 * PI / 3.0;
        egui::pos2(center.x + r * a.cos(), center.y + r * a.sin())
    }).collect();
    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

fn paint_diamond(painter: &egui::Painter, center: Pos2, r: f32, fill: Color32, stroke: Stroke) {
    let pts = vec![
        egui::pos2(center.x,       center.y - r),
        egui::pos2(center.x + r,   center.y    ),
        egui::pos2(center.x,       center.y + r),
        egui::pos2(center.x - r,   center.y    ),
    ];
    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
}

fn paint_shield(painter: &egui::Painter, center: Pos2, r: f32, is_sel: bool) {
    let red = Color32::from_rgb(0xff, 0x33, 0x33);
    // Shield: pentagon-like top + pointed bottom
    let pts = vec![
        egui::pos2(center.x - r,       center.y - r * 0.6),
        egui::pos2(center.x,           center.y - r),
        egui::pos2(center.x + r,       center.y - r * 0.6),
        egui::pos2(center.x + r,       center.y + r * 0.1),
        egui::pos2(center.x,           center.y + r),
        egui::pos2(center.x - r,       center.y + r * 0.1),
    ];
    let border_w = if is_sel { 2.5_f32 } else { 1.5_f32 };
    painter.add(egui::Shape::convex_polygon(
        pts, red.gamma_multiply(0.9),
        Stroke::new(border_w, Color32::from_rgb(0xff, 0x66, 0x66)),
    ));
    // ⚠ glyph inside
    painter.text(center, egui::Align2::CENTER_CENTER, "⚠",
        egui::FontId::proportional(r * 0.85), Color32::WHITE);
}

// ── Main canvas ────────────────────────────────────────────────────────────

pub fn paint_canvas(ui: &mut egui::Ui, app: &mut SynapseApp) {
    let (response, painter) =
        ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
    let rect = response.rect;

    // Snapshot input state before any borrows (avoids re-borrow issues)
    let scroll        = ui.input(|i| i.smooth_scroll_delta.y);
    let hover_pos     = response.hover_pos();
    let click_pos     = if response.clicked()       { response.interact_pointer_pos() } else { None };
    let dbl_click_pos = if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) {
        response.interact_pointer_pos()
    } else { None };
    let ds_pos        = if response.drag_started()  { response.interact_pointer_pos() } else { None };
    let drag_delta    = response.drag_delta();
    let drag_cur      = if response.dragged()        { response.interact_pointer_pos() } else { None };
    let drag_going    = response.dragged();
    let drag_done     = response.drag_stopped();

    // Minimap rect (160×120, bottom-right corner)
    let mm_rect = Rect::from_min_size(
        egui::pos2(rect.max.x - 170.0, rect.max.y - 130.0),
        Vec2::new(160.0, 120.0),
    );

    // Compute world bounds once (used for minimap click and rendering)
    let world_bounds: Option<(f32, f32, f32, f32)> = if app.sim.nodes.is_empty() {
        None
    } else {
        let wx_min = app.sim.nodes.iter().map(|n| n.pos.x).fold(f32::INFINITY, f32::min) - 60.0;
        let wx_max = app.sim.nodes.iter().map(|n| n.pos.x).fold(f32::NEG_INFINITY, f32::max) + 60.0;
        let wy_min = app.sim.nodes.iter().map(|n| n.pos.y).fold(f32::INFINITY, f32::min) - 60.0;
        let wy_max = app.sim.nodes.iter().map(|n| n.pos.y).fold(f32::NEG_INFINITY, f32::max) + 60.0;
        Some((wx_min, wx_max, wy_min, wy_max))
    };

    // Minimap click/drag → pan canvas (handle before hit tests so it doesn't select nodes)
    let pointer_in_mm = hover_pos.map(|p| mm_rect.contains(p)).unwrap_or(false);
    if pointer_in_mm {
        if let Some((wx_min, wx_max, wy_min, wy_max)) = world_bounds {
            let w_rx = (wx_max - wx_min).max(1.0);
            let w_ry = (wy_max - wy_min).max(1.0);
            let mm_pos = drag_cur.filter(|_| response.dragged())
                .or_else(|| click_pos.filter(|_| response.clicked()));
            if let Some(pos) = mm_pos {
                let wx = wx_min + (pos.x - mm_rect.min.x) / 160.0 * w_rx;
                let wy = wy_min + (pos.y - mm_rect.min.y) / 120.0 * w_ry;
                app.pan = Vec2::new(-wx * app.zoom, -wy * app.zoom);
            }
        }
    }

    // Pan: canvas drag (not on a node)
    if drag_going && app.drag_node.is_none() && !pointer_in_mm {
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
    app.hover = hover_id.clone();
    if response.clicked() {
        app.selected = clicked_id;
    }
    // Double-click: select + zoom to node
    if dbl_click_pos.is_some() {
        let dbl_id = dbl_click_pos.and_then(|p| hit_test(p, app, rect));
        if let Some(ref id) = dbl_id {
            app.selected = Some(id.clone());
            app.zoom_to_node = Some(id.clone());
        }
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
        // Safeguards are ALWAYS visible — cannot be filtered
        if graph::is_safeguard(n) { return true; }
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

    // Edges — Bézier fiber bundles (the main visual)
    let hover_screen = hover_pos.filter(|_| !pointer_in_mm);
    for sim_node in &app.sim.nodes {
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        for tgt_id in &node.connects {
            let Some(tgt_node) = graph.nodes.get(tgt_id) else { continue };
            let Some(&src_sp)  = pos_map.get(sim_node.id.as_str()) else { continue };
            let Some(&tgt_sp)  = pos_map.get(tgt_id.as_str())      else { continue };
            let alpha = if is_vis(node) && is_vis(tgt_node) { 0.55_f32 } else { 0.04_f32 };

            // Hover detection (approximate: check distance to straight segment as heuristic)
            let edge_hovered = hover_screen.map(|hp| {
                point_to_segment_dist(hp, src_sp, tgt_sp) < 10.0
            }).unwrap_or(false);

            let type_color = graph::node_color(node, claudes);
            let arc_hash = edge_arc_hash(sim_node.id.as_str(), tgt_id.as_str());
            bezier_bundle(&painter, src_sp, tgt_sp, type_color, alpha, edge_hovered, arc_hash);

            // Endpoint rings when edge hovered
            if edge_hovered {
                for ep_id in [sim_node.id.as_str(), tgt_id.as_str()] {
                    if let Some(&ep_sp) = pos_map.get(ep_id) {
                        if let Some(ep_node) = graph.nodes.get(ep_id) {
                            if !ep_node.id.starts_with("root_") {
                                let r = graph::node_radius(ep_id, graph, bl) * zoom;
                                // Cyan glow ring on hover
                                painter.circle_stroke(ep_sp, r + 3.0,
                                    Stroke::new(1.0_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
                            }
                        }
                    }
                }
            }
        }
    }

    // Nodes — regular pass (excludes safeguards which are drawn last)
    for sim_node in &app.sim.nodes {
        if hidden.contains(sim_node.id.as_str()) { continue; }
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        if graph::is_safeguard(node) { continue; } // drawn in safeguard pass
        let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };

        let is_root = sim_node.id.starts_with("root_");
        let is_sel  = sel == Some(sim_node.id.as_str());
        let base    = graph::node_color(node, claudes);

        if is_root {
            let r = 20.0_f32 * zoom;
            let sq = egui::Rect::from_center_size(sp, Vec2::splat(r * 2.0));
            painter.rect_filled(sq, 6.0_f32 * zoom, base);
            let ring_a = if is_sel { 230u8 } else { 102u8 };
            painter.rect_stroke(sq, 6.0_f32 * zoom,
                Stroke::new(2.0_f32, Color32::from_white_alpha(ring_a)));
            // Label is drawn in the deferred agent-label pass below (overlap-safe)
        } else {
            let r       = graph::node_radius(&sim_node.id, graph, bl) * zoom;
            let visible = is_vis(node);
            let opacity = if visible { graph::node_opacity(node) } else { 0.05 };
            paint_node_shape(&painter, node, sp, r, base, opacity, is_sel, collapsed, graph, zoom);
        }
    }

    // Safeguard pass — always on top (z-order last)
    for sim_node in &app.sim.nodes {
        if hidden.contains(sim_node.id.as_str()) { continue; }
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        if !graph::is_safeguard(node) { continue; }
        let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };
        let is_sel = sel == Some(sim_node.id.as_str());
        let r = graph::node_radius(&sim_node.id, graph, bl) * zoom;
        paint_shield(&painter, sp, r, is_sel);
    }

    // Agent label pass — cyan chip labels, deferred for overlap correction
    {
        let mut labels: Vec<(Pos2, Color32, String)> = vec![];
        for sim_node in &app.sim.nodes {
            if !sim_node.id.starts_with("root_") { continue; }
            let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };
            let r = 20.0_f32 * zoom;
            let name = sim_node.id.trim_start_matches("root_").to_string();
            let color = graph.nodes.get(&sim_node.id)
                .map(|n| graph::node_color(n, claudes))
                .unwrap_or(Color32::from_gray(100));
            labels.push((egui::pos2(sp.x, sp.y + r + 8.0), color, name));
        }
        labels.sort_by(|a, b| a.2.cmp(&b.2));
        let min_gap = 20.0_f32;
        for i in 0..labels.len() {
            for j in (0..i).rev() {
                if (labels[i].0.x - labels[j].0.x).abs() < 80.0 {
                    let gap = labels[i].0.y - labels[j].0.y;
                    if gap < min_gap { labels[i].0.y = labels[j].0.y + min_gap; }
                }
            }
        }
        // Cyan chip: filled rect + name text
        let chip_bg = Color32::from_rgb(0x06, 0x2b, 0x33); // very dark cyan tint
        let chip_border = Color32::from_rgb(0x22, 0xd3, 0xee); // cyan-400
        let chip_text   = Color32::from_rgb(0x22, 0xd3, 0xee);
        for (pos, _color, name) in &labels {
            let chip_w = name.len() as f32 * 6.5 + 14.0;
            let chip_h = 16.0_f32;
            let chip_rect = egui::Rect::from_center_size(
                *pos + egui::vec2(0.0, chip_h / 2.0),
                egui::vec2(chip_w, chip_h),
            );
            painter.rect_filled(chip_rect, 2.0_f32, chip_bg);
            painter.rect_stroke(chip_rect, 2.0_f32, Stroke::new(0.75, chip_border));
            painter.text(
                chip_rect.center(),
                egui::Align2::CENTER_CENTER,
                name.as_str(),
                egui::FontId::proportional(9.5),
                chip_text,
            );
        }
    }

    // Selected node label chip — ID + summary excerpt in cyan
    if let Some(sel_id) = sel {
        if let Some(&sp) = pos_map.get(sel_id) {
            if let Some(node) = graph.nodes.get(sel_id) {
                if !sel_id.starts_with("root_") {
                    let type_name = format!("{:?}", node.node_type).to_lowercase();
                    let summary_short = if node.summary.len() > 28 {
                        format!("{}…", &node.summary[..26])
                    } else {
                        node.summary.clone()
                    };
                    let label = format!("{type_name}  {summary_short}");
                    let chip_w = label.len() as f32 * 5.8 + 16.0;
                    let chip_h = 18.0_f32;
                    let r = graph::node_radius(sel_id, graph, bl) * zoom;
                    let chip_rect = egui::Rect::from_center_size(
                        egui::pos2(sp.x, sp.y - r - 14.0),
                        egui::vec2(chip_w, chip_h),
                    );
                    painter.rect_filled(chip_rect, 3.0_f32, Color32::from_rgb(0x06, 0x2b, 0x33));
                    painter.rect_stroke(chip_rect, 3.0_f32,
                        Stroke::new(1.0, Color32::from_rgb(0x22, 0xd3, 0xee)));
                    painter.text(chip_rect.center(), egui::Align2::CENTER_CENTER,
                        &label, egui::FontId::proportional(9.5),
                        Color32::from_rgb(0x22, 0xd3, 0xee));
                }
            }
        }
    }

    // Hover tooltip — 400ms delay
    {
        use std::time::Instant;
        let now = Instant::now();
        if let Some(hid) = hover {
            if !pointer_in_mm {
                // Update hover_since: start timer if first frame on this node
                let since = app.hover_since.entry(hid.to_string())
                    .or_insert_with(|| now);
                if since.elapsed().as_millis() >= 400 {
                    if let Some(node) = graph.nodes.get(hid) {
                        let type_name = format!("[{:?}]", node.node_type).to_lowercase();
                        let type_name = type_name.trim_matches(|c: char| !c.is_alphabetic() && c != '_').to_string();
                        let label = format!("{type_name}  {}", node.summary);
                        let tip_id = egui::Id::new("node_tip");
                        egui::show_tooltip_at_pointer(
                            ui.ctx(),
                            egui::LayerId::new(egui::Order::Tooltip, tip_id),
                            tip_id,
                            |ui: &mut egui::Ui| {
                                ui.set_max_width(240.0);
                                ui.add(egui::Label::new(
                                    egui::RichText::new(&label)
                                        .monospace()
                                        .size(11.0)
                                        .color(Color32::from_rgb(0xcc, 0xcc, 0xcc)),
                                ).wrap_mode(egui::TextWrapMode::Wrap));
                            },
                        );
                    }
                } else {
                    ui.ctx().request_repaint(); // keep checking until delay passes
                }
            }
        } else {
            // Clear hover_since when not hovering
            app.hover_since.retain(|_, _| false);
        }
    }

    // ── Minimap overlay ───────────────────────────────────────────────────────
    if let Some((wx_min, wx_max, wy_min, wy_max)) = world_bounds {
        let w_rx = (wx_max - wx_min).max(1.0);
        let w_ry = (wy_max - wy_min).max(1.0);

        let w2mm = |wx: f32, wy: f32| -> Pos2 {
            egui::pos2(
                mm_rect.min.x + (wx - wx_min) / w_rx * 160.0,
                mm_rect.min.y + (wy - wy_min) / w_ry * 120.0,
            )
        };

        // Background + border
        painter.rect_filled(mm_rect, 4.0_f32, Color32::from_black_alpha(165));
        painter.rect_stroke(mm_rect, 4.0_f32,
            Stroke::new(1.0_f32, Color32::from_white_alpha(22)));

        // Node dots (clipped to mm_rect)
        for sn in &app.sim.nodes {
            let dot = w2mm(sn.pos.x, sn.pos.y);
            if !mm_rect.contains(dot) { continue; }
            let color = graph.nodes.get(&sn.id)
                .map(|n| graph::node_color(n, claudes).gamma_multiply(0.75))
                .unwrap_or(Color32::from_gray(80));
            let r = if sn.id.starts_with("root_") { 3.0_f32 } else { 2.0_f32 };
            painter.circle_filled(dot, r, color);
        }

        // Viewport rect (white outline)
        let vp_wmin = screen_to_world(rect.min, pan, zoom, rect);
        let vp_wmax = screen_to_world(rect.max, pan, zoom, rect);
        let vp_mm = Rect::from_min_max(
            w2mm(vp_wmin.x, vp_wmin.y),
            w2mm(vp_wmax.x, vp_wmax.y),
        ).intersect(mm_rect);
        if vp_mm.is_positive() {
            painter.rect_stroke(vp_mm, 0.0_f32,
                Stroke::new(1.0_f32, Color32::from_white_alpha(90)));
        }

        // "MAP" label
        painter.text(
            mm_rect.min + Vec2::new(4.0, 2.0),
            egui::Align2::LEFT_TOP,
            "MAP",
            egui::FontId::monospace(7.0),
            Color32::from_white_alpha(38),
        );
    }
}
