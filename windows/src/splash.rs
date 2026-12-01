use crate::appearance;
use egui::{
    Align2, Color32, Context, Event, FontId, Id, Key, LayerId, Order, PointerButton, Rect, Stroke,
    TextureHandle, TextureOptions, pos2, vec2,
};
use std::time::{Duration, Instant};
use wifi_map::{i18n::Text, preferences::Preferences};

const DURATION: Duration = Duration::from_millis(1320);
const HANDOFF: f32 = 0.79;
const FRAME_INTERVAL: Duration = Duration::from_millis(32);
const INK: Color32 = Color32::from_rgb(12, 22, 38);
const PAPER: Color32 = Color32::from_rgb(240, 246, 254);
const BLUE: Color32 = Color32::from_rgb(148, 212, 243);
const AMBER: Color32 = Color32::from_rgb(242, 195, 142);
const UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

pub struct Animation {
    pub art: TextureHandle,
    start: Option<Instant>,
}

impl Animation {
    pub fn new(art: TextureHandle) -> Self {
        Self { art, start: None }
    }

    pub fn frame(&mut self, now: Instant) -> Option<Frame> {
        let start = *self.start.get_or_insert(now);
        Frame::from_elapsed(now.saturating_duration_since(start))
    }
}

pub fn enabled(prefs: &Preferences) -> bool {
    prefs.show_splash_on_launch && !prefs.reduced_motion
}

pub fn load_art(ctx: &Context) -> image::ImageResult<TextureHandle> {
    let art = image::load_from_memory(include_bytes!("../assets/splash-plan.jpg"))?.into_rgb8();
    let size = [art.width() as usize, art.height() as usize];
    Ok(ctx.load_texture(
        "Launch floor plan",
        egui::ColorImage::from_rgb(size, art.as_raw()),
        TextureOptions::LINEAR,
    ))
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

#[derive(Clone, Copy)]
pub struct Frame {
    elapsed: Duration,
}

impl Frame {
    pub fn from_elapsed(elapsed: Duration) -> Option<Self> {
        (elapsed < DURATION).then_some(Self { elapsed })
    }

    fn progress(self) -> f32 {
        self.elapsed.as_secs_f32() / DURATION.as_secs_f32()
    }

    pub fn shows_workspace(self) -> bool {
        self.progress() >= HANDOFF
    }

    pub fn next_frame(self) -> Duration {
        FRAME_INTERVAL.min(DURATION - self.elapsed)
    }
}

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn paint(ctx: &Context, art: &TextureHandle, text: Text, frame: Frame) {
    let t = frame.progress();
    let viewport = ctx.viewport_rect();
    let wipe = smooth((t - HANDOFF) / (1.0 - HANDOFF));
    let edge = viewport.left() + wipe * viewport.width();
    let clip = Rect::from_min_max(pos2(edge, viewport.top()), viewport.max);
    let painter = ctx
        .layer_painter(LayerId::new(Order::Foreground, Id::new("launch-scene")))
        .with_clip_rect(clip);
    painter.rect_filled(viewport, 0.0, INK);

    let width = (viewport.width() - 64.0).clamp(1.0, 1160.0);
    let scale = (width / 1120.0).min((viewport.height() - 32.0).max(1.0) / 510.0);
    let center = viewport.center() + vec2(120.0 * wipe * scale, 0.0);
    let enter = smooth(t / 0.49);
    let art_center = center + vec2((190.0 + 29.0 * (1.0 - enter)) * scale, 0.0);
    let art_width = (720.0 + 30.0 * enter) * scale;
    let plan = Rect::from_center_size(art_center, vec2(art_width, art_width * (2.0 / 3.0)));
    painter.image(art.id(), plan, UV, Color32::WHITE);

    let point = |x: f32, y: f32| {
        pos2(
            plan.left() + plan.width() * x,
            plan.top() + plan.height() * y,
        )
    };
    let router = point(0.522, 0.547);
    let survey = [
        point(0.322, 0.374),
        point(0.655, 0.367),
        point(0.712, 0.638),
        point(0.321, 0.661),
        point(0.505, 0.719),
    ];
    for (index, location) in survey.into_iter().enumerate() {
        let strength = smooth((t - 0.23 - index as f32 * 0.055) / 0.14);
        let end = router.lerp(location, strength);
        if strength > 0.0 {
            painter.line_segment(
                [router, end],
                Stroke::new(1.25_f32 * scale, BLUE.gamma_multiply(0.27 * strength)),
            );
            painter.circle_stroke(
                location,
                8.0 * scale,
                Stroke::new(1.0_f32 * scale, BLUE.gamma_multiply(0.60 * strength)),
            );
            painter.circle_filled(location, 3.8 * scale, PAPER.gamma_multiply(strength));
        }
    }
    for index in 0..3 {
        let wave = ((t - index as f32 * 0.117) / 0.48).clamp(0.0, 1.0);
        if (0.0..1.0).contains(&wave) {
            let radius = plan.height() * (0.045 + 0.33 * smooth(wave));
            let strength = smooth(wave * 6.0) * (1.0 - wave);
            painter.circle_stroke(
                router,
                radius,
                Stroke::new(2.0_f32 * scale, BLUE.gamma_multiply(strength)),
            );
        }
    }
    painter.circle_filled(
        router,
        12.0 * scale,
        AMBER.gamma_multiply(0.20 + 0.19 * enter),
    );
    painter.circle_filled(router, 5.2 * scale, AMBER);

    let brand = center + vec2(-490.0 * scale, -111.0 * scale);
    if let Some(logo) = appearance::logo_texture(ctx) {
        painter.image(
            logo.id(),
            Rect::from_min_size(brand, vec2(61.0, 61.0) * scale),
            UV,
            Color32::WHITE,
        );
    }
    painter.text(
        brand + vec2(0.0, 76.0) * scale,
        Align2::LEFT_TOP,
        "WifiMap",
        FontId::proportional(69.0 * scale),
        PAPER,
    );
    painter.text(
        brand + vec2(1.0, 159.0) * scale,
        Align2::LEFT_TOP,
        text.get("tagline"),
        FontId::proportional(18.0 * scale),
        BLUE,
    );
    let bar = brand + vec2(1.0, 212.0) * scale;
    painter.line_segment(
        [bar, bar + vec2(123.0 * scale, 0.0)],
        Stroke::new(1.0_f32 * scale, BLUE.gamma_multiply(0.26)),
    );
    painter.line_segment(
        [bar, bar + vec2(123.0 * scale * t, 0.0)],
        Stroke::new(2.0_f32 * scale, AMBER),
    );
    painter.text(
        viewport.right_bottom() - vec2(33.0, 25.0),
        Align2::RIGHT_BOTTOM,
        text.get("splash_skip"),
        FontId::proportional(15.0),
        PAPER.gamma_multiply(0.83),
    );
    if wipe > 0.0 {
        painter.line_segment(
            [
                pos2(edge + 1.0, viewport.top()),
                pos2(edge + 1.0, viewport.bottom()),
            ],
            Stroke::new(2.0_f32, BLUE),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_and_handoff_have_a_finite_deadline() {
        let origin = Instant::now();
        let ctx = Context::default();
        let mut animation = Animation::new(load_art(&ctx).unwrap());
        assert!(!animation.frame(origin).unwrap().shows_workspace());
        assert!(
            !animation
                .frame(origin + Duration::from_millis(650))
                .unwrap()
                .shows_workspace()
        );
        let last = animation
            .frame(origin + DURATION - Duration::from_millis(1))
            .unwrap();
        assert!(last.shows_workspace());
        assert_eq!(last.next_frame(), Duration::from_millis(1));
        assert!(animation.frame(origin + DURATION).is_none());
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
}
