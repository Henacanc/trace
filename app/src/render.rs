use std::collections::HashMap;

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use egui::epaint::{CubicBezierShape, PathStroke};

use crate::{graph, TraceApp};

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

fn hit_test(pos: Pos2, app: &TraceApp, rect: Rect) -> Option<String> {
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
            stroke: PathStroke::new(0.55_f32, Color32::from_white_alpha(f_a)),
        }));
    }
}

// ── Node shape painters ────────────────────────────────────────────────────

fn paint_node_shape(
    painter: &egui::Painter,
    node: &graph::Node,
    sp: Pos2,
    r: f32,
    _base: Color32,
    visible: bool,
    hover_t: f32,  // 0.0 = idle, 1.0 = fully hovered
    is_sel: bool,
    collapsed: &std::collections::HashSet<String>,
    graph: &graph::Graph,
) {
    use graph::NodeType;

    // All nodes are white-ring circles with solid dark fill.
    // Smaller (80%) for a denser, more premium look.
    let dim = !visible;

    // 80% base radius + hover grow
    let r = r * 0.80_f32 * (1.0_f32 + hover_t * 0.08_f32);

    // Stroke weight and alpha by type
    let (stroke_w, stroke_a) = match node.node_type {
        NodeType::Plan | NodeType::Decision              => (1.2_f32, 195u8),
        NodeType::Safeguard                              => (1.5_f32, 210u8),
        NodeType::Code | NodeType::Research | NodeType::Human => (1.0_f32, 165u8),
        NodeType::Handoff                                => (1.0_f32, 150u8),
        NodeType::Error                                  => (1.2_f32, 185u8),
        _                                                => (0.9_f32, 130u8),
    };

    let is_red = node.node_type == NodeType::Safeguard || node.node_type == NodeType::Error;
    let (stroke_color, fill_color) = if is_red {
        let red  = Color32::from_rgb(0xf8, 0x71, 0x71);
        let fill = Color32::from_rgb(0x14, 0x06, 0x06); // very dark red
        (red.gamma_multiply(if dim { 0.2 } else { 1.0 }), fill)
    } else {
        let a = if dim { (stroke_a as f32 * 0.18) as u8 } else { stroke_a };
        // Solid near-black fill — edges behind won't show through
        let fill = if dim {
            Color32::from_rgb(0x05, 0x05, 0x08)
        } else {
            Color32::from_rgb(0x06, 0x06, 0x0b)
        };
        (Color32::from_white_alpha(a), fill)
    };

    // Outer glow rings (expand/fade with hover_t) — drawn BEFORE the node
    if hover_t > 0.005 {
        let t = hover_t;
        let ring_color = Color32::from_white_alpha((t * 42.0) as u8);
        painter.circle_stroke(sp, r + 3.0_f32 * t, Stroke::new(0.75_f32, ring_color));
        let ring2 = Color32::from_white_alpha((t * 22.0) as u8);
        painter.circle_stroke(sp, r + 7.0_f32 * t, Stroke::new(0.5_f32, ring2));
        let ring3 = Color32::from_white_alpha((t * 11.0) as u8);
        painter.circle_stroke(sp, r + 12.0_f32 * t, Stroke::new(0.4_f32, ring3));
    }

    // Node fill + stroke
    painter.circle_filled(sp, r, fill_color);
    painter.circle_stroke(sp, r, Stroke::new(stroke_w, stroke_color));

    // Safeguard: tiny warning icon inside
    if node.node_type == NodeType::Safeguard {
        let icon_col = Color32::from_rgb(0xf8, 0x71, 0x71).gamma_multiply(if dim { 0.15 } else { 0.9 });
        crate::icons::icon_warning(painter, sp, (r * 0.80).max(6.0), icon_col);
    }

    // Plan version badge on hover
    if node.node_type == NodeType::Plan {
        if let Some(v) = node.plan_version {
            if hover_t > 0.1 {
                let a = (hover_t * 200.0) as u8;
                painter.text(
                    egui::pos2(sp.x + r + 3.0, sp.y - r),
                    egui::Align2::LEFT_CENTER,
                    format!("v{v}"),
                    egui::FontId::monospace(7.0),
                    Color32::from_rgb(0x22, 0xd3, 0xee).gamma_multiply(hover_t).linear_multiply(a as f32 / 255.0),
                );
            }
        }
    }

    // Selected: cyan ring
    if is_sel {
        painter.circle_stroke(sp, r + 3.5_f32,
            Stroke::new(1.5_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
    }

    // Collapse badge — type-colored dots for hidden children
    if collapsed.contains(&node.id) {
        let children: Vec<&graph::Node> = node.connects.iter()
            .filter_map(|c| graph.nodes.get(c.as_str()))
            .collect();
        if !children.is_empty() {
            let badge_pos = sp + Vec2::new(r + 2.0_f32, -(r + 2.0_f32));
            let badge_r = 8.0_f32;
            painter.circle_filled(badge_pos, badge_r, Color32::from_rgb(0x0c, 0x0c, 0x10));
            painter.circle_stroke(badge_pos, badge_r,
                Stroke::new(1.0_f32, Color32::from_white_alpha(35)));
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
            if children.len() > 5 {
                let overflow = children.len() - 5;
                painter.text(
                    badge_pos + egui::vec2(badge_r - 1.0, -(badge_r - 1.0)),
                    egui::Align2::RIGHT_TOP,
                    &format!("+{overflow}"),
                    egui::FontId::monospace(6.0),
                    Color32::from_white_alpha(140),
                );
            }
        }
    }
}


// ── Main canvas ────────────────────────────────────────────────────────────

pub fn paint_canvas(ui: &mut egui::Ui, app: &mut TraceApp) {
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

    // Minimap rect (280×200, bottom-right corner)
    let mm_rect = Rect::from_min_size(
        egui::pos2(rect.max.x - 292.0, rect.max.y - 212.0),
        Vec2::new(280.0, 200.0),
    );

    // Compute world bounds once (used for minimap click and rendering)
    let world_bounds: Option<(f32, f32, f32, f32)> = if app.sim.nodes.is_empty() {
        None
    } else {
        let wx_min = app.sim.nodes.iter().map(|n| n.pos.x).fold(f32::INFINITY,     f32::min) - 60.0;
        let wx_max = app.sim.nodes.iter().map(|n| n.pos.x).fold(f32::NEG_INFINITY, f32::max) + 60.0;
        let wy_min = app.sim.nodes.iter().map(|n| n.pos.y).fold(f32::INFINITY,     f32::min) - 60.0;
        let wy_max = app.sim.nodes.iter().map(|n| n.pos.y).fold(f32::NEG_INFINITY, f32::max) + 60.0;
        Some((wx_min, wx_max, wy_min, wy_max))
    };

    // Zoom-to-fit: triggered by F key or needs_zoom_fit flag (set on first project load)
    let fit_key = ui.ctx().input(|i| i.key_pressed(egui::Key::F));
    if (fit_key || app.needs_zoom_fit) {
        app.needs_zoom_fit = false;
        if let Some((wx_min, wx_max, wy_min, wy_max)) = world_bounds {
            let w = wx_max - wx_min;
            let h = wy_max - wy_min;
            let pad = 60.0_f32;
            let zoom_x = (rect.width()  - pad * 2.0) / w.max(1.0);
            let zoom_y = (rect.height() - pad * 2.0) / h.max(1.0);
            app.zoom = zoom_x.min(zoom_y).clamp(0.08, 4.0);
            let world_cx = (wx_min + wx_max) * 0.5;
            let world_cy = (wy_min + wy_max) * 0.5;
            app.pan = Vec2::new(-world_cx * app.zoom, -world_cy * app.zoom);
        }
    }

    // Minimap click/drag → pan canvas (handle before hit tests so it doesn't select nodes)
    let pointer_in_mm = hover_pos.map(|p| mm_rect.contains(p)).unwrap_or(false);
    if pointer_in_mm {
        if let Some((wx_min, wx_max, wy_min, wy_max)) = world_bounds {
            let w_rx = (wx_max - wx_min).max(1.0);
            let w_ry = (wy_max - wy_min).max(1.0);
            let mm_pos = drag_cur.filter(|_| response.dragged())
                .or_else(|| click_pos.filter(|_| response.clicked()));
            if let Some(pos) = mm_pos {
                let wx = wx_min + (pos.x - mm_rect.min.x) / 280.0 * w_rx;
                let wy = wy_min + (pos.y - mm_rect.min.y) / 200.0 * w_ry;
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
        // Keep fixed=true so the node stays where the user placed it; clear velocity
        if let Some(ref id) = app.drag_node {
            if let Some(n) = app.sim.nodes.iter_mut().find(|n| &n.id == id) {
                n.vel   = Vec2::ZERO;
                n.fixed = true;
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
            "No graph found — run `trace init` then `trace push`",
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
                                painter.circle_stroke(ep_sp, r + 3.0_f32,
                                    Stroke::new(1.0_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
                            }
                        }
                    }
                }
            }
        }
    }

    // Per-node hover animation update (smooth lerp, drives glow + labels)
    {
        let visible_ids: Vec<String> = pos_map.keys().map(|s| s.to_string()).collect();
        let mut any_mid = false;
        for id in visible_ids {
            let is_hov = hover == Some(id.as_str());
            let prev   = app.node_hover_t.get(&id).copied().unwrap_or(0.0_f32);
            let speed  = if is_hov { 0.15_f32 } else { 0.08_f32 };
            let target = if is_hov { 1.0_f32  } else { 0.0_f32  };
            let next   = (prev + (target - prev) * speed).clamp(0.0_f32, 1.0_f32);
            if next > 0.001 { app.node_hover_t.insert(id, next); }
            else            { app.node_hover_t.remove(&id); }
            if (next - target).abs() > 0.005 { any_mid = true; }
        }
        if any_mid { ui.ctx().request_repaint(); }
    }

    // Nodes — regular pass (safeguards last for z-order)
    for sim_node in &app.sim.nodes {
        if hidden.contains(sim_node.id.as_str()) { continue; }
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        if graph::is_safeguard(node) { continue; }
        let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };

        let is_root   = sim_node.id.starts_with("root_");
        let is_sel    = sel == Some(sim_node.id.as_str());
        let hover_t   = app.node_hover_t.get(sim_node.id.as_str()).copied().unwrap_or(0.0_f32);

        if is_root {
            // Agent soma: large white circle with nucleus dot
            let r = 14.0_f32 * zoom * (1.0_f32 + hover_t * 0.08_f32);
            // Hover glow rings
            if hover_t > 0.005 {
                let t = hover_t;
                painter.circle_stroke(sp, r + 4.0_f32 * t,
                    Stroke::new(0.75_f32, Color32::from_white_alpha((t * 40.0) as u8)));
                painter.circle_stroke(sp, r + 9.0_f32 * t,
                    Stroke::new(0.5_f32,  Color32::from_white_alpha((t * 20.0) as u8)));
            }
            // Fill + main ring
            painter.circle_filled(sp, r, Color32::from_white_alpha(10));
            painter.circle_stroke(sp, r,
                Stroke::new(1.5_f32, Color32::from_white_alpha(if is_sel { 240 } else { 200 })));
            // Nucleus dot
            painter.circle_filled(sp, r * 0.28_f32, Color32::from_white_alpha(55));
            // Selected cyan ring
            if is_sel {
                painter.circle_stroke(sp, r + 4.0_f32,
                    Stroke::new(1.5_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
            }
        } else {
            let r       = graph::node_radius(&sim_node.id, graph, bl) * zoom;
            let visible = is_vis(node);
            let base    = graph::node_color(node, claudes);
            paint_node_shape(&painter, node, sp, r, base, visible, hover_t, is_sel, collapsed, graph);
        }
    }

    // Safeguard pass — always on top (z-order)
    for sim_node in &app.sim.nodes {
        if hidden.contains(sim_node.id.as_str()) { continue; }
        let Some(node) = graph.nodes.get(&sim_node.id) else { continue };
        if !graph::is_safeguard(node) { continue; }
        let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };
        let is_sel  = sel == Some(sim_node.id.as_str());
        let hover_t = app.node_hover_t.get(sim_node.id.as_str()).copied().unwrap_or(0.0_f32);
        let r       = graph::node_radius(&sim_node.id, graph, bl) * zoom;
        let visible = is_vis(node);
        let base    = graph::node_color(node, claudes);
        paint_node_shape(&painter, node, sp, r, base, visible, hover_t, is_sel, collapsed, graph);
    }

    // Agent label pass — cyan chip labels, fade in on hover only
    {
        let mut labels: Vec<(Pos2, f32, String)> = vec![]; // pos, hover_t, name
        for sim_node in &app.sim.nodes {
            if !sim_node.id.starts_with("root_") { continue; }
            let Some(&sp) = pos_map.get(sim_node.id.as_str()) else { continue };
            let t = app.node_hover_t.get(sim_node.id.as_str()).copied().unwrap_or(0.0_f32);
            if t < 0.01 { continue; } // skip fully idle agents
            let r = 14.0_f32 * zoom;
            let name = sim_node.id.trim_start_matches("root_").to_string();
            labels.push((egui::pos2(sp.x, sp.y + r + 8.0), t, name));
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
        for (pos, t, name) in &labels {
            // Chip rises 4px into place as it fades in
            let slide_y = (1.0_f32 - t) * 4.0;
            let draw_pos = *pos + egui::vec2(0.0, -slide_y);
            let chip_w = name.len() as f32 * 6.5 + 14.0;
            let chip_h = 16.0_f32;
            let chip_rect = egui::Rect::from_center_size(
                draw_pos + egui::vec2(0.0, chip_h / 2.0),
                egui::vec2(chip_w, chip_h),
            );
            let alpha = *t;
            let chip_bg = Color32::from_rgba_premultiplied(6, 43, 51, (alpha * 230.0) as u8);
            let chip_border = Color32::from_rgba_premultiplied(0x22, 0xd3, 0xee, (alpha * 200.0) as u8);
            let chip_text   = Color32::from_rgba_premultiplied(0x22, 0xd3, 0xee, (alpha * 240.0) as u8);
            painter.rect_filled(chip_rect, 3.0_f32, chip_bg);
            painter.rect_stroke(chip_rect, 3.0_f32, Stroke::new(0.75_f32, chip_border));
            painter.text(chip_rect.center(), egui::Align2::CENTER_CENTER,
                name.as_str(), egui::FontId::proportional(9.5), chip_text);
        }
    }

    // Selected node label chip — ID + summary excerpt in cyan
    if let Some(sel_id) = sel {
        if let Some(&sp) = pos_map.get(sel_id) {
            if let Some(node) = graph.nodes.get(sel_id) {
                if !sel_id.starts_with("root_") {
                    let type_name = format!("{:?}", node.node_type).to_lowercase();
                    let summary_short = if node.summary.chars().count() > 28 {
                        format!("{}…", node.summary.chars().take(26).collect::<String>())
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
                        Stroke::new(1.0_f32, Color32::from_rgb(0x22, 0xd3, 0xee)));
                    painter.text(chip_rect.center(), egui::Align2::CENTER_CENTER,
                        &label, egui::FontId::proportional(9.5),
                        Color32::from_rgb(0x22, 0xd3, 0xee));
                }
            }
        }
    }

    // Hover tooltip — 500ms delay, rich card style
    {
        use std::time::Instant;
        let now = Instant::now();
        if let Some(hid) = hover {
            if !pointer_in_mm {
                let since = app.hover_since.entry(hid.to_string()).or_insert_with(|| now);
                if since.elapsed().as_millis() >= 500 {
                    if let Some(node) = graph.nodes.get(hid) {
                        let tip_id = egui::Id::new("node_tip");
                        egui::show_tooltip_at_pointer(
                            ui.ctx(),
                            egui::LayerId::new(egui::Order::Tooltip, tip_id),
                            tip_id,
                            |ui: &mut egui::Ui| {
                                ui.set_max_width(260.0);
                                ui.set_min_width(140.0);
                                ui.spacing_mut().item_spacing.y = 4.0;
                                // Type badge row
                                let type_str = format!("{:?}", node.node_type).to_lowercase();
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(&type_str)
                                        .size(10.0)
                                        .monospace()
                                        .color(Color32::from_rgb(0x22, 0xd3, 0xee)));
                                    if !hid.starts_with("root_") {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(egui::RichText::new(&node.id)
                                                    .size(9.0)
                                                    .monospace()
                                                    .color(Color32::from_gray(85)));
                                            }
                                        );
                                    }
                                });
                                // Summary
                                if !node.summary.is_empty() {
                                    ui.add(egui::Label::new(
                                        egui::RichText::new(&node.summary)
                                            .size(11.5)
                                            .color(Color32::from_gray(210)),
                                    ).wrap_mode(egui::TextWrapMode::Wrap));
                                }
                                // Agent / created_by
                                if !node.created_by.is_empty() && node.created_by != "unknown" {
                                    ui.label(egui::RichText::new(format!("by {}", node.created_by))
                                        .size(9.5)
                                        .color(Color32::from_gray(100)));
                                }
                            },
                        );
                    }
                } else {
                    ui.ctx().request_repaint();
                }
            }
        } else {
            app.hover_since.retain(|_, _| false);
        }
    }

    // ── Minimap overlay ───────────────────────────────────────────────────────
    if let Some((wx_min, wx_max, wy_min, wy_max)) = world_bounds {
        let w_rx = (wx_max - wx_min).max(1.0);
        let w_ry = (wy_max - wy_min).max(1.0);
        let mm_w = mm_rect.width();
        let mm_h = mm_rect.height();

        let w2mm = |wx: f32, wy: f32| -> Pos2 {
            egui::pos2(
                mm_rect.min.x + (wx - wx_min) / w_rx * mm_w,
                mm_rect.min.y + (wy - wy_min) / w_ry * mm_h,
            )
        };

        // Solid dark background + subtle rounded border
        painter.rect_filled(mm_rect, 6.0_f32, Color32::from_rgb(0x05, 0x05, 0x08));
        painter.rect_stroke(mm_rect, 6.0_f32,
            Stroke::new(1.0_f32, Color32::from_white_alpha(16)));

        // Draw edges — very faint, using source node color
        for sn in &app.sim.nodes {
            if let Some(node) = graph.nodes.get(&sn.id) {
                for tgt_id in &node.connects {
                    if let Some(tgt_sn) = app.sim.nodes.iter().find(|n| &n.id == tgt_id) {
                        let a = w2mm(sn.pos.x, sn.pos.y);
                        let b = w2mm(tgt_sn.pos.x, tgt_sn.pos.y);
                        if mm_rect.contains(a) || mm_rect.contains(b) {
                            let ec = graph::node_color(node, claudes);
                            let edge_col = Color32::from_rgba_premultiplied(
                                ec.r(), ec.g(), ec.b(), 18,
                            );
                            painter.line_segment([a, b], Stroke::new(0.6_f32, edge_col));
                        }
                    }
                }
            }
        }

        // Node dots — type-colored, crisp
        for sn in &app.sim.nodes {
            let dot = w2mm(sn.pos.x, sn.pos.y);
            if !mm_rect.contains(dot) { continue; }
            let is_sel = sel == Some(sn.id.as_str());

            if sn.id.starts_with("root_") {
                // Agent node: white ring, premium feel
                painter.circle_stroke(dot, 2.8_f32, Stroke::new(1.0_f32, Color32::from_white_alpha(160)));
                painter.circle_filled(dot, 1.0_f32, Color32::from_white_alpha(200));
            } else if let Some(node) = graph.nodes.get(&sn.id) {
                let base_col = graph::node_color(node, claudes);
                if is_sel {
                    painter.circle_filled(dot, 3.0_f32, Color32::from_rgb(0x22, 0xd3, 0xee));
                } else if graph::is_safeguard(node) {
                    painter.circle_filled(dot, 2.2_f32, Color32::from_rgb(0xf8, 0x71, 0x71));
                } else {
                    let alpha = if is_vis(node) { 190u8 } else { 35u8 };
                    let col = Color32::from_rgba_premultiplied(
                        base_col.r(), base_col.g(), base_col.b(), alpha,
                    );
                    painter.circle_filled(dot, 1.8_f32, col);
                }
            }
        }

        // Viewport rect — cyan tinted outline
        let vp_wmin = screen_to_world(rect.min, pan, zoom, rect);
        let vp_wmax = screen_to_world(rect.max, pan, zoom, rect);
        let vp_mm = Rect::from_min_max(
            w2mm(vp_wmin.x, vp_wmin.y),
            w2mm(vp_wmax.x, vp_wmax.y),
        ).intersect(mm_rect);
        if vp_mm.is_positive() {
            // Faint viewport fill
            painter.rect_filled(vp_mm, 2.0_f32, Color32::from_white_alpha(5));
            // Cyan border
            painter.rect_stroke(vp_mm, 2.0_f32,
                Stroke::new(1.0_f32, Color32::from_rgb(0x22, 0xd3, 0xee).gamma_multiply(0.55)));
        }

        // Node count label — bottom right, monospace tiny
        let n_visible = app.sim.nodes.iter()
            .filter(|n| !n.id.starts_with("root_")).count();
        painter.text(
            mm_rect.max - Vec2::new(5.0, 3.0),
            egui::Align2::RIGHT_BOTTOM,
            format!("{n_visible}"),
            egui::FontId::monospace(7.0),
            Color32::from_white_alpha(32),
        );
    }
}
