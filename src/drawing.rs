//! Top-view drawings of the mice, with every button clickable and lit up
//! when it's the one being edited or pressed.
//!
//! Geometry is in a 200 x 320 box, front of the mouse at the top. Outlines
//! are smooth curves through hand-placed points; the main buttons are cut
//! out of the outline, so they follow its curves.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape as EShape, Stroke, StrokeKind, Vec2, epaint::Mesh, pos2, vec2};

use crate::devices::{Layout, Shape, Spot};
use crate::settings::{ACCENT, BG, LINE, ON_ACCENT};

const W: f32 = 200.0;
const H: f32 = 320.0;

fn control_points(shape: Shape) -> &'static [(f32, f32)] {
    match shape {
        Shape::Compact => &[
            (100.0, 8.0), (140.0, 14.0), (166.0, 40.0), (178.0, 90.0), (182.0, 150.0), (180.0, 210.0), (170.0, 262.0), (146.0, 300.0),
            (100.0, 314.0), (54.0, 300.0), (30.0, 262.0), (20.0, 210.0), (18.0, 150.0), (22.0, 90.0), (34.0, 40.0), (60.0, 14.0),
        ],
        Shape::Ergo => &[
            (98.0, 8.0), (136.0, 12.0), (164.0, 34.0), (176.0, 80.0), (178.0, 140.0), (182.0, 200.0), (178.0, 256.0), (156.0, 296.0),
            (112.0, 314.0), (66.0, 306.0), (34.0, 280.0), (14.0, 236.0), (10.0, 180.0), (16.0, 120.0), (30.0, 60.0), (58.0, 18.0),
        ],
        Shape::G502 => &[
            (96.0, 6.0), (128.0, 8.0), (152.0, 24.0), (166.0, 60.0), (171.0, 110.0), (177.0, 160.0), (186.0, 210.0), (188.0, 250.0),
            (178.0, 286.0), (150.0, 308.0), (108.0, 316.0), (66.0, 313.0), (34.0, 302.0), (16.0, 286.0), (10.0, 266.0), (15.0, 246.0),
            (24.0, 224.0), (30.0, 196.0), (29.0, 160.0), (27.0, 124.0), (29.0, 86.0), (41.0, 40.0), (64.0, 14.0),
        ],
        Shape::Ambi => &[
            (100.0, 8.0), (140.0, 13.0), (166.0, 38.0), (180.0, 88.0), (186.0, 150.0), (184.0, 212.0), (172.0, 264.0), (146.0, 302.0),
            (100.0, 316.0), (54.0, 302.0), (28.0, 264.0), (16.0, 212.0), (14.0, 150.0), (20.0, 88.0), (34.0, 38.0), (60.0, 13.0),
        ],
    }
}

/// The areas the two main buttons are cut from: (x0, x1, y1), from the top.
fn main_cuts(shape: Shape) -> [(f32, f32, f32); 2] {
    match shape {
        Shape::Compact => [(0.0, 98.5, 128.0), (101.5, W, 128.0)],
        Shape::Ergo => [(0.0, 97.5, 124.0), (100.5, W, 124.0)],
        Shape::G502 => [(54.0, 96.5, 134.0), (99.5, W, 134.0)],
        Shape::Ambi => [(0.0, 98.5, 130.0), (101.5, W, 130.0)],
    }
}

/// Where a small button sits: centre, size, corner radius.
fn spot_geometry(shape: Shape, spot: Spot) -> Option<(Pos2, Vec2, f32)> {
    let r = |x: f32, y: f32, w: f32, h: f32, rad: f32| Some((pos2(x, y), vec2(w, h), rad));
    match (shape, spot) {
        (_, Spot::LeftMain | Spot::RightMain | Spot::Hidden) => None,
        (Shape::Compact, Spot::Wheel) | (Shape::Ambi, Spot::Wheel) => r(100.0, 58.0, 17.0, 44.0, 8.0),
        (Shape::Ergo, Spot::Wheel) => r(99.0, 56.0, 17.0, 44.0, 8.0),
        (Shape::G502, Spot::Wheel) => r(98.0, 62.0, 18.0, 48.0, 8.0),
        (Shape::Compact | Shape::Ambi, Spot::Dpi) => r(100.0, 102.0, 12.0, 17.0, 4.0),
        (Shape::Ergo, Spot::Dpi) => r(99.0, 98.0, 12.0, 17.0, 4.0),
        (Shape::G502, Spot::Dpi) => r(98.0, 110.0, 12.0, 16.0, 4.0),
        (Shape::G502, Spot::TiltLeft) => r(82.0, 62.0, 8.0, 18.0, 3.0),
        (Shape::G502, Spot::TiltRight) => r(114.0, 62.0, 8.0, 18.0, 3.0),
        (_, Spot::TiltLeft) => r(84.0, 58.0, 8.0, 16.0, 3.0),
        (_, Spot::TiltRight) => r(116.0, 58.0, 8.0, 16.0, 3.0),
        (Shape::Compact, Spot::SideFront) => r(19.0, 152.0, 12.0, 36.0, 5.0),
        (Shape::Compact, Spot::SideRear) => r(19.0, 193.0, 12.0, 36.0, 5.0),
        (Shape::Ergo, Spot::SideFront) => r(13.0, 150.0, 12.0, 34.0, 5.0),
        (Shape::Ergo, Spot::SideRear) => r(12.0, 189.0, 12.0, 34.0, 5.0),
        (Shape::Ambi, Spot::SideFront) => r(15.0, 158.0, 12.0, 32.0, 5.0),
        (Shape::Ambi, Spot::SideRear) => r(16.0, 196.0, 12.0, 32.0, 5.0),
        (Shape::Ambi, Spot::RightSideFront) => r(185.0, 158.0, 12.0, 32.0, 5.0),
        (Shape::Ambi, Spot::RightSideRear) => r(184.0, 196.0, 12.0, 32.0, 5.0),
        (Shape::G502, Spot::SideExtra) => r(28.0, 124.0, 13.0, 26.0, 5.0),
        (Shape::G502, Spot::SideFront) => r(31.0, 158.0, 12.0, 28.0, 5.0),
        (Shape::G502, Spot::SideRear) => r(32.0, 190.0, 12.0, 28.0, 5.0),
        (Shape::G502, Spot::TopLeft1) => r(43.0, 70.0, 12.0, 26.0, 5.0),
        (Shape::G502, Spot::TopLeft2) => r(43.0, 102.0, 12.0, 26.0, 5.0),
        (Shape::Ambi, Spot::TopLeft1) => r(62.0, 150.0, 10.0, 22.0, 4.0),
        (Shape::Ambi, Spot::TopRight1) => r(138.0, 150.0, 10.0, 22.0, 4.0),
        _ => None,
    }
}

/// A closed Catmull-Rom curve through the control points.
fn outline(shape: Shape) -> Vec<(f32, f32)> {
    let p = control_points(shape);
    let n = p.len();
    let mut out = Vec::with_capacity(n * 10);
    for i in 0..n {
        let (p0, p1, p2, p3) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
        for k in 0..10 {
            let t = k as f32 / 10.0;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push((f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1)));
        }
    }
    out
}

/// Sutherland-Hodgman: the part of a polygon inside an axis-aligned box.
fn clip(poly: &[(f32, f32)], x0: f32, x1: f32, y0: f32, y1: f32) -> Vec<(f32, f32)> {
    let mut out = poly.to_vec();
    let edges: [(&dyn Fn((f32, f32)) -> bool, &dyn Fn((f32, f32), (f32, f32)) -> (f32, f32)); 4] = [
        (&|p| p.0 >= x0, &|a, b| (x0, a.1 + (b.1 - a.1) * (x0 - a.0) / (b.0 - a.0))),
        (&|p| p.0 <= x1, &|a, b| (x1, a.1 + (b.1 - a.1) * (x1 - a.0) / (b.0 - a.0))),
        (&|p| p.1 >= y0, &|a, b| (a.0 + (b.0 - a.0) * (y0 - a.1) / (b.1 - a.1), y0)),
        (&|p| p.1 <= y1, &|a, b| (a.0 + (b.0 - a.0) * (y1 - a.1) / (b.1 - a.1), y1)),
    ];
    for (inside, cross) in edges {
        let input = std::mem::take(&mut out);
        if input.is_empty() {
            break;
        }
        for i in 0..input.len() {
            let (a, b) = (input[i], input[(i + 1) % input.len()]);
            match (inside(a), inside(b)) {
                (true, true) => out.push(b),
                (true, false) => out.push(cross(a, b)),
                (false, true) => {
                    out.push(cross(a, b));
                    out.push(b);
                }
                (false, false) => {}
            }
        }
    }
    out
}

fn contains(poly: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// Fills a polygon (seen whole from its centre) with a soft gradient from
/// `inner` at the centre to `outer` at the edge.
fn fill(painter: &egui::Painter, pts: &[Pos2], inner: Color32, outer: Color32) {
    if pts.len() < 3 {
        return;
    }
    let c = pts.iter().fold(Vec2::ZERO, |acc, p| acc + p.to_vec2()) / pts.len() as f32;
    // Light comes from the upper left.
    let center = pos2(c.x - 6.0, c.y - 18.0);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, inner);
    for p in pts {
        mesh.colored_vertex(*p, outer);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(EShape::mesh(mesh));
}

fn lighten(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (f32::from(v) + (255.0 - f32::from(v)) * k) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

const BODY_IN: Color32 = Color32::from_rgb(0x2E, 0x37, 0x47);
const BODY_OUT: Color32 = Color32::from_rgb(0x1B, 0x21, 0x2B);
const KEY_IN: Color32 = Color32::from_rgb(0x36, 0x41, 0x54);
const KEY_OUT: Color32 = Color32::from_rgb(0x25, 0x2D, 0x3A);
const SMALL: Color32 = Color32::from_rgb(0x3B, 0x46, 0x59);

/// Draws `layout`'s mouse. `hot` is the key of the button to light up.
/// Returns the button under the pointer, and the one clicked.
pub fn mouse(ui: &mut egui::Ui, layout: &Layout, hot: Option<&str>) -> (Option<String>, Option<String>) {
    let shape = layout.shape;
    let size = vec2(210.0, 336.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let scale = (size.x / W).min(size.y / H);
    let origin = rect.center() - vec2(W, H) * scale / 2.0;
    let at = |(x, y): (f32, f32)| origin + vec2(x, y) * scale;
    let painter = ui.painter_at(rect.expand(8.0));

    let body: Vec<Pos2> = outline(shape).into_iter().map(at).collect();
    // Soft shadow under the mouse.
    for (dy, a) in [(10.0, 30u8), (6.0, 45), (3.0, 60)] {
        let sh: Vec<Pos2> = body.iter().map(|p| *p + vec2(0.0, dy)).collect();
        fill(&painter, &sh, Color32::from_black_alpha(a), Color32::from_black_alpha(a / 3));
    }
    fill(&painter, &body, BODY_IN, BODY_OUT);

    let is_hot = |spot: Spot| layout.buttons.iter().any(|b| b.spot == spot && Some(b.key.as_str()) == hot);

    // Main buttons, cut out of the body outline.
    let raw = outline(shape);
    let mut mains: Vec<(Spot, Vec<Pos2>)> = Vec::new();
    for (spot, (x0, x1, y1)) in [Spot::LeftMain, Spot::RightMain].into_iter().zip(main_cuts(shape)) {
        let poly: Vec<Pos2> = clip(&raw, x0, x1, -10.0, y1).into_iter().map(at).collect();
        let on = is_hot(spot);
        if on {
            fill(&painter, &poly, lighten(ACCENT, 0.25), ACCENT);
        } else {
            fill(&painter, &poly, KEY_IN, KEY_OUT);
        }
        painter.add(EShape::closed_line(poly.clone(), Stroke::new(1.6 * scale, BG)));
        mains.push((spot, poly));
    }

    // Body edge, with a faint highlight along the upper left.
    painter.add(EShape::closed_line(body.clone(), Stroke::new(1.2, LINE)));
    let rim: Vec<Pos2> = outline(shape)
        .into_iter()
        .filter(|&(x, y)| x < 96.0 && y < 200.0)
        .map(|(x, y)| at((x + 2.0, y + 2.0)))
        .collect();
    if rim.len() > 2 {
        painter.add(EShape::line(rim, Stroke::new(1.2, Color32::from_white_alpha(14))));
    }

    // Small buttons.
    let mut smalls: Vec<(Spot, Rect)> = Vec::new();
    for b in &layout.buttons {
        let Some((c, s, rad)) = spot_geometry(shape, b.spot) else { continue };
        if smalls.iter().any(|(sp, _)| *sp == b.spot) {
            continue;
        }
        let r = Rect::from_center_size(at((c.x, c.y)), s * scale);
        let on = Some(b.key.as_str()) == hot;
        if b.spot == Spot::Wheel {
            painter.rect_filled(r.expand(2.0 * scale), rad * scale + 2.0, BG);
            painter.rect_filled(r, rad * scale, if on { ACCENT } else { Color32::from_rgb(0x14, 0x18, 0x20) });
            let ridge = if on { ON_ACCENT.gamma_multiply(0.45) } else { Color32::from_rgb(0x3A, 0x44, 0x55) };
            let mut y = r.min.y + 6.0 * scale;
            while y < r.max.y - 5.0 * scale {
                painter.line_segment([pos2(r.min.x + 3.5 * scale, y), pos2(r.max.x - 3.5 * scale, y)], Stroke::new(1.0, ridge));
                y += 5.0 * scale;
            }
        } else if matches!(b.spot, Spot::TiltLeft | Spot::TiltRight) {
            // A small arrow pointing the way the wheel tilts.
            let dir = if b.spot == Spot::TiltLeft { -1.0 } else { 1.0 };
            let (c, hw, hh) = (r.center(), r.width() / 2.0, r.height() / 2.0);
            let tri = vec![pos2(c.x + dir * hw, c.y), pos2(c.x - dir * hw, c.y - hh), pos2(c.x - dir * hw, c.y + hh)];
            if on {
                painter.circle_filled(c, hh + 3.0, ACCENT.gamma_multiply(0.25));
            }
            painter.add(EShape::convex_polygon(tri, if on { ACCENT } else { Color32::from_rgb(0x55, 0x61, 0x76) }, Stroke::NONE));
        } else {
            if on {
                painter.rect_filled(r.expand(4.0), rad * scale + 4.0, ACCENT.gamma_multiply(0.25));
            }
            painter.rect_filled(r, rad * scale, if on { ACCENT } else { SMALL });
            painter.rect_stroke(r, rad * scale, Stroke::new(1.0, if on { lighten(ACCENT, 0.3) } else { BG }), StrokeKind::Outside);
        }
        smalls.push((b.spot, r));
    }

    // What's under the pointer: small buttons first, they sit on top.
    let mut hovered: Option<Spot> = None;
    if let Some(p) = resp.hover_pos() {
        hovered = smalls.iter().find(|(_, r)| r.expand(3.0).contains(p)).map(|(s, _)| *s);
        if hovered.is_none() {
            hovered = mains.iter().find(|(_, poly)| contains(poly, p)).map(|(s, _)| *s);
        }
    }
    let key_of = |spot: Option<Spot>| spot.and_then(|s| layout.buttons.iter().find(|b| b.spot == s)).map(|b| b.key.clone());
    let hovered_key = key_of(hovered);
    if hovered_key.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let clicked = if resp.clicked() { hovered_key.clone() } else { None };
    (hovered_key, clicked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices;

    #[test]
    fn every_drawn_button_has_a_place() {
        for l in devices::known() {
            for b in &l.buttons {
                let drawn = matches!(b.spot, Spot::LeftMain | Spot::RightMain | Spot::Hidden) || spot_geometry(l.shape, b.spot).is_some();
                assert!(drawn, "{} {} has no place on the drawing", l.key, b.key);
            }
        }
    }

    #[test]
    fn main_buttons_are_real_areas() {
        for shape in [Shape::Compact, Shape::Ergo, Shape::G502, Shape::Ambi] {
            let o = outline(shape);
            for (x0, x1, y1) in main_cuts(shape) {
                let c = clip(&o, x0, x1, -10.0, y1);
                assert!(c.len() > 6, "{shape:?}");
                let area: f32 = (0..c.len()).map(|i| c[i].0 * c[(i + 1) % c.len()].1 - c[(i + 1) % c.len()].0 * c[i].1).sum::<f32>().abs() / 2.0;
                assert!(area > 2500.0, "{shape:?} main button area {area}");
            }
        }
    }
}
