use autov_contracts::document_content::DocumentContentKind;
use autov_providers::document_content::{
    detect_document_content_kind, DocumentContentExtractor, MAX_DOCUMENT_CONTENT_SOURCE_BYTES,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Serialize)]
struct Outcome {
    path: String,
    extension: String,
    bytes: u64,
    status: String,
    detected: Option<String>,
    error_code: Option<String>,
    error_message: Option<String>,
    title_present: bool,
    outline: usize,
    text_blocks: usize,
    notes: usize,
    losses: BTreeMap<String, usize>,
    duration_ms: u128,
}

fn collect_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out);
        } else if path.is_file()
            && matches!(
                path.extension()
                    .and_then(|value| value.to_str())
                    .map(str::to_ascii_lowercase)
                    .as_deref(),
                Some("pdf" | "docx" | "pptx")
            )
        {
            out.push(path);
        }
    }
}

fn main() {
    let mut roots = Vec::new();
    let mut output = PathBuf::from("target/document-content-probe.json");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--output" {
            output = PathBuf::from(args.next().expect("output path"));
        } else {
            roots.push(PathBuf::from(arg));
        }
    }
    let mut files = Vec::new();
    for root in roots {
        if root.is_file() {
            files.push(root);
        } else {
            collect_files(&root, &mut files);
        }
    }
    files.sort();
    let extractor = DocumentContentExtractor::default_adapters();
    let started = Instant::now();
    let mut outcomes = Vec::with_capacity(files.len());
    for path in files {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let metadata = std::fs::metadata(&path).expect("sample metadata");
        let bytes_len = metadata.len();
        let mut outcome = Outcome {
            path: path.to_string_lossy().into_owned(),
            extension,
            bytes: bytes_len,
            status: "unknown".to_owned(),
            detected: None,
            error_code: None,
            error_message: None,
            title_present: false,
            outline: 0,
            text_blocks: 0,
            notes: 0,
            losses: BTreeMap::new(),
            duration_ms: 0,
        };
        if bytes_len > MAX_DOCUMENT_CONTENT_SOURCE_BYTES as u64 {
            outcome.status = "too_large".to_owned();
            outcomes.push(outcome);
            continue;
        }
        let file_started = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<_, (String, String)> {
            let bytes =
                std::fs::read(&path).map_err(|error| ("Io".to_owned(), error.to_string()))?;
            let Some(kind) = detect_document_content_kind(&bytes) else {
                return Ok(None);
            };
            let report = extractor
                .extract(kind, &bytes)
                .map_err(|error| (format!("{:?}", error.code), error.message))?;
            Ok(Some((kind, report)))
        }));
        outcome.duration_ms = file_started.elapsed().as_millis();
        match result {
            Err(_) => outcome.status = "panic".to_owned(),
            Ok(Err((code, message))) => {
                outcome.status = "error".to_owned();
                outcome.error_code = Some(code);
                outcome.error_message = Some(message);
            }
            Ok(Ok(None)) => outcome.status = "not_detected".to_owned(),
            Ok(Ok(Some((_, report)))) => {
                outcome.status = "ok".to_owned();
                outcome.detected = Some(
                    match report.source_kind {
                        DocumentContentKind::Pdf => "pdf",
                        DocumentContentKind::Pptx => "pptx",
                        DocumentContentKind::Docx => "docx",
                    }
                    .to_owned(),
                );
                outcome.title_present = report
                    .title
                    .as_ref()
                    .is_some_and(|title| !title.trim().is_empty());
                outcome.outline = report.outline.len();
                outcome.text_blocks = report.text_blocks.len();
                outcome.notes = report.notes.len();
                for loss in &report.losses {
                    *outcome
                        .losses
                        .entry(format!("{:?}", loss.kind))
                        .or_insert(0) += 1;
                }
            }
        }
        outcomes.push(outcome);
    }
    let report = serde_json::json!({
        "elapsed_ms": started.elapsed().as_millis(),
        "files": outcomes,
    });
    std::fs::write(
        &output,
        serde_json::to_vec_pretty(&report).expect("serialize probe"),
    )
    .expect("write probe");
    println!("wrote {} outcomes to {}", outcomes.len(), output.display());
}
