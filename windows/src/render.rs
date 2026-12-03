use crate::{app::WifiApp, appearance, splash, workers::EventSink};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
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
        save_pixels(path, self.size, &self.pixels)
    }
}

fn save_pixels(
    path: &Path,
    size: [u32; 2],
    pixels: &[u32],
) -> Result<(), Box<dyn std::error::Error>> {
    let rgb: Vec<u8> = pixels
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
        size[0],
        size[1],
        image::ExtendedColorType::Rgb8,
    )?;
    wifi_map::persistence::atomic_write(path, &png)?;
    Ok(())
}

pub struct LaunchRecording {
    directory: PathBuf,
    frames: Vec<(Instant, Vec<u32>)>,
    source_size: [u32; 2],
    dimensions: [u32; 2],
    finished: bool,
    error: Option<&'static str>,
}

impl LaunchRecording {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            frames: Vec::new(),
            source_size: [0; 2],
            dimensions: [0; 2],
            finished: false,
            error: None,
        }
    }

    pub fn presented(&mut self, time: Instant, bitmap: &Bitmap, splash_visible: bool) {
        if self.finished || self.error.is_some() {
            return;
        }
        if self.frames.is_empty() {
            self.source_size = bitmap.size;
            // Record up to the application's normal logical size. Higher DPI
            // does not change the composition or timing of the sampled frame.
            let [width, height] = bitmap.size;
            let max_ratio = (width as f64 / 1280.0).max(height as f64 / 860.0).max(1.0);
            self.dimensions = bitmap
                .size
                .map(|axis| (axis as f64 / max_ratio).round().max(1.0) as u32);
        }
        if self.source_size != bitmap.size {
            self.error = Some("The window changed size during the launch recording");
            return;
        }
        let [width, height] = self.dimensions.map(|value| value as usize);
        let memory = (self.frames.len() + 1) * width * height * size_of::<u32>();
        if memory > 384 * 1024 * 1024 {
            self.error = Some("Launch recording exceeded its frame buffer");
            return;
        }
        let pixels = if self.dimensions == bitmap.size {
            bitmap.pixels.clone()
        } else {
            let [source_width, source_height] = bitmap.size.map(|value| value as usize);
            let columns: Vec<_> = (0..width).map(|x| x * source_width / width).collect();
            let mut scaled = Vec::with_capacity(width * height);
            for y in 0..height {
                let row = y * source_height / height * source_width;
                scaled.extend(columns.iter().map(|x| bitmap.pixels[row + x]));
            }
            scaled
        };
        self.frames.push((time, pixels));
        self.finished = !splash_visible;
    }

    pub fn save(self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(error) = self.error {
            return Err(error.into());
        }
        if !self.finished || self.frames.len() < 2 {
            return Err(
                "Launch recording requires an enabled splash and a completed handoff".into(),
            );
        }
        fs::create_dir(&self.directory)?;
        let first = self.frames[0].0;
        let mut manifest = String::new();
        use std::fmt::Write as _;
        for (index, (presented, pixels)) in self.frames.iter().enumerate() {
            let name = format!("{index:03}.png");
            save_pixels(&self.directory.join(&name), self.dimensions, pixels)?;
            writeln!(manifest, "{name}\t{}", (*presented - first).as_micros())?;
        }
        wifi_map::persistence::atomic_write(
            &self.directory.join("timestamps.tsv"),
            manifest.as_bytes(),
        )?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub enum Screen {
    Workspace,
    Settings,
    Splash(Duration),
}

impl Screen {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "workspace" => Some(Self::Workspace),
            "settings" => Some(Self::Settings),
            "splash" => Some(Self::Splash(Duration::ZERO)),
            "splash-reveal" => Some(Self::Splash(Duration::from_millis(1250))),
            "splash-handoff" => Some(Self::Splash(Duration::from_millis(1760))),
            _ => None,
        }
    }
}

pub fn capture(
    path: &Path,
    screen: Screen,
    theme: Theme,
) -> Result<(), Box<dyn std::error::Error>> {
    let ctx = egui::Context::default();
    appearance::apply_style(&ctx, theme, true);
    appearance::load_logo(&ctx, &appearance::icon()?);
    let scene = match screen {
        Screen::Splash(elapsed) => Some((
            splash::load_art(&ctx)?,
            splash::Frame::from_elapsed(elapsed)
                .ok_or("Splash capture phase exceeds its duration")?,
        )),
        _ => None,
    };
    let (sender, receiver) = mpsc::channel();
    let sink = EventSink::new(sender, || {});
    let mut app = WifiApp::with_preferences(
        ctx.clone(),
        receiver,
        sink,
        None,
        Preferences {
            theme,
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
            |ctx| {
                if scene
                    .as_ref()
                    .is_none_or(|(_, frame)| frame.shows_workspace())
                {
                    app.ui(ctx);
                }
                if let Some((art, frame)) = &scene {
                    splash::paint(ctx, art, app.text(), *frame);
                }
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
