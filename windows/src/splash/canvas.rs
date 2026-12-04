//! Antialiased vector drawing for the launch scene, built as one egui mesh.
//!
//! The software renderer samples each pixel once, so every edge here carries a feather one
//! physical pixel wide, as egui's own tessellator does. Linear gradients are exact: shapes are cut
//! into bands at the gradient stops and each band is coloured per vertex. Radial gradients are
//! rings of vertices at the stops.

use egui::{
    Color32, Mesh, Pos2, Rect, Vec2,
    epaint::{Vertex, WHITE_UV},
    pos2, vec2,
};
use std::f32::consts::TAU;

/// Maps scene units to screen points: each axis is scaled, then offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub scale: Vec2,
    pub offset: Vec2,
}

impl Place {
    pub const IDENTITY: Self = Self {
        scale: Vec2::splat(1.0),
        offset: Vec2::ZERO,
    };

    pub fn new(scale: f32, offset: Vec2) -> Self {
        Self {
            scale: Vec2::splat(scale),
            offset,
        }
    }

    /// Scales by `scale` around the point `pivot`, given in the coordinates this maps from.
    pub fn around(pivot: Pos2, scale: Vec2) -> Self {
        Self {
            scale,
            offset: pivot.to_vec2() - pivot.to_vec2() * scale,
        }
    }

    pub fn apply(self, point: Pos2) -> Pos2 {
        pos2(
            point.x * self.scale.x + self.offset.x,
            point.y * self.scale.y + self.offset.y,
        )
    }

    /// Applies `inner` first, then `self`.
    pub fn then(self, inner: Self) -> Self {
        Self {
            scale: self.scale * inner.scale,
            offset: inner.offset * self.scale + self.offset,
        }
    }

    fn length(self) -> f32 {
        (self.scale.x.abs() + self.scale.y.abs()) * 0.5
    }
}

/// Colour stops at positions 0..=1, premultiplied.
pub type Stops = [(f32, Color32)];

fn lerp(a: Color32, b: Color32, f: f32) -> Color32 {
    let f = f.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * f).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
        channel(a.a(), b.a()),
    )
}

fn sample(stops: &Stops, t: f32) -> Color32 {
    let Some(&(first, color)) = stops.first() else {
        return Color32::TRANSPARENT;
    };
    if t <= first {
        return color;
    }
    for pair in stops.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if t <= to {
            return lerp(
                a,
                b,
                if to > from {
                    (t - from) / (to - from)
                } else {
                    1.0
                },
            );
        }
    }
    stops[stops.len() - 1].1
}

/// A linear gradient between two points in scene units.
pub struct Linear<'a> {
    pub from: Pos2,
    pub to: Pos2,
    pub stops: &'a Stops,
}

impl Linear<'_> {
    fn at(&self, point: Pos2) -> f32 {
        let axis = self.to - self.from;
        (point - self.from).dot(axis) / axis.length_sq().max(f32::EPSILON)
    }
}

pub enum Paint<'a> {
    Solid(Color32),
    Linear(Linear<'a>),
}

impl Paint<'_> {
    fn position(&self, point: Pos2) -> f32 {
        match self {
            Self::Solid(_) => 0.0,
            Self::Linear(linear) => linear.at(point),
        }
    }

    fn color(&self, position: f32) -> Color32 {
        match self {
            Self::Solid(color) => *color,
            Self::Linear(linear) => sample(linear.stops, position),
        }
    }

    fn stops(&self) -> &Stops {
        match self {
            Self::Solid(_) => &[],
            Self::Linear(linear) => linear.stops,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Cap {
    Butt,
    Round,
}

/// A screen point with the gradient position it carries.
#[derive(Clone, Copy)]
struct Corner {
    at: Pos2,
    position: f32,
}

fn crossing(a: Corner, b: Corner, value: f32) -> Corner {
    let f = (value - a.position) / (b.position - a.position);
    Corner {
        at: a.at + (b.at - a.at) * f,
        position: value,
    }
}

/// Keeps the part of a convex polygon where `keep(position)` holds, for one bound `value`.
fn clip(polygon: &[Corner], value: f32, above: bool) -> Vec<Corner> {
    let inside = |corner: &Corner| {
        if above {
            corner.position >= value
        } else {
            corner.position <= value
        }
    };
    let mut kept = Vec::with_capacity(polygon.len() + 2);
    for (index, &current) in polygon.iter().enumerate() {
        let previous = polygon[(index + polygon.len() - 1) % polygon.len()];
        match (inside(&previous), inside(&current)) {
            (true, true) => kept.push(current),
            (true, false) => kept.push(crossing(previous, current, value)),
            (false, true) => {
                kept.push(crossing(previous, current, value));
                kept.push(current);
            }
            (false, false) => {}
        }
    }
    kept
}

/// Outward miter offsets of a closed, counter-clockwise screen polygon (y down: clockwise on screen).
fn miters(points: &[Pos2]) -> Vec<Vec2> {
    let count = points.len();
    (0..count)
        .map(|index| {
            let previous = points[(index + count - 1) % count];
            let current = points[index];
            let next = points[(index + 1) % count];
            let outward = |from: Pos2, to: Pos2| {
                let edge = (to - from).normalized();
                vec2(edge.y, -edge.x)
            };
            let (a, b) = (outward(previous, current), outward(current, next));
            let miter = (a + b) / (1.0 + a.dot(b)).max(0.05);
            if miter.length() > 4.0 {
                miter.normalized() * 4.0
            } else {
                miter
            }
        })
        .collect()
}

fn signed_area(points: &[Pos2]) -> f32 {
    let mut area = 0.0;
    for (index, a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area * 0.5
}

pub struct Canvas {
    mesh: Mesh,
    /// One physical pixel in points.
    feather: f32,
    pub place: Place,
}

impl Canvas {
    pub fn new(pixels_per_point: f32) -> Self {
        Self {
            mesh: Mesh::default(),
            feather: 1.0 / pixels_per_point.max(0.25),
            place: Place::IDENTITY,
        }
    }

    pub fn into_mesh(self) -> Mesh {
        self.mesh
    }

    /// Runs `draw` with `place` applied inside the current placement.
    pub fn placed(&mut self, place: Place, draw: impl FnOnce(&mut Self)) {
        let outer = self.place;
        self.place = outer.then(place);
        draw(self);
        self.place = outer;
    }

    fn vertex(&mut self, at: Pos2, color: Color32) -> u32 {
        let index = self.mesh.vertices.len() as u32;
        self.mesh.vertices.push(Vertex {
            pos: at,
            uv: WHITE_UV,
            color,
        });
        index
    }

    fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.mesh.indices.extend([a, b, c]);
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.mesh.indices.extend([a, b, c, a, c, d]);
    }

    /// Fills a convex polygon given in scene units.
    pub fn convex(&mut self, points: &[Pos2], paint: &Paint) {
        let place = self.place;
        let mut corners: Vec<Corner> = Vec::with_capacity(points.len() * 2);
        for (index, &point) in points.iter().enumerate() {
            let next = points[(index + 1) % points.len()];
            let (from, to) = (paint.position(point), paint.position(next));
            corners.push(Corner {
                at: place.apply(point),
                position: from,
            });
            // Corners at every stop crossing keep the feather exact along long edges.
            let mut crossings: Vec<f32> = paint
                .stops()
                .iter()
                .map(|(stop, _)| *stop)
                .filter(|stop| (from.min(to) < *stop) && (*stop < from.max(to)))
                .collect();
            if to < from {
                crossings.reverse();
            }
            for stop in crossings {
                let f = (stop - from) / (to - from);
                corners.push(Corner {
                    at: place.apply(point + (next - point) * f),
                    position: stop,
                });
            }
        }
        corners.dedup_by(|b, a| a.at.distance_sq(b.at) < 1e-6);
        if corners.len() > 2 && corners[0].at.distance_sq(corners[corners.len() - 1].at) < 1e-6 {
            corners.pop();
        }
        if corners.len() < 3 {
            return;
        }
        let screen: Vec<Pos2> = corners.iter().map(|c| c.at).collect();
        if signed_area(&screen) < 0.0 {
            corners.reverse();
        }
        let screen: Vec<Pos2> = corners.iter().map(|c| c.at).collect();
        let miters = miters(&screen);
        let half = self.feather * 0.5;
        let inner: Vec<Corner> = corners
            .iter()
            .zip(&miters)
            .map(|(corner, miter)| Corner {
                at: corner.at - *miter * half,
                position: corner.position,
            })
            .collect();

        // Bands between the stops, each coloured exactly by its corners.
        let stops = paint.stops();
        let mut bounds: Vec<(f32, f32)> = Vec::with_capacity(stops.len() + 1);
        let mut low = f32::NEG_INFINITY;
        for (stop, _) in stops {
            bounds.push((low, *stop));
            low = *stop;
        }
        bounds.push((low, f32::INFINITY));
        for (low, high) in bounds {
            let mut band = inner.clone();
            if low.is_finite() {
                band = clip(&band, low, true);
            }
            if high.is_finite() && band.len() >= 3 {
                band = clip(&band, high, false);
            }
            if band.len() < 3 {
                continue;
            }
            let first = self.mesh.vertices.len() as u32;
            for corner in &band {
                self.vertex(corner.at, paint.color(corner.position));
            }
            for index in 1..band.len() as u32 - 1 {
                self.triangle(first, first + index, first + index + 1);
            }
        }

        let count = corners.len();
        let first = self.mesh.vertices.len() as u32;
        for (corner, miter) in corners.iter().zip(&miters) {
            let color = paint.color(corner.position);
            self.vertex(corner.at - *miter * half, color);
            self.vertex(corner.at + *miter * half, Color32::TRANSPARENT);
        }
        for index in 0..count as u32 {
            let next = (index + 1) % count as u32;
            self.quad(
                first + 2 * index,
                first + 2 * next,
                first + 2 * next + 1,
                first + 2 * index + 1,
            );
        }
    }

    pub fn rect(&mut self, rect: Rect, paint: &Paint) {
        self.convex(
            &[
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ],
            paint,
        );
    }

    /// A polygon approximating an ellipse, in scene units.
    pub fn ellipse_points(center: Pos2, radius: Vec2, segments: usize) -> Vec<Pos2> {
        (0..segments)
            .map(|index| {
                let angle = index as f32 / segments as f32 * TAU;
                center + vec2(angle.cos() * radius.x, angle.sin() * radius.y)
            })
            .collect()
    }

    /// Enough segments for a circle of `radius` scene units to stay within a quarter pixel.
    fn segments(&self, radius: f32) -> usize {
        let pixels = (radius * self.place.length() / self.feather).max(1.0);
        let step = (1.0 - 0.25 / pixels).max(-1.0).acos();
        (std::f32::consts::PI / step).ceil().clamp(12.0, 180.0) as usize
    }

    pub fn disc(&mut self, center: Pos2, radius: f32, paint: &Paint) {
        let segments = self.segments(radius);
        self.convex(
            &Self::ellipse_points(center, Vec2::splat(radius), segments),
            paint,
        );
    }

    /// A radial gradient filling an ellipse, with `stops` from the centre to the rim.
    pub fn glow(&mut self, center: Pos2, radius: Vec2, stops: &Stops) {
        self.glow_clipped(center, radius, stops, None);
    }

    /// A radial gradient, optionally kept inside `clip` (a rectangle in scene units).
    pub fn glow_clipped(&mut self, center: Pos2, radius: Vec2, stops: &Stops, clip: Option<Rect>) {
        if stops
            .iter()
            .all(|(_, color)| *color == Color32::TRANSPARENT)
        {
            return;
        }
        let segments = self.segments(radius.x.max(radius.y));
        let rings: Vec<(f32, Color32)> = if stops.first().is_some_and(|(at, _)| *at > 0.0) {
            std::iter::once((0.0, stops[0].1))
                .chain(stops.iter().copied())
                .collect()
        } else {
            stops.to_vec()
        };
        let place = self.place;
        let ring = |distance: f32, index: usize| {
            let angle = index as f32 / segments as f32 * TAU;
            place.apply(center + vec2(angle.cos() * radius.x, angle.sin() * radius.y) * distance)
        };
        let clip =
            clip.map(|rect| Rect::from_two_pos(place.apply(rect.min), place.apply(rect.max)));
        for pair in rings.windows(2) {
            let ((inner, inner_color), (outer, outer_color)) = (pair[0], pair[1]);
            if inner_color == Color32::TRANSPARENT && outer_color == Color32::TRANSPARENT {
                continue;
            }
            for index in 0..segments {
                let next = (index + 1) % segments;
                let a = (ring(outer, index), outer_color);
                let b = (ring(outer, next), outer_color);
                if inner <= 0.0 {
                    self.colored_polygon(&[(ring(0.0, 0), inner_color), a, b], clip);
                } else {
                    let c = (ring(inner, next), inner_color);
                    let d = (ring(inner, index), inner_color);
                    self.colored_polygon(&[d, a, b, c], clip);
                }
            }
        }
    }

    /// A convex polygon with its own vertex colours, cut to `clip` (screen points), no feather.
    fn colored_polygon(&mut self, corners: &[(Pos2, Color32)], clip: Option<Rect>) {
        let mut polygon: Vec<(Pos2, Color32)> = corners.to_vec();
        if let Some(rect) = clip {
            for (axis, bound, above) in [
                (0, rect.min.x, true),
                (0, rect.max.x, false),
                (1, rect.min.y, true),
                (1, rect.max.y, false),
            ] {
                let value = |point: &Pos2| if axis == 0 { point.x } else { point.y };
                let inside = |point: &Pos2| {
                    if above {
                        value(point) >= bound
                    } else {
                        value(point) <= bound
                    }
                };
                let mut kept = Vec::with_capacity(polygon.len() + 2);
                for (index, &current) in polygon.iter().enumerate() {
                    let previous = polygon[(index + polygon.len() - 1) % polygon.len()];
                    let cut = || {
                        let f =
                            (bound - value(&previous.0)) / (value(&current.0) - value(&previous.0));
                        (
                            previous.0 + (current.0 - previous.0) * f,
                            lerp(previous.1, current.1, f),
                        )
                    };
                    match (inside(&previous.0), inside(&current.0)) {
                        (true, true) => kept.push(current),
                        (true, false) => kept.push(cut()),
                        (false, true) => {
                            kept.push(cut());
                            kept.push(current);
                        }
                        (false, false) => {}
                    }
                }
                polygon = kept;
                if polygon.len() < 3 {
                    return;
                }
            }
        }
        let first = self.mesh.vertices.len() as u32;
        for &(at, color) in &polygon {
            self.vertex(at, color);
        }
        for index in 1..polygon.len() as u32 - 1 {
            self.triangle(first, first + index, first + index + 1);
        }
    }

    /// The backdrop outside a round opening: clear inside `clear` of the radius, then a soft edge.
    pub fn iris(&mut self, center: Pos2, radius: f32, clear: f32, color: Color32, bounds: Rect) {
        let reach = [
            bounds.left_top(),
            bounds.right_top(),
            bounds.left_bottom(),
            bounds.right_bottom(),
        ]
        .into_iter()
        .map(|corner| corner.distance(center))
        .fold(0.0, f32::max)
            + 2.0;
        if radius * clear >= reach {
            return;
        }
        let segments = 160;
        let point = |distance: f32, index: usize| {
            let angle = index as f32 / segments as f32 * TAU;
            center + vec2(angle.cos(), angle.sin()) * distance
        };
        let rings = [
            (radius * clear, Color32::TRANSPARENT),
            (radius, color),
            (radius.max(reach), color),
        ];
        for pair in rings.windows(2) {
            let ((inner, inner_color), (outer, outer_color)) = (pair[0], pair[1]);
            if outer <= inner {
                continue;
            }
            for index in 0..segments {
                let next = (index + 1) % segments;
                let a = self.vertex(point(inner, index), inner_color);
                let b = self.vertex(point(outer, index), outer_color);
                let c = self.vertex(point(outer, next), outer_color);
                let d = self.vertex(point(inner, next), inner_color);
                self.quad(a, b, c, d);
            }
        }
    }

    /// Strokes a polyline in scene units; `width` is in scene units too.
    pub fn stroke(&mut self, points: &[Pos2], width: f32, paint: &Paint, closed: bool, cap: Cap) {
        let place = self.place;
        let mut line: Vec<(Pos2, Color32)> = points
            .iter()
            .map(|&point| (place.apply(point), paint.color(paint.position(point))))
            .collect();
        line.dedup_by(|b, a| a.0.distance_sq(b.0) < 1e-6);
        if line.len() < 2 {
            return;
        }
        let half = width * place.length() * 0.5;
        let feather = self.feather;
        let (core, fade) = if 2.0 * half >= feather {
            (half - feather * 0.5, 1.0)
        } else {
            (0.0, 2.0 * half / feather)
        };
        let count = line.len();
        let normal = |from: Pos2, to: Pos2| {
            let edge = (to - from).normalized();
            vec2(-edge.y, edge.x)
        };
        let normals: Vec<Vec2> = (0..count)
            .map(|index| {
                let previous = if index > 0 {
                    Some(line[index - 1].0)
                } else if closed {
                    Some(line[count - 1].0)
                } else {
                    None
                };
                let next = if index + 1 < count {
                    Some(line[index + 1].0)
                } else if closed {
                    Some(line[0].0)
                } else {
                    None
                };
                let current = line[index].0;
                match (previous, next) {
                    (Some(previous), Some(next)) => {
                        let (a, b) = (normal(previous, current), normal(current, next));
                        let miter = (a + b) / (1.0 + a.dot(b)).max(0.05);
                        if miter.length() > 4.0 {
                            miter.normalized() * 4.0
                        } else {
                            miter
                        }
                    }
                    (Some(previous), None) => normal(previous, current),
                    (None, Some(next)) => normal(current, next),
                    (None, None) => Vec2::ZERO,
                }
            })
            .collect();
        let faded = |color: Color32| {
            if fade < 1.0 {
                lerp(Color32::TRANSPARENT, color, fade)
            } else {
                color
            }
        };
        let first = self.mesh.vertices.len() as u32;
        for (&(at, color), &normal) in line.iter().zip(&normals) {
            let color = faded(color);
            self.vertex(at + normal * (core + feather), Color32::TRANSPARENT);
            self.vertex(at + normal * core, color);
            self.vertex(at - normal * core, color);
            self.vertex(at - normal * (core + feather), Color32::TRANSPARENT);
        }
        let segments = if closed { count } else { count - 1 };
        for index in 0..segments as u32 {
            let (a, b) = (first + 4 * index, first + 4 * ((index + 1) % count as u32));
            for row in 0..3 {
                self.quad(a + row, b + row, b + row + 1, a + row + 1);
            }
        }
        if closed {
            return;
        }
        for (end, inward) in [(0, line[1].0), (count - 1, line[count - 2].0)] {
            let (at, color) = line[end];
            let color = faded(color);
            let out = (at - inward).normalized();
            let side = vec2(-out.y, out.x);
            match cap {
                Cap::Butt => {
                    let base = first + 4 * end as u32;
                    let normal = normals[end];
                    let a = self.vertex(at + normal * core + out * feather, Color32::TRANSPARENT);
                    let b = self.vertex(at - normal * core + out * feather, Color32::TRANSPARENT);
                    self.quad(base + 1, a, b, base + 2);
                }
                Cap::Round => {
                    let steps = 10;
                    let center = self.vertex(at, color);
                    let mut previous: Option<(u32, u32)> = None;
                    for step in 0..=steps {
                        let angle = std::f32::consts::PI * step as f32 / steps as f32;
                        let direction = side * angle.cos() + out * angle.sin();
                        let rim = self.vertex(at + direction * core, color);
                        let edge =
                            self.vertex(at + direction * (core + feather), Color32::TRANSPARENT);
                        if let Some((last_rim, last_edge)) = previous {
                            self.triangle(center, last_rim, rim);
                            self.quad(last_rim, last_edge, edge, rim);
                        }
                        previous = Some((rim, edge));
                    }
                }
            }
        }
    }

    /// Strokes an arc from `angles.0` over `angles.1` radians (clockwise on screen).
    pub fn arc(
        &mut self,
        center: Pos2,
        radius: f32,
        (start, sweep): (f32, f32),
        width: f32,
        paint: &Paint,
        cap: Cap,
    ) {
        let segments = ((sweep.abs() / TAU) * self.segments(radius) as f32 * 1.5)
            .ceil()
            .max(2.0) as usize;
        let points: Vec<Pos2> = (0..=segments)
            .map(|index| {
                let angle = start + sweep * index as f32 / segments as f32;
                center + vec2(angle.cos(), angle.sin()) * radius
            })
            .collect();
        self.stroke(&points, width, paint, false, cap);
    }

    pub fn ring(&mut self, center: Pos2, radius: f32, width: f32, paint: &Paint) {
        let segments = (self.segments(radius) * 2).min(160);
        let points = Self::ellipse_points(center, Vec2::splat(radius), segments);
        self.stroke(&points, width, paint, true, Cap::Butt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_bands_meet_at_every_stop() {
        let stops = [
            (0.0, Color32::from_rgb(0, 0, 0)),
            (0.5, Color32::from_rgb(200, 100, 0)),
            (1.0, Color32::from_rgb(0, 0, 200)),
        ];
        let paint = Paint::Linear(Linear {
            from: pos2(0.0, 0.0),
            to: pos2(100.0, 0.0),
            stops: &stops,
        });
        let mut canvas = Canvas::new(1.0);
        canvas.rect(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 10.0)),
            &paint,
        );
        let mesh = canvas.into_mesh();
        assert!(mesh.is_valid());
        // The vertex at the middle stop takes the stop colour exactly.
        assert!(mesh.vertices.iter().any(|vertex| {
            (vertex.pos.x - 50.0).abs() < 0.6 && vertex.color == Color32::from_rgb(200, 100, 0)
        }));
    }

    #[test]
    fn placement_composes_inner_first() {
        let outer = Place::new(2.0, vec2(10.0, 0.0));
        let inner = Place::around(pos2(5.0, 5.0), Vec2::splat(3.0));
        let point = pos2(6.0, 4.0);
        assert_eq!(
            outer.then(inner).apply(point),
            outer.apply(inner.apply(point))
        );
    }
}
