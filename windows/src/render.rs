use crate::{app::WifiApp, appearance, workers::EventSink};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{path::Path, sync::mpsc};
use wifi_map::preferences::{Preferences, Theme};

pub struct Bitmap {
    renderer: EguiSoftwareRender,
    pub pixels: Vec<u32>,
    pub size: [u32; 2],
}

impl Default for Bitmap {
    fn default() -> Self {
        Self {
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            pixels: Vec::new(),
            size: [0; 2],
        }
    }
}

impl Bitmap {
    pub fn resize(&mut self, size: [u32; 2]) {
        self.size = size;
        self.pixels.resize(size[0] as usize * size[1] as usize, 0);
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        shapes: Vec<egui::epaint::ClippedShape>,
        textures: &egui::TexturesDelta,
        scale: f32,
    ) {
        let jobs = ctx.tessellate(shapes, scale);
        self.renderer.render(
            &mut BufferMutRef::new(
                bytemuck::cast_slice_mut(&mut self.pixels),
                self.size[0] as usize,
                self.size[1] as usize,
            ),
            &jobs,
            textures,
            scale,
        );
    }

    fn save(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let rgb: Vec<u8> = self
            .pixels
            .iter()
            .flat_map(|pixel| {
                let [b, g, r, _] = pixel.to_le_bytes();
                [r, g, b]
            })
            .collect();
        let mut png = Vec::new();
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut png).write_image(
            &rgb,
            self.size[0],
            self.size[1],
            image::ExtendedColorType::Rgb8,
        )?;
        wifi_map::persistence::atomic_write(path, &png)?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub enum Screen {
    Workspace,
    Settings,
    Splash,
}

impl Screen {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "workspace" => Some(Self::Workspace),
            "settings" => Some(Self::Settings),
            "splash" => Some(Self::Splash),
            _ => None,
        }
    }
}

pub fn capture(path: &Path, screen: Screen) -> Result<(), Box<dyn std::error::Error>> {
    let ctx = egui::Context::default();
    appearance::apply_style(&ctx, Theme::Light, true);
    appearance::load_logo(&ctx, &appearance::icon()?);
    let (sender, receiver) = mpsc::channel();
    let sink = EventSink::new(sender, || {});
    let mut app = WifiApp::with_preferences(
        ctx.clone(),
        receiver,
        sink,
        None,
        Preferences {
            reduced_motion: true,
            check_updates_on_startup: false,
            ..Preferences::default()
        },
        path.with_extension("unused"),
        None,
    );
    app.settings = matches!(screen, Screen::Settings);
    let mut bitmap = Bitmap::default();
    bitmap.resize([1280, 860]);
    // Let egui settle the auto-sized settings window without creating a native window.
    for pass in 0..3 {
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 860.0),
                )),
                time: Some(f64::from(pass) / 60.0),
                ..Default::default()
            },
            |ctx| match screen {
                Screen::Splash => appearance::splash(ctx, Theme::Light, app.text().get("working")),
                _ => app.ui(ctx),
            },
        );
        bitmap.draw(
            &ctx,
            output.shapes,
            &output.textures_delta,
            output.pixels_per_point,
        );
    }
    bitmap.save(path)
}
