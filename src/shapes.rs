//! Shared shape helpers for the Star Academy screens.
//!
//! Rounded rectangles ("pills") are built from a single triangle fan so that
//! no part of the shape is painted twice. Translucent fills therefore stay
//! even, with no darker seams where corner circles used to overlap the body.

use macroquad::prelude::*;

/// Line segments used for each rounded corner.
const CORNER_SEGMENTS: usize = 8;

/// Points around a rounded rectangle, clockwise from the top-left corner.
fn rounded_rect_points(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Vec<Vec2> {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.0 {
        return vec![
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
        ];
    }

    // Corner centers with the angle each arc starts at.
    let corners = [
        (vec2(x + r, y + r), std::f32::consts::PI),
        (vec2(x + w - r, y + r), std::f32::consts::PI * 1.5),
        (vec2(x + w - r, y + h - r), 0.0),
        (vec2(x + r, y + h - r), std::f32::consts::FRAC_PI_2),
    ];

    let mut points = Vec::with_capacity(corners.len() * (CORNER_SEGMENTS + 1));
    for (center, start) in corners {
        for step in 0..=CORNER_SEGMENTS {
            let angle = start + std::f32::consts::FRAC_PI_2 * step as f32 / CORNER_SEGMENTS as f32;
            points.push(center + vec2(angle.cos(), angle.sin()) * r);
        }
    }
    points
}

/// Filled rounded rectangle (all corners share one radius).
pub fn filled_pill(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let points = rounded_rect_points(x, y, w, h, radius);
    let center = vec2(x + w * 0.5, y + h * 0.5);
    for i in 0..points.len() {
        draw_triangle(center, points[i], points[(i + 1) % points.len()], color);
    }
}

/// Outline that follows the same rounded rectangle as [`filled_pill`].
pub fn pill_outline(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color, thickness: f32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let points = rounded_rect_points(x, y, w, h, radius);
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        draw_line(a.x, a.y, b.x, b.y, thickness, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_points_stay_inside_the_bounds() {
        let points = rounded_rect_points(10.0, 20.0, 200.0, 60.0, 30.0);
        assert_eq!(points.len(), 4 * (CORNER_SEGMENTS + 1));
        for p in points {
            assert!(
                (10.0 - 0.01..=210.01).contains(&p.x),
                "x out of bounds: {p}"
            );
            assert!((20.0 - 0.01..=80.01).contains(&p.y), "y out of bounds: {p}");
        }
    }

    #[test]
    fn oversized_radius_is_clamped_to_half_the_short_side() {
        let points = rounded_rect_points(0.0, 0.0, 100.0, 40.0, 500.0);
        // With the radius clamped to 20 the left-most point sits on x = 0.
        let min_x = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        assert!(min_x.abs() < 0.01);
    }

    #[test]
    fn zero_radius_is_a_plain_rectangle() {
        assert_eq!(rounded_rect_points(0.0, 0.0, 10.0, 10.0, 0.0).len(), 4);
    }
}
