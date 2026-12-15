#!/usr/bin/env python3
"""Generate synthetic G03 document fixtures and their manifest.

All fixtures are self-authored synthetic test data. The script deliberately
creates each failure/security sample (corrupt, macro indicator, zip bomb, path
traversal, DTD/entity, encrypted PDF, over-limit pages, external links) so the
G03 analysis harness can be exercised without third-party samples.

Requirements (see experiments/g03_docs/requirements.txt):
  python-pptx==1.0.2, pypdf==6.1.1, reportlab==4.4.4, pypdfium2==5.0.0,
  Pillow==13.0.0, lxml==6.2.1 (transitive for python-pptx).

Run from anywhere:
  experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/generate_fixtures.py
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import random
import re
import sys
import zipfile
from datetime import datetime, timezone
from pathlib import Path

from lxml import etree
from PIL import Image, ImageDraw, ImageFont
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.dml.color import RGBColor
from pptx.enum.chart import XL_CHART_TYPE
from pptx.enum.shapes import MSO_SHAPE
from pptx.opc.constants import RELATIONSHIP_TYPE as RT
from pptx.oxml.ns import nsdecls
from pptx.util import Inches, Pt
from reportlab.lib import colors
from reportlab.lib.pagesizes import A4
from reportlab.lib.pdfencrypt import StandardEncryption
from reportlab.lib.utils import ImageReader
from reportlab.pdfgen import canvas as rl_canvas

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from g03_common import (  # noqa: E402
    EXPERIMENT_ID,
    LICENSE,
    LIMITS,
    MAX_PDF_PAGES,
    ORIGIN,
    SCHEMA_VERSION,
    TASK_REF,
)

ROOT = SCRIPT_DIR.parent
DEFAULT_FIXTURES = ROOT / "fixtures"
DEFAULT_OUTPUTS = ROOT / "outputs"
FIXED_DT = datetime(2026, 12, 15, 0, 0, 0)
FIXED_ZIP_DATE = (2026, 12, 15, 0, 0, 0)
FIXED_UTC = "2026-12-15T00:00:00Z"

P_NS = "http://schemas.openxmlformats.org/presentationml/2006/main"
A_NS = "http://schemas.openxmlformats.org/drawingml/2006/main"
R_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"


# --------------------------------------------------------------------------
# Generic helpers
# --------------------------------------------------------------------------


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_zip_entries(path: Path) -> list[tuple[str, bytes]]:
    with zipfile.ZipFile(path) as archive:
        return [(info.filename, archive.read(info.filename)) for info in archive.infolist()]


def write_zip_entries(path: Path, entries: list[tuple[str, bytes]]) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, data in entries:
            info = zipfile.ZipInfo(name, date_time=FIXED_ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o600 << 16
            archive.writestr(info, data)


def replace_entry(entries: list[tuple[str, bytes]], name: str, data: bytes) -> None:
    for index, (entry_name, _) in enumerate(entries):
        if entry_name == name:
            entries[index] = (name, data)
            return
    raise KeyError(f"package entry not found: {name}")


def convert_media_entries_to_audio(entries: list[tuple[str, bytes]]) -> list[tuple[str, bytes]]:
    """Turn python-pptx ``add_movie`` scaffolding for a WAV into an audio shape.

    ``add_movie`` always creates a video relationship + ``a:videoFile``. For a
    WAV we rewrite the package to the audio equivalents (relationship type
    ``/audio``, ``a:audioFile``, timing ``p:audio``, ``.wav`` part name and
    ``audio/x-wav`` content type). This is a synthetic-fixture transformation,
    not a product importer.
    """
    converted: list[tuple[str, bytes]] = []
    for name, data in entries:
        if name.startswith("ppt/media/") and name.endswith(".vid"):
            name = name[:-4] + ".wav"
        if name == "[Content_Types].xml":
            root = etree.fromstring(data)
            ct_ns = "{http://schemas.openxmlformats.org/package/2006/content-types}"
            for element in root:
                if element.tag == ct_ns + "Default" and element.get("Extension") == "vid":
                    element.set("Extension", "wav")
                    element.set("ContentType", "audio/x-wav")
                if element.tag == ct_ns + "Override" and element.get("PartName", "").endswith(".vid"):
                    element.set("PartName", element.get("PartName")[:-4] + ".wav")
                    element.set("ContentType", "audio/x-wav")
            data = etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True)
        elif name.endswith(".rels"):
            root = etree.fromstring(data)
            for element in root:
                rel_type = element.get("Type", "")
                if rel_type.endswith("/video"):
                    element.set("Type", rel_type[: -len("video")] + "audio")
                target = element.get("Target", "")
                if target.endswith(".vid"):
                    element.set("Target", target[:-4] + ".wav")
            data = etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True)
        elif name.startswith("ppt/slides/slide") and name.endswith(".xml"):
            data = (
                data.replace(b"a:videoFile", b"a:audioFile")
                .replace(b"<p:video>", b"<p:audio>")
                .replace(b"</p:video>", b"</p:audio>")
                .replace(b"movie.vid", b"audio.wav")
            )
        converted.append((name, data))
    return converted


def normalize_embedded_xlsx(data: bytes) -> bytes:
    """Make python-pptx/XlsxWriter chart workbooks deterministic.

    The generated embedded workbook carries current-time values in
    docProps/core.xml; replacing them with the fixture timestamp keeps the
    fixture hashes reproducible. The inner ZIP is rewritten with fixed dates.
    """
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        inner_entries = [
            (info.filename, archive.read(info.filename)) for info in archive.infolist()
        ]
    normalized: list[tuple[str, bytes]] = []
    for name, payload in inner_entries:
        if name == "docProps/core.xml":
            payload = re.sub(
                rb"(<dcterms:(?:created|modified)[^>]*>)[^<]*(</dcterms:(?:created|modified)>)",
                rb"\g<1>2026-12-15T00:00:00Z\g<2>",
                payload,
            )
        normalized.append((name, payload))
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for name, payload in normalized:
            info = zipfile.ZipInfo(name, date_time=FIXED_ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o600 << 16
            archive.writestr(info, payload)
    return out.getvalue()


def save_pptx(prs: Presentation, path: Path, *, audio: bool = False) -> None:
    tmp = path.with_suffix(path.suffix + ".tmp")
    prs.save(tmp)
    entries = read_zip_entries(tmp)
    tmp.unlink()
    entries = [
        (name, normalize_embedded_xlsx(data) if name.lower().endswith(".xlsx") else data)
        for name, data in entries
    ]
    if audio:
        entries = convert_media_entries_to_audio(entries)
    write_zip_entries(path, entries)


# --------------------------------------------------------------------------
# Synthetic assets (self-authored, in-memory)
# --------------------------------------------------------------------------


def make_png_bytes(width: int = 640, height: int = 360) -> bytes:
    image = Image.new("RGB", (width, height), (247, 249, 252))
    draw = ImageDraw.Draw(image)
    for y in range(height):
        ratio = y / max(1, height - 1)
        color = (int(30 + 60 * ratio), int(100 + 80 * ratio), int(190 - 40 * ratio))
        draw.line([(0, y), (width, y)], fill=color)
    draw.rectangle([40, 40, width - 40, height - 40], outline=(255, 255, 255), width=4)
    draw.ellipse([60, 60, 220, 220], fill=(255, 255, 255), outline=(20, 60, 120), width=3)
    draw.polygon([(300, 60), (380, 210), (220, 210)], fill=(255, 214, 102), outline=(20, 60, 120))
    try:
        font = ImageFont.load_default(size=34)
        draw.text((60, 260), "G03 synthetic image", fill=(255, 255, 255), font=font)
    except Exception:  # pragma: no cover - Pillow always offers the default font
        draw.text((60, 260), "G03 synthetic image", fill=(255, 255, 255))
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def make_scan_jpeg_bytes() -> bytes:
    rng = random.Random(3303)
    width, height = 1240, 1754
    paper = (246, 244, 238)
    image = Image.new("RGB", (width, height), paper)
    draw = ImageDraw.Draw(image)
    title_font = ImageFont.load_default(size=36)
    body_font = ImageFont.load_default(size=23)
    draw.text((110, 110), "G03 SYNTHETIC SCANNED PAGE", fill=(32, 32, 32), font=title_font)
    draw.line([(110, 170), (1130, 170)], fill=(80, 80, 80), width=3)
    lines = [
        "This page is a raster image only.",
        "It intentionally contains no extractable text layer.",
        "OCR must be an independent Job and was NOT run for this fixture.",
        "Fixture origin: G03 self-authored synthetic scan.",
        "No third-party document, image, or font file is embedded.",
        "Generation: Pillow built-in default font + deterministic noise.",
    ]
    y = 230
    for line in lines:
        draw.text((110, y), line, fill=(45, 45, 45), font=body_font)
        y += 46
    draw.rectangle([110, 560, 1130, 760], outline=(70, 70, 70), width=3)
    draw.text((130, 590), "Synthetic chart placeholder", fill=(60, 60, 60), font=body_font)
    for step in range(6):
        bar_height = 40 + step * 22
        draw.rectangle(
            [150 + step * 150, 730 - bar_height, 240 + step * 150, 730],
            fill=(90, 110, 140),
        )
    draw.text((820, 1640), "G03-SCAN-001", fill=(120, 120, 120), font=body_font)
    for _ in range(3600):
        x = rng.randrange(width)
        y = rng.randrange(height)
        value = rng.randrange(150, 232)
        draw.point((x, y), fill=(value, value, value))
    image = image.rotate(-0.7, resample=Image.BICUBIC, expand=False, fillcolor=paper)
    out = io.BytesIO()
    image.save(out, "JPEG", quality=82, optimize=True)
    return out.getvalue()


def make_audio_icon_bytes() -> bytes:
    image = Image.new("RGBA", (240, 240), (255, 255, 255, 255))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle([12, 12, 228, 228], radius=24, fill=(31, 78, 121, 255))
    draw.polygon([(70, 120), (105, 90), (105, 150)], fill=(255, 255, 255, 255))
    draw.rectangle([105, 90, 135, 150], fill=(255, 255, 255, 255))
    draw.arc([120, 80, 190, 160], start=-55, end=55, fill=(255, 255, 255, 255), width=7)
    draw.arc([130, 64, 212, 176], start=-55, end=55, fill=(255, 255, 255, 255), width=7)
    try:
        font = ImageFont.load_default(size=34)
        draw.text((78, 178), "WAV", fill=(255, 255, 255, 255), font=font)
    except Exception:  # pragma: no cover
        draw.text((78, 178), "WAV", fill=(255, 255, 255, 255))
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def make_wav_bytes(seconds: float = 1.0, frequency: float = 440.0) -> bytes:
    import math
    import struct
    import wave

    sample_rate = 44100
    frame_count = int(sample_rate * seconds)
    frames = bytearray()
    amplitude = 6000
    for index in range(frame_count):
        value = int(amplitude * math.sin(2 * math.pi * frequency * index / sample_rate))
        frames += struct.pack("<h", value)
    out = io.BytesIO()
    with wave.open(out, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(sample_rate)
        wav.writeframes(bytes(frames))
    return out.getvalue()


# --------------------------------------------------------------------------
# PPTX fixtures
# --------------------------------------------------------------------------


def new_presentation() -> Presentation:
    prs = Presentation()
    prs.slide_width = Inches(13.333)
    prs.slide_height = Inches(7.5)
    core = prs.core_properties
    core.title = "G03 synthetic document-import fixture"
    core.author = "G03 experiment (self-authored synthetic data)"
    core.subject = "Synthetic fixture for document import loss and security analysis"
    core.comments = "Synthetic self-authored fixture; no third-party content."
    core.keywords = "G03; synthetic; document import"
    core.category = "experiment"
    core.created = FIXED_DT
    core.modified = FIXED_DT
    core.last_modified_by = "G03 fixture generator"
    core.revision = 1
    return prs


def _add_textbox(slide, left, top, width, height, paragraphs: list[tuple[str, str, int, bool]]):
    """Add a textbox. Each paragraph tuple is (text, font_name, size_pt, bold)."""
    box = slide.shapes.add_textbox(Inches(left), Inches(top), Inches(width), Inches(height))
    frame = box.text_frame
    frame.word_wrap = True
    for index, (text, font_name, size, bold) in enumerate(paragraphs):
        paragraph = frame.paragraphs[0] if index == 0 else frame.add_paragraph()
        run = paragraph.add_run()
        run.text = text
        run.font.name = font_name
        run.font.size = Pt(size)
        run.font.bold = bold
        run.font.color.rgb = RGBColor(0x1F, 0x2A, 0x37)
    return box


def _add_transition(slide) -> None:
    transition = etree.fromstring(
        f'<p:transition {nsdecls("p")}><p:fade/></p:transition>'
    )
    slide_element = slide._element
    clr_map = slide_element.find(f"{{{P_NS}}}clrMapOvr")
    position = list(slide_element).index(clr_map) + 1 if clr_map is not None else len(slide_element)
    slide_element.insert(position, transition)


APPEAR_TIMING_TEMPLATE = """<p:timing xmlns:p="{p}" xmlns:a="{a}" xmlns:r="{r}">
  <p:tnLst>
    <p:par>
      <p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot">
        <p:childTnLst>
          <p:seq concurrent="1" nextAc="seek">
            <p:cTn id="2" dur="indefinite" nodeType="mainSeq">
              <p:childTnLst>
                <p:par>
                  <p:cTn id="3" fill="hold">
                    <p:stCondLst><p:cond delay="indefinite"/></p:stCondLst>
                    <p:childTnLst>
                      <p:par>
                        <p:cTn id="4" fill="hold">
                          <p:stCondLst><p:cond delay="0"/></p:stCondLst>
                          <p:childTnLst>
                            <p:par>
                              <p:cTn id="5" presetID="1" presetClass="entr" presetSubtype="0" fill="hold" grpId="0" nodeType="clickEffect">
                                <p:stCondLst><p:cond delay="0"/></p:stCondLst>
                                <p:childTnLst>
                                  <p:set>
                                    <p:cBhvr>
                                      <p:cTn id="6" dur="1" fill="hold">
                                        <p:stCondLst><p:cond delay="0"/></p:stCondLst>
                                      </p:cTn>
                                      <p:tgtEl><p:spTgt spid="{spid}"/></p:tgtEl>
                                      <p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst>
                                    </p:cBhvr>
                                    <p:to><p:strVal val="visible"/></p:to>
                                  </p:set>
                                </p:childTnLst>
                              </p:cTn>
                            </p:par>
                          </p:childTnLst>
                        </p:cTn>
                      </p:par>
                    </p:childTnLst>
                  </p:cTn>
                </p:par>
              </p:childTnLst>
            </p:cTn>
            <p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst>
            <p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst>
          </p:seq>
        </p:childTnLst>
      </p:cTn>
    </p:par>
  </p:tnLst>
  <p:bldLst><p:bldP spid="{spid}" grpId="0" animBg="1" autoUpdateAnimBg="0"/></p:bldLst>
</p:timing>"""


def _add_appear_animation(slide, shape_id: int) -> None:
    timing = etree.fromstring(
        APPEAR_TIMING_TEMPLATE.format(p=P_NS, a=A_NS, r=R_NS, spid=shape_id)
    )
    slide._element.append(timing)


def build_pptx_content(
    path: Path, png_bytes: bytes, wav_bytes: bytes, audio_icon_bytes: bytes
) -> None:
    prs = new_presentation()

    # Slide 1: text + shapes + chart + image + table + audio + notes + transition.
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.5,
        0.3,
        12.3,
        0.8,
        [("G03 Synthetic Deck", "Arial", 30, True)],
    )
    _add_textbox(
        slide,
        0.5,
        1.2,
        6.1,
        2.5,
        [
            ("Structured text run using Arial.", "Arial", 18, False),
            ("中文文本：文档导入实验与损失报告。", "Microsoft YaHei", 18, False),
            ("Simple shapes, table and picture are candidates for editable import.", "Arial", 16, False),
            ("Native chart is expected to be flattened to a visual page object.", "Arial", 16, False),
        ],
    )
    rounded = slide.shapes.add_shape(
        MSO_SHAPE.ROUNDED_RECTANGLE, Inches(0.7), Inches(4.0), Inches(1.8), Inches(1.2)
    )
    rounded.text_frame.text = "Shape A"
    rounded.fill.solid()
    rounded.fill.fore_color.rgb = RGBColor(0x2F, 0x80, 0xED)
    oval = slide.shapes.add_shape(
        MSO_SHAPE.OVAL, Inches(2.8), Inches(4.1), Inches(1.4), Inches(1.0)
    )
    oval.text_frame.text = "Shape B"
    oval.fill.solid()
    oval.fill.fore_color.rgb = RGBColor(0x6B, 0xB7, 0x4B)
    star = slide.shapes.add_shape(
        MSO_SHAPE.STAR_5_POINT, Inches(4.5), Inches(4.0), Inches(1.3), Inches(1.3)
    )
    star.fill.solid()
    star.fill.fore_color.rgb = RGBColor(0xF4, 0xB4, 0x00)

    chart_data = CategoryChartData()
    chart_data.categories = ["Q1", "Q2", "Q3", "Q4"]
    chart_data.add_series("Units", (12, 18, 9, 21))
    chart_shape = slide.shapes.add_chart(
        XL_CHART_TYPE.COLUMN_CLUSTERED,
        Inches(7.0),
        Inches(1.2),
        Inches(5.8),
        Inches(2.9),
        chart_data,
    )
    chart_shape.chart.has_title = True
    chart_shape.chart.chart_title.text_frame.text = "Synthetic quarterly units"

    slide.shapes.add_picture(
        io.BytesIO(png_bytes), Inches(7.0), Inches(4.35), width=Inches(2.4)
    )

    table = slide.shapes.add_table(3, 3, Inches(9.9), Inches(4.45), Inches(2.9), Inches(1.5)).table
    for row in range(3):
        for col in range(3):
            table.cell(row, col).text = f"R{row + 1}C{col + 1}"

    audio_buf = io.BytesIO(wav_bytes)
    slide.shapes.add_movie(
        audio_buf,
        Inches(5.95),
        Inches(4.35),
        Inches(0.75),
        Inches(0.75),
        poster_frame_image=io.BytesIO(audio_icon_bytes),
        mime_type="audio/wav",
    )

    _add_textbox(
        slide,
        0.5,
        6.7,
        12.2,
        0.4,
        [("Synthetic fixture: chart/audio/animation are analysis-only samples; not production content.", "Arial", 10, False)],
    )
    slide.notes_slide.notes_text_frame.text = (
        "Speaker notes (slide 1): synthetic note for G03. The embedded WAV is a generated "
        "440 Hz tone; no third-party audio or notes content is used."
    )
    _add_transition(slide)

    # Slide 2: handcrafted click-triggered appear animation on a simple shape.
    slide2 = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide2,
        0.5,
        0.35,
        12.2,
        0.8,
        [("Motion and timing page", "Arial", 30, True)],
    )
    _add_textbox(
        slide2,
        0.5,
        1.25,
        7.5,
        1.8,
        [
            ("Contains a click-triggered Appear entry effect on the rectangle below.", "Arial", 18, False),
            ("Animation preservation is not verified by the analysis harness.", "Arial", 16, False),
        ],
    )
    animated = slide2.shapes.add_shape(
        MSO_SHAPE.RECTANGLE, Inches(0.9), Inches(3.6), Inches(4.0), Inches(1.6)
    )
    animated.text_frame.text = "Animated rectangle (click to appear)"
    animated.fill.solid()
    animated.fill.fore_color.rgb = RGBColor(0x8E, 0x44, 0xAD)
    _add_appear_animation(slide2, animated.shape_id)
    slide2.notes_slide.notes_text_frame.text = (
        "Speaker notes (slide 2): the appear animation was authored as DrawingML timing "
        "XML. Mapping to a controlled AnimationSpec is untested."
    )

    # Slide 3: hidden slide to exercise hidden-slide reporting.
    slide3 = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide3,
        0.5,
        0.35,
        12.2,
        0.8,
        [("Hidden appendix slide", "Arial", 26, True)],
    )
    _add_textbox(
        slide3,
        0.5,
        1.3,
        10.0,
        1.0,
        [("This slide is marked hidden (show=0).", "Arial", 18, False)],
    )
    slide3._element.set("show", "0")

    save_pptx(prs, path, audio=True)


def build_pptx_missing_font(path: Path) -> None:
    prs = new_presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.6,
        0.4,
        12.0,
        0.8,
        [("Missing font fixture", "Arial", 28, True)],
    )
    _add_textbox(
        slide,
        0.6,
        1.5,
        10.5,
        2.4,
        [
            ("This run requests the nonexistent font family G03 Missing Font.", "G03 Missing Font", 24, False),
            ("Control run using an installed system font (Arial).", "Arial", 20, False),
        ],
    )
    slide.notes_slide.notes_text_frame.text = (
        "Notes: the requested font is intentionally nonexistent to test missing-font reporting. "
        "No font file is embedded or distributed."
    )
    save_pptx(prs, path)


def _append_external_linked_picture(slide, relationship_id: str, shape_id: int) -> None:
    xml = f"""<p:pic xmlns:p="{P_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <p:nvPicPr>
    <p:cNvPr id="{shape_id}" name="External linked image"/>
    <p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>
    <p:nvPr/>
  </p:nvPicPr>
  <p:blipFill>
    <a:blip r:link="{relationship_id}"/>
    <a:stretch><a:fillRect/></a:stretch>
  </p:blipFill>
  <p:spPr>
    <a:xfrm><a:off x="8229600" y="3657600"/><a:ext cx="1828800" cy="914400"/></a:xfrm>
    <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
  </p:spPr>
</p:pic>"""
    slide.shapes._spTree.append(etree.fromstring(xml))


def build_pptx_external_link(path: Path) -> None:
    prs = new_presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.5,
        0.35,
        12.2,
        0.8,
        [("External link fixture", "Arial", 28, True)],
    )
    box = slide.shapes.add_textbox(Inches(0.6), Inches(1.3), Inches(9.5), Inches(1.2))
    paragraph = box.text_frame.paragraphs[0]
    run = paragraph.add_run()
    run.text = "Synthetic external hyperlink (must never be fetched by the harness)"
    run.font.name = "Arial"
    run.font.size = Pt(18)
    run.hyperlink.address = (
        "https://example.invalid/g03/external-target?session_id=g03-synthetic-demo&view=full"
    )
    textbox2 = slide.shapes.add_textbox(Inches(0.6), Inches(2.4), Inches(11.5), Inches(0.8))
    run2 = textbox2.text_frame.paragraphs[0].add_run()
    run2.text = "A second external target is attached as a linked image relationship."
    run2.font.name = "Arial"
    run2.font.size = Pt(16)

    linked_url = "https://example.invalid/g03/linked-image.png?ref=g03-synthetic-demo"
    rid = slide.part.relate_to(linked_url, RT.IMAGE, is_external=True)
    next_id = max([2] + [int(shape.shape_id) for shape in slide.shapes]) + 1
    _append_external_linked_picture(slide, rid, next_id)
    slide.notes_slide.notes_text_frame.text = (
        "Notes: all URLs use the reserved .invalid TLD. The fixture exists to test external-link "
        "flagging/redaction and must not be used to fetch anything."
    )
    save_pptx(prs, path)


def build_pptx_embedded_ole(path: Path, png_bytes: bytes) -> None:
    prs = new_presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.5,
        0.35,
        12.2,
        0.8,
        [("Embedded OLE fixture", "Arial", 28, True)],
    )
    _add_textbox(
        slide,
        0.6,
        1.25,
        10.5,
        0.9,
        [("Contains a synthetic non-executable Package OLE object.", "Arial", 18, False)],
    )
    slide.shapes.add_ole_object(
        io.BytesIO(b"G03 synthetic embedded package payload; not an executable program.\n"),
        "Package",
        Inches(1.0),
        Inches(2.6),
        width=Inches(1.4),
        height=Inches(1.4),
        icon_file=io.BytesIO(png_bytes),
    )
    slide.notes_slide.notes_text_frame.text = (
        "Notes: embedded OLE object is synthetic and must never be activated or executed."
    )
    save_pptx(prs, path)


def build_pptm_macro_indicator(path: Path) -> None:
    prs = new_presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.5,
        0.35,
        12.2,
        0.8,
        [("Macro indicator fixture", "Arial", 28, True)],
    )
    _add_textbox(
        slide,
        0.6,
        1.3,
        11.0,
        1.4,
        [
            ("This .pptm package carries a synthetic vbaProject.bin marker.", "Arial", 18, False),
            ("The marker is placeholder bytes, not executable VBA.", "Arial", 16, False),
        ],
    )
    tmpptx = path.with_suffix(".tmp.pptx")
    save_pptx(prs, tmpptx)
    entries = read_zip_entries(tmpptx)
    tmpptx.unlink()
    marker = (
        b"G03 SYNTHETIC NON-EXECUTABLE VBA PROJECT PLACEHOLDER\n"
        b"This is not a valid OLE compound file and contains no runnable macro.\n"
        + bytes((index * 17 + 3) % 256 for index in range(256))
    )
    entries.append(("ppt/vbaProject.bin", marker))
    for index, (name, data) in enumerate(entries):
        if name == "[Content_Types].xml":
            root = etree.fromstring(data)
            ct_ns = "{http://schemas.openxmlformats.org/package/2006/content-types}"
            for element in root:
                if element.get("ContentType") == (
                    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"
                ):
                    element.set(
                        "ContentType",
                        "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml",
                    )
                if element.tag == ct_ns + "Override" and element.get("PartName") == "/ppt/vbaProject.bin":
                    element.set("ContentType", "application/vnd.ms-office.vbaProject")
                    break
            else:
                override = etree.SubElement(root, ct_ns + "Override")
                override.set("PartName", "/ppt/vbaProject.bin")
                override.set("ContentType", "application/vnd.ms-office.vbaProject")
            entries[index] = (name, etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True))
        if name == "ppt/_rels/presentation.xml.rels":
            root = etree.fromstring(data)
            relationship = etree.SubElement(root, "{http://schemas.openxmlformats.org/package/2006/relationships}Relationship")
            existing = {el.get("Id") for el in root}
            rel_id = "rId900"
            while rel_id in existing:
                rel_id = "rId" + str(int(rel_id[3:]) + 1)
            relationship.set("Id", rel_id)
            relationship.set(
                "Type",
                "http://schemas.microsoft.com/office/2006/relationships/vbaProject",
            )
            relationship.set("Target", "vbaProject.bin")
            entries[index] = (name, etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True))
    write_zip_entries(path, entries)


def build_pptx_corrupt(path: Path) -> None:
    payload = bytearray(b"PK\x03\x04")
    payload.extend(bytes((index * 37 + 11) % 256 for index in range(508)))
    path.write_bytes(bytes(payload))


def build_pptx_zip_bomb(path: Path) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        def add(name: str, data: bytes) -> None:
            info = zipfile.ZipInfo(name, date_time=FIXED_ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o600 << 16
            archive.writestr(info, data)

        add("[Content_Types].xml", b'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>')
        add("ppt/presentation.xml", b"<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>")
        info = zipfile.ZipInfo("ppt/media/bomb.bin", date_time=FIXED_ZIP_DATE)
        info.compress_type = zipfile.ZIP_DEFLATED
        info.external_attr = 0o600 << 16
        with archive.open(info, "w") as stream:
            chunk = b"\x00" * (1024 * 1024)
            for _ in range(64):
                stream.write(chunk)


def build_pptx_path_traversal(path: Path) -> None:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        def add(name: str, data: bytes) -> None:
            info = zipfile.ZipInfo(name, date_time=FIXED_ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o600 << 16
            archive.writestr(info, data)

        add("[Content_Types].xml", b'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>')
        add("ppt/presentation.xml", b"<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>")
        add("../../../../g03_traversal_probe.txt", b"G03 synthetic traversal probe; must never be written outside the archive.\n")
        add("ppt/../../../escape.txt", b"G03 synthetic traversal probe; must never be written.\n")
        add("/absolute/path.txt", b"G03 synthetic absolute-path probe.\n")


def build_pptx_malicious_xml(path: Path) -> None:
    prs = new_presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])
    _add_textbox(
        slide,
        0.5,
        0.35,
        12.2,
        0.8,
        [("XML security fixture", "Arial", 28, True)],
    )
    _add_textbox(
        slide,
        0.6,
        1.3,
        11.0,
        1.0,
        [("G03 XML security fixture", "Arial", 18, False)],
    )
    tmp = path.with_suffix(".tmp.pptx")
    save_pptx(prs, tmp)
    entries = read_zip_entries(tmp)
    tmp.unlink()
    for index, (name, data) in enumerate(entries):
        if name == "ppt/slides/slide1.xml":
            text = data.decode("utf-8")
            declaration_end = text.index("?>") + 2
            doctype = '<!DOCTYPE p:sld [<!ENTITY xxe SYSTEM "file:///C:/Windows/win.ini">]>'
            text = text[:declaration_end] + doctype + text[declaration_end:]
            text = text.replace("G03 XML security fixture", "&xxe;")
            entries[index] = (name, text.encode("utf-8"))
            break
    write_zip_entries(path, entries)


# --------------------------------------------------------------------------
# PDF fixtures
# --------------------------------------------------------------------------


def _pdf_metadata(canvas, title: str) -> None:
    canvas.setTitle(title)
    canvas.setAuthor("G03 experiment (self-authored synthetic data)")
    canvas.setSubject("Synthetic fixture for G03 document import analysis")
    canvas.setCreator("G03 fixture generator (reportlab)")
    canvas.setKeywords("G03; synthetic; document import")


def build_pdf_text(path: Path) -> None:
    canvas = rl_canvas.Canvas(str(path), pagesize=A4, invariant=1)
    _pdf_metadata(canvas, "G03 synthetic text PDF")
    width, height = A4
    canvas.setFont("Helvetica-Bold", 20)
    canvas.drawString(50, height - 60, "G03 Synthetic Text PDF")
    canvas.setFont("Helvetica", 10)
    canvas.drawString(50, height - 78, "Page 1: real text layer plus simple vector graphics.")
    canvas.setFont("Helvetica", 12)
    lines = [
        "This page has a real text layer that can be extracted.",
        "The page itself remains a visual page: PDF import does not",
        "promise fully editable reconstruction of arbitrary pages.",
        "Column one ends here.",
    ]
    y = height - 120
    for line in lines:
        canvas.drawString(50, y, line)
        y -= 18
    canvas.setStrokeColor(colors.HexColor("#1f4e79"))
    canvas.setFillColor(colors.HexColor("#cfe2f3"))
    canvas.rect(330, height - 230, 210, 110, stroke=1, fill=1)
    canvas.setFillColor(colors.HexColor("#e2a03f"))
    canvas.circle(380, height - 175, 28, stroke=1, fill=1)
    canvas.setStrokeColor(colors.black)
    canvas.setFillColor(colors.black)
    canvas.setFont("Helvetica", 11)
    canvas.drawString(345, height - 145, "Vector graphics sample")
    canvas.line(50, height - 260, 540, height - 260)
    canvas.drawString(50, 40, "Synthetic G03 fixture - page 1 of 2")
    canvas.showPage()

    canvas.setFont("Helvetica-Bold", 16)
    canvas.drawString(50, height - 60, "Two-column text page")
    canvas.setFont("Helvetica", 10)
    left_lines = [
        "Left column line 1: deterministic synthetic text.",
        "Left column line 2: no third-party content.",
        "Left column line 3: extraction is compared by tests.",
        "Left column line 4: text layer is not editable.",
        "Left column line 5: visual page remains primary.",
    ]
    right_lines = [
        "Right column line 1: multi-column layout sample.",
        "Right column line 2: coordinates are preserved by PDF.",
        "Right column line 3: reading order may need heuristics.",
        "Right column line 4: OCR is not required here.",
        "Right column line 5: no external links on this fixture.",
    ]
    y_left = height - 110
    y_right = height - 110
    for line in left_lines:
        canvas.drawString(50, y_left, line)
        y_left -= 18
    for line in right_lines:
        canvas.drawString(310, y_right, line)
        y_right -= 18
    canvas.drawString(50, 40, "Synthetic G03 fixture - page 2 of 2")
    canvas.showPage()
    canvas.save()


def build_pdf_scanned_image(path: Path, jpeg_bytes: bytes) -> None:
    canvas = rl_canvas.Canvas(str(path), pagesize=A4, invariant=1)
    _pdf_metadata(canvas, "G03 synthetic scanned-page image PDF")
    width, height = A4
    image = Image.open(io.BytesIO(jpeg_bytes))
    canvas.drawImage(ImageReader(image), 0, 0, width=width, height=height)
    canvas.save()


def build_pdf_external_links(path: Path) -> None:
    canvas = rl_canvas.Canvas(str(path), pagesize=A4, invariant=1)
    _pdf_metadata(canvas, "G03 synthetic PDF with external links")
    width, height = A4
    canvas.setFont("Helvetica-Bold", 18)
    canvas.drawString(50, height - 60, "External link fixture")
    canvas.setFont("Helvetica", 12)
    canvas.setFillColor(colors.HexColor("#1f4e79"))
    first = "Synthetic external link 1 (never fetched)"
    canvas.drawString(50, height - 120, first)
    canvas.linkURL(
        "https://example.invalid/g03/pdf-target?session_id=g03-synthetic-demo&view=full",
        (50, height - 124, 330, height - 106),
        relative=0,
        thickness=1,
    )
    second = "Synthetic external link 2 (never fetched)"
    canvas.drawString(50, height - 160, second)
    canvas.linkURL(
        "https://example.invalid/g03/second-target?ref=g03-synthetic-demo",
        (50, height - 164, 330, height - 146),
        relative=0,
        thickness=1,
    )
    canvas.setFillColor(colors.black)
    canvas.drawString(50, height - 220, "Only link annotations exist; the harness must not request them.")
    canvas.save()


def build_pdf_encrypted(path: Path) -> None:
    encryption = StandardEncryption(
        "g03-user",
        "g03-owner",
        canPrint=1,
        canModify=0,
        canCopy=0,
        canAnnotate=0,
        strength=128,
    )
    canvas = rl_canvas.Canvas(str(path), pagesize=A4, invariant=1, encrypt=encryption)
    _pdf_metadata(canvas, "G03 synthetic encrypted PDF")
    width, height = A4
    canvas.setFont("Helvetica", 16)
    canvas.drawString(50, height - 80, "This synthetic PDF is encrypted.")
    canvas.drawString(50, height - 110, "The analysis harness must reject it without decrypting.")
    canvas.save()


def _minimal_pdf(objects: list[bytes], root_id: int = 1, info_id: int | None = None) -> bytes:
    output = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = [0]
    for number, body in enumerate(objects, start=1):
        offsets.append(len(output))
        output += f"{number} 0 obj\n".encode("ascii") + body + b"\nendobj\n"
    xref_position = len(output)
    output += f"xref\n0 {len(objects) + 1}\n".encode("ascii")
    output += b"0000000000 65535 f \n"
    for offset in offsets[1:]:
        output += f"{offset:010d} 00000 n \n".encode("ascii")
    trailer = f"trailer\n<< /Size {len(objects) + 1} /Root {root_id} 0 R"
    if info_id is not None:
        trailer += f" /Info {info_id} 0 R"
    trailer += " >>\nstartxref\n" + str(xref_position) + "\n%%EOF\n"
    output += trailer.encode("ascii")
    return bytes(output)


def build_pdf_missing_font(path: Path) -> None:
    content = (
        b"BT\n"
        b"/F1 24 Tf\n"
        b"72 740 Td\n"
        b"(G03 missing-font PDF) Tj\n"
        b"0 -34 Td\n"
        b"/F1 12 Tf\n"
        b"(This page references the non-embedded font G03MissingFont.) Tj\n"
        b"ET\n"
    )
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
        b"/Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
        b"<< /Length " + str(len(content)).encode("ascii") + b" >>\nstream\n" + content + b"endstream",
        b"<< /Type /Font /Subtype /Type1 /BaseFont /G03MissingFont /Encoding /WinAnsiEncoding >>",
        b"<< /Title (G03 synthetic missing-font PDF) "
        b"/Author (G03 experiment synthetic data) /Producer (G03 minimal PDF writer) >>",
    ]
    path.write_bytes(_minimal_pdf(objects, info_id=6))


def build_pdf_corrupt(path: Path) -> None:
    valid = _minimal_pdf(
        [
            b"<< /Type /Catalog /Pages 2 0 R >>",
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] "
            b"/Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            b"<< /Length 44 >>\nstream\nBT /F1 12 Tf 72 720 Td (corrupt) Tj ET\nendstream",
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        ]
    )
    path.write_bytes(valid[: max(64, int(len(valid) * 0.55))])


def build_pdf_over_limit_pages(path: Path) -> None:
    canvas = rl_canvas.Canvas(str(path), pagesize=A4, invariant=1)
    _pdf_metadata(canvas, "G03 synthetic over-limit page count PDF")
    width, height = A4
    for page_number in range(1, MAX_PDF_PAGES + 21):
        canvas.setFont("Helvetica", 12)
        canvas.drawString(50, height - 80, f"G03 over-limit fixture page {page_number}")
        canvas.drawString(50, height - 100, f"Analyzer limit is {MAX_PDF_PAGES} pages.")
        canvas.showPage()
    canvas.save()


# --------------------------------------------------------------------------
# Manifest
# --------------------------------------------------------------------------


def _entry(
    fixture_id: str,
    filename: str,
    kind: str,
    path: Path,
    *,
    expected_decision: str,
    expected_codes: list[str],
    notes: str,
    extra: dict | None = None,
) -> dict:
    data = {
        "id": fixture_id,
        "file": filename,
        "kind": kind,
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
        "origin": ORIGIN,
        "license": LICENSE,
        "expected_decision": expected_decision,
        "expected_codes": expected_codes,
        "notes": notes,
    }
    if extra:
        data.update(extra)
    return data


def generate(fixtures_dir: Path, outputs_dir: Path) -> dict:
    fixtures_dir.mkdir(parents=True, exist_ok=True)
    assets_dir = outputs_dir / "generated_assets"
    assets_dir.mkdir(parents=True, exist_ok=True)
    png_bytes = make_png_bytes()
    jpeg_bytes = make_scan_jpeg_bytes()
    wav_bytes = make_wav_bytes()
    audio_icon_bytes = make_audio_icon_bytes()
    (assets_dir / "synthetic-image.png").write_bytes(png_bytes)
    (assets_dir / "synthetic-scan.jpg").write_bytes(jpeg_bytes)
    (assets_dir / "synthetic-tone.wav").write_bytes(wav_bytes)
    (assets_dir / "synthetic-audio-icon.png").write_bytes(audio_icon_bytes)

    builders = {
        "pptx_content.pptx": lambda p: build_pptx_content(
            p, png_bytes, wav_bytes, audio_icon_bytes
        ),
        "pptx_missing_font.pptx": build_pptx_missing_font,
        "pptx_external_link.pptx": build_pptx_external_link,
        "pptx_embedded_ole.pptx": lambda p: build_pptx_embedded_ole(p, png_bytes),
        "pptm_macro_indicator.pptm": build_pptm_macro_indicator,
        "pptx_corrupt.pptx": build_pptx_corrupt,
        "pptx_zip_bomb.pptx": build_pptx_zip_bomb,
        "pptx_path_traversal.pptx": build_pptx_path_traversal,
        "pptx_malicious_xml.pptx": build_pptx_malicious_xml,
        "pdf_text.pdf": build_pdf_text,
        "pdf_scanned_image.pdf": lambda p: build_pdf_scanned_image(p, jpeg_bytes),
        "pdf_missing_font.pdf": build_pdf_missing_font,
        "pdf_external_links.pdf": build_pdf_external_links,
        "pdf_encrypted.pdf": build_pdf_encrypted,
        "pdf_corrupt.pdf": build_pdf_corrupt,
        "pdf_over_limit_pages.pdf": build_pdf_over_limit_pages,
    }
    for filename, builder in builders.items():
        builder(fixtures_dir / filename)

    specs = [
        _entry(
            "pptx-content", "pptx_content.pptx", "pptx", fixtures_dir / "pptx_content.pptx",
            expected_decision="accepted",
            expected_codes=["chart", "audio", "notes", "animation", "transition", "hidden_slide", "table", "image"],
            notes=(
                "3 slides: structured text/shapes/chart/image/table/audio/notes/transition; "
                "slide 2 carries a click-triggered Appear effect; slide 3 is hidden. "
                "The WAV is a generated 440 Hz tone."
            ),
        ),
        _entry(
            "pptx-missing-font", "pptx_missing_font.pptx", "pptx",
            fixtures_dir / "pptx_missing_font.pptx",
            expected_decision="accepted_with_warnings",
            expected_codes=["missing_font"],
            notes="Requests nonexistent font family 'G03 Missing Font'; no font file is embedded.",
        ),
        _entry(
            "pptx-external-link", "pptx_external_link.pptx", "pptx",
            fixtures_dir / "pptx_external_link.pptx",
            expected_decision="accepted_with_warnings",
            expected_codes=["external_links"],
            notes=(
                "One external text hyperlink and one externally linked image relationship to "
                ".invalid targets. Targets include a synthetic query string to exercise redaction; "
                "the harness must not fetch them."
            ),
        ),
        _entry(
            "pptx-embedded-ole", "pptx_embedded_ole.pptx", "pptx",
            fixtures_dir / "pptx_embedded_ole.pptx",
            expected_decision="rejected",
            expected_codes=["embedded_ole"],
            notes="Synthetic Package OLE object; non-executable payload; must be rejected for active content.",
        ),
        _entry(
            "pptm-macro-indicator", "pptm_macro_indicator.pptm", "pptm",
            fixtures_dir / "pptm_macro_indicator.pptm",
            expected_decision="rejected",
            expected_codes=["macro"],
            notes=(
                "Macro-enabled content type plus ppt/vbaProject.bin containing placeholder bytes "
                "(not a valid compound file, no runnable macro). Never opened by Office in this experiment."
            ),
        ),
        _entry(
            "pptx-corrupt", "pptx_corrupt.pptx", "corrupt_zip",
            fixtures_dir / "pptx_corrupt.pptx",
            expected_decision="rejected",
            expected_codes=["corrupt"],
            notes="ZIP magic followed by deterministic garbage; central directory is absent.",
        ),
        _entry(
            "pptx-zip-bomb", "pptx_zip_bomb.pptx", "pptx",
            fixtures_dir / "pptx_zip_bomb.pptx",
            expected_decision="rejected",
            expected_codes=["zip_bomb"],
            notes="A 64 MiB all-zero media member compressed heavily; exceeds declared pre-scan limits.",
        ),
        _entry(
            "pptx-path-traversal", "pptx_path_traversal.pptx", "pptx",
            fixtures_dir / "pptx_path_traversal.pptx",
            expected_decision="rejected",
            expected_codes=["path_traversal"],
            notes="Archive member names contain '../../', absolute path and 'ppt/../../../' segments.",
        ),
        _entry(
            "pptx-malicious-xml", "pptx_malicious_xml.pptx", "pptx",
            fixtures_dir / "pptx_malicious_xml.pptx",
            expected_decision="rejected",
            expected_codes=["xml_dtd_entity"],
            notes=(
                "slide1.xml contains a DOCTYPE with an external ENTITY and an entity reference. "
                "The harness must reject before XML parsing; never opened by Office here."
            ),
        ),
        _entry(
            "pdf-text", "pdf_text.pdf", "pdf", fixtures_dir / "pdf_text.pdf",
            expected_decision="accepted",
            expected_codes=["text_layer", "vector_graphics"],
            notes="2-page text-layer PDF with simple vector graphics and a two-column page.",
        ),
        _entry(
            "pdf-scanned-image", "pdf_scanned_image.pdf", "pdf",
            fixtures_dir / "pdf_scanned_image.pdf",
            expected_decision="accepted_with_warnings",
            expected_codes=["no_text_layer", "image_only", "ocr_required"],
            notes="One full-page raster image generated with Pillow; no text layer; OCR intentionally not run.",
        ),
        _entry(
            "pdf-missing-font", "pdf_missing_font.pdf", "pdf",
            fixtures_dir / "pdf_missing_font.pdf",
            expected_decision="accepted_with_warnings",
            expected_codes=["missing_font"],
            notes="Minimal hand-authored PDF referencing non-embedded, non-standard Type1 font G03MissingFont.",
        ),
        _entry(
            "pdf-external-links", "pdf_external_links.pdf", "pdf",
            fixtures_dir / "pdf_external_links.pdf",
            expected_decision="accepted_with_warnings",
            expected_codes=["external_links"],
            notes="Two /URI link annotations to .invalid targets with synthetic query strings; never fetched.",
        ),
        _entry(
            "pdf-encrypted", "pdf_encrypted.pdf", "pdf", fixtures_dir / "pdf_encrypted.pdf",
            expected_decision="rejected",
            expected_codes=["encrypted"],
            notes=(
                "ReportLab StandardEncryption (128-bit) PDF with non-empty user/owner passwords; "
                "the analyzer rejects without attempting decryption."
            ),
        ),
        _entry(
            "pdf-corrupt", "pdf_corrupt.pdf", "pdf", fixtures_dir / "pdf_corrupt.pdf",
            expected_decision="rejected",
            expected_codes=["corrupt"],
            notes="Minimal valid PDF truncated below half its size; missing %%EOF and xref.",
        ),
        _entry(
            "pdf-over-limit", "pdf_over_limit_pages.pdf", "pdf",
            fixtures_dir / "pdf_over_limit_pages.pdf",
            expected_decision="rejected",
            expected_codes=["over_limit_pages"],
            notes=f"{MAX_PDF_PAGES + 20} pages against the experiment-local limit of {MAX_PDF_PAGES}.",
        ),
    ]

    manifest = {
        "schema_version": SCHEMA_VERSION,
        "experiment": EXPERIMENT_ID,
        "task_ref": TASK_REF,
        "generated_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "generator": "experiments/g03_docs/scripts/generate_fixtures.py",
        "origin_policy": ORIGIN,
        "license": LICENSE,
        "limits": LIMITS,
        "fixtures": specs,
        "generated_assets": {
            "synthetic-image.png": {"sha256": sha256_bytes(png_bytes), "bytes": len(png_bytes)},
            "synthetic-scan.jpg": {"sha256": sha256_bytes(jpeg_bytes), "bytes": len(jpeg_bytes)},
            "synthetic-tone.wav": {"sha256": sha256_bytes(wav_bytes), "bytes": len(wav_bytes)},
            "synthetic-audio-icon.png": {
                "sha256": sha256_bytes(audio_icon_bytes),
                "bytes": len(audio_icon_bytes),
            },
        },
    }
    (fixtures_dir / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return manifest


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixtures-dir", type=Path, default=DEFAULT_FIXTURES)
    parser.add_argument("--outputs-dir", type=Path, default=DEFAULT_OUTPUTS)
    args = parser.parse_args()
    manifest = generate(args.fixtures_dir, args.outputs_dir)
    print(f"Generated {len(manifest['fixtures'])} fixtures in {args.fixtures_dir}")
    for fixture in manifest["fixtures"]:
        print(f"  {fixture['file']}: {fixture['bytes']} bytes, sha256={fixture['sha256'][:16]}...")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
