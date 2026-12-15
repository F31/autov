#!/usr/bin/env python3
"""G03 lightweight document analysis harness (S0 experiment only).

This is an isolated experiment helper, not a production ImportAdapter. It does
NOT build DocumentIR/ImportReport/Revision/Project/Analysis/Job objects and it
does not execute macros, OLE objects, external links, or any embedded content.

What it does:
  * content sniffs PDF / ZIP-based OOXML / legacy OLE container;
  * applies experiment-local ZIP and XML safety pre-scans before any package
    parsing (path traversal, zip bombs, DTD/entity, macro, OLE, ActiveX);
  * extracts PPTX slide text/notes/metadata, fonts, media, chart/diagram/
    animation/transition/hidden-slide indicators, external relationships;
  * extracts PDF page count, text layer, fonts (embedded/standard/missing),
    images, vector-operator hints, link annotations and metadata;
  * assigns an analysis-level page status recommendation
    (editable / mixed / visual_only) and a loss report;
  * records what could not be verified (editable reconstruction, rendering,
    OCR, macro execution, etc.).

Run:
  experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/analyze.py \
      --fixtures-dir experiments/g03_docs/fixtures \
      --out experiments/g03_docs/outputs/analysis.json
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import posixpath
import re
import sys
import zipfile
from pathlib import Path
from typing import Any
from urllib.parse import urlsplit, urlunsplit
from xml.etree import ElementTree as ET

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from g03_common import (  # noqa: E402
    COMPRESSION_RATIO_MIN_UNCOMPRESSED,
    EXPERIMENT_ID,
    LIMITS,
    MAX_PDF_PAGES,
    MAX_SLIDES,
    MAX_XML_PART_BYTES,
    MAX_ZIP_COMPRESSION_RATIO,
    MAX_ZIP_ENTRIES,
    MAX_ZIP_UNCOMPRESSED_BYTES,
    SCHEMA_VERSION,
    TASK_REF,
)

try:
    from pypdf import PdfReader
except ImportError:  # pragma: no cover - dependency is declared in requirements.txt
    PdfReader = None  # type: ignore[assignment]

P_NS = "http://schemas.openxmlformats.org/presentationml/2006/main"
A_NS = "http://schemas.openxmlformats.org/drawingml/2006/main"
R_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
C_NS = "http://schemas.openxmlformats.org/drawingml/2006/chart"
DGM_NS = "http://schemas.openxmlformats.org/drawingml/2006/diagram"
REL_NS = "http://schemas.openxmlformats.org/package/2006/relationships"
CT_NS = "http://schemas.openxmlformats.org/package/2006/content-types"

STANDARD_14_FONTS = {
    "Helvetica",
    "Helvetica-Bold",
    "Helvetica-Oblique",
    "Helvetica-BoldOblique",
    "Times-Roman",
    "Times-Bold",
    "Times-Italic",
    "Times-BoldItalic",
    "Courier",
    "Courier-Bold",
    "Courier-Oblique",
    "Courier-BoldOblique",
    "Symbol",
    "ZapfDingbats",
}

DTD_PATTERN = re.compile(r"<\s*!\s*(DOCTYPE|ENTITY)\b", re.IGNORECASE)
VECTOR_TOKEN_PATTERN = re.compile(rb"(?<![A-Za-z])(re|l|c|m|S|s|f|Do)(?![A-Za-z])")
SUBSET_PREFIX_PATTERN = re.compile(r"^[A-Z]{6}\+")

FORMAT_EXTENSIONS = {
    "pptx": ".pptx",
    "pptm": ".pptm",
    "ppsx": ".ppsx",
    "docx": ".docx",
    "docm": ".docm",
    "xlsx": ".xlsx",
    "xlsm": ".xlsm",
    "pdf": ".pdf",
}


# --------------------------------------------------------------------------
# Generic helpers
# --------------------------------------------------------------------------


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sniff_container(data: bytes) -> str:
    if data.startswith(b"%PDF-"):
        return "pdf"
    if data[:4] in (b"PK\x03\x04", b"PK\x05\x06", b"PK\x07\x08"):
        return "zip"
    if data.startswith(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"):
        return "ole_compound"
    return "unknown"


def xml_has_dtd(data: bytes) -> bool:
    """Detect DTD/ENTITY declarations without decoding/expanding anything.

    UTF-16 BOMs are handled; otherwise UTF-8 is assumed. Character references
    and CDATA in normal OOXML do not contain literal '<!DOCTYPE'/'<!ENTITY'.
    """
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        text = data.decode("utf-16", errors="ignore")
    else:
        text = data.decode("utf-8", errors="ignore")
    return DTD_PATTERN.search(text) is not None


def parse_xml_bytes(data: bytes, label: str) -> ET.Element:
    if xml_has_dtd(data):
        raise ValueError(f"DTD/ENTITY is not allowed in {label}")
    return ET.fromstring(data)


def sanitize_url(url: str) -> dict[str, Any]:
    """Return a redacted representation: no userinfo, query, or fragment."""
    try:
        parts = urlsplit(url)
    except ValueError:
        return {
            "sanitized": "[unparseable-url]",
            "scheme": None,
            "host": None,
            "has_query": False,
            "has_fragment": False,
            "has_userinfo": False,
        }
    host = parts.hostname or ""
    if parts.port:
        host = f"{host}:{parts.port}"
    suffix = "?[redacted]" if parts.query else ""
    if parts.fragment:
        suffix += "#[redacted]"
    sanitized = urlunsplit((parts.scheme, host, parts.path, "", "")) + suffix
    return {
        "sanitized": sanitized,
        "scheme": parts.scheme,
        "host": host,
        "has_query": bool(parts.query),
        "has_fragment": bool(parts.fragment),
        "has_userinfo": parts.username is not None,
    }


def unsafe_member_name(name: str) -> bool:
    if "\x00" in name or "\\" in name:
        return True
    if name.startswith("/"):
        return True
    if re.match(r"^[A-Za-z]:", name):
        return True
    return any(part == ".." for part in name.split("/"))


def read_installed_font_names() -> tuple[set[str], str]:
    """Best-effort Windows font family probe via the registry (heuristic)."""
    names: set[str] = set()
    method = "unsupported platform"
    try:
        import winreg
    except ImportError:
        return names, method
    method = "Windows registry font value names (heuristic)"
    locations = [
        (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts"),
        (winreg.HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts"),
    ]
    for root, path in locations:
        try:
            key = winreg.OpenKey(root, path)
        except OSError:
            continue
        try:
            index = 0
            while True:
                try:
                    name, _value, _type = winreg.EnumValue(key, index)
                except OSError:
                    break
                index += 1
                if name:
                    names.add(name.strip().lower())
                    stripped = re.sub(r"\s*\([^)]*\)\s*$", "", name).strip().lower()
                    if stripped:
                        names.add(stripped)
        finally:
            winreg.CloseKey(key)
    return names, method


def font_installed(name: str, installed: set[str]) -> bool:
    candidate = name.strip().lower()
    if not candidate or candidate.startswith("+"):
        return False
    if candidate in installed:
        return True
    for entry in installed:
        if entry.startswith(candidate + " (") or entry.startswith(candidate + " & "):
            return True
    return False


def _local_name(tag: str) -> str:
    return tag.rsplit("}", 1)[-1] if "}" in tag else tag


def _short_rel_type(rel_type: str) -> str:
    return rel_type.rsplit("/", 1)[-1]


# --------------------------------------------------------------------------
# Result skeleton
# --------------------------------------------------------------------------


def new_result(
    fixture_id: str,
    filename: str,
    data: bytes,
    manifest_entry: dict[str, Any] | None,
) -> dict[str, Any]:
    entry = manifest_entry or {}
    return {
        "id": fixture_id,
        "file": filename,
        "bytes": len(data),
        "sha256": sha256_bytes(data),
        "origin": entry.get("origin"),
        "license": entry.get("license"),
        "detected": {
            "container": None,
            "kind": None,
            "content_type": None,
            "extension": Path(filename).suffix.lower(),
            "extension_matches": None,
        },
        "decision": None,
        "rejection": None,
        "issues": [],
        "security": {
            "macro_present": False,
            "embedded_ole_present": False,
            "activex_present": False,
            "encrypted": False,
            "corrupt": False,
            "zip_bomb": False,
            "path_traversal": False,
            "xml_dtd_entity": False,
            "over_limit": False,
            "external_link_count": 0,
            "external_targets_not_fetched": True,
        },
        "metadata": {},
        "pages": [],
        "page_status_summary": {},
        "features": [],
        "loss_report": [],
        "fonts": [],
        "missing_fonts": [],
        "media": [],
        "embedded_parts": [],
        "external_links": [],
        "notes": [],
        "text": {"total_chars": 0, "slide_or_page_text_chars": 0, "notes_chars": 0},
        "unsupported_or_unverified": [
            "editable reconstruction of PPTX/PDF content (not implemented in this analysis harness)",
            "page rendering inside the analyzer (see render_probe.py / render-probe.json)",
            "OCR of scanned pages (not run; OCR is a separate Job in the design)",
            "playback of audio/video, macro/OLE behavior or animation playback",
            "font glyph fidelity when a requested font is absent/not embedded",
        ],
        "rendering": None,
    }


def add_issue(result: dict[str, Any], code: str, severity: str, detail: str) -> None:
    result["issues"].append({"code": code, "severity": severity, "detail": detail})


def add_feature(result: dict[str, Any], feature: str) -> None:
    if feature not in result["features"]:
        result["features"].append(feature)


def reject(result: dict[str, Any], code: str, detail: str) -> dict[str, Any]:
    result["decision"] = "rejected"
    result["rejection"] = {"code": code, "detail": detail}
    add_issue(result, code, "blocking", detail)
    return result


def finalize_decision(result: dict[str, Any]) -> dict[str, Any]:
    if result["decision"] == "rejected":
        return result
    warnings = [issue for issue in result["issues"] if issue["severity"] == "warning"]
    result["decision"] = "accepted_with_warnings" if warnings else "accepted"
    return result


def summarize_page_status(pages: list[dict[str, Any]]) -> dict[str, int]:
    summary: dict[str, int] = {}
    for page in pages:
        status = page.get("status", "not_analyzed")
        summary[status] = summary.get(status, 0) + 1
    return summary


# --------------------------------------------------------------------------
# OOXML helpers
# --------------------------------------------------------------------------


def parse_relationships(entries: dict[str, bytes], source_part: str) -> list[dict[str, str]]:
    if source_part == "":
        rels_part = "_rels/.rels"
    else:
        directory, base = posixpath.split(source_part)
        rels_part = posixpath.join(directory, "_rels", base + ".rels")
    data = entries.get(rels_part)
    if data is None:
        return []
    root = parse_xml_bytes(data, rels_part)
    relationships = []
    for element in root:
        relationships.append(
            {
                "id": element.get("Id", ""),
                "type": element.get("Type", ""),
                "target": element.get("Target", ""),
                "target_mode": element.get("TargetMode", "Internal"),
            }
        )
    return relationships


def resolve_target(source_part: str, target: str) -> str:
    if target.startswith("/"):
        return target.lstrip("/")
    return posixpath.normpath(posixpath.join(posixpath.dirname(source_part), target))


def content_type_map(entries: dict[str, bytes]) -> dict[str, Any]:
    data = entries.get("[Content_Types].xml")
    if data is None:
        return {"overrides": {}, "defaults": {}, "main_content_type": None, "kind": None}
    root = parse_xml_bytes(data, "[Content_Types].xml")
    overrides: dict[str, str] = {}
    defaults: dict[str, str] = {}
    for element in root:
        if element.tag == f"{{{CT_NS}}}Override":
            part = (element.get("PartName") or "").lstrip("/")
            overrides[part] = element.get("ContentType") or ""
        elif element.tag == f"{{{CT_NS}}}Default":
            defaults[(element.get("Extension") or "").lower()] = element.get("ContentType") or ""

    kind = None
    main_content_type = None
    for content_type in overrides.values():
        lowered = content_type.lower()
        if "presentationml.presentation.main+xml" in lowered:
            kind, main_content_type = "pptx", content_type
        elif "ms-powerpoint.presentation.macroenabled.main+xml" in lowered:
            kind, main_content_type = "pptm", content_type
        elif "presentationml.slideshow.main+xml" in lowered:
            kind, main_content_type = "ppsx", content_type
        elif "wordprocessingml.document.main+xml" in lowered:
            kind, main_content_type = "docx", content_type
        elif "ms-word.document.macroenabled.main+xml" in lowered:
            kind, main_content_type = "docm", content_type
        elif "spreadsheetml.sheet.main+xml" in lowered:
            kind, main_content_type = "xlsx", content_type
        elif "ms-excel.sheet.macroenabled.main+xml" in lowered:
            kind, main_content_type = "xlsm", content_type

    def lookup(part: str) -> str | None:
        if part in overrides:
            return overrides[part]
        extension = part.rsplit(".", 1)[-1].lower() if "." in part else ""
        return defaults.get(extension)

    return {
        "overrides": overrides,
        "defaults": defaults,
        "main_content_type": main_content_type,
        "kind": kind,
        "lookup": lookup,
    }


def parse_rels_path_to_source(rels_path: str) -> str:
    if rels_path == "_rels/.rels":
        return ""
    directory, filename = posixpath.split(rels_path)
    if posixpath.basename(directory) == "_rels" and filename.endswith(".rels"):
        return posixpath.join(posixpath.dirname(directory), filename[: -len(".rels")])
    return rels_path


def collect_external_links(entries: dict[str, bytes]) -> list[dict[str, Any]]:
    links: list[dict[str, Any]] = []
    for name, data in sorted(entries.items()):
        if not name.endswith(".rels"):
            continue
        try:
            root = parse_xml_bytes(data, name)
        except Exception:
            continue
        source_part = parse_rels_path_to_source(name)
        for element in root:
            if element.tag != f"{{{REL_NS}}}Relationship":
                continue
            if element.get("TargetMode") != "External":
                continue
            target = element.get("Target") or ""
            info = sanitize_url(target)
            links.append(
                {
                    "source_part": source_part,
                    "rel_id": element.get("Id"),
                    "rel_type": _short_rel_type(element.get("Type") or ""),
                    "target": info["sanitized"],
                    "scheme": info["scheme"],
                    "host": info["host"],
                    "has_query": info["has_query"],
                    "has_fragment": info["has_fragment"],
                    "has_userinfo": info["has_userinfo"],
                    "fetched": False,
                }
            )
    return links


def extract_xml_texts(root: ET.Element) -> str:
    paragraphs = []
    for paragraph in root.iter(f"{{{A_NS}}}p"):
        text = "".join(node.text or "" for node in paragraph.iter(f"{{{A_NS}}}t"))
        if text.strip():
            paragraphs.append(text)
    return "\n".join(paragraphs)


def extract_pptx_metadata(entries: dict[str, bytes]) -> dict[str, Any]:
    metadata: dict[str, Any] = {}
    core = entries.get("docProps/core.xml")
    if core is not None:
        try:
            root = parse_xml_bytes(core, "docProps/core.xml")
        except Exception:
            root = None
        if root is not None:
            mapping = {
                "title": "{http://purl.org/dc/elements/1.1/}title",
                "creator": "{http://purl.org/dc/elements/1.1/}creator",
                "subject": "{http://purl.org/dc/elements/1.1/}subject",
                "description": "{http://purl.org/dc/elements/1.1/}description",
                "keywords": "{http://schemas.openxmlformats.org/package/2006/metadata/core-properties}keywords",
                "category": "{http://schemas.openxmlformats.org/package/2006/metadata/core-properties}category",
                "last_modified_by": "{http://schemas.openxmlformats.org/package/2006/metadata/core-properties}lastModifiedBy",
                "revision": "{http://schemas.openxmlformats.org/package/2006/metadata/core-properties}revision",
                "created": "{http://purl.org/dc/terms/}created",
                "modified": "{http://purl.org/dc/terms/}modified",
            }
            for key, tag in mapping.items():
                element = root.find(tag)
                if element is not None:
                    metadata[key] = element.text or ""
            metadata["raw_core_xml_chars"] = len(core)
    app = entries.get("docProps/app.xml")
    if app is not None:
        try:
            root = parse_xml_bytes(app, "docProps/app.xml")
        except Exception:
            root = None
        if root is not None:
            app_map = {}
            for element in root:
                app_map[_local_name(element.tag)] = element.text or ""
            for key in ("Application", "AppVersion", "PresentationFormat", "Slides", "Company"):
                if key in app_map:
                    metadata[key] = app_map[key]
    return metadata


# --------------------------------------------------------------------------
# PPTX analysis
# --------------------------------------------------------------------------


def _font_entry(
    name: str, installed: set[str], embedded_names: set[str], sources: set[str]
) -> dict[str, Any]:
    embedded = name in embedded_names
    installed_flag = font_installed(name, installed)
    return {
        "name": name,
        "embedded_in_package": embedded,
        "installed_system_font_heuristic": installed_flag,
        "missing": (not embedded) and (not installed_flag),
        "sources": sorted(sources),
    }


def analyze_pptx(
    entries: dict[str, bytes],
    result: dict[str, Any],
    installed_fonts: set[str],
) -> dict[str, Any]:
    ct_info = content_type_map(entries)
    lookup = ct_info["lookup"]
    presentation_part = "ppt/presentation.xml"
    presentation_data = entries.get(presentation_part)
    if presentation_data is None:
        return reject(result, "corrupt", "presentation part ppt/presentation.xml is missing")

    try:
        presentation = parse_xml_bytes(presentation_data, presentation_part)
    except Exception as exc:
        return reject(result, "corrupt", f"presentation.xml parse failed: {exc}")

    presentation_rels = parse_relationships(entries, presentation_part)
    rel_by_id = {rel["id"]: rel for rel in presentation_rels}

    slide_parts: list[str] = []
    slide_id_list = presentation.find(f"{{{P_NS}}}sldIdLst")
    if slide_id_list is not None:
        ids = [child for child in slide_id_list if child.tag == f"{{{P_NS}}}sldId"]
    else:
        ids = []
    for slide_id in ids:
        rid = slide_id.get(f"{{{R_NS}}}id")
        rel = rel_by_id.get(rid or "")
        if rel is None:
            continue
        target = rel["target"]
        if rel["target_mode"] == "External":
            continue
        slide_parts.append(resolve_target(presentation_part, target))

    if not slide_parts:
        return reject(result, "corrupt", "presentation contains no resolvable slides")
    if len(slide_parts) > MAX_SLIDES:
        result["security"]["over_limit"] = True
        return reject(
            result,
            "over_limit_slides",
            f"slide count {len(slide_parts)} exceeds experiment limit {MAX_SLIDES}",
        )

    # Theme font defaults (informational; theme defaults are not counted as
    # explicitly declared missing fonts unless installed probe also fails).
    theme_fonts: set[str] = set()
    theme_part = next(
        (name for name in sorted(entries) if name.startswith("ppt/theme/theme") and name.endswith(".xml")),
        None,
    )
    if theme_part is not None:
        try:
            theme_root = parse_xml_bytes(entries[theme_part], theme_part)
            font_scheme = theme_root.find(f".//{{{A_NS}}}fontScheme")
            if font_scheme is not None:
                for family in ("majorFont", "minorFont"):
                    node = font_scheme.find(f"{{{A_NS}}}{family}")
                    if node is None:
                        continue
                    for script in ("latin", "ea", "cs"):
                        typeface = node.find(f"{{{A_NS}}}{script}")
                        if typeface is not None and typeface.get("typeface"):
                            theme_fonts.add(typeface.get("typeface") or "")
        except Exception:
            pass

    embedded_font_names: set[str] = set()
    for element in presentation.iter(f"{{{P_NS}}}embeddedFont"):
        font = element.find(f"{{{P_NS}}}font")
        if font is not None and font.get("typeface"):
            embedded_font_names.add(font.get("typeface") or "")
    font_parts = [name for name in entries if name.startswith("ppt/fonts/")]
    if font_parts:
        add_feature(result, "embedded_fonts")

    declared_sources: dict[str, set[str]] = {}
    declared_pages: dict[str, set[int]] = {}

    def add_declared_font(name: str, source: str, page: int | None) -> None:
        name = (name or "").strip()
        if not name or name.startswith("+"):
            return
        declared_sources.setdefault(name, set()).add(source)
        if page is not None:
            declared_pages.setdefault(name, set()).add(page)

    def add_theme_font(name: str) -> None:
        name = (name or "").strip()
        if not name:
            return
        declared_sources.setdefault(name, set()).add("theme_default")
        add_declared_font(name, "theme_default", None)

    full_text_chars = 0
    notes_chars = 0
    slide_has_text = False

    for page_index, slide_part in enumerate(slide_parts, start=1):
        slide_data = entries.get(slide_part)
        if slide_data is None:
            add_issue(result, "corrupt", "blocking", f"slide part missing: {slide_part}")
            continue
        try:
            slide_root = parse_xml_bytes(slide_data, slide_part)
        except Exception as exc:
            add_issue(result, "corrupt", "blocking", f"slide parse failed: {slide_part}: {exc}")
            continue
        slide_rels = parse_relationships(entries, slide_part)
        external_slide_links = [
            link for link in collect_external_links(entries) if link["source_part"] == slide_part
        ]

        paragraphs: list[str] = []
        for paragraph in slide_root.iter(f"{{{A_NS}}}p"):
            text = "".join(node.text or "" for node in paragraph.iter(f"{{{A_NS}}}t"))
            if text.strip():
                paragraphs.append(text)
        slide_text = "\n".join(paragraphs)
        full_text_chars += len(slide_text)
        if slide_text.strip():
            slide_has_text = True

        # Notes are a separate part via the notesSlide relationship.
        notes_texts: list[str] = []
        for rel in slide_rels:
            if rel["type"].endswith("/notesSlide"):
                notes_part = resolve_target(slide_part, rel["target"])
                notes_data = entries.get(notes_part)
                if notes_data is not None:
                    try:
                        notes_root = parse_xml_bytes(notes_data, notes_part)
                        notes_text = extract_xml_texts(notes_root)
                        if notes_text.strip():
                            notes_texts.append(notes_text)
                            notes_chars += len(notes_text)
                            add_feature(result, "notes")
                        for element in notes_root.iter():
                            if element.tag in (
                                f"{{{A_NS}}}latin",
                                f"{{{A_NS}}}ea",
                                f"{{{A_NS}}}cs",
                            ):
                                add_declared_font(
                                    element.get("typeface") or "",
                                    f"notes:{notes_part}",
                                    page_index,
                                )
                    except Exception as exc:
                        add_issue(result, "corrupt", "warning", f"notes parse failed: {notes_part}: {exc}")

        # Explicit fonts in the slide.
        for element in slide_root.iter():
            if element.tag in (f"{{{A_NS}}}latin", f"{{{A_NS}}}ea", f"{{{A_NS}}}cs"):
                add_declared_font(element.get("typeface") or "", f"slide:{slide_part}", page_index)

        shape_counts = {
            "sp": len(slide_root.findall(f".//{{{P_NS}}}sp")),
            "pic": len(slide_root.findall(f".//{{{P_NS}}}pic")),
            "graphicFrame": len(slide_root.findall(f".//{{{P_NS}}}graphicFrame")),
            "grpSp": len(slide_root.findall(f".//{{{P_NS}}}grpSp")),
            "cxnSp": len(slide_root.findall(f".//{{{P_NS}}}cxnSp")),
            "tables": len(slide_root.findall(f".//{{{A_NS}}}tbl")),
        }
        if shape_counts["sp"] or shape_counts["cxnSp"]:
            add_feature(result, "shapes")
        if shape_counts["pic"]:
            add_feature(result, "image")
        if shape_counts["tables"]:
            add_feature(result, "table")

        chart_parts: list[str] = []
        diagram_parts: list[str] = []
        for rel in slide_rels:
            shortType = _short_rel_type(rel["type"])
            if shortType == "chart":
                chart_parts.append(resolve_target(slide_part, rel["target"]))
            elif shortType.startswith("diagram"):
                diagram_parts.append(resolve_target(slide_part, rel["target"]))
        if chart_parts:
            add_feature(result, "chart")
        if diagram_parts:
            add_feature(result, "smartart")

        ole_in_slide = any(
            _local_name(element.tag) == "oleObj" for element in slide_root.iter()
        ) or any(_short_rel_type(rel["type"]) == "oleObject" for rel in slide_rels)
        if ole_in_slide:
            result["security"]["embedded_ole_present"] = True
            add_feature(result, "embedded_ole")

        audio_shapes = sum(1 for _ in slide_root.iter(f"{{{A_NS}}}audioFile"))
        video_shapes = sum(1 for _ in slide_root.iter(f"{{{A_NS}}}videoFile"))
        if audio_shapes or any(_short_rel_type(rel["type"]) == "audio" for rel in slide_rels):
            add_feature(result, "audio")
        if video_shapes or any(_short_rel_type(rel["type"]) == "video" for rel in slide_rels):
            add_feature(result, "video")

        timing = slide_root.find(f"{{{P_NS}}}timing")
        transition = slide_root.find(f"{{{P_NS}}}transition")
        effect_count = sum(
            1 for node in slide_root.iter(f"{{{P_NS}}}cTn") if node.get("presetClass")
        )
        media_timing_nodes = 0
        if timing is not None:
            media_timing_nodes = sum(
                1
                for node in timing.iter()
                if _local_name(node.tag) in ("audio", "video")
            )
        transition_type = None
        if transition is not None:
            children = list(transition)
            transition_type = _local_name(children[0].tag) if children else None
        if timing is not None and effect_count:
            add_feature(result, "animation")
        if timing is not None and media_timing_nodes:
            add_feature(result, "media_timing")
        if transition is not None:
            add_feature(result, "transition")

        hidden = (slide_root.get("show") or "1") == "0"
        if hidden:
            add_feature(result, "hidden_slide")

        external_slide_images = [
            link for link in external_slide_links if link["rel_type"] == "image"
        ]
        external_slide_links_all = external_slide_links

        complex_reasons: list[str] = []
        if chart_parts:
            complex_reasons.append("chart")
        if diagram_parts:
            complex_reasons.append("smartart")
        if ole_in_slide:
            complex_reasons.append("ole")
        if audio_shapes or video_shapes:
            complex_reasons.append("media")
        if effect_count or transition is not None:
            complex_reasons.append("animation_or_transition")
        if external_slide_images:
            complex_reasons.append("external_linked_object")

        simple_object_count = (
            shape_counts["sp"] + shape_counts["pic"] + shape_counts["tables"]
        )
        if complex_reasons:
            status = "mixed" if (slide_has_text or simple_object_count > 0) else "visual_only"
        else:
            status = "editable" if (slide_has_text or simple_object_count > 0) else "visual_only"

        losses: list[dict[str, Any]] = []
        for chart_part in sorted(set(chart_parts)):
            losses.append(
                {
                    "page": page_index,
                    "object": "chart",
                    "part": chart_part,
                    "disposition": "flatten_to_visual_object",
                    "detail": "Native chart structure is a visual-flatten candidate; editable chart reconstruction was not verified.",
                }
            )
        for diagram_part in sorted(set(diagram_parts)):
            losses.append(
                {
                    "page": page_index,
                    "object": "smartart_or_diagram",
                    "part": diagram_part,
                    "disposition": "flatten_to_visual_object",
                    "detail": "SmartArt/diagram reconstruction was not verified; expected to be flattened visually.",
                }
            )
        if audio_shapes or any(_short_rel_type(rel["type"]) == "audio" for rel in slide_rels):
            losses.append(
                {
                    "page": page_index,
                    "object": "audio",
                    "part": None,
                    "disposition": "presence_recorded_import_not_verified",
                    "detail": "Audio shape/relationship detected; the analyzer does not decode or import audio into DocumentIR.",
                }
            )
        if video_shapes or any(_short_rel_type(rel["type"]) == "video" for rel in slide_rels):
            losses.append(
                {
                    "page": page_index,
                    "object": "video",
                    "part": None,
                    "disposition": "presence_recorded_import_not_verified",
                    "detail": "Video shape/relationship detected; not decoded or imported by the analyzer.",
                }
            )
        if effect_count:
            losses.append(
                {
                    "page": page_index,
                    "object": "animation",
                    "part": slide_part,
                    "disposition": "mapping_unverified",
                    "detail": f"{effect_count} animation effect node(s) detected; mapping to a controlled AnimationSpec was not verified.",
                }
            )
        if transition is not None:
            losses.append(
                {
                    "page": page_index,
                    "object": "transition",
                    "part": slide_part,
                    "disposition": "mapping_unverified",
                    "detail": f"Slide transition ({transition_type or 'unknown'}) detected; timing/cue conversion was not verified.",
                }
            )
        for link in external_slide_links_all:
            losses.append(
                {
                    "page": page_index,
                    "object": f"external_{link['rel_type']}",
                    "part": link["source_part"],
                    "disposition": "blocked_not_fetched",
                    "detail": f"External target was not fetched; target={link['target']}",
                }
            )
        if hidden:
            losses.append(
                {
                    "page": page_index,
                    "object": "hidden_slide",
                    "part": slide_part,
                    "disposition": "reported_hidden",
                    "detail": "Slide has show=0; included in analysis and flagged as hidden.",
                }
            )

        page = {
            "index": page_index,
            "part": slide_part,
            "hidden": hidden,
            "text": slide_text,
            "text_chars": len(slide_text),
            "notes": "\n".join(notes_texts),
            "shape_counts": shape_counts,
            "chart_parts": sorted(set(chart_parts)),
            "diagram_parts": sorted(set(diagram_parts)),
            "audio_shapes": audio_shapes,
            "video_shapes": video_shapes,
            "has_ole_object": ole_in_slide,
            "animation": {
                "has_timing": timing is not None,
                "effect_count": effect_count,
                "media_timing_nodes": media_timing_nodes,
                "has_transition": transition is not None,
                "transition_type": transition_type,
            },
            "external_links": [
                {
                    "rel_type": link["rel_type"],
                    "target": link["target"],
                    "source_part": link["source_part"],
                }
                for link in external_slide_links_all
            ],
            "status": status,
            "status_basis": complex_reasons,
            "losses": losses,
        }
        result["pages"].append(page)
        result["loss_report"].extend(losses)
        result["external_links"].extend(external_slide_links_all)
        if notes_texts:
            result["notes"].append({"page": page_index, "text": "\n".join(notes_texts)})

    # Theme/default fonts are informational but still useful for missing-font
    # triage; only slide/notes-declared fonts are counted as missing fonts.
    for name in sorted(theme_fonts):
        add_theme_font(name)

    fonts: list[dict[str, Any]] = []
    missing_fonts: list[str] = []
    for name in sorted(declared_sources):
        entry = _font_entry(name, installed_fonts, embedded_font_names, declared_sources[name])
        entry["declared_pages"] = sorted(declared_pages.get(name, set()))
        fonts.append(entry)
        explicitly_declared = any(
            source.startswith(("slide:", "notes:")) for source in declared_sources[name]
        )
        if entry["missing"] and explicitly_declared:
            missing_fonts.append(name)
            add_issue(
                result,
                "missing_font",
                "warning",
                f"font '{name}' is declared in slide content but is not embedded in the package and was not found by the system-font heuristic",
            )
            for page_index in sorted(declared_pages.get(name, set())):
                result["loss_report"].append(
                    {
                        "page": page_index,
                        "object": "font",
                        "part": None,
                        "disposition": "font_fallback_required",
                        "detail": f"Requested font '{name}' is unavailable; fallback rendering may change glyph metrics/wrapping.",
                    }
                )
    result["fonts"] = fonts
    result["missing_fonts"] = missing_fonts

    external_all = collect_external_links(entries)
    result["external_links"] = external_all
    if external_all:
        add_feature(result, "external_links")
        result["security"]["external_link_count"] = len(external_all)
        add_issue(
            result,
            "external_links",
            "warning",
            f"{len(external_all)} external relationship(s) detected; targets are redacted and were not fetched",
        )

    # Media and embedded package inventory (never executed/opened).
    media: list[dict[str, Any]] = []
    for name in sorted(entries):
        if name.startswith("ppt/media/"):
            content_type = lookup(name) or ""
            if content_type.startswith("audio/"):
                kind = "audio"
            elif content_type.startswith("video/"):
                kind = "video"
            elif content_type.startswith("image/"):
                kind = "image"
            else:
                kind = "other"
            media.append(
                {
                    "part": name,
                    "content_type": content_type,
                    "bytes": len(entries[name]),
                    "kind": kind,
                }
            )
    result["media"] = media
    if any(item["kind"] == "audio" for item in media):
        add_feature(result, "audio")
    if any(item["kind"] == "video" for item in media):
        add_feature(result, "video")

    embedded: list[dict[str, Any]] = []
    for name in sorted(entries):
        if name.startswith("ppt/embeddings/"):
            content_type = lookup(name) or ""
            if "oleObject" in content_type:
                classification = "ole_object"
            elif "spreadsheet" in content_type:
                classification = "embedded_spreadsheet_package"
            else:
                classification = "embedded_package"
            embedded.append(
                {
                    "part": name,
                    "content_type": content_type,
                    "bytes": len(entries[name]),
                    "classification": classification,
                    "opened": False,
                }
            )
    result["embedded_parts"] = embedded
    if any(item["classification"] == "embedded_spreadsheet_package" for item in embedded):
        add_feature(result, "embedded_spreadsheet_package")

    result["metadata"] = extract_pptx_metadata(entries)
    result["page_status_summary"] = summarize_page_status(result["pages"])
    result["text"]["slide_or_page_text_chars"] = full_text_chars
    result["text"]["notes_chars"] = notes_chars
    result["text"]["total_chars"] = full_text_chars + notes_chars
    if slide_has_text:
        add_feature(result, "text")
    if result["pages"]:
        add_feature(result, "slides")

    return finalize_decision(result)


# --------------------------------------------------------------------------
# PDF analysis
# --------------------------------------------------------------------------


def _pdf_font_embedded(font_object: Any) -> bool:
    subtype = str(font_object.get("/Subtype", ""))
    if subtype == "/Type3":
        return True
    descriptors = []
    descriptor = font_object.get("/FontDescriptor")
    if descriptor is not None:
        descriptors.append(descriptor.get_object())
    if subtype == "/Type0":
        descendants = font_object.get("/DescendantFonts")
        if descendants is not None:
            try:
                for descendant in descendants.get_object() or []:
                    descendant_object = descendant.get_object()
                    child_descriptor = descendant_object.get("/FontDescriptor")
                    if child_descriptor is not None:
                        descriptors.append(child_descriptor.get_object())
            except Exception:
                pass
    for item in descriptors:
        for key in ("/FontFile", "/FontFile2", "/FontFile3"):
            if key in item:
                return True
    return False


def _pdf_font_name(font_object: Any) -> str:
    base = str(font_object.get("/BaseFont", "")).lstrip("/")
    if base.startswith("#"):
        try:
            base = bytes.fromhex(base[1:].replace("#", "")).decode("latin-1")
        except Exception:
            pass
    return SUBSET_PREFIX_PATTERN.sub("", base)


def analyze_pdf(
    data: bytes,
    result: dict[str, Any],
) -> dict[str, Any]:
    if PdfReader is None:
        return reject(result, "missing_dependency", "pypdf is not available")
    if not data.startswith(b"%PDF-"):
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", "missing PDF header")
    tail = data[-2048:]
    if b"%%EOF" not in tail:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", "PDF is truncated or lacks the %%EOF marker")
    if b"startxref" not in tail:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", "PDF lacks a startxref marker")

    try:
        reader = PdfReader(io.BytesIO(data), strict=False)
    except Exception as exc:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", f"PDF parse failed: {type(exc).__name__}: {exc}")

    if reader.is_encrypted:
        result["security"]["encrypted"] = True
        return reject(
            result,
            "encrypted",
            "PDF is encrypted; this experiment rejects it without attempting decryption",
        )

    try:
        page_count = len(reader.pages)
    except Exception as exc:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", f"PDF page tree parse failed: {type(exc).__name__}: {exc}")

    if page_count > MAX_PDF_PAGES:
        result["security"]["over_limit"] = True
        return reject(
            result,
            "over_limit_pages",
            f"PDF page count {page_count} exceeds experiment limit {MAX_PDF_PAGES}",
        )

    metadata: dict[str, Any] = {}
    try:
        raw_metadata = reader.metadata or {}
        for key, value in raw_metadata.items():
            clean_key = str(key).lstrip("/")
            metadata[clean_key] = str(value)
    except Exception:
        pass
    result["metadata"] = {"pdf_version": str(reader.pdf_header), **metadata}

    aggregated_fonts: dict[str, dict[str, Any]] = {}
    all_links: list[dict[str, Any]] = []
    total_text_chars = 0
    image_pages = 0
    vector_pages = 0
    any_text = False

    for page_index, page in enumerate(reader.pages, start=1):
        try:
            text = page.extract_text() or ""
        except Exception as exc:
            text = ""
            add_issue(result, "corrupt", "warning", f"page {page_index} text extraction failed: {exc}")
        stripped_text = text.strip()
        if stripped_text:
            any_text = True
            add_feature(result, "text")
            add_feature(result, "text_layer")
        total_text_chars += len(text)

        resources = None
        try:
            resources_ref = page.get("/Resources")
            if resources_ref is not None:
                resources = resources_ref.get_object()
        except Exception:
            resources = None

        page_fonts: list[dict[str, Any]] = []
        if resources is not None:
            font_dict = resources.get("/Font")
            if font_dict is not None:
                try:
                    for font_key, font_ref in font_dict.get_object().items():
                        try:
                            font_object = font_ref.get_object()
                        except Exception:
                            continue
                        name = _pdf_font_name(font_object)
                        subtype = str(font_object.get("/Subtype", "")).lstrip("/")
                        embedded = _pdf_font_embedded(font_object)
                        standard = name in STANDARD_14_FONTS
                        missing = (not embedded) and (not standard)
                        entry = aggregated_fonts.setdefault(
                            name,
                            {
                                "name": name,
                                "subtypes": [],
                                "embedded": True,
                                "standard_14": standard,
                                "missing": False,
                                "pages": [],
                                "resource_names": [],
                            },
                        )
                        # If any occurrence is embedded, treat the family as embedded.
                        entry["embedded"] = entry["embedded"] and embedded
                        entry["missing"] = entry["missing"] or missing
                        entry["standard_14"] = entry["standard_14"] and standard
                        if page_index not in entry["pages"]:
                            entry["pages"].append(page_index)
                        if subtype not in entry["subtypes"]:
                            entry["subtypes"].append(subtype)
                        if font_key not in entry["resource_names"]:
                            entry["resource_names"].append(str(font_key))
                        page_fonts.append(
                            {
                                "name": name,
                                "subtype": subtype,
                                "embedded": embedded,
                                "standard_14": standard,
                            }
                        )
                except Exception:
                    pass

        image_count = 0
        if resources is not None:
            xobjects = resources.get("/XObject")
            if xobjects is not None:
                try:
                    for _name, ref in xobjects.get_object().items():
                        try:
                            obj = ref.get_object()
                        except Exception:
                            continue
                        if obj.get("/Subtype") == "/Image":
                            image_count += 1
                except Exception:
                    pass
        if image_count:
            add_feature(result, "image_only")
            image_pages += 1

        vector_count = 0
        try:
            contents = page.get_contents()
            if contents is not None:
                content_bytes = contents.get_data()
                vector_count = len(VECTOR_TOKEN_PATTERN.findall(content_bytes))
        except Exception:
            vector_count = 0
        if vector_count >= 2:
            add_feature(result, "vector_graphics")
            vector_pages += 1

        links: list[dict[str, Any]] = []
        try:
            annots = page.get("/Annots")
            if annots is not None:
                for annot_ref in annots.get_object():
                    annot = annot_ref.get_object()
                    if annot.get("/Subtype") != "/Link":
                        continue
                    action = annot.get("/A")
                    action_object = action.get_object() if action is not None else None
                    uri = None
                    action_type = None
                    if action_object is not None:
                        action_type = str(action_object.get("/S") or "")
                        if action_type == "/URI":
                            uri = str(action_object.get("/URI") or "")
                    if uri:
                        info = sanitize_url(uri)
                        link = {
                            "page": page_index,
                            "kind": "uri",
                            "target": info["sanitized"],
                            "scheme": info["scheme"],
                            "host": info["host"],
                            "has_query": info["has_query"],
                            "has_fragment": info["has_fragment"],
                            "has_userinfo": info["has_userinfo"],
                            "fetched": False,
                        }
                        links.append(link)
                        all_links.append(link)
                    else:
                        links.append(
                            {
                                "page": page_index,
                                "kind": "non_uri_link",
                                "action_type": action_type,
                                "target": None,
                                "fetched": False,
                            }
                        )
        except Exception:
            pass

        if not stripped_text:
            add_issue(
                result,
                "no_text_layer",
                "warning",
                f"page {page_index} has no extractable text layer",
            )
        if image_count and not stripped_text:
            add_feature(result, "scanned_image_like")
            add_issue(
                result,
                "ocr_required",
                "warning",
                f"page {page_index} appears image-only; OCR is a separate Job and was not run",
            )

        losses: list[dict[str, Any]] = []
        losses.append(
            {
                "page": page_index,
                "object": "page",
                "part": None,
                "disposition": "visual_only_page",
                "detail": "PDF pages are treated as visual pages; no fully editable reconstruction is claimed.",
            }
        )
        if stripped_text:
            losses.append(
                {
                    "page": page_index,
                    "object": "text_layer",
                    "part": None,
                    "disposition": "extracted_for_reference_only",
                    "detail": "Text and coordinates can be extracted for search/reference; editable object reconstruction is not implemented/verified.",
                }
            )
        if image_count:
            losses.append(
                {
                    "page": page_index,
                    "object": "raster_images",
                    "part": None,
                    "disposition": "page_visual_content",
                    "detail": f"{image_count} image XObject(s) detected on the page; OCR/text reconstruction not performed.",
                }
            )
        if vector_count >= 2:
            losses.append(
                {
                    "page": page_index,
                    "object": "vector_graphics",
                    "part": None,
                    "disposition": "flattened_visual",
                    "detail": f"{vector_count} vector-operator hints detected; vector objects are not reconstructed as editable shapes.",
                }
            )
        for link in links:
            losses.append(
                {
                    "page": page_index,
                    "object": "external_link" if link.get("target") else "link_annotation",
                    "part": None,
                    "disposition": "blocked_not_fetched",
                    "detail": f"Link annotation target={link.get('target')} was not fetched.",
                }
            )

        page_width = page_height = None
        try:
            box = page.get("/MediaBox")
            if box is not None:
                values = [float(value) for value in box.get_object()]
                if len(values) == 4:
                    page_width = round(values[2] - values[0], 2)
                    page_height = round(values[3] - values[1], 2)
        except Exception:
            pass

        result["pages"].append(
            {
                "index": page_index,
                "text": text,
                "text_chars": len(text),
                "has_text_layer": bool(stripped_text),
                "fonts": page_fonts,
                "image_count": image_count,
                "vector_operator_hints": vector_count,
                "links": links,
                "page_size_points": {"width": page_width, "height": page_height},
                "status": "visual_only",
                "status_basis": ["pdf_page_visual_primary"],
                "losses": losses,
            }
        )
        result["loss_report"].extend(losses)

    result["fonts"] = sorted(aggregated_fonts.values(), key=lambda item: item["name"])
    result["missing_fonts"] = [
        item["name"] for item in result["fonts"] if item.get("missing")
    ]
    for name in result["missing_fonts"]:
        add_issue(
            result,
            "missing_font",
            "warning",
            f"font '{name}' is not embedded and is not a PDF standard-14 font; rendering fallback is unverified",
        )

    result["external_links"] = all_links
    if all_links:
        add_feature(result, "external_links")
        result["security"]["external_link_count"] = len(all_links)
        add_issue(
            result,
            "external_links",
            "warning",
            f"{len(all_links)} URI link annotation(s) detected; targets are redacted and were not fetched",
        )
    result["metadata"]["page_count"] = page_count
    result["text"] = {
        "total_chars": total_text_chars,
        "slide_or_page_text_chars": total_text_chars,
        "notes_chars": 0,
    }
    result["page_status_summary"] = summarize_page_status(result["pages"])
    if any_text:
        add_feature(result, "text_layer")
    add_feature(result, "pdf_pages")
    result["text"]["pages_with_text"] = sum(
        1 for page in result["pages"] if page["has_text_layer"]
    )
    result["text"]["pages_with_images"] = image_pages
    result["text"]["pages_with_vector_hints"] = vector_pages

    if not any_text:
        add_feature(result, "no_text_layer")
    return finalize_decision(result)


# --------------------------------------------------------------------------
# Per-fixture dispatch
# --------------------------------------------------------------------------


def analyze_file(
    path: Path,
    fixture_id: str,
    manifest_entry: dict[str, Any] | None,
    installed_fonts: set[str],
) -> dict[str, Any]:
    data = path.read_bytes()
    result = new_result(fixture_id, path.name, data, manifest_entry)
    container = sniff_container(data)
    result["detected"]["container"] = container

    if container == "pdf":
        result["detected"]["kind"] = "pdf"
        result["detected"]["content_type"] = "application/pdf"
        result["detected"]["extension_matches"] = path.suffix.lower() == ".pdf"
        return analyze_pdf(data, result)

    if container == "ole_compound":
        result["security"]["encrypted"] = True
        result["security"]["corrupt"] = False
        return reject(
            result,
            "unsupported_container",
            "legacy OLE compound container (legacy Office or encrypted OOXML) is not supported by this slice",
        )

    if container != "zip":
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", "unrecognized container magic")

    # ZIP/OOXML pre-scan: limits and path validation before any XML parsing or
    # content extraction. Nothing is ever written to disk from the archive.
    try:
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            infos = archive.infolist()
    except (zipfile.BadZipFile, OSError, ValueError) as exc:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", f"invalid ZIP central directory: {type(exc).__name__}: {exc}")

    if len(infos) > MAX_ZIP_ENTRIES:
        result["security"]["zip_bomb"] = True
        return reject(
            result,
            "zip_bomb",
            f"ZIP entry count {len(infos)} exceeds limit {MAX_ZIP_ENTRIES}",
        )
    total_uncompressed = sum(info.file_size for info in infos)
    if total_uncompressed > MAX_ZIP_UNCOMPRESSED_BYTES:
        result["security"]["zip_bomb"] = True
        return reject(
            result,
            "zip_bomb",
            f"ZIP uncompressed total {total_uncompressed} bytes exceeds limit {MAX_ZIP_UNCOMPRESSED_BYTES}",
        )
    ratio_violations = []
    for info in infos:
        if info.file_size < COMPRESSION_RATIO_MIN_UNCOMPRESSED:
            continue
        if info.compress_size <= 0:
            ratio_violations.append((info.filename, info.file_size, 0.0))
            continue
        ratio = info.file_size / info.compress_size
        if ratio > MAX_ZIP_COMPRESSION_RATIO:
            ratio_violations.append((info.filename, info.file_size, ratio))
    if ratio_violations:
        result["security"]["zip_bomb"] = True
        detail = ", ".join(
            f"{name}:{size}/{ratio:.1f}x" for name, size, ratio in ratio_violations[:3]
        )
        return reject(
            result,
            "zip_bomb",
            f"ZIP compression ratio exceeds limit {MAX_ZIP_COMPRESSION_RATIO}x for large members: {detail}",
        )
    unsafe_names = [info.filename for info in infos if unsafe_member_name(info.filename)]
    if unsafe_names:
        result["security"]["path_traversal"] = True
        return reject(
            result,
            "path_traversal",
            f"unsafe archive member name(s): {unsafe_names[:5]}",
        )
    if any(info.flag_bits & 0x1 for info in infos):
        result["security"]["encrypted"] = True
        return reject(result, "encrypted_zip_entry", "ZIP package has encrypted entries")

    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        entries = {}
        for info in infos:
            if info.is_dir():
                continue
            entries[info.filename] = archive.read(info.filename)

    for name, entry_data in entries.items():
        if name.lower().endswith((".xml", ".rels")):
            if len(entry_data) > MAX_XML_PART_BYTES:
                result["security"]["over_limit"] = True
                return reject(
                    result,
                    "over_limit_xml_part",
                    f"XML part {name} size {len(entry_data)} exceeds limit {MAX_XML_PART_BYTES}",
                )
    dtd_parts = [
        name
        for name, entry_data in entries.items()
        if name.lower().endswith((".xml", ".rels")) and xml_has_dtd(entry_data)
    ]
    if dtd_parts:
        result["security"]["xml_dtd_entity"] = True
        result["detected"]["kind"] = "ooxml_unsafe_xml"
        return reject(
            result,
            "xml_dtd_entity",
            f"XML DTD/ENTITY declaration found in: {dtd_parts[:5]}",
        )

    if "[Content_Types].xml" not in entries:
        result["detected"]["kind"] = "zip_unknown"
        return reject(result, "unsupported_format", "ZIP package has no [Content_Types].xml")
    try:
        ct_info = content_type_map(entries)
    except Exception as exc:
        result["security"]["corrupt"] = True
        return reject(result, "corrupt", f"content types parse failed: {exc}")
    kind = ct_info["kind"]
    result["detected"]["kind"] = kind
    result["detected"]["content_type"] = ct_info["main_content_type"]
    expected_extension = FORMAT_EXTENSIONS.get(kind or "")
    result["detected"]["extension_matches"] = (
        expected_extension == path.suffix.lower() if expected_extension else None
    )

    lookup = ct_info["lookup"]
    vba_parts = [
        name
        for name in entries
        if name.lower().endswith("vbaproject.bin")
        or "vbaproject" in (lookup(name) or "").lower()
    ]
    macro_enabled_kind = kind in ("pptm", "docm", "xlsm")
    if macro_enabled_kind or vba_parts:
        result["security"]["macro_present"] = True
        add_feature(result, "macro")
        return reject(
            result,
            "macro",
            f"macro-enabled content detected (kind={kind}, vba_parts={vba_parts[:3]}); never executed, rejected",
        )

    activex_parts = [
        name
        for name in entries
        if "activex" in name.lower() or "activex" in (lookup(name) or "").lower()
    ]
    if activex_parts:
        result["security"]["activex_present"] = True
        return reject(
            result,
            "activex",
            f"ActiveX/content-control part detected: {activex_parts[:3]}; rejected",
        )

    ole_parts = [
        name
        for name in entries
        if "oleobject" in (lookup(name) or "").lower()
        or name.lower().startswith("ppt/embeddings/oleobject")
    ]
    if ole_parts:
        result["security"]["embedded_ole_present"] = True
        add_feature(result, "embedded_ole")
        return reject(
            result,
            "embedded_ole",
            f"embedded OLE object detected: {ole_parts[:3]}; never activated, rejected",
        )

    if kind != "pptx":
        return reject(
            result,
            "unsupported_format",
            f"OOXML kind '{kind}' is not analyzed by this PPTX/PDF slice",
        )

    return analyze_pptx(entries, result, installed_fonts)


# --------------------------------------------------------------------------
# Run over a fixture directory
# --------------------------------------------------------------------------


def build_harness_info(installed_fonts: set[str], font_method: str) -> dict[str, Any]:
    return {
        "name": "G03 document analysis harness",
        "version": 1,
        "experiment": EXPERIMENT_ID,
        "task_ref": TASK_REF,
        "scope": (
            "S0 experiment-only analysis slice. Not a production ImportAdapter, not a "
            "DocumentIR/ImportReport implementation, creates no Project/Revision/Analysis/Job, "
            "and produces no final import evidence."
        ),
        "limits": LIMITS,
        "font_probe": {
            "method": font_method,
            "installed_font_name_count": len(installed_fonts),
            "result_use": "heuristic only; absence is not proof a font is missing",
        },
        "capabilities": {
            "content_type_detection": True,
            "pptx_structure_analysis": True,
            "pptx_text_extraction": True,
            "pptx_notes_extraction": True,
            "pptx_metadata_extraction": True,
            "pptx_editable_reconstruction": False,
            "pptx_page_rendering": "not implemented in analyzer; see render_probe.py",
            "pdf_structure_metadata_extraction": True,
            "pdf_text_extraction": True,
            "pdf_page_rendering": "not implemented in analyzer; see render_probe.py",
            "pdf_editable_reconstruction": False,
            "ocr": False,
            "macro_ole_execution": False,
            "external_link_fetch": False,
        },
        "security_controls": [
            "ZIP entry count / total uncompressed size / compression-ratio pre-scan before extraction",
            "ZIP member path validation (absolute, drive-letter, backslash, '..' segments)",
            "XML DTD/ENTITY pre-scan before any XML parse",
            "OOXML macro / ActiveX / embedded OLE detection and rejection",
            "PDF header/%%EOF/startxref validation and encrypted-PDF rejection without decrypting",
            "PDF page-count limit before page analysis",
            "no extraction of archive members to disk",
            "no network fetch for external targets; URLs are redacted (no userinfo/query/fragment)",
            "macro/OLE/ActiveX content is never executed",
        ],
    }


def analyze_directory(
    fixtures_dir: Path,
    render_probe: dict[str, Any] | None = None,
) -> dict[str, Any]:
    manifest_path = fixtures_dir / "manifest.json"
    if not manifest_path.exists():
        raise FileNotFoundError(f"manifest not found: {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    installed_fonts, font_method = read_installed_font_names()
    results = []
    for entry in manifest.get("fixtures", []):
        path = fixtures_dir / entry["file"]
        result = analyze_file(path, entry["id"], entry, installed_fonts)
        if render_probe is not None:
            result["rendering"] = render_probe.get("fixtures", {}).get(entry["id"])
        results.append(result)
    return {
        "schema_version": SCHEMA_VERSION,
        "experiment": EXPERIMENT_ID,
        "task_ref": TASK_REF,
        "harness": build_harness_info(installed_fonts, font_method),
        "manifest_limits": manifest.get("limits"),
        "fixtures": results,
    }


def summarize_results(results: list[dict[str, Any]]) -> str:
    lines = []
    for result in results:
        codes = ",".join(issue["code"] for issue in result["issues"]) or "-"
        pages = result.get("page_status_summary") or {}
        lines.append(
            f"{result['id']}: decision={result['decision']} pages={pages or '-'} issues={codes}"
        )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--fixtures-dir",
        type=Path,
        default=Path(__file__).resolve().parents[1] / "fixtures",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parents[1] / "outputs" / "analysis.json",
    )
    parser.add_argument(
        "--render-probe",
        type=Path,
        default=None,
        help="Optional render-probe.json whose per-fixture rendering results are merged.",
    )
    args = parser.parse_args()
    render_probe = None
    if args.render_probe is not None:
        render_probe = json.loads(args.render_probe.read_text(encoding="utf-8"))
    report = analyze_directory(args.fixtures_dir, render_probe)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(summarize_results(report["fixtures"]))
    accepted = sum(1 for item in report["fixtures"] if item["decision"] != "rejected")
    rejected = len(report["fixtures"]) - accepted
    print(f"fixtures={len(report['fixtures'])} accepted={accepted} rejected={rejected}")
    print(f"analysis written to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
