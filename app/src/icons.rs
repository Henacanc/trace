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
