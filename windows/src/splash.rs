use egui::{
    Align2, Color32, Context, Event, FontId, Id, Key, LayerId, Order, PointerButton, Rect, Stroke,
    TextureHandle, TextureOptions, pos2, vec2,
};
use std::time::{Duration, Instant};
use wifi_map::{i18n::Text, preferences::Preferences};

const DURATION: Duration = Duration::from_millis(1920);
const HANDOFF: f32 = 0.82;
const FRAME_INTERVAL: Duration = Duration::from_millis(32);
const INK: Color32 = Color32::from_rgb(16, 27, 39);
const PAPER: Color32 = Color32::from_rgb(240, 246, 254);
const BLUE: Color32 = Color32::from_rgb(148, 212, 243);
const AMBER: Color32 = Color32::from_rgb(242, 195, 142);
const UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
const ROUTE: [(f32, f32, f32); 9] = [
    (0.430, 0.850, 0.12),
    (0.357, 0.560, 0.27),
    (0.395, 0.469, 0.34),
    (0.552, 0.469, 0.41),
    (0.552, 0.314, 0.49),
    (0.552, 0.470, 0.56),
    (0.747, 0.470, 0.66),
    (0.756, 0.728, 0.75),
    (0.872, 0.743, 0.80),
];

pub struct Animation {
    pub art: TextureHandle,
    start: Option<Instant>,
}

impl Animation {
    pub fn new(art: TextureHandle) -> Self {
        Self { art, start: None }
    }

    pub fn frame(&self, now: Instant) -> Option<Frame> {
        Frame::from_elapsed(
            self.start
                .map_or(Duration::ZERO, |start| now.saturating_duration_since(start)),
        )
    }

    pub fn presented(&mut self, now: Instant) {
        self.start.get_or_insert(now);
    }
}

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

pub fn load_art(ctx: &Context) -> image::ImageResult<TextureHandle> {
    let art =
        image::load_from_memory(include_bytes!("../../shared/splash/survey-plan.jpg"))?.into_rgb8();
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
    let style = ctx.style();
    let visuals = &style.visuals;
    let wipe = smooth((t - HANDOFF) / (1.0 - HANDOFF));
    let edge = viewport.left() + wipe * viewport.width();
    let clip = Rect::from_min_max(pos2(edge, viewport.top()), viewport.max);
    let painter = ctx
        .layer_painter(LayerId::new(Order::Foreground, Id::new("launch-scene")))
        .with_clip_rect(clip);
    painter.rect_filled(viewport, 0.0, visuals.panel_fill);

    let width = (viewport.width() - 64.0).clamp(1.0, 1160.0);
    let scale = (width / 1120.0).min((viewport.height() - 32.0).max(1.0) / 510.0);
    let center = viewport.center() + vec2(84.0 * wipe * scale, 0.0);
    let enter = smooth(t / 0.43);
    let art_center = center + vec2((168.0 + 30.0 * (1.0 - enter)) * scale, 0.0);
    let art_width = (755.0 + 61.0 * enter) * scale;
    let plan = Rect::from_center_size(art_center, vec2(art_width, art_width * (2.0 / 3.0)));
    let point = |x: f32, y: f32| {
        pos2(
            plan.left() + plan.width() * x,
            plan.top() + plan.height() * y,
        )
    };
    painter.image(art.id(), plan, UV, Color32::from_gray(172));
    for (bounds, time, tint) in [
        (
            [0.052, 0.538, 0.474, 0.941],
            0.12,
            Color32::from_rgb(247, 185, 113),
        ),
        (
            [0.266, 0.060, 0.624, 0.386],
            0.39,
            Color32::from_rgb(111, 209, 195),
        ),
        (
            [0.716, 0.376, 0.949, 0.803],
            0.60,
            Color32::from_rgb(140, 191, 246),
        ),
    ] {
        let [left, top, right, bottom] = bounds;
        let reveal = smooth((t - time) / 0.17);
        if reveal > 0.0 {
            let front = egui::lerp(left..=right, reveal);
            let band = Rect::from_min_max(point(left, top), point(front, bottom));
            painter.rect_filled(band, 0.0, tint.gamma_multiply(0.46));
            let strength = (1.0 - reveal) * 0.85;
            painter.line_segment(
                [point(front, top), point(front, bottom)],
                Stroke::new(2.4 * scale, tint.gamma_multiply(strength)),
            );
        }
    }
    let map = painter.with_clip_rect(plan);
    let (x, y, _) = ROUTE[0];
    let router = point(x, y);
    for index in 0..3 {
        let wave = ((t + 0.025 - index as f32 * 0.13) / 0.56).clamp(0.0, 1.0);
        if (0.0..1.0).contains(&wave) {
            let radius = plan.width() * (0.055 + 0.64 * wave);
            let strength = smooth(wave * 11.0) * (1.0 - wave).sqrt();
            map.circle_stroke(
                router,
                radius,
                Stroke::new(9.0 * scale, BLUE.gamma_multiply(0.19 * strength)),
            );
            map.circle_stroke(
                router,
                radius,
                Stroke::new(3.1 * scale, BLUE.gamma_multiply(strength)),
            );
        }
    }
    let mut probe = router;
    for segment in ROUTE.windows(2) {
        let (x, y, start) = segment[0];
        let (end_x, end_y, end) = segment[1];
        if t < start {
            break;
        }
        let from = point(x, y);
        probe = from.lerp(point(end_x, end_y), smooth((t - start) / (end - start)));
        map.line_segment(
            [from, probe],
            Stroke::new(8.0 * scale, INK.gamma_multiply(0.78)),
        );
        map.line_segment([from, probe], Stroke::new(3.2 * scale, PAPER));
    }
    for index in [0, 1, 4, 8] {
        let (x, y, time) = ROUTE[index];
        if index == 0 || t >= time {
            let location = point(x, y);
            map.circle_filled(location, 8.0 * scale, INK);
            map.circle_stroke(location, 8.0 * scale, Stroke::new(2.4 * scale, AMBER));
            map.circle_filled(location, 3.7 * scale, AMBER);
        }
    }
    let halo = if t < 0.80 {
        0.32
    } else {
        0.32 + 0.24 * (1.0 - wipe)
    };
    map.circle_filled(probe, 20.0 * scale, BLUE.gamma_multiply(halo));
    map.circle_filled(probe, 8.0 * scale, INK);
    map.circle_stroke(probe, 8.0 * scale, Stroke::new(3.0 * scale, PAPER));

    let brand = center + vec2(-500.0 * scale, -57.0 * scale);
    painter.text(
        brand,
        Align2::LEFT_TOP,
        "WifiMap",
        FontId::proportional(61.0 * scale),
        visuals.text_color(),
    );
    painter.text(
        brand + vec2(1.0, 78.0) * scale,
        Align2::LEFT_TOP,
        text.get("tagline"),
        FontId::proportional(18.0 * scale),
        visuals.hyperlink_color,
    );
    painter.text(
        viewport.right_bottom() - vec2(33.0, 25.0),
        Align2::RIGHT_BOTTOM,
        text.get("splash_skip"),
        FontId::proportional(15.0),
        visuals.weak_text_color(),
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
                .frame(origin + DURATION)
                .unwrap()
                .shows_workspace()
        );
        animation.presented(origin);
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
