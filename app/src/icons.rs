use egui::{Color32, Painter, Pos2, Stroke, pos2};

// ── Geometric icon primitives — no unicode, no emoji ─────────────────────────

/// Chevron pointing right (collapsed / next).
pub fn chevron_right(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.42;
    painter.line_segment([pos2(center.x - d * 0.4, center.y - d), pos2(center.x + d * 0.6, center.y)], Stroke::new(1.3_f32, color));
    painter.line_segment([pos2(center.x + d * 0.6, center.y), pos2(center.x - d * 0.4, center.y + d)], Stroke::new(1.3_f32, color));
}

/// Chevron pointing down (expanded).
pub fn chevron_down(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.42;
    painter.line_segment([pos2(center.x - d, center.y - d * 0.4), pos2(center.x, center.y + d * 0.6)], Stroke::new(1.3_f32, color));
    painter.line_segment([pos2(center.x, center.y + d * 0.6), pos2(center.x + d, center.y - d * 0.4)], Stroke::new(1.3_f32, color));
}

/// Mini graph icon — 3 nodes + 3 connecting edges.
pub fn icon_nodes(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r  = size * 0.17;
    let d  = size * 0.37;
    let p0 = pos2(center.x - d * 0.8, center.y + d * 0.5);
    let p1 = pos2(center.x + d * 0.3,  center.y - d * 0.7);
    let p2 = pos2(center.x + d * 0.7,  center.y + d * 0.5);
    let edge = color.gamma_multiply(0.4);
    painter.line_segment([p0, p1], Stroke::new(0.9_f32, edge));
    painter.line_segment([p1, p2], Stroke::new(0.9_f32, edge));
    painter.line_segment([p0, p2], Stroke::new(0.9_f32, edge));
    painter.circle_filled(p0, r,          color);
    painter.circle_filled(p1, r,          color);
    painter.circle_filled(p2, r * 0.75,   color);
}

/// Agent icon — circle head + shoulder arc.
pub fn icon_agents(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let head_r  = size * 0.24;
    let head_cy = center.y - size * 0.2;
    painter.circle_stroke(pos2(center.x, head_cy), head_r, Stroke::new(1.2_f32, color));
    let sw = size * 0.44;
    let sy = head_cy + head_r + 1.5;
    let dy = size * 0.28;
    // Left shoulder, neckline, right shoulder
    painter.line_segment([pos2(center.x - sw / 2.0, sy + dy), pos2(center.x - sw / 4.0, sy)], Stroke::new(1.2_f32, color));
    painter.line_segment([pos2(center.x - sw / 4.0, sy), pos2(center.x + sw / 4.0, sy)],       Stroke::new(1.2_f32, color));
    painter.line_segment([pos2(center.x + sw / 4.0, sy), pos2(center.x + sw / 2.0, sy + dy)], Stroke::new(1.2_f32, color));
}

/// Active sessions icon — solid dot with optional pulse ring.
/// `pulse` in [0, 1] — ring opacity and expansion.
pub fn icon_active(painter: &Painter, center: Pos2, size: f32, color: Color32, pulse: f32) {
    let r = size * 0.28;
    if pulse > 0.0 {
        let ring_r = r + size * 0.18 * pulse;
        let ring_a = (color.a() as f32 * 0.4 * (1.0 - pulse * 0.6)) as u8;
        painter.circle_stroke(center, ring_r, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), ring_a)));
    }
    painter.circle_filled(center, r, color);
}

/// Warning triangle with an exclamation mark inside.
pub fn icon_warning(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let h  = size * 0.78;
    let hw = size * 0.44;
    let top = pos2(center.x, center.y - h * 0.52);
    let bl  = pos2(center.x - hw, center.y + h * 0.46);
    let br  = pos2(center.x + hw, center.y + h * 0.46);
    let st  = Stroke::new(1.3_f32, color);
    painter.line_segment([top, bl],  st);
    painter.line_segment([bl,  br],  st);
    painter.line_segment([br,  top], st);
    // Exclamation mark
    painter.line_segment(
        [pos2(center.x, center.y - h * 0.15), pos2(center.x, center.y + h * 0.14)],
        Stroke::new(1.2_f32, color),
    );
    painter.circle_filled(pos2(center.x, center.y + h * 0.28), 1.0, color);
}

/// Hexagon outline — used for empty states.
pub fn icon_hexagon(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.5;
    let pts: Vec<Pos2> = (0..6).map(|i| {
        let a = std::f32::consts::FRAC_PI_6 + i as f32 * std::f32::consts::FRAC_PI_3;
        pos2(center.x + r * a.cos(), center.y + r * a.sin())
    }).collect();
    for i in 0..6 {
        painter.line_segment([pts[i], pts[(i + 1) % 6]], Stroke::new(1.5_f32, color));
    }
}

/// Small "plus" mark — for add buttons when you need a painted variant.
#[allow(dead_code)]
pub fn icon_plus(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.4;
    painter.line_segment([pos2(center.x, center.y - d), pos2(center.x, center.y + d)], Stroke::new(1.4_f32, color));
    painter.line_segment([pos2(center.x - d, center.y), pos2(center.x + d, center.y)], Stroke::new(1.4_f32, color));
}

/// Folder icon — tab on top-left + rectangular body.
pub fn icon_folder(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.44;
    let hh = size * 0.32;
    let tab_w = size * 0.22;
    let tab_h = size * 0.10;
    let top = center.y - hh;
    let bot = center.y + hh;
    let lx  = center.x - hw;
    let rx  = center.x + hw;
    let st  = Stroke::new(1.2_f32, color);
    // Folder body outline
    painter.line_segment([pos2(lx, top + tab_h), pos2(lx, bot)], st);
    painter.line_segment([pos2(lx, bot), pos2(rx, bot)], st);
    painter.line_segment([pos2(rx, bot), pos2(rx, top + tab_h)], st);
    painter.line_segment([pos2(rx, top + tab_h), pos2(lx + tab_w + tab_h, top + tab_h)], st);
    // Tab
    painter.line_segment([pos2(lx + tab_w + tab_h, top + tab_h), pos2(lx + tab_w, top)], st);
    painter.line_segment([pos2(lx + tab_w, top), pos2(lx, top)], st);
    painter.line_segment([pos2(lx, top), pos2(lx, top + tab_h)], st);
}

/// Code brackets — `< />`
pub fn icon_code(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.32;
    let gap = size * 0.12;
    let st  = Stroke::new(1.2_f32, color);
    // <
    painter.line_segment([pos2(center.x - gap - d * 0.5, center.y - d), pos2(center.x - gap - d, center.y)], st);
    painter.line_segment([pos2(center.x - gap - d, center.y), pos2(center.x - gap - d * 0.5, center.y + d)], st);
    // >
    painter.line_segment([pos2(center.x + gap + d * 0.5, center.y - d), pos2(center.x + gap + d, center.y)], st);
    painter.line_segment([pos2(center.x + gap + d, center.y), pos2(center.x + gap + d * 0.5, center.y + d)], st);
    // / slash
    painter.line_segment([pos2(center.x + size * 0.08, center.y - d), pos2(center.x - size * 0.08, center.y + d)], st);
}

/// Diamond — decision node.
pub fn icon_diamond(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.40;
    let st = Stroke::new(1.2_f32, color);
    painter.line_segment([pos2(center.x, center.y - d), pos2(center.x + d * 0.7, center.y)], st);
    painter.line_segment([pos2(center.x + d * 0.7, center.y), pos2(center.x, center.y + d)], st);
    painter.line_segment([pos2(center.x, center.y + d), pos2(center.x - d * 0.7, center.y)], st);
    painter.line_segment([pos2(center.x - d * 0.7, center.y), pos2(center.x, center.y - d)], st);
}

/// Magnifying glass — research node.
pub fn icon_search(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r  = size * 0.28;
    let cx = center.x - size * 0.08;
    let cy = center.y - size * 0.08;
    painter.circle_stroke(pos2(cx, cy), r, Stroke::new(1.2_f32, color));
    let angle = std::f32::consts::FRAC_PI_4;
    let hx = cx + r * angle.cos();
    let hy = cy + r * angle.sin();
    let hlen = size * 0.22;
    painter.line_segment([pos2(hx, hy), pos2(hx + hlen * angle.cos(), hy + hlen * angle.sin())], Stroke::new(1.4_f32, color));
}

/// Three horizontal lines — plan / document.
pub fn icon_lines(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.38;
    let dy = size * 0.22;
    let st = Stroke::new(1.2_f32, color);
    for i in -1i32..=1 {
        let y = center.y + i as f32 * dy;
        let w = if i == 0 { hw * 0.7 } else { hw };
        painter.line_segment([pos2(center.x - w, y), pos2(center.x + w, y)], st);
    }
}

/// Arrow pointing right — handoff.
pub fn icon_arrow_right(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.38;
    let hh = size * 0.24;
    let st = Stroke::new(1.2_f32, color);
    painter.line_segment([pos2(center.x - hw, center.y), pos2(center.x + hw, center.y)], st);
    painter.line_segment([pos2(center.x + hw * 0.3, center.y - hh), pos2(center.x + hw, center.y)], st);
    painter.line_segment([pos2(center.x + hw, center.y), pos2(center.x + hw * 0.3, center.y + hh)], st);
}

/// X mark — error or close.
pub fn icon_x(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let d = size * 0.32;
    let st = Stroke::new(1.3_f32, color);
    painter.line_segment([pos2(center.x - d, center.y - d), pos2(center.x + d, center.y + d)], st);
    painter.line_segment([pos2(center.x + d, center.y - d), pos2(center.x - d, center.y + d)], st);
}

/// Star / sparkle — discovery.
pub fn icon_star(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r_out = size * 0.38;
    let r_in  = size * 0.17;
    let st    = Stroke::new(1.1_f32, color);
    let n     = 4usize;
    let pts: Vec<Pos2> = (0..n * 2).map(|i| {
        let a = i as f32 * std::f32::consts::PI / n as f32 - std::f32::consts::FRAC_PI_4;
        let r = if i % 2 == 0 { r_out } else { r_in };
        pos2(center.x + r * a.cos(), center.y + r * a.sin())
    }).collect();
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], st);
    }
}

/// Bar chart — benchmark.
pub fn icon_bars(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let bw  = size * 0.14;
    let gap = size * 0.06;
    let bot = center.y + size * 0.3;
    let heights = [0.5_f32, 1.0, 0.75];
    let total_w = heights.len() as f32 * (bw + gap) - gap;
    let start_x = center.x - total_w / 2.0;
    for (i, &h) in heights.iter().enumerate() {
        let x = start_x + i as f32 * (bw + gap);
        let bar_h = size * 0.6 * h;
        painter.rect_filled(
            egui::Rect::from_min_size(pos2(x, bot - bar_h), egui::vec2(bw, bar_h)),
            1.0_f32, color,
        );
    }
}

/// Rotate arrow — plan_change.
pub fn icon_rotate(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r  = size * 0.3;
    let st = Stroke::new(1.2_f32, color);
    // Arc (top-right 270 degrees)
    let steps = 16usize;
    let start_a = std::f32::consts::FRAC_PI_4;
    let sweep   = std::f32::consts::PI * 1.75;
    for i in 0..steps {
        let a0 = start_a + i as f32 / steps as f32 * sweep;
        let a1 = start_a + (i + 1) as f32 / steps as f32 * sweep;
        painter.line_segment([
            pos2(center.x + r * a0.cos(), center.y + r * a0.sin()),
            pos2(center.x + r * a1.cos(), center.y + r * a1.sin()),
        ], st);
    }
    // Arrowhead at end of arc
    let a_end = start_a + sweep;
    let ax = center.x + r * a_end.cos();
    let ay = center.y + r * a_end.sin();
    let perp = a_end + std::f32::consts::FRAC_PI_2;
    let ad = size * 0.14;
    painter.line_segment([pos2(ax, ay), pos2(ax + ad * perp.cos() + ad * a_end.cos(), ay + ad * perp.sin() + ad * a_end.sin())], st);
    painter.line_segment([pos2(ax, ay), pos2(ax - ad * perp.cos() + ad * a_end.cos(), ay - ad * perp.sin() + ad * a_end.sin())], st);
}

/// Dispatch the right icon for a node type string.
pub fn icon_node_type(painter: &Painter, center: Pos2, size: f32, color: Color32, node_type: &str) {
    match node_type {
        "code"           => icon_code(painter, center, size, color),
        "decision"       => icon_diamond(painter, center, size, color),
        "research"       => icon_search(painter, center, size, color),
        "error"          => icon_x(painter, center, size, color),
        "discovery"      => icon_star(painter, center, size, color),
        "plan"           => icon_lines(painter, center, size, color),
        "handoff"        => icon_arrow_right(painter, center, size, color),
        "safeguard"      => icon_warning(painter, center, size, color),
        "plan_change"    => icon_rotate(painter, center, size, color),
        "context_limit"  => icon_bars(painter, center, size, color),
        "model_switch"   => icon_arrow_right(painter, center, size, color),
        "human"          => icon_agents(painter, center, size, color),
        "benchmark"      => icon_bars(painter, center, size, color),
        _                => icon_nodes(painter, center, size, color),
    }
}

/// Trash / delete — bin with lid.
pub fn icon_trash(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.28;
    let hh = size * 0.32;
    let lid_y = center.y - hh + size * 0.06;
    let st = Stroke::new(1.2_f32, color);
    // Bin body
    painter.line_segment([pos2(center.x - hw, lid_y), pos2(center.x - hw + size * 0.06, center.y + hh)], st);
    painter.line_segment([pos2(center.x - hw + size * 0.06, center.y + hh), pos2(center.x + hw - size * 0.06, center.y + hh)], st);
    painter.line_segment([pos2(center.x + hw - size * 0.06, center.y + hh), pos2(center.x + hw, lid_y)], st);
    // Lid
    let lid_w = hw + size * 0.08;
    painter.line_segment([pos2(center.x - lid_w, lid_y), pos2(center.x + lid_w, lid_y)], st);
    // Lid handle
    painter.line_segment([pos2(center.x - size * 0.12, lid_y), pos2(center.x - size * 0.12, lid_y - size * 0.12)], st);
    painter.line_segment([pos2(center.x - size * 0.12, lid_y - size * 0.12), pos2(center.x + size * 0.12, lid_y - size * 0.12)], st);
    painter.line_segment([pos2(center.x + size * 0.12, lid_y - size * 0.12), pos2(center.x + size * 0.12, lid_y)], st);
    // Lines inside bin
    for dx in [-size * 0.1, 0.0, size * 0.1] {
        painter.line_segment([pos2(center.x + dx, lid_y + size * 0.08), pos2(center.x + dx, center.y + hh - size * 0.06)],
            Stroke::new(0.9_f32, color.gamma_multiply(0.5)));
    }
}

/// Enter arrow — open/enter a project.
pub fn icon_enter(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.36;
    let hh = size * 0.24;
    let st = Stroke::new(1.2_f32, color);
    // Horizontal line
    painter.line_segment([pos2(center.x - hw, center.y), pos2(center.x + hw * 0.4, center.y)], st);
    // Arrowhead
    painter.line_segment([pos2(center.x + hw * 0.4 - hh, center.y - hh), pos2(center.x + hw * 0.4, center.y)], st);
    painter.line_segment([pos2(center.x + hw * 0.4, center.y), pos2(center.x + hw * 0.4 - hh, center.y + hh)], st);
    // Vertical drop from right
    painter.line_segment([pos2(center.x + hw * 0.4, center.y), pos2(center.x + hw * 0.4, center.y - hh * 1.5)], st);
    painter.line_segment([pos2(center.x + hw * 0.4, center.y - hh * 1.5), pos2(center.x + hw, center.y - hh * 1.5)], st);
}

/// Gear / settings — cog icon.
pub fn icon_settings(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r_out = size * 0.38;
    let r_in  = size * 0.22;
    let teeth  = 6usize;
    let st     = Stroke::new(1.1_f32, color);
    painter.circle_stroke(center, r_in, st);
    let tooth_w = std::f32::consts::PI / teeth as f32 * 0.5;
    for i in 0..teeth {
        let a_mid = i as f32 * 2.0 * std::f32::consts::PI / teeth as f32;
        let a0 = a_mid - tooth_w;
        let a1 = a_mid + tooth_w;
        let p0 = pos2(center.x + r_out * a0.cos(), center.y + r_out * a0.sin());
        let p1 = pos2(center.x + r_out * a1.cos(), center.y + r_out * a1.sin());
        let q0 = pos2(center.x + r_in  * a0.cos(), center.y + r_in  * a0.sin());
        let q1 = pos2(center.x + r_in  * a1.cos(), center.y + r_in  * a1.sin());
        painter.line_segment([q0, p0], st);
        painter.line_segment([p0, p1], st);
        painter.line_segment([p1, q1], st);
    }
}
