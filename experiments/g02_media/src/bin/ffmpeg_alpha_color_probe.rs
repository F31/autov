//! G02 probe: verify lossless alpha round-trip, overlay compositing over
//! black/white backgrounds, Rec.709 color metadata, solid color bars and a
//! grayscale gradient through a real FFmpeg H.264 path.
//!
//! Run with `AUTOV_FFMPEG` and `AUTOV_FFPROBE` (or a sibling ffprobe). This is
//! an isolated S0 experiment, not a production media worker.

use autov_g02_media::ffmpeg_support::{
    decode_video_rgb, ffmpeg_program, ffprobe_program, os, run, TempDir,
};
use std::fs;
use std::path::Path;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 64;
const ALPHA_BLOCK_START: u32 = 16;
const ALPHA_BLOCK_END: u32 = 48;
const ALPHA_LEVEL: u8 = 128;
const COLOR_TOLERANCE: i16 = 12;
const ALPHA_TOLERANCE: i16 = 2;
const OUTER_TOLERANCE: i16 = 1;
const SOLID_BARS: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [128, 128, 128]];
const BAR_CENTERS: [u32; 4] = [8, 24, 40, 56];
const GRADIENT_SAMPLES: [u32; 5] = [0, 16, 32, 48, 63];
const SOFTWARE_H264_ENCODER: &str = "libopenh264";

fn frame_rgba_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 4
}

fn frame_rgb_len() -> usize {
    (WIDTH as usize) * (HEIGHT as usize) * 3
}

fn rgba_offset(x: u32, y: u32) -> usize {
    (y as usize * WIDTH as usize + x as usize) * 4
}

fn rgb_offset(x: u32, y: u32) -> usize {
    (y as usize * WIDTH as usize + x as usize) * 3
}

fn render_alpha_fixture() -> Vec<u8> {
    let mut output = vec![0_u8; frame_rgba_len()];
    for y in ALPHA_BLOCK_START..ALPHA_BLOCK_END {
        for x in ALPHA_BLOCK_START..ALPHA_BLOCK_END {
            let offset = rgba_offset(x, y);
            output[offset] = 255;
            output[offset + 1] = 0;
            output[offset + 2] = 0;
            output[offset + 3] = ALPHA_LEVEL;
        }
    }
    output
}

fn render_background(color: [u8; 3]) -> Vec<u8> {
    solid_image(color)
}

fn solid_image(color: [u8; 3]) -> Vec<u8> {
    let mut output = Vec::with_capacity(frame_rgb_len());
    for _ in 0..(WIDTH * HEIGHT) {
        output.extend_from_slice(&color);
    }
    output
}

fn render_color_fixture() -> (Vec<u8>, Vec<[u8; 3]>, Vec<[u8; 3]>) {
    let mut output = vec![0_u8; frame_rgb_len()];
    let mut gradient_expected = Vec::with_capacity(GRADIENT_SAMPLES.len());

    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let color = if y < HEIGHT / 2 {
                SOLID_BARS[(x / (WIDTH / 4)) as usize]
            } else {
                let value = ((x * 255) / (WIDTH - 1)) as u8;
                [value, value, value]
            };
            let offset = rgb_offset(x, y);
            output[offset] = color[0];
            output[offset + 1] = color[1];
            output[offset + 2] = color[2];
        }
    }

    for x in GRADIENT_SAMPLES {
        let value = ((x * 255) / (WIDTH - 1)) as u8;
        gradient_expected.push([value, value, value]);
    }

    (output, SOLID_BARS.to_vec(), gradient_expected)
}

fn to_png(
    ffmpeg: &std::ffi::OsStr,
    raw_path: &Path,
    png_path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgba"),
        os("-s"),
        os(format!("{WIDTH}x{HEIGHT}")),
        os("-i"),
        os(raw_path),
        os("-frames:v"),
        os("1"),
        os(png_path),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn decode_rgba(
    ffmpeg: &std::ffi::OsStr,
    input: &Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-i"),
        os(input),
        os("-frames:v"),
        os("1"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgba"),
        os("pipe:1"),
    ];
    Ok(run(ffmpeg, &args)?.stdout)
}

fn overlay_on_background(
    ffmpeg: &std::ffi::OsStr,
    background: &Path,
    overlay: &Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let filter = "[0:v][1:v]overlay=0:0:format=auto,format=rgb24";
    let args = vec![
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("-s"),
        os(format!("{WIDTH}x{HEIGHT}")),
        os("-framerate"),
        os("30"),
        os("-i"),
        os(background),
        os("-i"),
        os(overlay),
        os("-filter_complex"),
        os(filter),
        os("-frames:v"),
        os("1"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("pipe:1"),
    ];
    Ok(run(ffmpeg, &args)?.stdout)
}

fn encode_color_fixture(
    ffmpeg: &std::ffi::OsStr,
    raw_path: &Path,
    output_path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let args = vec![
        os("-y"),
        os("-hide_banner"),
        os("-loglevel"),
        os("error"),
        os("-f"),
        os("rawvideo"),
        os("-pix_fmt"),
        os("rgb24"),
        os("-s"),
        os(format!("{WIDTH}x{HEIGHT}")),
        os("-framerate"),
        os("30"),
        os("-i"),
        os(raw_path),
        os("-frames:v"),
        os("1"),
        os("-vf"),
        os("scale=in_range=full:out_range=limited:out_color_matrix=bt709,format=yuv420p"),
        os("-c:v"),
        os(SOFTWARE_H264_ENCODER),
        os("-b:v"),
        os("2M"),
        os("-pix_fmt"),
        os("yuv420p"),
        os("-color_primaries"),
        os("bt709"),
        os("-color_trc"),
        os("bt709"),
        os("-colorspace"),
        os("bt709"),
        os("-color_range"),
        os("tv"),
        os("-bsf:v"),
        os(
            "h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0",
        ),
        os(output_path),
    ];
    run(ffmpeg, &args)?;
    Ok(())
}

fn probe_stream_color(
    ffprobe: &std::ffi::OsStr,
    input: &Path,
) -> Result<String, Box<dyn std::error::Error>> {
    let args = vec![
        os("-v"),
        os("error"),
        os("-select_streams"),
        os("v:0"),
        os("-show_entries"),
        os("stream=color_primaries,color_transfer,color_space,color_range,pix_fmt"),
        os("-of"),
        os("default=noprint_wrappers=1"),
        os(input),
    ];
    let output = run(ffprobe, &args)?;
    let text = String::from_utf8(output.stdout)?;
    for required in [
        "color_primaries=bt709",
        "color_transfer=bt709",
        "color_space=bt709",
        "color_range=tv",
    ] {
        if !text.contains(required) {
            return Err(format!("ffprobe metadata does not contain {required:?}: {text}").into());
        }
    }
    Ok(text)
}

fn blend(foreground: [u8; 3], alpha: u8, background: [u8; 3]) -> [u8; 3] {
    let alpha = f64::from(alpha) / 255.0;
    let inverse = 1.0 - alpha;
    [0, 1, 2].map(|channel| {
        (f64::from(foreground[channel]) * alpha + f64::from(background[channel]) * inverse).round()
            as u8
    })
}

fn channel_distance(actual: [u8; 3], expected: [u8; 3]) -> i16 {
    (0..3)
        .map(|channel| (i16::from(actual[channel]) - i16::from(expected[channel])).abs())
        .max()
        .unwrap_or(0)
}

fn read_rgb_pixel(frame: &[u8], x: u32, y: u32) -> [u8; 3] {
    let offset = rgb_offset(x, y);
    [frame[offset], frame[offset + 1], frame[offset + 2]]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ffmpeg = ffmpeg_program();
    let ffprobe = ffprobe_program();
    let temp = TempDir::new("alpha-color-probe")?;
    let alpha_raw = temp.path().join("alpha.rgba");
    let alpha_png = temp.path().join("alpha.png");
    let black_raw = temp.path().join("black.rgb");
    let white_raw = temp.path().join("white.rgb");
    let colors_raw = temp.path().join("colors.rgb");
    let colors_mp4 = temp.path().join("colors.mp4");

    let alpha_source = render_alpha_fixture();
    fs::write(&alpha_raw, &alpha_source)?;
    to_png(&ffmpeg, &alpha_raw, &alpha_png)?;
    let alpha_roundtrip = decode_rgba(&ffmpeg, &alpha_png)?;
    if alpha_roundtrip.len() != frame_rgba_len() || alpha_roundtrip != alpha_source {
        return Err("PNG RGBA round-trip did not preserve the alpha fixture bytes".into());
    }

    let black = [0_u8, 0, 0];
    let white = [255_u8, 255, 255];
    fs::write(&black_raw, render_background(black))?;
    fs::write(&white_raw, render_background(white))?;

    let mut alpha_results = Vec::new();
    for (name, background_path, background_color) in
        [("black", &black_raw, black), ("white", &white_raw, white)]
    {
        let composite = overlay_on_background(&ffmpeg, background_path, &alpha_png)?;
        if composite.len() != frame_rgb_len() {
            return Err("overlay output is not one RGB frame".into());
        }
        let center = read_rgb_pixel(&composite, WIDTH / 2, HEIGHT / 2);
        let expected_center = blend([255, 0, 0], ALPHA_LEVEL, background_color);
        let center_error = channel_distance(center, expected_center);
        if center_error > ALPHA_TOLERANCE {
            return Err(format!(
                "{name} background center {center:?} exceeds alpha tolerance; expected {expected_center:?}"
            )
            .into());
        }

        let outer = read_rgb_pixel(&composite, 0, 0);
        let outer_error = channel_distance(outer, background_color);
        if outer_error > OUTER_TOLERANCE {
            return Err(format!(
                "{name} background transparent pixel {outer:?} differs from {background_color:?}"
            )
            .into());
        }
        alpha_results.push((
            name,
            center,
            expected_center,
            center_error,
            outer,
            outer_error,
        ));
    }

    let (color_source, bars_source, gradient_source) = render_color_fixture();
    fs::write(&colors_raw, &color_source)?;
    encode_color_fixture(&ffmpeg, &colors_raw, &colors_mp4)?;
    let metadata = probe_stream_color(&ffprobe, &colors_mp4)?;
    let decoded_colors = decode_video_rgb(&ffmpeg, &colors_mp4)?;
    if decoded_colors.len() != frame_rgb_len() {
        return Err("decoded color fixture is not one RGB frame".into());
    }

    let mut max_bar_error = 0_i16;
    for (bar_index, x) in BAR_CENTERS.iter().enumerate() {
        let expected = bars_source[bar_index];
        let actual = read_rgb_pixel(&decoded_colors, *x, 16);
        let error = channel_distance(actual, expected);
        max_bar_error = max_bar_error.max(error);
        if error > COLOR_TOLERANCE {
            return Err(format!(
                "color bar {bar_index} {actual:?} exceeds tolerance {COLOR_TOLERANCE}; expected {expected:?}"
            )
            .into());
        }
    }

    let mut max_gradient_error = 0_i16;
    let mut previous_luma: Option<u8> = None;
    for (sample_index, x) in GRADIENT_SAMPLES.iter().enumerate() {
        let expected = gradient_source[sample_index];
        let actual = read_rgb_pixel(&decoded_colors, *x, 48);
        let error = channel_distance(actual, expected);
        max_gradient_error = max_gradient_error.max(error);
        if error > COLOR_TOLERANCE {
            return Err(format!(
                "gradient sample {sample_index} {actual:?} exceeds tolerance {COLOR_TOLERANCE}; expected {expected:?}"
            )
            .into());
        }
        let luma = actual[0];
        if previous_luma.is_some_and(|previous| luma < previous) {
            return Err("grayscale gradient is not monotonic".into());
        }
        previous_luma = Some(luma);
    }

    println!("ffmpeg: {}", ffmpeg.to_string_lossy());
    println!("alpha: png rgba round-trip exact, outer transparency preserved");
    for (name, center, expected_center, center_error, outer, outer_error) in alpha_results {
        println!(
            "alpha/{name}: center={center:?}, expected={expected_center:?}, channel_error={center_error}, outer={outer:?}, outer_error={outer_error}"
        );
    }
    println!("color metadata:");
    for line in metadata.lines() {
        println!("  {line}");
    }
    println!(
        "color bars: max_channel_error={max_bar_error}, tolerance={COLOR_TOLERANCE}, result=pass"
    );
    println!(
        "gradient: max_channel_error={max_gradient_error}, tolerance={COLOR_TOLERANCE}, monotonic=true, result=pass"
    );
    Ok(())
}
