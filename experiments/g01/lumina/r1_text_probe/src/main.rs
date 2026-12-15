//! R1 text probe for Lumina 0.5.0 (uses the same fontdue 0.9.4 as the engine).
//!
//! Reports:
//! - real cmap coverage of the fixture's font stack vs. Lumina 0.5.0's
//!   per-character selection rule (`font.metrics(c, 16.0).advance_width > 0.0`,
//!   which uses fontdue's .notdef glyph for unmapped characters);
//! - measured widths of the fixture lines at their authored size;
//! - a greedy wrapped line plan for the external adapter scene, since Lumina
//!   0.5.0 has no wrapping and no `max_width` property.
//!
//! Usage: g01-r1-text-probe [adapter-wrap-plan.json]

use fontdue::Font;
use std::fs;
use std::process::ExitCode;

const WRAP_TEXT: &str = "自动视频工具需要准确的中文排版、字体回退、换行和标点，以及 English words、数字 12345 与符号 ★。";
const EMOJI_TEXT: &str = "自动 Emoji 回退: 😀 🎬 ✅";
const MISSING_TEXT: &str = "缺字测试 \u{FDD0}";
const WRAP_SIZE: f32 = 72.0;
const EMOJI_SIZE: f32 = 72.0;
const MISSING_SIZE: f32 = 36.0;
const MAX_WIDTH: f32 = 1300.0;
const FONT_PATHS: [(&str, &str); 3] = [
    ("NotoSansSC-VF", "C:/Windows/Fonts/NotoSansSC-VF.ttf"),
    ("seguisym", "C:/Windows/Fonts/seguisym.ttf"),
    ("seguiemj", "C:/Windows/Fonts/seguiemj.ttf"),
];

struct FontEntry {
    id: String,
    font: Font,
}

#[derive(Clone)]
struct Item {
    ch: char,
    width: f32,
}

fn is_closing(c: char) -> bool {
    "、。，．；：！？）】》」』〉｝".contains(c)
}

fn is_opening(c: char) -> bool {
    "（【《「『〈｛".contains(c)
}

/// Lumina 0.5.0's selection rule: first font whose 16px metrics for the
/// character report a positive advance.
fn lumina_choice(fonts: &[FontEntry], c: char) -> usize {
    for (i, entry) in fonts.iter().enumerate() {
        if entry.font.metrics(c, 16.0).advance_width > 0.0 {
            return i;
        }
    }
    0
}

/// A cmap-based selection: first font that actually maps the character.
fn cmap_choice(fonts: &[FontEntry], c: char) -> Option<usize> {
    fonts.iter().position(|entry| entry.font.has_glyph(c))
}

fn build_items(fonts: &[FontEntry], text: &str, size: f32) -> Vec<Item> {
    text.chars()
        .map(|c| {
            let width = match cmap_choice(fonts, c) {
                Some(index) => fonts[index].font.metrics(c, size).advance_width,
                None => fonts[0].font.metrics(c, size).advance_width,
            };
            Item { ch: c, width }
        })
        .collect()
}

fn lumina_width(fonts: &[FontEntry], text: &str, size: f32) -> (f32, Vec<String>) {
    let mut width = 0.0;
    let mut suspicious = Vec::new();
    for c in text.chars() {
        let entry = &fonts[lumina_choice(fonts, c)];
        width += entry.font.metrics(c, size).advance_width;
        if !entry.font.has_glyph(c) {
            suspicious.push(format!("{c} (U+{:04X}) -> {}", c as u32, entry.id));
        }
    }
    (width, suspicious)
}

fn cmap_width(fonts: &[FontEntry], text: &str, size: f32) -> (f32, Vec<String>) {
    let mut width = 0.0;
    let mut uncovered = Vec::new();
    for c in text.chars() {
        match cmap_choice(fonts, c) {
            Some(index) => width += fonts[index].font.metrics(c, size).advance_width,
            None => {
                uncovered.push(format!("{c} (U+{:04X})", c as u32));
                width += fonts[0].font.metrics(c, size).advance_width;
            }
        }
    }
    (width, uncovered)
}

fn can_break_before(items: &[Item], i: usize) -> bool {
    if i == 0 {
        return false;
    }
    let prev = items[i - 1].ch;
    let cur = items[i].ch;
    if cur == ' ' || prev == ' ' {
        return true;
    }
    if is_closing(cur) || is_opening(prev) {
        return false;
    }
    if prev.is_ascii_alphanumeric() && cur.is_ascii_alphanumeric() {
        return false;
    }
    true
}

/// Greedy character-level wrap with simple CJK/Latin break rules. Lines stay
/// <= max_width where a break opportunity exists; edge spaces are trimmed.
fn wrap(fonts: &[FontEntry], text: &str, size: f32, max_width: f32) -> Vec<(String, f32)> {
    let items = build_items(fonts, text, size);
    let mut lines: Vec<(String, f32)> = Vec::new();
    let mut start = 0;
    while start < items.len() {
        while start < items.len() && items[start].ch == ' ' {
            start += 1;
        }
        if start >= items.len() {
            break;
        }
        let mut width = 0.0f32;
        let mut last_break: Option<usize> = None;
        let mut end = start;
        let mut i = start;
        while i < items.len() {
            if i > start && can_break_before(&items, i) {
                last_break = Some(i);
            }
            let w = items[i].width;
            if width + w > max_width && i > start {
                let mut break_at = last_break.unwrap_or(i);
                if break_at <= start {
                    break_at = i;
                }
                while break_at > start + 1 && is_closing(items[break_at].ch) {
                    break_at -= 1;
                }
                while break_at > start + 1 && is_opening(items[break_at - 1].ch) {
                    break_at -= 1;
                }
                end = break_at;
                break;
            }
            width += w;
            end = i + 1;
            i += 1;
        }
        while end > start && items[end - 1].ch == ' ' {
            end -= 1;
        }
        let mut content = String::new();
        let mut line_width = 0.0f32;
        for item in &items[start..end] {
            content.push(item.ch);
            line_width += item.width;
        }
        lines.push((content, line_width));
        start = end;
    }
    lines
}

fn json_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut fonts: Vec<FontEntry> = Vec::new();
    println!("== fonts ==");
    for (id, path) in FONT_PATHS {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("cannot read font {path}: {error}");
                return ExitCode::from(1);
            }
        };
        match Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default()) {
            Ok(font) => {
                println!(
                    "font id={id} path={path} loaded=true glyph_count={} notdef_advance_16={:.4} notdef_advance_72={:.4}",
                    font.glyph_count(),
                    font.metrics('\u{FDD0}', 16.0).advance_width,
                    font.metrics('\u{FDD0}', 72.0).advance_width,
                );
                fonts.push(FontEntry {
                    id: id.to_string(),
                    font,
                });
            }
            Err(error) => {
                println!("font id={id} path={path} loaded=false error={error}");
            }
        }
    }
    if fonts.is_empty() {
        eprintln!("no fonts loaded");
        return ExitCode::from(1);
    }

    let mut all: Vec<char> = Vec::new();
    for text in [WRAP_TEXT, EMOJI_TEXT, MISSING_TEXT] {
        all.extend(text.chars());
    }
    all.sort_unstable();
    all.dedup();
    println!("\n== character coverage (distinct fixture chars = {}) ==", all.len());
    println!("char\tcodepoint\thas_glyph(fonts)\tlumina_choice\tlumina_choice_has_glyph\tcmap_choice");
    let mut native_mismatch_count = 0;
    for c in &all {
        let has: Vec<String> = fonts
            .iter()
            .map(|entry| format!("{}={}", entry.id, entry.font.has_glyph(*c)))
            .collect();
        let native = lumina_choice(&fonts, *c);
        let native_has = fonts[native].font.has_glyph(*c);
        if !native_has {
            native_mismatch_count += 1;
        }
        let proper = cmap_choice(&fonts, *c)
            .map(|i| fonts[i].id.clone())
            .unwrap_or_else(|| "NONE".to_string());
        println!(
            "{}\tU+{:04X}\t{}\t{}\t{}\t{}",
            c, *c as u32, has.join(","), fonts[native].id, native_has, proper
        );
    }
    println!("native_selection_chars_without_glyph={native_mismatch_count}/{}", all.len());

    println!("\n== line measurements ==");
    for (label, text, size) in [
        ("wrap", WRAP_TEXT, WRAP_SIZE),
        ("emoji", EMOJI_TEXT, EMOJI_SIZE),
        ("missing", MISSING_TEXT, MISSING_SIZE),
    ] {
        let (native_width, suspicious) = lumina_width(&fonts, text, size);
        let (cmap_metric_width, uncovered) = cmap_width(&fonts, text, size);
        println!(
            "label={label} font_size={size} lumina_rule_width={native_width:.2} cmap_rule_width={cmap_metric_width:.2}"
        );
        println!("  lumina_rule_wrong_selection={suspicious:?}");
        println!("  cmap_uncovered={uncovered:?}");
    }

    let wrapped = wrap(&fonts, WRAP_TEXT, WRAP_SIZE, MAX_WIDTH);
    println!("\n== adapter wrap plan (max_width={MAX_WIDTH}, font_size={WRAP_SIZE}) ==");
    for (index, (content, width)) in wrapped.iter().enumerate() {
        println!("line[{index}] width={width:.2} chars={} text={content}", content.chars().count());
    }
    println!("max_line_width={:.2} lines={} within_limit={}",
        wrapped.iter().map(|(_, w)| *w).fold(0.0f32, f32::max),
        wrapped.len(),
        wrapped.iter().all(|(_, w)| *w <= MAX_WIDTH),
    );

    let (emoji_prefix_width, _) = cmap_width(&fonts, "自动 Emoji 回退: ", EMOJI_SIZE);
    println!("adapter_emoji_prefix_width={emoji_prefix_width:.2} (Noto Sans SC at {EMOJI_SIZE}px)");

    if let Some(path) = args.get(1) {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str(&format!("  \"max_width\": {MAX_WIDTH},\n"));
        out.push_str(&format!("  \"font_size\": {WRAP_SIZE},\n"));
        out.push_str("  \"lines\": [\n");
        for (index, (content, width)) in wrapped.iter().enumerate() {
            let comma = if index + 1 == wrapped.len() { "" } else { "," };
            out.push_str(&format!(
                "    {{ \"content\": \"{}\", \"measured_width\": {:.2} }}{}\n",
                json_escape(content),
                width,
                comma
            ));
        }
        out.push_str("  ]\n}\n");
        if let Err(error) = fs::write(path, out) {
            eprintln!("cannot write {path}: {error}");
            return ExitCode::from(1);
        }
        println!("wrote wrap plan to {path}");
    }

    ExitCode::SUCCESS
}
