use serde::Deserialize;
use skia_safe::surfaces;
use skia_safe::{
    AlphaType, Color, ColorSpace, ColorType, EncodedImageFormat, Font, FontMgr, ImageInfo, Paint,
    Rect, Surface, Typeface,
};
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Deserialize)]
struct Spec {
    width: i32,
    height: i32,
    fps: u32,
    duration_seconds: f64,
    background: String,
    font: FontSpec,
    elements: Vec<Element>,
    seek_times_seconds: Vec<f64>,
}

#[derive(Deserialize)]
struct FontSpec {
    path: String,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Element {
    Text {
        id: String,
        lines: Vec<String>,
        x: f32,
        y: f32,
        font_size: f32,
        color: String,
    },
    Rect {
        id: String,
        x: AnimatedX,
        y: f32,
        width: f32,
        height: f32,
        color: String,
        opacity: f32,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AnimatedX {
    Static(f32),
    Keyframes {
        from: f32,
        to: f32,
        start: f64,
        end: f64,
        easing: String,
    },
}

impl AnimatedX {
    fn at(&self, time: f64) -> Result<f32, Box<dyn Error>> {
        match self {
            AnimatedX::Static(value) => Ok(*value),
            AnimatedX::Keyframes {
                from,
                to,
                start,
                end,
                easing,
            } => {
                if easing != "linear" {
                    return Err(format!("unsupported easing {easing:?}").into());
                }
                let span = end - start;
                if span <= 0.0 {
                    return Err("animation end must be after start".into());
                }
                let progress = ((time - start) / span).clamp(0.0, 1.0) as f32;
                Ok(from + (to - from) * progress)
            }
        }
    }
}

struct Renderer {
    spec: Spec,
    typeface: Typeface,
    background: Color,
}

fn parse_color(hex: &str) -> Result<Color, Box<dyn Error>> {
    let hex = hex.strip_prefix('#').ok_or("color must start with '#'")?;
    if hex.len() != 6 {
        return Err(format!("expected 6 hex digits, got {hex:?}").into());
    }
    let red = u8::from_str_radix(&hex[0..2], 16)?;
    let green = u8::from_str_radix(&hex[2..4], 16)?;
    let blue = u8::from_str_radix(&hex[4..6], 16)?;
    Ok(Color::from_rgb(red, green, blue))
}

impl Renderer {
    fn load(spec: Spec) -> Result<Self, Box<dyn Error>> {
        let font_bytes = fs::read(&spec.font.path)?;
        let typeface = FontMgr::new()
            .new_from_bytes(&font_bytes, None)
            .ok_or("Skia could not load the configured font")?;
        let background = parse_color(&spec.background)?;
        let mut ids = HashSet::new();
        for element in &spec.elements {
            let id = match element {
                Element::Text { id, .. } => id,
                Element::Rect { id, .. } => id,
            };
            if !ids.insert(id.as_str()) {
                return Err(format!("duplicate element id {id:?}").into());
            }
        }
        Ok(Self {
            spec,
            typeface,
            background,
        })
    }

    fn glyph_checks(&self) -> (usize, Vec<char>) {
        let mut checked = 0;
        let mut missing = Vec::new();
        for element in &self.spec.elements {
            if let Element::Text { lines, .. } = element {
                for line in lines {
                    for ch in line.chars() {
                        if ch.is_whitespace() {
                            continue;
                        }
                        checked += 1;
                        if self.typeface.unichar_to_glyph(ch as i32) == 0 {
                            missing.push(ch);
                        }
                    }
                }
            }
        }
        (checked, missing)
    }

    fn surface(&self, time: f64) -> Result<Surface, Box<dyn Error>> {
        let mut surface = surfaces::raster_n32_premul((self.spec.width, self.spec.height))
            .ok_or("Skia could not create the raster surface")?;
        let canvas = surface.canvas();
        canvas.clear(self.background);

        for element in &self.spec.elements {
            match element {
                Element::Text {
                    id: _,
                    lines,
                    x,
                    y,
                    font_size,
                    color,
                } => {
                    let font = Font::from_typeface(self.typeface.clone(), *font_size);
                    let mut paint = Paint::default();
                    paint.set_anti_alias(true);
                    paint.set_color(parse_color(color)?);
                    for (line_index, line) in lines.iter().enumerate() {
                        let line_height = *font_size * 1.25;
                        let baseline = *y + *font_size + line_index as f32 * line_height;
                        canvas.draw_str(line, (*x, baseline), &font, &paint);
                    }
                }
                Element::Rect {
                    id: _,
                    x,
                    y,
                    width,
                    height,
                    color,
                    opacity,
                } => {
                    let color = parse_color(color)?;
                    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                    let mut paint = Paint::default();
                    paint.set_anti_alias(true);
                    paint.set_color(Color::from_argb(alpha, color.r(), color.g(), color.b()));
                    canvas.draw_rect(Rect::from_xywh(x.at(time)?, *y, *width, *height), &paint);
                }
            }
        }
        Ok(surface)
    }

    fn rgba(&self, time: f64) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut surface = self.surface(time)?;
        let width = usize::try_from(self.spec.width)?;
        let height = usize::try_from(self.spec.height)?;
        let row_bytes = width * 4;
        let info = ImageInfo::new(
            (self.spec.width, self.spec.height),
            ColorType::RGBA8888,
            AlphaType::Unpremul,
            None::<ColorSpace>,
        );
        let mut pixels = vec![0_u8; row_bytes * height];
        if !surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)) {
            return Err("Skia could not read back the rendered pixels".into());
        }
        Ok(pixels)
    }

    fn png(&self, time: f64) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut surface = self.surface(time)?;
        let image = surface.image_snapshot();
        let data = image
            .encode(
                None::<&mut skia_safe::gpu::DirectContext>,
                EncodedImageFormat::PNG,
                100,
            )
            .ok_or("Skia PNG encoding failed")?;
        Ok(data.as_bytes().to_vec())
    }

    fn overlay_expectation(&self) -> Result<[u8; 3], Box<dyn Error>> {
        for element in &self.spec.elements {
            if let Element::Rect {
                id, opacity, color, ..
            } = element
            {
                if id == "overlay" {
                    let overlay = parse_color(color)?;
                    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                    let background = self.background;
                    let blend = |foreground: u8, background: u8| {
                        let foreground = f64::from(foreground) * f64::from(alpha) / 255.0;
                        let background = f64::from(background) * (1.0 - f64::from(alpha) / 255.0);
                        (foreground + background).round() as u8
                    };
                    return Ok([
                        blend(overlay.r(), background.r()),
                        blend(overlay.g(), background.g()),
                        blend(overlay.b(), background.b()),
                    ]);
                }
            }
        }
        Err("overlay element not found".into())
    }
}

fn pixel_at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let offset = (y * width + x) * 4;
    [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
}

fn max_channel_difference(actual: [u8; 3], expected: [u8; 3]) -> i16 {
    (0..3)
        .map(|channel| (i16::from(actual[channel]) - i16::from(expected[channel])).abs())
        .max()
        .unwrap_or(0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let spec_path = manifest_dir.join("..").join("render-spec-spike.json");
    let spec: Spec = serde_json::from_slice(&fs::read(&spec_path)?)?;
    let renderer = Renderer::load(spec)?;

    let (glyph_checked, missing) = renderer.glyph_checks();
    if !missing.is_empty() {
        return Err(format!(
            "font {} is missing glyphs for: {missing:?}",
            renderer.spec.font.path
        )
        .into());
    }

    let fps = renderer.spec.fps;
    let frame_count = (renderer.spec.duration_seconds * f64::from(fps)).round() as usize;
    let start = Instant::now();
    let mut sequential = Vec::with_capacity(frame_count);
    for index in 0..frame_count {
        sequential.push(renderer.rgba(index as f64 / f64::from(fps))?);
    }
    let sequential_ms = start.elapsed().as_secs_f64() * 1000.0;

    let width = usize::try_from(renderer.spec.width)?;
    let background_pixel = pixel_at(&sequential[0], width, 0, 0);
    let overlay_pixel = pixel_at(&sequential[0], width, 500, 50);
    let overlay_expected = renderer.overlay_expectation()?;
    let overlay_error = max_channel_difference(overlay_pixel, overlay_expected);
    let mover_at_half = pixel_at(&sequential[frame_count / 4], width, 210, 240);

    let mut seek_results = Vec::new();
    for time in &renderer.spec.seek_times_seconds {
        let frame_index = (time * f64::from(fps)).round() as usize;
        let frame_index = frame_index.min(frame_count - 1);
        let frame = renderer.rgba(*time)?;
        if frame != sequential[frame_index] {
            return Err(format!(
                "random seek at {time}s did not match sequential frame {frame_index}"
            )
            .into());
        }
        seek_results.push((*time, frame_index));
    }

    let output_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("out"));
    let frames_dir = output_dir.join("frames");
    fs::create_dir_all(&frames_dir)?;
    for (index, _) in sequential.iter().enumerate() {
        let png = renderer.png(index as f64 / f64::from(fps))?;
        fs::write(frames_dir.join(format!("frame_{index:04}.png")), png)?;
    }

    println!("spec: {}", spec_path.display());
    println!("adapter: skia-safe 0.159.0, CPU raster (N32 premul), no GPU device");
    println!("glyphs: checked={glyph_checked}, missing={missing:?}");
    println!(
        "frames: count={frame_count}, sequential_render_ms={sequential_ms:.3}, average_ms={:.3}",
        sequential_ms / frame_count as f64
    );
    println!(
        "background_pixel={background_pixel:?}, overlay_pixel={overlay_pixel:?}, overlay_expected={:?}, overlay_channel_error={overlay_error}",
        overlay_expected
    );
    println!("mover_pixel_at_0.5s_center={mover_at_half:?}");
    println!("seek: {:?}, equality_with_sequential=true", seek_results);
    println!("png_frames: {} -> {}", frame_count, frames_dir.display());
    Ok(())
}
