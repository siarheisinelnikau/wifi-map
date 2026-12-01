use egui::{Color32, FontId, Stroke, vec2};
use wifi_map::preferences::Theme;

pub const PRIMARY_FILL: Color32 = Color32::from_rgb(53, 105, 121);

pub fn icon() -> image::ImageResult<image::RgbaImage> {
    image::load_from_memory(include_bytes!("../assets/icon.png"))
        .map(image::DynamicImage::into_rgba8)
}

fn logo_id() -> egui::Id {
    egui::Id::new("wifimap-logo")
}

pub fn load_logo(ctx: &egui::Context, icon: &image::RgbaImage) {
    let size = [icon.width() as usize, icon.height() as usize];
    let logo = ctx.load_texture(
        "WifiMap logo",
        egui::ColorImage::from_rgba_unmultiplied(size, icon.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(logo_id(), logo));
}

pub fn logo(ui: &mut egui::Ui, size: f32) {
    if let Some(logo) = ui
        .ctx()
        .data(|data| data.get_temp::<egui::TextureHandle>(logo_id()))
    {
        ui.image((logo.id(), egui::Vec2::splat(size)));
    }
}

pub fn splash(ctx: &egui::Context, theme: Theme, message: &str) {
    let p = Palette::for_theme(theme);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.background))
        .show(ctx, |ui| {
            ui.add_space((ui.available_height() - 172.0).max(0.0) / 2.0);
            ui.vertical_centered(|ui| {
                logo(ui, 88.0);
                ui.add_space(8.0);
                ui.heading("WifiMap");
                ui.colored_label(p.muted, message);
            });
        });
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub selected: Color32,
}
impl Palette {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self {
                background: Color32::from_rgb(239, 244, 245),
                surface: Color32::from_rgb(250, 252, 252),
                text: Color32::from_rgb(25, 48, 62),
                muted: Color32::from_rgb(79, 102, 113),
                border: Color32::from_rgb(207, 220, 223),
                accent: PRIMARY_FILL,
                selected: Color32::from_rgb(220, 236, 242),
            },
            Theme::Dark => Self {
                background: Color32::from_rgb(16, 28, 37),
                surface: Color32::from_rgb(24, 40, 50),
                text: Color32::from_rgb(230, 240, 240),
                muted: Color32::from_rgb(161, 183, 192),
                border: Color32::from_rgb(59, 80, 91),
                accent: Color32::from_rgb(130, 185, 206),
                selected: Color32::from_rgb(40, 73, 89),
            },
        }
    }
}
pub fn apply_style(ctx: &egui::Context, theme: Theme, reduced_motion: bool) {
    let p = Palette::for_theme(theme);
    let mut style = (*ctx.style()).clone();
    style.visuals = if theme == Theme::Dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    style.visuals.panel_fill = p.surface;
    style.visuals.window_fill = p.surface;
    style.visuals.extreme_bg_color = p.background;
    style.visuals.faint_bg_color = p.background;
    style.visuals.override_text_color = Some(p.text);
    style.visuals.weak_text_color = Some(p.muted);
    style.visuals.text_cursor.blink = false;
    style.visuals.selection.bg_fill = p.selected;
    style.visuals.selection.stroke = Stroke::new(1.5_f32, p.accent);
    style.visuals.widgets.inactive.bg_fill = p.background;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    style.visuals.widgets.hovered.bg_fill = p.selected;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, p.accent);
    style.visuals.widgets.active.bg_fill = p.selected;
    style.visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, p.accent);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(7);
    style.visuals.window_corner_radius = egui::CornerRadius::same(12);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(8);
    style.spacing.item_spacing = vec2(8.0, 9.0);
    style.spacing.button_padding = vec2(12.0, 8.0);
    style.spacing.interact_size = vec2(32.0, 32.0);
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::proportional(24.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(15.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, FontId::monospace(13.0));
    style.animation_time = if reduced_motion { 0.0 } else { 0.14 };
    ctx.set_style(style);
}
