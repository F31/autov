//! Deterministic single-line/multiline text layout with per-glyph font
//! fallback, explicit newlines and max-width wrapping.

use super::fonts::{select_face, LoadedFonts};
use autov_contracts::composition::{Color, TextLayer};
use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use skia_safe::{Font, Paint, Typeface};
use std::collections::BTreeSet;

/// Punctuation that must not start a wrapped line. This is the same conservative
/// subset used by the G01 text probe for CJK and full-width punctuation.
const LINE_START_FORBIDDEN: &str = "、。，．・：；！？）］｝〕〉》」』】〙〛…—ー";

pub(crate) struct PreparedText {
    pub(crate) fonts: Vec<Font>,
    pub(crate) lines: Vec<LaidLine>,
    pub(crate) color: Color,
}

pub(crate) struct LaidLine {
    pub(crate) baseline: f32,
    pub(crate) runs: Vec<LaidRun>,
}

pub(crate) struct LaidRun {
    pub(crate) font_index: usize,
    pub(crate) x: f32,
    pub(crate) text: String,
}

/// Prepares layout once per render call. Text content and font metrics are not
/// animated by the supported property set, so layout never depends on frame
/// time or wall clock.
pub(crate) fn prepare_text(
    text: &TextLayer,
    layer_id: &str,
    loaded: &LoadedFonts,
) -> CoreResult<PreparedText> {
    let chain = loaded.chain(&text.font_family, &text.font_fallbacks)?;
    let mut missing = BTreeSet::new();
    for character in text.text.chars() {
        if character.is_whitespace() {
            continue;
        }
        if select_face(&chain, character).is_none() {
            missing.insert(character);
        }
    }
    if !missing.is_empty() {
        let described = missing
            .iter()
            .map(|character| format!("'{character}' (U+{:04X})", u32::from(*character)))
            .collect::<Vec<_>>()
            .join(", ");
        let codepoints = missing
            .iter()
            .map(|character| u32::from(*character))
            .collect::<Vec<_>>();
        return Err(CoreError::new(
            ErrorCode::MissingInput,
            format!(
                "text layer {layer_id} contains characters with no glyph in font family {:?} or its fallbacks: {described}",
                text.font_family
            ),
        )
        .with_stage("scene2d.text")
        .with_details(serde_json::json!({
            "layer_id": layer_id,
            "font_family": text.font_family,
            "fallbacks": text.font_fallbacks,
            "missing_codepoints": codepoints,
        }))
        .with_suggestion(
            "add a fallback font family that covers these characters, or change the text",
        ));
    }

    let line_height = match text.line_height {
        Some(value) => {
            if !value.is_finite() || value <= 0.0 {
                return Err(CoreError::validation(format!(
                    "text layer {layer_id} line_height must be positive and finite"
                ))
                .with_stage("scene2d.text"));
            }
            value
        }
        None => text.font_size * DEFAULT_LINE_HEIGHT_FACTOR,
    };

    let fonts = chain
        .iter()
        .map(|typeface| Font::from_typeface(typeface.clone(), text.font_size))
        .collect::<Vec<_>>();
    let measure_paint = Paint::default();
    let normalized = text.text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    let mut baseline = text.font_size;
    for paragraph in normalized.split('\n') {
        let wrapped = wrap_paragraph(paragraph, &chain, &fonts, &measure_paint, text.max_width);
        for line in wrapped {
            let runs = build_runs(&line, &chain, &fonts, &measure_paint, layer_id)?;
            lines.push(LaidLine { baseline, runs });
            baseline += line_height;
        }
    }

    Ok(PreparedText {
        fonts,
        lines,
        color: text.color,
    })
}

const DEFAULT_LINE_HEIGHT_FACTOR: f32 = 1.25;

fn build_runs(
    line: &str,
    chain: &[Typeface],
    fonts: &[Font],
    paint: &Paint,
    layer_id: &str,
) -> CoreResult<Vec<LaidRun>> {
    let mut runs: Vec<LaidRun> = Vec::new();
    let mut pen = 0.0_f32;
    for character in line.chars() {
        let font_index = match select_face(chain, character) {
            Some(index) => index,
            None if character.is_whitespace() => 0,
            None => {
                return Err(CoreError::new(
                    ErrorCode::MissingInput,
                    format!(
                        "text layer {layer_id} has no glyph for character U+{:04X}",
                        u32::from(character)
                    ),
                )
                .with_stage("scene2d.text")
                .with_details(serde_json::json!({
                    "layer_id": layer_id,
                    "codepoint": u32::from(character),
                }))
                .with_suggestion("add a fallback font family that covers this character"));
            }
        };
        let width = measure_char(fonts, font_index, character, paint);
        if let Some(last) = runs.last_mut() {
            if last.font_index == font_index {
                last.text.push(character);
                pen += width;
                continue;
            }
        }
        runs.push(LaidRun {
            font_index,
            x: pen,
            text: character.to_string(),
        });
        pen += width;
    }
    Ok(runs)
}

fn wrap_paragraph(
    line: &str,
    chain: &[Typeface],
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
        let atom_width = measure_atom(&atom, chain, fonts, paint);
        let starts_with_forbidden = atom
            .chars()
            .next()
            .is_some_and(|character| LINE_START_FORBIDDEN.contains(character));
        if !current.is_empty() && current_width + atom_width > max_width && !starts_with_forbidden {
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

/// Splits ASCII-like words into atomic atoms and treats other characters
/// (including CJK) as individual atoms so lines can break between them.
fn text_atoms(line: &str) -> Vec<String> {
    let mut atoms = Vec::new();
    let mut word = String::new();
    for character in line.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '\'') {
            word.push(character);
        } else {
            if !word.is_empty() {
                atoms.push(std::mem::take(&mut word));
            }
            atoms.push(character.to_string());
        }
    }
    if !word.is_empty() {
        atoms.push(word);
    }
    atoms
}

fn measure_atom(atom: &str, chain: &[Typeface], fonts: &[Font], paint: &Paint) -> f32 {
    atom.chars()
        .map(|character| {
            let font_index = select_face(chain, character).unwrap_or(0);
            measure_char(fonts, font_index, character, paint)
        })
        .sum()
}

fn measure_char(fonts: &[Font], font_index: usize, character: char, paint: &Paint) -> f32 {
    let mut buffer = [0_u8; 4];
    let encoded = character.encode_utf8(&mut buffer);
    fonts
        .get(font_index)
        .map(|font| font.measure_str(encoded, Some(paint)).0)
        .unwrap_or(0.0)
}
