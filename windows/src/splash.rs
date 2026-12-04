//! The launch scene: a steel floor plan on which a Wi-Fi heat map blooms.
//!
//! The walls of the example apartment draw in as steel; a steel map pin drops onto the router
//! and Wi-Fi arcs spring open above its head; a survey walks through the rooms, and soft heat
//! blooms under each measured point in the app's signal colours. When the map is complete the
//! steel charges in the accent and two rings leave the pin. The name, five signal bars and the
//! tagline sit under the plan. The text fades, the plan flies toward the viewer and an iris opens
//! from the pin head onto the workspace. A click or Esc runs that ending at once.
//!
//! Everything the Android port needs to match is in [`timeline`] and [`geometry`].

mod canvas;

use crate::appearance::Palette;
use canvas::{Canvas, Cap, Linear, Paint, Place};
use egui::{
    Color32, Context, Event, FontId, Id, Key, LayerId, Order, PointerButton, Pos2, Rect, Vec2,
    pos2, vec2,
};
use std::time::{Duration, Instant};
use wifi_map::{
    heatmap,
    i18n::Text,
    model::Metric,
    preferences::{Preferences, Theme},
};

/// When each beat plays, in milliseconds from the first presented frame.
pub mod timeline {
    /// The ground shadow of the plan fades in (the room lights are on from the first frame).
    pub const REVEAL: (f32, f32) = (0., 260.);
    pub const FLOOR: (f32, f32) = (80., 420.);
    /// The outer walls draw as one stroke, clockwise from the bottom-left corner.
    pub const PERIMETER: (f32, f32) = (0., 460.);
    /// The inner walls draw from the walls they meet, one after another.
    pub const PARTITION_START: f32 = 200.;
    pub const PARTITION_STAGGER: f32 = 55.;
    pub const PARTITION_DRAW: f32 = 240.;
    /// The pin drops onto the router with a back overshoot.
    pub const PIN: (f32, f32) = (220., 520.);
    pub const PIN_VISIBLE: f32 = 140.;
    /// Wi-Fi arcs spring open above the pin head, inner first.
    pub const ARC_START: f32 = 400.;
    pub const ARC_STAGGER: f32 = 55.;
    pub const ARC_OPEN: f32 = 360.;
    pub const ARC_VISIBLE: f32 = 160.;
    /// The router's own heat blooms as the pin lands.
    pub const ROUTER_BLOOM: f32 = 440.;
    /// The survey walks through the rooms; each point pops and its heat blooms.
    pub const WALK: (f32, f32) = (470., 800.);
    pub const POINT_POP: f32 = 260.;
    pub const BLOOM: f32 = 440.;
    pub const TITLE: (f32, f32) = (300., 560.);
    /// The rule draws out from the centre; the signal bars rise one after another.
    pub const RULE: (f32, f32) = (420., 700.);
    pub const BAR_START: f32 = 480.;
    pub const BAR_STAGGER: f32 = 55.;
    pub const BAR_RISE: f32 = 260.;
    pub const CAPTION: (f32, f32) = (500., 760.);
    /// One diagonal light stripe sweeps across all the steel.
    pub const GLINT: (f32, f32) = (380., 1080.);
    /// The steel takes the accent: rises, holds, falls.
    pub const CHARGE: (f32, f32, f32, f32) = (740., 860., 940., 1120.);
    /// Each arc charges this much later than the one inside it.
    pub const CHARGE_STAGGER: f32 = 35.;
    pub const PULSES: [f32; 2] = [760., 880.];
    pub const PULSE_LENGTH: f32 = 420.;
    pub const TEXT_FADE: (f32, f32) = (1210., 1380.);
    /// The plan flies toward the viewer and fades.
    pub const EXIT: (f32, f32) = (1320., 1640.);
    /// From here the workspace is laid out under the opaque backdrop, during a quiet moment of
    /// the hold, so its first (slow) frame does not stall the iris.
    pub const WARM: f32 = 1150.;
    /// The iris opens from the pin head onto the workspace.
    pub const OPEN_START: f32 = 1380.;
    pub const END: f32 = 1720.;
    /// A click or Esc runs the ending over this time.
    pub const DISMISS: f32 = 340.;
}

/// The scene's shapes in its own units (1 unit = 1 point at scale 1), origin at the plan centre.
pub mod geometry {
    /// The example project's floor plan (`model::demo_project`), in plan pixels.
    pub const PLAN_CENTER: (f32, f32) = (500., 350.);
    /// Units per plan pixel.
    pub const PLAN_SCALE: f32 = 0.23;
    /// Outer walls, walked clockwise from the bottom-left corner.
    pub const OUTLINE: [(f32, f32); 5] = [
        (40., 660.),
        (40., 40.),
        (960., 40.),
        (960., 660.),
        (40., 660.),
    ];
    /// Inner walls, each drawn from its first point.
    pub const PARTITIONS: [[(f32, f32); 2]; 4] = [
        [(410., 40.), (410., 300.)],
        [(410., 660.), (410., 390.)],
        [(410., 350.), (710., 350.)],
        [(960., 350.), (800., 350.)],
    ];
    pub const WALL: f32 = 4.4;
    /// The pin's tip stands on the router.
    pub const ROUTER: (f32, f32) = (500., 200.);
    pub const ROUTER_DBM: f32 = -38.;
    /// From the tip to the centre of the pin head, which is the focal point of the scene.
    pub const PIN_HEIGHT: f32 = 40.;
    pub const PIN_RADIUS: f32 = 15.;
    pub const EYE_RADIUS: f32 = 6.5;
    /// The pin falls this far before it lands.
    pub const PIN_DROP: f32 = 26.;
    /// Wi-Fi arcs around the pin head: radius, width, opacity; they span `ARC_HALF_ANGLE` each side of up.
    pub const ARCS: [(f32, f32, f32); 3] = [(25., 4.2, 1.), (35., 3.8, 0.88), (45., 3.4, 0.76)];
    pub const ARC_HALF_ANGLE: f32 = 42.;
    /// The survey walk in plan pixels with the signal measured at each point (dBm); `None` is a doorway.
    pub const WALK: [(f32, f32, Option<f32>); 11] = [
        (500., 200., None),
        (650., 120., Some(-49.)),
        (800., 170., Some(-61.)),
        (755., 350., None),
        (850., 540., Some(-80.)),
        (550., 510., Some(-67.)),
        (410., 372., None),
        (340., 570., Some(-74.)),
        (160., 500., Some(-78.)),
        (150., 150., Some(-70.)),
        (300., 220., Some(-59.)),
    ];
    pub const POINT_RADIUS: f32 = 2.6;
    pub const ROUTER_HEAT: f32 = 58.;
    pub const POINT_HEAT: f32 = 46.;
    /// Vertical extent of the mark (arcs to ground shadow) and its width.
    pub const MARK_TOP: f32 = -122.;
    pub const MARK_HEIGHT: f32 = 200.;
    pub const MARK_WIDTH: f32 = 220.;
    /// The mark takes this share of the window height (and at most `MARK_WIDTH_SHARE` of its width).
    pub const MARK_HEIGHT_SHARE: f32 = 0.40;
    pub const MARK_WIDTH_SHARE: f32 = 0.34;
    pub const MARK_SCALE: (f32, f32) = (0.7, 2.);
    /// The text block under the mark, in points.
    pub const TITLE_GAP: f32 = 20.;
    pub const TITLE_HEIGHT: f32 = 29.;
    pub const TITLE_SIZE: f32 = 24.;
    pub const RULE_GAP: f32 = 13.;
    pub const BARS: [f32; 5] = [5., 8., 11., 14., 17.];
    pub const BAR_WIDTH: f32 = 5.;
    pub const BAR_GAP: f32 = 3.;
    pub const RULE_HALF: f32 = 110.;
    pub const CAPTION_GAP: f32 = 9.;
    pub const CAPTION_HEIGHT: f32 = 17.;
    pub const CAPTION_SIZE: f32 = 14.;
    /// The pulse rings and halo, as shares of the mark height.
    pub const HALO: f32 = 1.05;
    /// The accent bloom at the charge, as a share of the halo.
    pub const BLOOM: f32 = 0.62;
    /// The share of the iris that is clear; the rest is its soft edge.
    pub const IRIS_CLEAR: f32 = 0.68;
    /// The mark grows by this share as it flies toward the viewer. The workspace under the iris
    /// does not move: the software renderer would have to rasterize all of it again every frame.
    pub const FLIGHT: f32 = 0.32;
}

use geometry as g;
use timeline as tl;

const FRAME: Duration = Duration::from_millis(16);
const WHITE: Color32 = Color32::WHITE;
const WARM: Color32 = Color32::from_rgb(0xe1, 0xc9, 0x92);
const COOL: Color32 = Color32::from_rgb(0xb5, 0xcf, 0xff);
const CHARGE_DEPTH: f32 = 0.82;

pub fn enabled(prefs: &Preferences) -> bool {
    prefs.show_splash_on_launch && !prefs.reduced_motion
}

#[cfg(windows)]
pub fn system_motion_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 1_i32;
    // The Win32 query writes one BOOL into this live stack variable.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        );
    }
    enabled != 0
}

#[cfg(not(windows))]
pub fn system_motion_enabled() -> bool {
    true
}

pub fn skip_requested(events: &[Event]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            Event::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                ..
            } | Event::Touch {
                phase: egui::TouchPhase::Start,
                ..
            } | Event::Key {
                key: Key::Escape | Key::Enter | Key::Space,
                pressed: true,
                repeat: false,
                ..
            }
        )
    })
}

/// The scene's clock. It starts with the first presented frame and runs on the wall clock, so a
/// late paint skips frames rather than stretching the scene.
#[derive(Default)]
pub struct Animation {
    start: Option<Instant>,
    dismissed: Option<Instant>,
}

impl Animation {
    pub fn presented(&mut self, now: Instant) {
        self.start.get_or_insert(now);
    }

    /// Runs the ending from now on.
    pub fn dismiss(&mut self, now: Instant) {
        self.dismissed.get_or_insert(now);
    }

    /// The frame to draw at `now`, or `None` once the scene is over.
    pub fn frame(&self, now: Instant) -> Option<Frame> {
        let since = |instant: Option<Instant>| {
            instant.map_or(0., |instant| {
                now.saturating_duration_since(instant).as_secs_f32() * 1000.
            })
        };
        Frame::new(
            since(self.start),
            self.dismissed.map(|_| since(self.dismissed) / tl::DISMISS),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    millis: f32,
    /// How far a click or Esc has run the ending, 0..1.
    dismissed: Option<f32>,
}

impl Frame {
    fn new(millis: f32, dismissed: Option<f32>) -> Option<Self> {
        (millis < tl::END && dismissed.is_none_or(|share| share < 1.))
            .then_some(Self { millis, dismissed })
    }

    pub fn from_elapsed(elapsed: Duration) -> Option<Self> {
        Self::new(elapsed.as_secs_f32() * 1000., None)
    }

    fn ending(self) -> f32 {
        self.dismissed.unwrap_or(0.)
    }

    fn open(self) -> f32 {
        span(self.millis, tl::OPEN_START, tl::END).max(self.ending())
    }

    /// The workspace is drawn under the scene from the warm-up or a skip; the backdrop covers it
    /// completely until the iris opens.
    pub fn shows_workspace(self) -> bool {
        self.millis >= tl::WARM || self.dismissed.is_some()
    }

    pub fn next_frame(self) -> Duration {
        let mut remaining = tl::END - self.millis;
        if let Some(share) = self.dismissed {
            remaining = remaining.min((1. - share) * tl::DISMISS);
        }
        FRAME.min(Duration::from_secs_f32(remaining.max(1.) / 1000.))
    }
}

#[derive(Clone, Copy)]
struct Curve(f32, f32, f32, f32);

const STANDARD: Curve = Curve(0.4, 0., 0.2, 1.);
const DECELERATE: Curve = Curve(0., 0., 0.2, 1.);
const ACCELERATE: Curve = Curve(0.4, 0., 1., 1.);
const SPRING: Curve = Curve(0.22, 1.18, 0.36, 1.);
const BACK: Curve = Curve(0.34, 1.56, 0.64, 1.);

impl Curve {
    fn at(self, x: f32) -> f32 {
        if x <= 0. || x >= 1. {
            return x.clamp(0., 1.);
        }
        let value = |t: f32, p: f32, q: f32| {
            let u = 1. - t;
            3. * u * u * t * p + 3. * u * t * t * q + t * t * t
        };
        let (mut low, mut high) = (0., 1.);
        for _ in 0..17 {
            let middle = (low + high) * 0.5;
            if value(middle, self.0, self.2) < x {
                low = middle;
            } else {
                high = middle;
            }
        }
        value((low + high) * 0.5, self.1, self.3)
    }
}

fn span(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0., 1.)
}

fn ease(t: f32, from: f32, to: f32) -> f32 {
    STANDARD.at(span(t, from, to))
}

fn charge(t: f32) -> f32 {
    let (rise, full, fall, end) = tl::CHARGE;
    ease(t, rise, full) * (1. - ease(t, fall, end))
}

fn mix(from: Color32, to: Color32, fraction: f32) -> Color32 {
    let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * fraction).round() as u8;
    Color32::from_rgb(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
    )
}

fn alpha(color: Color32, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (opacity.clamp(0., 1.) * 255.).round() as u8,
    )
}

/// Multiplies a colour by the accent, which keeps the bevels of the steel while it takes the accent.
fn charged(color: Color32, accent: Color32) -> Color32 {
    let channel = |a: u8, b: u8| (a as u16 * b as u16 / 255) as u8;
    Color32::from_rgb(
        channel(color.r(), accent.r()),
        channel(color.g(), accent.g()),
        channel(color.b(), accent.b()),
    )
}

fn plan(x: f32, y: f32) -> Pos2 {
    pos2(
        (x - g::PLAN_CENTER.0) * g::PLAN_SCALE,
        (y - g::PLAN_CENTER.1) * g::PLAN_SCALE,
    )
}

fn tip() -> Pos2 {
    plan(g::ROUTER.0, g::ROUTER.1)
}

/// The centre of the pin head: pulses, the charge and the iris start here.
fn focus() -> Pos2 {
    tip() - vec2(0., g::PIN_HEIGHT)
}

fn floor() -> Rect {
    let (a, b) = (g::OUTLINE[1], g::OUTLINE[3]);
    Rect::from_two_pos(plan(a.0, a.1), plan(b.0, b.1))
}

fn signal(dbm: f32) -> Color32 {
    let [r, g, b] = heatmap::color(dbm, Metric::RssiDbm, false);
    Color32::from_rgb(r, g, b)
}

struct Metal {
    dark: Color32,
    body: Color32,
    light: Color32,
}

impl Metal {
    fn new(p: Palette, light_theme: bool) -> Self {
        if light_theme {
            Self {
                dark: mix(p.text, p.accent, 0.25),
                body: mix(p.muted, p.accent, 0.30),
                light: mix(p.accent, p.background, 0.48),
            }
        } else {
            let steel = mix(p.muted, p.border, 0.30);
            Self {
                dark: mix(mix(steel, p.background, 0.78), p.accent, 0.12),
                body: mix(steel, p.background, 0.32),
                light: mix(steel, WHITE, 0.86),
            }
        }
    }

    fn tone(&self, level: f32) -> Color32 {
        if level < 0.5 {
            mix(self.dark, self.body, level * 2.)
        } else {
            mix(self.body, self.light, (level - 0.5) * 2.)
        }
    }
}

/// One pass of steel: plain, or tinted by the accent for the charge.
#[derive(Clone, Copy)]
struct Pass {
    opacity: f32,
    tint: Option<Color32>,
}

impl Pass {
    fn passes(opacity: f32, charge: f32, accent: Color32) -> [Self; 2] {
        [
            Self {
                opacity,
                tint: None,
            },
            Self {
                opacity: opacity * charge * CHARGE_DEPTH,
                tint: Some(accent),
            },
        ]
    }

    fn color(self, color: Color32, opacity: f32) -> Color32 {
        let color = self.tint.map_or(color, |accent| charged(color, accent));
        alpha(color, opacity * self.opacity)
    }
}

/// The light stripe across the steel at time `t`, if it is passing.
fn glint<'a>(
    t: f32,
    accent: Color32,
    opacity: f32,
    stops: &'a mut [(f32, Color32); 5],
) -> Option<Paint<'a>> {
    if !(tl::GLINT.0..=tl::GLINT.1).contains(&t) || opacity <= 0. {
        return None;
    }
    // A stripe on the 30:-17 axis of the reference, from the lower left of the plan to the upper right.
    let from = pos2(-150., 85.);
    let to = pos2(150., -85.);
    let center = 0.08 + 0.84 * span(t, tl::GLINT.0, tl::GLINT.1);
    let half = 0.035;
    let shine = alpha(mix(WHITE, accent, 0.10), opacity);
    *stops = [
        (0., Color32::TRANSPARENT),
        (center - half, Color32::TRANSPARENT),
        (center, shine),
        (center + half, Color32::TRANSPARENT),
        (1., Color32::TRANSPARENT),
    ];
    Some(Paint::Linear(Linear {
        from,
        to,
        stops: &stops[..],
    }))
}

/// How far along the survey walk each stop is, in plan pixels, and the whole walk's length.
fn walk_lengths() -> ([f32; g::WALK.len()], f32) {
    let mut lengths = [0.; g::WALK.len()];
    let mut total = 0.;
    for (length, pair) in lengths[1..].iter_mut().zip(g::WALK.windows(2)) {
        total += (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
        *length = total;
    }
    (lengths, total)
}

/// When the walk reaches each stop.
fn arrival(index: usize) -> f32 {
    let (lengths, total) = walk_lengths();
    tl::WALK.0 + (tl::WALK.1 - tl::WALK.0) * lengths[index] / total
}

/// The scene's parts as separate meshes, back to front.
struct Layers {
    backdrop: Canvas,
    halo: Canvas,
    charge: Canvas,
    mark: Canvas,
    text: Canvas,
}

impl Layers {
    fn new(pixels_per_point: f32) -> Self {
        let canvas = || Canvas::new(pixels_per_point);
        Self {
            backdrop: canvas(),
            halo: canvas(),
            charge: canvas(),
            mark: canvas(),
            text: canvas(),
        }
    }

    fn into_meshes(self) -> [egui::Mesh; 5] {
        [self.backdrop, self.halo, self.charge, self.mark, self.text].map(Canvas::into_mesh)
    }
}

pub struct Scene {
    t: f32,
    viewport: Rect,
    /// Scene units to points, before the flight.
    mark: Place,
    flight: Place,
    title_top: f32,
    rule_y: f32,
    caption_top: f32,
    reveal: f32,
    open: f32,
    out: f32,
    text: f32,
    charge: f32,
}

impl Scene {
    pub fn new(frame: Frame, viewport: Rect) -> Self {
        let t = frame.millis;
        let (width, height) = (viewport.width().max(1.), viewport.height().max(1.));
        let scale = (height * g::MARK_HEIGHT_SHARE / g::MARK_HEIGHT)
            .min(width * g::MARK_WIDTH_SHARE / g::MARK_WIDTH)
            .clamp(g::MARK_SCALE.0, g::MARK_SCALE.1);
        let mark_height = g::MARK_HEIGHT * scale;
        let block = mark_height
            + g::TITLE_GAP
            + g::TITLE_HEIGHT
            + g::RULE_GAP
            + g::BARS[4]
            + g::CAPTION_GAP
            + g::CAPTION_HEIGHT;
        let top = viewport.top() + ((height - block) * 0.5).max(0.);
        let mark = Place::new(scale, vec2(viewport.center().x, top - g::MARK_TOP * scale));
        let title_top = top + mark_height + g::TITLE_GAP;
        let rule_y = title_top + g::TITLE_HEIGHT + g::RULE_GAP + g::BARS[4];
        let leave = span(t, tl::EXIT.0, tl::EXIT.1).max(frame.ending());
        let out = 1. - STANDARD.at(leave);
        let flight = 1. + g::FLIGHT * ACCELERATE.at(leave);
        Self {
            t,
            viewport,
            mark,
            flight: Place::around(mark.apply(focus()), Vec2::splat(flight)),
            title_top,
            rule_y,
            caption_top: rule_y + g::CAPTION_GAP,
            reveal: ease(t, tl::REVEAL.0, tl::REVEAL.1),
            open: frame.open(),
            out,
            text: (1. - ease(t, tl::TEXT_FADE.0, tl::TEXT_FADE.1)) * out,
            charge: charge(t),
        }
    }

    /// The pin head on screen, where the iris opens.
    pub fn focus(&self) -> Pos2 {
        self.mark.apply(focus())
    }

    fn draw(&self, layers: &mut Layers, p: Palette, light: bool) {
        let open = STANDARD.at(self.open);
        self.backdrop(&mut layers.backdrop, p.background, open);
        if self.out <= 0. {
            return;
        }
        // The corner lights and the halo light the room from the first frame and stay steady, so
        // the renderer keeps them; the lights go when the iris opens.
        let display = if open > 0. { 0. } else { 1. };
        let v = self.viewport;
        let edge = v.width().min(v.height());
        let cool = if light { p.accent } else { COOL };
        if display > 0. {
            layers.backdrop.glow(
                pos2(v.left() + v.width() * 0.94, v.top() + v.height() * 0.06),
                Vec2::splat(edge * 1.10),
                &[
                    (0., alpha(cool, 0.09 * display)),
                    (0.5, alpha(cool, 0.025 * display)),
                    (1., Color32::TRANSPARENT),
                ],
            );
            layers.backdrop.glow(
                pos2(v.left() + v.width() * 0.03, v.top() + v.height() * 0.98),
                Vec2::splat(edge * 0.85),
                &[
                    (0., alpha(WARM, 0.035 * display)),
                    (1., Color32::TRANSPARENT),
                ],
            );
        }
        let place = self.flight.then(self.mark);
        layers.halo.place = place;
        layers.charge.place = place;
        layers.mark.place = place;
        self.glows(&mut layers.halo, &mut layers.charge, p);
        self.draw_mark(&mut layers.mark, p, light);
    }

    fn backdrop(&self, canvas: &mut Canvas, color: Color32, open: f32) {
        if open <= 0. {
            canvas.rect(self.viewport.expand(2.), &Paint::Solid(color));
        } else if open < 1. {
            let center = self.focus();
            let v = self.viewport;
            let reach = (center.x - v.left())
                .max(v.right() - center.x)
                .hypot((center.y - v.top()).max(v.bottom() - center.y));
            canvas.iris(
                center,
                (reach * open / g::IRIS_CLEAR).max(1.),
                g::IRIS_CLEAR,
                color,
                v,
            );
        }
    }

    /// The room light behind the plan, the accent it takes at the charge and the pulse rings.
    fn glows(&self, halo: &mut Canvas, charge: &mut Canvas, p: Palette) {
        let out = self.out;
        let opacity = out;
        let accent = p.accent;
        let f = focus();
        let radius = g::MARK_HEIGHT * g::HALO;
        halo.glow(
            pos2(0., -40.),
            Vec2::splat(radius),
            &[
                (0., alpha(mix(p.background, accent, 0.30), opacity)),
                (0.5, alpha(mix(p.background, accent, 0.13), 0.64 * opacity)),
                (1., Color32::TRANSPARENT),
            ],
        );
        if self.charge > 0. {
            charge.glow(
                f,
                Vec2::splat(radius * g::BLOOM),
                &[
                    (0., alpha(accent, 0.42 * self.charge * out)),
                    (0.45, alpha(accent, 0.12 * self.charge * out)),
                    (1., Color32::TRANSPARENT),
                ],
            );
        }
        for (index, begin) in tl::PULSES.into_iter().enumerate() {
            let pulse = span(self.t, begin, begin + tl::PULSE_LENGTH);
            if pulse > 0. && pulse < 1. {
                let brightness = if index == 0 { 1. } else { 0.7 };
                let fade = 0.5 * (1. - pulse).powi(2) * brightness * out;
                charge.ring(
                    f,
                    g::MARK_HEIGHT * (0.10 + 1.05 * STANDARD.at(pulse)),
                    1.5 / charge.place.scale.x,
                    &Paint::Solid(alpha(accent, fade)),
                );
            }
        }
    }

    fn draw_mark(&self, canvas: &mut Canvas, p: Palette, light: bool) {
        let out = self.out;
        let opacity = self.reveal * out;
        let accent = p.accent;
        let metal = Metal::new(p, light);

        // The plan rests on a soft ground shadow.
        let room = floor();
        canvas.glow(
            pos2(0., room.bottom() + g::WALL * 0.9),
            vec2(room.width() * 0.56, 7.),
            &[
                (
                    0.,
                    alpha(Color32::BLACK, if light { 0.20 } else { 0.55 } * opacity),
                ),
                (1., Color32::TRANSPARENT),
            ],
        );

        self.floor(canvas, p, light, &metal);
        self.heat(canvas, accent);
        self.survey(canvas, p, light, &metal);
        self.walls(canvas, &metal, accent);

        self.pin(canvas, p, light, &metal);
        self.arcs(canvas, &metal, accent);
    }

    fn floor(&self, canvas: &mut Canvas, p: Palette, light: bool, metal: &Metal) {
        let shown = ease(self.t, tl::FLOOR.0, tl::FLOOR.1) * self.out;
        if shown <= 0. {
            return;
        }
        let room = floor();
        let (top, bottom) = if light {
            (
                mix(p.background, metal.body, 0.10),
                mix(p.background, metal.body, 0.16),
            )
        } else {
            (
                mix(p.background, metal.light, 0.09),
                mix(p.background, metal.dark, 0.10),
            )
        };
        let stops = [(0., alpha(top, shown)), (1., alpha(bottom, shown))];
        canvas.rect(
            room,
            &Paint::Linear(Linear {
                from: room.left_top(),
                to: room.right_bottom(),
                stops: &stops,
            }),
        );
    }

    fn heat(&self, canvas: &mut Canvas, accent: Color32) {
        let t = self.t;
        let room = floor();
        let strength = self.out * (1. + 0.25 * self.charge);
        let bloom = |canvas: &mut Canvas, center: Pos2, radius: f32, dbm: f32, start: f32| {
            let grown = span(t, start, start + tl::BLOOM);
            if grown <= 0. {
                return;
            }
            let color = mix(accent, signal(dbm), DECELERATE.at(grown));
            let opacity = ease(t, start, start + tl::BLOOM * 0.3) * strength;
            canvas.glow_clipped(
                center,
                Vec2::splat(radius * (0.3 + 0.7 * DECELERATE.at(grown))),
                &[
                    (0., alpha(color, 0.58 * opacity)),
                    (0.42, alpha(color, 0.30 * opacity)),
                    (1., Color32::TRANSPARENT),
                ],
                Some(room),
            );
        };
        bloom(
            canvas,
            tip(),
            g::ROUTER_HEAT,
            g::ROUTER_DBM,
            tl::ROUTER_BLOOM,
        );
        for (index, &(x, y, dbm)) in g::WALK.iter().enumerate() {
            if let Some(dbm) = dbm {
                bloom(canvas, plan(x, y), g::POINT_HEAT, dbm, arrival(index));
            }
        }
    }

    fn survey(&self, canvas: &mut Canvas, p: Palette, light: bool, metal: &Metal) {
        let t = self.t;
        let out = self.out;
        let walked = span(t, tl::WALK.0, tl::WALK.1);
        if walked <= 0. {
            return;
        }
        let (lengths, total) = walk_lengths();
        let reached = walked * total;
        let mut path = vec![plan(g::WALK[0].0, g::WALK[0].1)];
        for index in 1..g::WALK.len() {
            let (a, b) = (g::WALK[index - 1], g::WALK[index]);
            if reached >= lengths[index] {
                path.push(plan(b.0, b.1));
            } else {
                let share = (reached - lengths[index - 1]) / (lengths[index] - lengths[index - 1]);
                path.push(plan(a.0 + (b.0 - a.0) * share, a.1 + (b.1 - a.1) * share));
                break;
            }
        }
        let trail = if light { metal.dark } else { metal.light };
        canvas.stroke(
            &path,
            1.,
            &Paint::Solid(alpha(trail, 0.38 * out)),
            false,
            Cap::Round,
        );
        if walked < 1. {
            let head = *path.last().unwrap_or(&tip());
            canvas.glow(
                head,
                Vec2::splat(7.),
                &[
                    (0., alpha(mix(p.accent, WHITE, 0.4), 0.85 * out)),
                    (0.4, alpha(p.accent, 0.35 * out)),
                    (1., Color32::TRANSPARENT),
                ],
            );
        }
        for (index, &(x, y, dbm)) in g::WALK.iter().enumerate() {
            if dbm.is_none() {
                continue;
            }
            let start = arrival(index);
            let shown = ease(t, start, start + 120.) * out;
            if shown <= 0. {
                continue;
            }
            let pop = BACK.at(span(t, start, start + tl::POINT_POP));
            let center = plan(x, y);
            let (rim, core) = if light {
                (alpha(WHITE, 0.9 * shown), alpha(metal.dark, shown))
            } else {
                (alpha(p.background, 0.75 * shown), alpha(metal.light, shown))
            };
            canvas.disc(center, (g::POINT_RADIUS + 1.1) * pop, &Paint::Solid(rim));
            canvas.disc(center, g::POINT_RADIUS * pop, &Paint::Solid(core));
        }
    }

    fn walls(&self, canvas: &mut Canvas, metal: &Metal, accent: Color32) {
        let t = self.t;
        let out = self.out;
        let room = floor();
        let span_from = room.left_top() - vec2(4., 4.);
        let span_to = room.right_bottom() + vec2(4., 4.);
        let half = g::WALL * 0.5;
        // Each drawn wall as a rectangle between its two ends, with square ends.
        let mut bars: Vec<[Pos2; 4]> = Vec::new();
        let mut heads: Vec<(Pos2, f32)> = Vec::new();
        let mut bar = |from: Pos2, to: Pos2, start_cap: bool| {
            let along = (to - from).normalized();
            let side = vec2(-along.y, along.x) * half;
            let a = if start_cap { from - along * half } else { from };
            let b = to + along * half;
            bars.push([a + side, b + side, b - side, a - side]);
        };
        let drawn = ease(t, tl::PERIMETER.0, tl::PERIMETER.1);
        let outline: Vec<Pos2> = g::OUTLINE.iter().map(|&(x, y)| plan(x, y)).collect();
        let perimeter: f32 = outline
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .sum();
        let mut left = drawn * perimeter;
        for pair in outline.windows(2) {
            if left <= 0. {
                break;
            }
            let length = pair[0].distance(pair[1]);
            let share = (left / length).min(1.);
            let end = pair[0] + (pair[1] - pair[0]) * share;
            bar(pair[0], end, true);
            if share < 1. {
                heads.push((end, drawn));
            }
            left -= length;
        }
        for (index, wall) in g::PARTITIONS.iter().enumerate() {
            let start = tl::PARTITION_START + index as f32 * tl::PARTITION_STAGGER;
            let share = DECELERATE.at(span(t, start, start + tl::PARTITION_DRAW));
            if share <= 0. {
                continue;
            }
            let (a, b) = (plan(wall[0].0, wall[0].1), plan(wall[1].0, wall[1].1));
            let end = a + (b - a) * share;
            bar(a, end, false);
            if share < 1. {
                heads.push((end, share));
            }
        }
        if bars.is_empty() {
            return;
        }
        let charge = self.charge;
        for pass in Pass::passes(out, charge, accent) {
            if pass.opacity <= 0. {
                continue;
            }
            let depth = [
                (0., pass.color(metal.tone(0.95), 0.9)),
                (0.5, pass.color(metal.tone(0.), 0.9)),
                (1., pass.color(metal.tone(0.5), 0.9)),
            ];
            let depth = Paint::Linear(Linear {
                from: span_from,
                to: span_to,
                stops: &depth,
            });
            let offset = vec2(0.9, 1.8);
            for corners in &bars {
                canvas.convex(&corners.map(|corner| corner + offset), &depth);
            }
            let bevel = [
                (0., pass.color(metal.tone(1.), 1.)),
                (0.38, pass.color(metal.tone(0.80), 1.)),
                (0.57, pass.color(metal.tone(0.30), 1.)),
                (0.72, pass.color(metal.tone(0.97), 1.)),
                (1., pass.color(metal.tone(0.56), 1.)),
            ];
            let bevel = Paint::Linear(Linear {
                from: span_from,
                to: span_to,
                stops: &bevel,
            });
            for corners in &bars {
                canvas.convex(corners, &bevel);
            }
        }
        // A thin bright edge along the lit side of each wall.
        let edge = Paint::Solid(alpha(metal.tone(0.98), 0.55 * out));
        for corners in &bars {
            canvas.stroke(&[corners[3], corners[0]], 0.45, &edge, false, Cap::Butt);
            canvas.stroke(&[corners[0], corners[1]], 0.45, &edge, false, Cap::Butt);
        }
        let mut stops = [(0., Color32::TRANSPARENT); 5];
        if let Some(shine) = glint(t, accent, (0.66 - 0.30 * charge) * out, &mut stops) {
            for corners in &bars {
                canvas.convex(corners, &shine);
            }
        }
        // The pen that draws each wall glows at its head.
        for (head, share) in heads {
            let glow = 0.6 * (1. - share.powi(4)) * out;
            canvas.glow(
                head,
                Vec2::splat(9.),
                &[
                    (0., alpha(mix(accent, WHITE, 0.5), glow)),
                    (0.35, alpha(accent, 0.4 * glow)),
                    (1., Color32::TRANSPARENT),
                ],
            );
        }
    }

    fn pin(&self, canvas: &mut Canvas, p: Palette, light: bool, metal: &Metal) {
        let t = self.t;
        let shown = ease(t, tl::PIN.0, tl::PIN.0 + tl::PIN_VISIBLE) * self.out;
        if shown <= 0. {
            return;
        }
        let accent = p.accent;
        let progress = span(t, tl::PIN.0, tl::PIN.1);
        let landed = DECELERATE.at(progress);
        let tip = tip();
        canvas.glow(
            tip + vec2(0., 0.6),
            vec2(9. * (0.4 + 0.6 * landed), 2.6),
            &[
                (
                    0.,
                    alpha(
                        Color32::BLACK,
                        if light { 0.28 } else { 0.6 } * landed * shown,
                    ),
                ),
                (1., Color32::TRANSPARENT),
            ],
        );
        let drop = -g::PIN_DROP * (1. - BACK.at(progress));
        let grow = 0.86 + 0.14 * landed;
        let place = Place::around(tip, Vec2::splat(grow)).then(Place {
            scale: Vec2::splat(1.),
            offset: vec2(0., drop),
        });
        let charge = self.charge;
        canvas.placed(place, |canvas| {
            let head = focus();
            let radius = g::PIN_RADIUS;
            let reach = (radius / g::PIN_HEIGHT).acos();
            let segments = 40;
            let mut outline: Vec<Pos2> = (0..=segments)
                .map(|index| {
                    let angle = reach
                        + (std::f32::consts::TAU - 2. * reach) * index as f32 / segments as f32;
                    head + vec2(angle.sin(), angle.cos()) * radius
                })
                .collect();
            outline.push(tip);
            let from = head - vec2(radius, radius);
            let to = tip + vec2(radius * 0.6, 0.);
            for pass in Pass::passes(shown, charge, accent) {
                if pass.opacity <= 0. {
                    continue;
                }
                let depth = [
                    (0., pass.color(metal.tone(0.9), 0.9)),
                    (0.55, pass.color(metal.tone(0.), 0.9)),
                    (1., pass.color(metal.tone(0.35), 0.9)),
                ];
                let shifted: Vec<Pos2> =
                    outline.iter().map(|point| *point + vec2(1.1, 2.)).collect();
                canvas.convex(
                    &shifted,
                    &Paint::Linear(Linear {
                        from,
                        to,
                        stops: &depth,
                    }),
                );
                let body = [
                    (0., pass.color(metal.tone(1.), 1.)),
                    (0.34, pass.color(metal.tone(0.84), 1.)),
                    (0.58, pass.color(metal.tone(0.32), 1.)),
                    (0.78, pass.color(metal.tone(0.92), 1.)),
                    (1., pass.color(metal.tone(0.5), 1.)),
                ];
                canvas.convex(
                    &outline,
                    &Paint::Linear(Linear {
                        from,
                        to,
                        stops: &body,
                    }),
                );
                // The socket of the eye is cut into the steel: dark above, lit below.
                let socket = [
                    (0., pass.color(metal.tone(0.05), 1.)),
                    (1., pass.color(metal.tone(0.9), 1.)),
                ];
                canvas.disc(
                    head,
                    g::EYE_RADIUS + 1.3,
                    &Paint::Linear(Linear {
                        from: head - vec2(5., 7.),
                        to: head + vec2(5., 7.),
                        stops: &socket,
                    }),
                );
            }
            canvas.arc(
                head,
                radius - 0.4,
                (std::f32::consts::PI * 1.08, std::f32::consts::PI * 0.62),
                0.45,
                &Paint::Solid(alpha(metal.tone(0.98), 0.6 * shown)),
                Cap::Round,
            );
            let mut stops = [(0., Color32::TRANSPARENT); 5];
            if let Some(shine) = glint(t, accent, (0.66 - 0.30 * charge) * shown, &mut stops) {
                canvas.convex(&outline, &shine);
            }
            // The eye: a gold light, the router's signal at its strongest.
            let gold = signal(g::ROUTER_DBM);
            let halo = (0.35 + 0.65 * charge) * shown;
            canvas.glow(
                head,
                Vec2::splat(13.),
                &[
                    (0., alpha(mix(gold, accent, 0.5), 0.5 * halo)),
                    (0.45, alpha(accent, 0.16 * halo)),
                    (1., Color32::TRANSPARENT),
                ],
            );
            let lit = mix(gold, WHITE, 0.2 + 0.4 * charge);
            let jewel = [
                (0., alpha(mix(lit, WHITE, 0.55), shown)),
                (0.5, alpha(lit, shown)),
                (1., alpha(mix(gold, Color32::BLACK, 0.35), shown)),
            ];
            canvas.disc(
                head,
                g::EYE_RADIUS,
                &Paint::Linear(Linear {
                    from: head - vec2(4., 5.),
                    to: head + vec2(4., 5.),
                    stops: &jewel,
                }),
            );
            canvas.glow(
                head - vec2(6., 7.),
                Vec2::splat(6.),
                &[
                    (0., alpha(WHITE, if light { 0.35 } else { 0.45 } * shown)),
                    (1., Color32::TRANSPARENT),
                ],
            );
        });
    }

    fn arcs(&self, canvas: &mut Canvas, metal: &Metal, accent: Color32) {
        let t = self.t;
        let head = focus();
        for (index, (radius, width, strength)) in g::ARCS.into_iter().enumerate() {
            let start = tl::ARC_START + index as f32 * tl::ARC_STAGGER;
            let opacity = ease(t, start, start + tl::ARC_VISIBLE) * self.out * strength;
            if opacity <= 0. {
                continue;
            }
            let open = SPRING.at(span(t, start, start + tl::ARC_OPEN));
            let radius = radius * (0.55 + 0.45 * open);
            let half = g::ARC_HALF_ANGLE.to_radians() * (0.12 + 0.88 * open);
            let up = -std::f32::consts::FRAC_PI_2;
            let reach = radius * 0.7;
            let arc_charge = charge(t - (index + 1) as f32 * tl::CHARGE_STAGGER);
            for pass in Pass::passes(opacity, arc_charge, accent) {
                if pass.opacity <= 0. {
                    continue;
                }
                let stops = [
                    (0., 0.95, 0.85),
                    (0.30, 0.72, 0.55),
                    (0.50, 0.45, 0.42),
                    (0.70, 0.72, 0.55),
                    (1., 0.92, 0.80),
                ]
                .map(|(at, level, opacity)| (at, pass.color(metal.tone(level), opacity)));
                canvas.arc(
                    head,
                    radius,
                    (up - half, 2. * half),
                    width,
                    &Paint::Linear(Linear {
                        from: head - vec2(reach, 0.),
                        to: head + vec2(reach, 0.),
                        stops: &stops,
                    }),
                    Cap::Round,
                );
            }
            canvas.arc(
                head,
                radius + width * 0.18,
                (up - half, 2. * half),
                0.45,
                &Paint::Solid(alpha(metal.tone(0.98), 0.55 * opacity)),
                Cap::Round,
            );
            let mut stops = [(0., Color32::TRANSPARENT); 5];
            if let Some(shine) = glint(t, accent, (0.66 - 0.30 * arc_charge) * opacity, &mut stops)
            {
                canvas.arc(
                    head,
                    radius,
                    (up - half, 2. * half),
                    width,
                    &shine,
                    Cap::Round,
                );
            }
        }
    }

    fn rule(&self, canvas: &mut Canvas, p: Palette, light: bool) {
        let t = self.t;
        let out = self.text;
        let drawn = ease(t, tl::RULE.0, tl::RULE.1);
        if drawn <= 0. || out <= 0. {
            return;
        }
        let center = self.viewport.center().x;
        let y = self.rule_y;
        let tint = alpha(p.accent, (0.55 + 0.45 * self.charge) * out);
        let clear = alpha(p.accent, 0.);
        let stops = [(0., clear), (0.5, tint), (1., clear)];
        canvas.rect(
            Rect::from_min_max(
                pos2(center - g::RULE_HALF * drawn, y),
                pos2(center + g::RULE_HALF * drawn, y + 1.2),
            ),
            &Paint::Linear(Linear {
                from: pos2(center - g::RULE_HALF, y),
                to: pos2(center + g::RULE_HALF, y),
                stops: &stops,
            }),
        );
        let total = g::BARS.len() as f32 * g::BAR_WIDTH + (g::BARS.len() - 1) as f32 * g::BAR_GAP;
        let shown_any = ease(t, tl::BAR_START, tl::BAR_START + 120.);
        if shown_any > 0. {
            canvas.glow(
                pos2(center, y - 9.),
                vec2(30., 20.),
                &[
                    (
                        0.,
                        alpha(
                            p.accent,
                            0.32 * (0.45 + 0.55 * self.charge) * shown_any * out,
                        ),
                    ),
                    (1., Color32::TRANSPARENT),
                ],
            );
        }
        for (index, height) in g::BARS.into_iter().enumerate() {
            let start = tl::BAR_START + index as f32 * tl::BAR_STAGGER;
            let shown = ease(t, start, start + 120.) * out;
            if shown <= 0. {
                continue;
            }
            let rise = BACK.at(span(t, start, start + tl::BAR_RISE));
            let dbm = -90. + 50. * index as f32 / (g::BARS.len() - 1) as f32;
            let mut color = signal(dbm);
            if light {
                color = mix(color, p.text, 0.18);
            }
            let color = mix(color, WHITE, 0.3 * self.charge);
            let left = center - total * 0.5 + index as f32 * (g::BAR_WIDTH + g::BAR_GAP);
            let bottom = y - 2.5;
            let bar = Rect::from_min_max(
                pos2(left, bottom - height * rise),
                pos2(left + g::BAR_WIDTH, bottom),
            );
            let stops = [
                (0., alpha(mix(color, WHITE, 0.35), shown)),
                (1., alpha(color, shown)),
            ];
            canvas.rect(
                bar,
                &Paint::Linear(Linear {
                    from: bar.left_top(),
                    to: bar.left_bottom(),
                    stops: &stops,
                }),
            );
        }
    }
}

/// Draws the scene over the frame, above the workspace when that is drawn.
pub fn paint(ctx: &Context, theme: Theme, text: Text, frame: Frame) {
    let viewport = ctx.viewport_rect();
    let scene = Scene::new(frame, viewport);
    let layer = LayerId::new(Order::Foreground, Id::new("launch-scene"));
    let p = Palette::for_theme(theme);
    let light = theme == Theme::Light;
    let mut layers = Layers::new(ctx.pixels_per_point());
    scene.draw(&mut layers, p, light);
    scene.rule(&mut layers.text, p, light);
    // Each part gets its own clip rectangle (a thousandth of a point apart, which clips nothing),
    // so it stays a separate primitive for the software renderer: parts that did not change since
    // the last frame are not rasterized again.
    let base = ctx.layer_painter(layer);
    let meshes = layers.into_meshes();
    let count = meshes.len();
    for (index, mesh) in meshes.into_iter().enumerate() {
        base.with_clip_rect(viewport.shrink(index as f32 * 1e-3))
            .add(egui::Shape::mesh(mesh));
    }
    // The text shares the last part's primitive.
    let painter = base.with_clip_rect(viewport.shrink((count - 1) as f32 * 1e-3));

    let t = scene.t;
    let title = ease(t, tl::TITLE.0, tl::TITLE.1) * scene.text;
    if title > 0. {
        let galley = painter.layout_job(egui::text::LayoutJob::single_section(
            "WifiMap".into(),
            egui::TextFormat {
                font_id: FontId::proportional(g::TITLE_SIZE),
                extra_letter_spacing: 1.2,
                ..Default::default()
            },
        ));
        let color = alpha(mix(p.text, p.accent, scene.charge * 0.85), title);
        let at = pos2(
            viewport.center().x - galley.size().x * 0.5,
            scene.title_top + 6. * (1. - ease(t, tl::TITLE.0, tl::TITLE.1)),
        );
        // The proportional face is light; two passes a pixel apart give the name its weight.
        let pixel = 1. / ctx.pixels_per_point();
        for shift in [0., 0.6 * pixel.max(0.5)] {
            painter.galley_with_override_text_color(at + vec2(shift, 0.), galley.clone(), color);
        }
    }
    let caption = ease(t, tl::CAPTION.0, tl::CAPTION.1);
    if caption > 0. && scene.text > 0. {
        let galley = painter.layout_job(egui::text::LayoutJob::single_section(
            text.get("tagline").into(),
            egui::TextFormat {
                font_id: FontId::proportional(g::CAPTION_SIZE),
                extra_letter_spacing: 0.4,
                ..Default::default()
            },
        ));
        painter.galley_with_override_text_color(
            pos2(
                viewport.center().x - galley.size().x * 0.5,
                scene.caption_top + 6. * (1. - caption),
            ),
            galley,
            alpha(p.muted, caption * scene.text),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewports() -> [Rect; 3] {
        [
            Rect::from_min_size(Pos2::ZERO, vec2(1280., 860.)),
            Rect::from_min_size(Pos2::ZERO, vec2(720., 500.)),
            Rect::from_min_size(Pos2::ZERO, vec2(2560., 1400.)),
        ]
    }

    #[test]
    fn workspace_stays_hidden_until_the_iris_opens() {
        for viewport in viewports() {
            for millis in [0., 16., 240., 800., tl::WARM - 1.] {
                assert!(!Frame::new(millis, None).unwrap().shows_workspace());
            }
            // Laid out early, the workspace stays under the opaque backdrop until the iris.
            for millis in [tl::WARM, 1300., tl::OPEN_START] {
                let frame = Frame::new(millis, None).unwrap();
                assert!(frame.shows_workspace() && Scene::new(frame, viewport).open == 0.);
            }
            let scene = Scene::new(Frame::new(1500., None).unwrap(), viewport);
            assert!(scene.open > 0. && scene.open < 1.);
            assert_eq!(scene.focus().x, viewport.center().x);
            assert!(Frame::new(tl::END, None).is_none());
        }
    }

    #[test]
    fn the_scene_is_centred_and_fits_every_window() {
        for viewport in viewports() {
            let scene = Scene::new(Frame::new(900., None).unwrap(), viewport);
            let top = scene.mark.apply(pos2(0., g::MARK_TOP));
            let bottom = scene.caption_top + g::CAPTION_HEIGHT;
            assert!(top.y >= viewport.top() && bottom <= viewport.bottom());
            assert!((top.y - viewport.top() - (viewport.bottom() - bottom)).abs() < 1.);
            assert_eq!(scene.focus().x, viewport.center().x);
            for x in [-g::MARK_WIDTH * 0.5, g::MARK_WIDTH * 0.5] {
                assert!(viewport.x_range().contains(scene.mark.apply(pos2(x, 0.)).x));
            }
        }
    }

    #[test]
    fn late_paint_does_not_extend_the_scene() {
        let start = Instant::now();
        let mut animation = Animation::default();
        animation.presented(start);
        // A second presentation does not restart the clock.
        animation.presented(start + Duration::from_millis(400));
        let at = |millis| animation.frame(start + Duration::from_millis(millis));
        assert_eq!(at(250).unwrap().millis, 250.);
        assert!(!at(1100).unwrap().shows_workspace());
        assert_eq!(at(1300).unwrap().open(), 0.);
        let last = at(tl::END as u64 - 1).unwrap();
        assert!(last.shows_workspace());
        assert_eq!(last.next_frame(), Duration::from_millis(1));
        assert!(at(tl::END as u64).is_none());
        assert!(at(5_000).is_none());
    }

    #[test]
    fn skip_runs_the_ending_at_once() {
        let start = Instant::now();
        let mut animation = Animation::default();
        animation.presented(start);
        let pressed = start + Duration::from_millis(300);
        animation.dismiss(pressed);
        // Later presses do not restart the ending.
        animation.dismiss(pressed + Duration::from_millis(100));
        let at = |millis| animation.frame(pressed + Duration::from_millis(millis));
        assert!(at(0).unwrap().shows_workspace());
        assert_eq!(at(0).unwrap().open(), 0.);
        let halfway = at(tl::DISMISS as u64 / 2).unwrap();
        assert!(halfway.open() > 0.4);
        let viewport = viewports()[0];
        let scene = Scene::new(halfway, viewport);
        assert!(scene.out < 0.5 && scene.text < 0.5);
        assert!(at(tl::DISMISS as u64 - 1).is_some());
        assert!(at(tl::DISMISS as u64).is_none());
    }

    #[test]
    fn launch_preference_and_reduced_motion_each_skip_animation() {
        let mut prefs = Preferences::default();
        assert!(enabled(&prefs));
        prefs.reduced_motion = true;
        assert!(!enabled(&prefs));
        prefs.reduced_motion = false;
        prefs.show_splash_on_launch = false;
        assert!(!enabled(&prefs));
    }

    #[test]
    fn primary_press_skips_but_motion_and_release_do_not() {
        let pointer = pos2(100.0, 100.0);
        assert!(!skip_requested(&[Event::PointerMoved(pointer)]));
        let event = |pressed| Event::PointerButton {
            pos: pointer,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        assert!(skip_requested(&[event(true)]));
        assert!(!skip_requested(&[event(false)]));
    }

    #[test]
    fn every_frame_paints_a_valid_mesh_in_both_themes() {
        for theme in [Theme::Dark, Theme::Light] {
            for millis in (0..tl::END as u32).step_by(40) {
                let frame = Frame::new(millis as f32, None).unwrap();
                let mut layers = Layers::new(1.25);
                let scene = Scene::new(frame, viewports()[0]);
                let (p, light) = (Palette::for_theme(theme), theme == Theme::Light);
                scene.draw(&mut layers, p, light);
                scene.rule(&mut layers.text, p, light);
                for mesh in layers.into_meshes() {
                    assert!(mesh.is_valid());
                    let finite =
                        |v: &egui::epaint::Vertex| v.pos.x.is_finite() && v.pos.y.is_finite();
                    assert!(mesh.vertices.iter().all(finite));
                }
            }
        }
    }
}
