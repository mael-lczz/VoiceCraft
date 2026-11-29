//! Line icons drawn in code with the egui painter.
//!
//! Every icon lives on a 24x24 design grid that is scaled to the target square. Strokes are
//! 1.75 units wide at 24 px (never thinner than 1.2 px) with round caps and softened corners.
//! One colour, no fills except small dots.

use egui::epaint::PathShape;
use egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    vec2,
};

/// The icons of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Home,
    Meetings,
    History,
    Vocabulary,
    Settings,
    Copy,
    Trash,
    Mic,
    MicOff,
    Stop,
    Record,
    Send,
    Plus,
    Back,
    File,
    Sparkles,
    Chat,
    Close,
    Check,
    Search,
    Download,
    Merge,
    Refresh,
    Window,
    Upload,
    Clock,
    Play,
    Pause,
    Pencil,
}

impl Icon {
    /// Every icon, in declaration order.
    pub const ALL: [Icon; 29] = [
        Icon::Home,
        Icon::Meetings,
        Icon::History,
        Icon::Vocabulary,
        Icon::Settings,
        Icon::Copy,
        Icon::Trash,
        Icon::Mic,
        Icon::MicOff,
        Icon::Stop,
        Icon::Record,
        Icon::Send,
        Icon::Plus,
        Icon::Back,
        Icon::File,
        Icon::Sparkles,
        Icon::Chat,
        Icon::Close,
        Icon::Check,
        Icon::Search,
        Icon::Download,
        Icon::Merge,
        Icon::Refresh,
        Icon::Window,
        Icon::Upload,
        Icon::Clock,
        Icon::Play,
        Icon::Pause,
        Icon::Pencil,
    ];
}

/// Paints `icon` centred in `rect` (square area, the smaller side is used).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    painter.extend(shapes(rect, icon, color));
}

/// Allocates a square of `size` points and paints the icon; returns the response (hover sense).
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint(ui.painter(), rect, icon, color);
    }
    response
}

/// The shapes of `icon` inside `rect`.
pub fn shapes(rect: Rect, icon: Icon, color: Color32) -> Vec<Shape> {
    let side = rect.width().min(rect.height());
    let scale = side / 24.0;
    let origin = rect.center() - vec2(side, side) / 2.0;
    let mut pen = Pen {
        origin,
        scale,
        width: (1.75 * scale).max(1.2),
        color,
        out: Vec::new(),
    };
    draw(&mut pen, icon);
    pen.out
}

type P = (f32, f32);

struct Pen {
    origin: Pos2,
    scale: f32,
    /// Stroke width in points.
    width: f32,
    color: Color32,
    out: Vec<Shape>,
}

impl Pen {
    fn map(&self, (x, y): P) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn stroke(&self) -> Stroke {
        Stroke::new(self.width, self.color)
    }

    fn cap(&mut self, at: P) {
        let center = self.map(at);
        self.out
            .push(Shape::circle_filled(center, self.width / 2.0, self.color));
    }

    /// Open path with round caps.
    fn line(&mut self, pts: &[P]) {
        if pts.len() < 2 {
            return;
        }
        let points = pts.iter().map(|&p| self.map(p)).collect();
        self.out
            .push(Shape::Path(PathShape::line(points, self.stroke())));
        self.cap(pts[0]);
        self.cap(pts[pts.len() - 1]);
    }

    fn closed(&mut self, pts: &[P]) {
        let points = pts.iter().map(|&p| self.map(p)).collect();
        self.out
            .push(Shape::Path(PathShape::closed_line(points, self.stroke())));
    }

    /// Path whose inner corners are rounded with radius `r` (grid units).
    fn soft(&mut self, pts: &[P], r: f32, closed: bool) {
        let pts = round_corners(pts, r, closed);
        if closed {
            self.closed(&pts);
        } else {
            self.line(&pts);
        }
    }

    fn circle(&mut self, c: P, r: f32) {
        self.out.push(Shape::circle_stroke(
            self.map(c),
            r * self.scale,
            self.stroke(),
        ));
    }

    fn dot(&mut self, c: P, r: f32) {
        self.out.push(Shape::circle_filled(
            self.map(c),
            r * self.scale,
            self.color,
        ));
    }

    fn rrect(&mut self, min: P, max: P, r: f32) {
        let rect = Rect::from_min_max(self.map(min), self.map(max));
        let radius = CornerRadius::same((r * self.scale).round().clamp(0.0, 255.0) as u8);
        self.out.push(Shape::rect_stroke(
            rect,
            radius,
            self.stroke(),
            StrokeKind::Middle,
        ));
    }

    /// Open arc, angles in degrees (clockwise on screen, 0 = right).
    fn arc(&mut self, c: P, r: f32, from: f32, to: f32) {
        let pts = arc_points(c, r, from, to);
        self.line(&pts);
    }

    /// Two short strokes forming a chevron at `tip`, pointing along `dir` (degrees).
    fn head(&mut self, tip: P, dir: f32, len: f32) {
        let back = |spread: f32| {
            let a = (dir + 180.0 + spread).to_radians();
            (tip.0 + len * a.cos(), tip.1 + len * a.sin())
        };
        self.line(&[back(-45.0), tip, back(45.0)]);
    }
}

fn arc_points(c: P, r: f32, from: f32, to: f32) -> Vec<P> {
    let steps = ((to - from).abs() / 10.0).ceil().max(2.0);
    let n = steps as usize;
    (0..=n)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / steps).to_radians();
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

fn round_corners(pts: &[P], r: f32, closed: bool) -> Vec<P> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let p = pts[i];
        if !closed && (i == 0 || i == n - 1) {
            out.push(p);
            continue;
        }
        let prev = pts[(i + n - 1) % n];
        let next = pts[(i + 1) % n];
        let d1 = ((prev.0 - p.0).powi(2) + (prev.1 - p.1).powi(2)).sqrt();
        let d2 = ((next.0 - p.0).powi(2) + (next.1 - p.1).powi(2)).sqrt();
        if d1 < 1e-3 || d2 < 1e-3 {
            out.push(p);
            continue;
        }
        let rr = r.min(d1 / 2.0).min(d2 / 2.0);
        let a = (
            p.0 + (prev.0 - p.0) / d1 * rr,
            p.1 + (prev.1 - p.1) / d1 * rr,
        );
        let b = (
            p.0 + (next.0 - p.0) / d2 * rr,
            p.1 + (next.1 - p.1) / d2 * rr,
        );
        for k in 0..=6 {
            let t = k as f32 / 6.0;
            let u = 1.0 - t;
            out.push((
                u * u * a.0 + 2.0 * u * t * p.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * p.1 + t * t * b.1,
            ));
        }
    }
    out
}

/// Four-point star with concave sides.
fn star(c: P, r: f32) -> Vec<P> {
    let tips = [(0.0, -r), (r, 0.0), (0.0, r), (-r, 0.0)];
    let mut out = Vec::new();
    for i in 0..4 {
        let a = tips[i];
        let b = tips[(i + 1) % 4];
        // Control point pulled close to the centre so the sides curve inwards.
        let ctrl = ((a.0 + b.0) * 0.12, (a.1 + b.1) * 0.12);
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let u = 1.0 - t;
            out.push((
                c.0 + u * u * a.0 + 2.0 * u * t * ctrl.0 + t * t * b.0,
                c.1 + u * u * a.1 + 2.0 * u * t * ctrl.1 + t * t * b.1,
            ));
        }
    }
    out
}

fn gear(c: P) -> Vec<P> {
    let teeth = 6;
    let (inner, outer) = (7.0_f32, 9.8_f32);
    let mut out = Vec::new();
    for i in 0..teeth {
        let base = 360.0 / teeth as f32 * i as f32 - 90.0;
        for (r, off) in [(inner, -17.0), (outer, -11.0), (outer, 11.0), (inner, 17.0)] {
            let a = (base + off).to_radians();
            out.push((c.0 + r * a.cos(), c.1 + r * a.sin()));
        }
    }
    out
}

fn draw(p: &mut Pen, icon: Icon) {
    match icon {
        Icon::Home => {
            p.soft(&[(3.0, 11.5), (12.0, 4.0), (21.0, 11.5)], 1.2, false);
            p.soft(
                &[(5.5, 10.0), (5.5, 19.5), (18.5, 19.5), (18.5, 10.0)],
                2.0,
                false,
            );
            p.soft(
                &[(10.0, 19.5), (10.0, 14.5), (14.0, 14.5), (14.0, 19.5)],
                1.0,
                false,
            );
        }
        Icon::Meetings => {
            p.circle((9.0, 8.0), 3.3);
            let mut body = arc_points((9.0, 19.0), 5.5, 180.0, 360.0);
            body.insert(0, (3.5, 19.5));
            body.push((14.5, 19.5));
            p.line(&body);
            p.arc((16.5, 8.5), 2.8, 250.0, 450.0);
            p.arc((17.0, 19.0), 4.0, 270.0, 360.0);
            p.line(&[(21.0, 19.0), (21.0, 19.5)]);
        }
        Icon::History => {
            let pts = arc_points((12.0, 12.0), 8.5, 215.0, 530.0);
            p.line(&pts);
            p.head(pts[0], 215.0 - 90.0, 4.2);
            p.soft(&[(12.0, 7.5), (12.0, 12.0), (15.5, 14.2)], 1.0, false);
        }
        Icon::Vocabulary => {
            p.soft(
                &[(12.0, 7.0), (3.5, 5.0), (3.5, 17.5), (12.0, 19.5)],
                1.5,
                true,
            );
            p.soft(
                &[(12.0, 7.0), (20.5, 5.0), (20.5, 17.5), (12.0, 19.5)],
                1.5,
                true,
            );
        }
        Icon::Settings => {
            p.soft(&gear((12.0, 12.0)), 0.9, true);
            p.circle((12.0, 12.0), 3.0);
        }
        Icon::Copy => {
            p.rrect((9.0, 9.0), (20.0, 20.0), 3.0);
            p.soft(
                &[
                    (9.0, 15.0),
                    (4.0, 15.0),
                    (4.0, 4.0),
                    (15.0, 4.0),
                    (15.0, 9.0),
                ],
                2.5,
                false,
            );
        }
        Icon::Trash => {
            p.line(&[(4.0, 6.5), (20.0, 6.5)]);
            p.soft(
                &[(9.5, 6.5), (9.5, 3.8), (14.5, 3.8), (14.5, 6.5)],
                1.0,
                false,
            );
            p.soft(
                &[(6.0, 6.5), (7.0, 19.0), (17.0, 19.0), (18.0, 6.5)],
                1.8,
                false,
            );
            p.line(&[(10.3, 10.5), (10.3, 15.5)]);
            p.line(&[(13.7, 10.5), (13.7, 15.5)]);
        }
        Icon::Mic => mic(p),
        Icon::MicOff => {
            mic(p);
            p.line(&[(4.5, 4.0), (19.5, 21.0)]);
        }
        Icon::Stop => p.rrect((6.0, 6.0), (18.0, 18.0), 3.0),
        Icon::Play => p.soft(&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0)], 1.5, true),
        Icon::Pause => {
            p.rrect((6.5, 5.0), (10.0, 19.0), 1.5);
            p.rrect((14.0, 5.0), (17.5, 19.0), 1.5);
        }
        Icon::Pencil => {
            // A slanted pencil: body, tip, and the line under it.
            p.soft(
                &[
                    (15.5, 4.5),
                    (19.5, 8.5),
                    (8.5, 19.5),
                    (4.0, 20.0),
                    (4.5, 15.5),
                ],
                1.2,
                true,
            );
            p.line(&[(13.0, 7.0), (17.0, 11.0)]);
        }
        Icon::Record => {
            p.circle((12.0, 12.0), 9.0);
            p.dot((12.0, 12.0), 4.0);
        }
        Icon::Send => {
            p.soft(
                &[(3.0, 11.0), (21.0, 3.5), (14.0, 21.0), (11.5, 13.5)],
                1.2,
                true,
            );
            p.line(&[(21.0, 3.5), (11.5, 13.5)]);
        }
        Icon::Plus => {
            p.line(&[(12.0, 5.0), (12.0, 19.0)]);
            p.line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Back => {
            p.line(&[(19.5, 12.0), (4.5, 12.0)]);
            p.head((4.5, 12.0), 180.0, 7.0);
        }
        Icon::File => {
            p.soft(
                &[
                    (6.0, 3.0),
                    (14.0, 3.0),
                    (19.0, 8.0),
                    (19.0, 21.0),
                    (6.0, 21.0),
                ],
                1.8,
                true,
            );
            p.soft(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)], 1.0, false);
        }
        Icon::Sparkles => {
            p.soft(&star((10.0, 14.0), 7.8), 0.6, true);
            p.soft(&star((19.0, 5.5), 3.2), 0.4, true);
            p.soft(&star((19.5, 17.5), 2.6), 0.4, true);
        }
        Icon::Chat => {
            p.soft(
                &[
                    (3.5, 4.5),
                    (20.5, 4.5),
                    (20.5, 16.0),
                    (11.0, 16.0),
                    (6.5, 20.5),
                    (6.5, 16.0),
                    (3.5, 16.0),
                ],
                2.8,
                true,
            );
        }
        Icon::Close => {
            p.line(&[(6.0, 6.0), (18.0, 18.0)]);
            p.line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Check => p.soft(&[(4.5, 12.5), (9.5, 17.5), (19.5, 7.0)], 0.8, false),
        Icon::Search => {
            p.circle((10.5, 10.5), 6.5);
            p.line(&[(15.3, 15.3), (20.0, 20.0)]);
        }
        Icon::Download => {
            p.line(&[(12.0, 4.0), (12.0, 15.5)]);
            p.head((12.0, 15.5), 90.0, 6.0);
            p.line(&[(5.0, 20.0), (19.0, 20.0)]);
        }
        Icon::Merge => {
            p.soft(
                &[(6.0, 4.0), (6.0, 9.0), (12.0, 13.5), (12.0, 20.0)],
                4.0,
                false,
            );
            p.soft(&[(18.0, 4.0), (18.0, 9.0), (12.0, 13.5)], 4.0, false);
        }
        Icon::Refresh => {
            let pts = arc_points((12.0, 12.0), 8.0, 20.0, 320.0);
            p.line(&pts);
            p.head(pts[pts.len() - 1], 320.0 + 90.0, 4.5);
        }
        Icon::Window => {
            p.rrect((3.0, 4.5), (21.0, 19.5), 3.5);
            p.line(&[(3.0, 9.5), (21.0, 9.5)]);
        }
        Icon::Upload => {
            p.line(&[(12.0, 16.0), (12.0, 4.5)]);
            p.head((12.0, 4.5), 270.0, 6.0);
            p.soft(
                &[(4.5, 15.0), (4.5, 19.5), (19.5, 19.5), (19.5, 15.0)],
                2.0,
                false,
            );
        }
        Icon::Clock => {
            p.circle((12.0, 12.0), 9.0);
            p.soft(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.2)], 1.0, false);
        }
    }
}

fn mic(p: &mut Pen) {
    p.rrect((8.8, 3.0), (15.2, 14.5), 3.2);
    p.arc((12.0, 11.0), 7.0, 0.0, 180.0);
    p.line(&[(12.0, 18.0), (12.0, 21.0)]);
    p.line(&[(8.5, 21.0), (15.5, 21.0)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn every_icon_produces_shapes() {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(24.0, 24.0));
        for icon in Icon::ALL {
            let shapes = shapes(rect, icon, Color32::WHITE);
            assert!(!shapes.is_empty(), "{icon:?} drew nothing");
        }
    }

    #[test]
    fn icons_stay_inside_their_square() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(48.0, 48.0));
        for icon in Icon::ALL {
            let bounds = shapes(rect, icon, Color32::WHITE)
                .iter()
                .fold(Rect::NOTHING, |acc, s| acc.union(s.visual_bounding_rect()));
            assert!(
                rect.expand(1.0).contains_rect(bounds),
                "{icon:?} overflows: {bounds:?}"
            );
        }
    }

    #[test]
    fn paint_adds_to_the_painter() {
        let ctx = egui::Context::default();
        let painter = ctx.layer_painter(egui::LayerId::background());
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(20.0, 20.0));
        paint(&painter, rect, Icon::Check, Color32::BLACK);
    }

    #[test]
    fn rounded_corners_keep_endpoints() {
        let out = round_corners(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 2.0, false);
        assert_eq!(out.first(), Some(&(0.0, 0.0)));
        assert_eq!(out.last(), Some(&(10.0, 10.0)));
    }
}
