use serde::Deserialize;
use skia_safe::surfaces;
use skia_safe::{
    AlphaType, Canvas, Color, ColorSpace, ColorType, EncodedImageFormat, Font, FontMgr, ImageInfo,
    Paint, Rect, Surface, Typeface,
};
use std::collections::{HashMap, HashSet};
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
    #[serde(default)]
    fallbacks: Vec<String>,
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
        #[serde(default)]
        max_width: Option<f32>,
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
    typefaces: Vec<Typeface>,
    background: Color,
}

fn parse_color(hex: &str) -> Result<Color, Box<dyn Error>> {
    let hex = hex.strip_prefix('#').ok_or("color must start with '#'")?;
    if hex.len() != 6 && hex.len() != 8 {
        return Err(format!("expected 6 or 8 hex digits, got {hex:?}").into());
    }
    let red = u8::from_str_radix(&hex[0..2], 16)?;
    let green = u8::from_str_radix(&hex[2..4], 16)?;
    let blue = u8::from_str_radix(&hex[4..6], 16)?;
    let alpha = if hex.len() == 8 {
        u8::from_str_radix(&hex[6..8], 16)?
    } else {
        255
    };
    Ok(Color::from_argb(alpha, red, green, blue))
}

fn text_atoms(line: &str) -> Vec<String> {
    let mut atoms = Vec::new();
    let mut word = String::new();
    for ch in line.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '\'' {
            word.push(ch);
        } else {
            if !word.is_empty() {
                atoms.push(std::mem::take(&mut word));
            }
            atoms.push(ch.to_string());
        }
    }
    if !word.is_empty() {
        atoms.push(word);
    }
    atoms
}

fn may_not_start_line(ch: char) -> bool {
    "、。，．・：；！？）］｝〕〉》」』】〙〛…—ー".contains(ch)
}

impl Renderer {
    fn load(spec: Spec) -> Result<Self, Box<dyn Error>> {
        let mut font_paths = Vec::with_capacity(1 + spec.font.fallbacks.len());
        font_paths.push(spec.font.path.clone());
        font_paths.extend(spec.font.fallbacks.iter().cloned());
        let mut typefaces = Vec::with_capacity(font_paths.len());
        for path in font_paths {
            let font_bytes = fs::read(&path)?;
            let typeface = FontMgr::new()
                .new_from_bytes(&font_bytes, None)
                .ok_or_else(|| format!("Skia could not load the configured font {path}"))?;
            typefaces.push(typeface);
        }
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
            typefaces,
            background,
        })
    }

    fn glyph_font_index(&self, ch: char) -> Option<usize> {
        self.typefaces
            .iter()
            .position(|typeface| typeface.unichar_to_glyph(ch as i32) != 0)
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
                        if self.glyph_font_index(ch).is_none() {
                            missing.push(ch);
                        }
                    }
                }
            }
        }
        (checked, missing)
    }

    fn draw_text(
        &self,
        canvas: &Canvas,
        lines: &[String],
        origin: (f32, f32),
        font_size: f32,
        color: &str,
        max_width: Option<f32>,
    ) -> Result<(), Box<dyn Error>> {
        let (x, y) = origin;
        let fonts = self
            .typefaces
            .iter()
            .map(|typeface| Font::from_typeface(typeface.clone(), font_size))
            .collect::<Vec<_>>();
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(parse_color(color)?);
        let line_height = font_size * 1.25;
        let mut baseline = y + font_size;

        for line in lines {
            let primary_has_all_glyphs = line
                .chars()
                .all(|ch| self.typefaces[0].unichar_to_glyph(ch as i32) != 0);
            if max_width.is_none() && primary_has_all_glyphs {
                canvas.draw_str(line, (x, baseline), &fonts[0], &paint);
                baseline += line_height;
                continue;
            }

            let wrapped = self.wrap_line(line, &fonts, &paint, max_width);
            for wrapped_line in wrapped {
                self.draw_fallback_line(canvas, &wrapped_line, x, baseline, &fonts, &paint);
                baseline += line_height;
            }
        }
        Ok(())
    }

    fn wrap_line(
        &self,
        line: &str,
        fonts: &[Font],
        paint: &Paint,
        max_width: Option<f32>,
    ) -> Vec<String> {
        let Some(max_width) = max_width else {
            return vec![line.to_owned()];
        };
        let mut wrapped = Vec::new();
        let mut current = String::new();
        let mut current_width = 0.0_f32;

        for atom in text_atoms(line) {
            let atom_width = self.atom_width(&atom, fonts, paint);
            let atom_starts_with_forbidden_punctuation =
                atom.chars().next().is_some_and(may_not_start_line);
            if !current.is_empty()
                && current_width + atom_width > max_width
                && !atom_starts_with_forbidden_punctuation
            {
                wrapped.push(current.trim_end().to_owned());
                current.clear();
                current_width = 0.0;
                if atom.chars().all(char::is_whitespace) {
                    continue;
                }
            }
            if current.is_empty() && atom.chars().all(char::is_whitespace) {
                continue;
            }
            current.push_str(&atom);
            current_width += atom_width;
        }
        if !current.is_empty() || wrapped.is_empty() {
            wrapped.push(current.trim_end().to_owned());
        }
        wrapped
    }

    fn atom_width(&self, atom: &str, fonts: &[Font], paint: &Paint) -> f32 {
        atom.chars()
            .map(|ch| {
                let index = self.glyph_font_index(ch).unwrap_or(0);
                fonts[index].measure_str(ch.to_string(), Some(paint)).0
            })
            .sum()
    }

    fn draw_fallback_line(
        &self,
        canvas: &Canvas,
        line: &str,
        x: f32,
        baseline: f32,
        fonts: &[Font],
        paint: &Paint,
    ) {
        let mut pen = x;
        for ch in line.chars() {
            let index = self.glyph_font_index(ch).unwrap_or(0);
            let font = &fonts[index];
            canvas.draw_str(ch.to_string(), (pen, baseline), font, paint);
            pen += font.measure_str(ch.to_string(), Some(paint)).0;
        }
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
                    max_width,
                } => {
                    self.draw_text(canvas, lines, (*x, *y), *font_size, color, *max_width)?;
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
                    let alpha = (f32::from(color.a()) * opacity.clamp(0.0, 1.0)).round() as u8;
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

    fn rect_center(&self, id: &str, time: f64) -> Result<Option<(usize, usize)>, Box<dyn Error>> {
        for element in &self.spec.elements {
            if let Element::Rect {
                id: rect_id,
                x,
                y,
                width,
                height,
                ..
            } = element
            {
                if rect_id == id {
                    let center_x = x.at(time)? + width / 2.0;
                    let center_y = y + height / 2.0;
                    if center_x < 0.0 || center_y < 0.0 {
                        return Err(format!("negative sample point for rectangle {id:?}").into());
                    }
                    let center_x = center_x.round() as i64;
                    let center_y = center_y.round() as i64;
                    if center_x >= i64::from(self.spec.width)
                        || center_y >= i64::from(self.spec.height)
                    {
                        return Err(format!("sample point outside canvas for {id:?}").into());
                    }
                    return Ok(Some((
                        usize::try_from(center_x)?,
                        usize::try_from(center_y)?,
                    )));
                }
            }
        }
        Ok(None)
    }
}

fn pixel_at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 3] {
    let offset = (y * width + x) * 4;
    [pixels[offset], pixels[offset + 1], pixels[offset + 2]]
}

fn rgba_at(pixels: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    let offset = (y * width + x) * 4;
    [
        pixels[offset],
        pixels[offset + 1],
        pixels[offset + 2],
        pixels[offset + 3],
    ]
}

fn max_channel_difference(actual: [u8; 3], expected: [u8; 3]) -> i16 {
    (0..3)
        .map(|channel| (i16::from(actual[channel]) - i16::from(expected[channel])).abs())
        .max()
        .unwrap_or(0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut args = std::env::args_os().skip(1);
    let spec_path = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("..").join("render-spec-spike.json"));
    let output_dir = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest_dir.join("out"));
    let spec: Spec = serde_json::from_slice(&fs::read(&spec_path)?)?;
    let renderer = Renderer::load(spec)?;

    let (glyph_checked, missing) = renderer.glyph_checks();
    if !missing.is_empty() {
        return Err(format!(
            "configured fonts (primary {} + {} fallbacks) are missing glyphs for: {missing:?}",
            renderer.spec.font.path,
            renderer.spec.font.fallbacks.len()
        )
        .into());
    }

    let fps = renderer.spec.fps;
    let frame_count = (renderer.spec.duration_seconds * f64::from(fps)).round() as usize;
    if frame_count == 0 {
        return Err("spec must render at least one frame".into());
    }
    let mover_time = 0.5;
    let mover_index = ((mover_time * f64::from(fps)).round() as usize).min(frame_count - 1);
    let seek_indices: Vec<usize> = renderer
        .spec
        .seek_times_seconds
        .iter()
        .map(|time| ((time * f64::from(fps)).round() as usize).min(frame_count - 1))
        .collect();
    let mut check_indices: HashSet<usize> = seek_indices.iter().copied().collect();
    check_indices.insert(0);
    check_indices.insert(mover_index);

    let start = Instant::now();
    let mut selected_sequential = HashMap::new();
    for index in 0..frame_count {
        let frame = renderer.rgba(index as f64 / f64::from(fps))?;
        if check_indices.contains(&index) {
            selected_sequential.insert(index, frame);
        }
    }
    let sequential_ms = start.elapsed().as_secs_f64() * 1000.0;

    let width = usize::try_from(renderer.spec.width)?;
    let frame_zero = selected_sequential
        .get(&0)
        .ok_or("sequential render did not capture frame 0")?;
    let background_pixel = pixel_at(frame_zero, width, 0, 0);
    let background_rgba = rgba_at(frame_zero, width, 0, 0);
    let overlay_center = renderer
        .rect_center("overlay", 0.0)?
        .ok_or("overlay element not found for sampling")?;
    let overlay_pixel = pixel_at(frame_zero, width, overlay_center.0, overlay_center.1);
    let overlay_rgba = rgba_at(frame_zero, width, overlay_center.0, overlay_center.1);
    let overlay_expected = renderer.overlay_expectation()?;
    let overlay_error = max_channel_difference(overlay_pixel, overlay_expected);
    let mover_frame = selected_sequential
        .get(&mover_index)
        .ok_or("sequential render did not capture the mover sample frame")?;
    let mover_center = renderer
        .rect_center("mover", mover_time)?
        .ok_or("mover element not found for sampling")?;
    let mover_pixel = pixel_at(mover_frame, width, mover_center.0, mover_center.1);

    let mut seek_results = Vec::new();
    for time in &renderer.spec.seek_times_seconds {
        let frame_index = (time * f64::from(fps)).round() as usize;
        let frame_index = frame_index.min(frame_count - 1);
        let frame = renderer.rgba(*time)?;
        let expected = selected_sequential
            .get(&frame_index)
            .ok_or("sequential render did not capture a seek frame")?;
        if frame.as_slice() != expected.as_slice() {
            return Err(format!(
                "random seek at {time}s did not match sequential frame {frame_index}"
            )
            .into());
        }
        seek_results.push((*time, frame_index));
    }

    let write_all_png = std::env::var("AUTOV_G01_WRITE_ALL_PNG")
        .map(|value| !matches!(value.as_str(), "0" | "false" | "no"))
        .unwrap_or(true);
    let png_indices: Vec<usize> = if write_all_png {
        (0..frame_count).collect()
    } else {
        let mut indices = check_indices.iter().copied().collect::<Vec<_>>();
        indices.sort_unstable();
        indices
    };
    let frames_dir = output_dir.join("frames");
    fs::create_dir_all(&frames_dir)?;
    for index in &png_indices {
        let png = renderer.png(*index as f64 / f64::from(fps))?;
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
    println!("background_rgba={background_rgba:?}, overlay_rgba={overlay_rgba:?}");
    println!(
        "overlay_sample={overlay_center:?}, mover_sample={mover_center:?}, mover_pixel_at_0.5s={mover_pixel:?}, mover_frame={mover_index}"
    );
    println!("seek: {:?}, equality_with_sequential=true", seek_results);
    println!(
        "png_frames: written={}, all={write_all_png}, -> {}",
        png_indices.len(),
        frames_dir.display()
    );
    Ok(())
}
