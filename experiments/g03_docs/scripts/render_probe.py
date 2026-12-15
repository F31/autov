#!/usr/bin/env python3
"""G03 page-rendering probe (S0 experiment only).

This script records what the currently available tooling can actually render:

* PDF pages: rasterized with PDFium via pypdfium2. Link annotations are never
  followed; no network access is performed.
* PPTX pages: only fixtures explicitly allowed by the policy are opened, by a
  locally installed Microsoft PowerPoint (COM automation, macros disabled,
  read-only/untitled). Macro/embedded-OLE/external-link/untrusted fixtures are
  never opened. This is a reference baseline only, not a distributable or
  headless-safe product renderer.

Rejected/untrusted fixtures are not handed to any renderer. The original
fixture is never modified; the probe hashes it before and after PPTX rendering.

Run after analyze.py:
  experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/render_probe.py \
      --analysis experiments/g03_docs/outputs/analysis.json \
      --out experiments/g03_docs/outputs/render-probe.json
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata as importlib_metadata
import json
import platform
import re
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from PIL import Image, ImageStat

SCRIPT_DIR = Path(__file__).resolve().parent
ROOT = SCRIPT_DIR.parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from g03_common import EXPERIMENT_ID, SCHEMA_VERSION, TASK_REF  # noqa: E402


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def package_info(distribution: str, import_name: str | None = None) -> dict[str, Any]:
    info: dict[str, Any] = {"installed": False, "version": None, "license": None}
    if import_name:
        try:
            __import__(import_name)
            info["importable"] = True
        except Exception as exc:  # pragma: no cover
            info["importable"] = False
            info["import_error"] = str(exc)
            return info
    try:
        dist = importlib_metadata.distribution(distribution)
    except importlib_metadata.PackageNotFoundError:
        return info
    info["installed"] = True
    info["version"] = dist.version
    info["license"] = dist.metadata.get("License-Expression") or dist.metadata.get("License")
    return info


def find_soffice() -> str | None:
    found = shutil.which("soffice") or shutil.which("libreoffice")
    if found:
        return found
    candidates = [
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
        "/usr/bin/soffice",
        "/usr/bin/libreoffice",
        "/Applications/LibreOffice.app/Contents/MacOS/soffice",
    ]
    for candidate in candidates:
        if Path(candidate).exists():
            return candidate
    return None


def find_powerpoint() -> dict[str, Any]:
    info: dict[str, Any] = {
        "executable": None,
        "com_progid_registered": False,
        "available": False,
    }
    candidates = [
        r"C:\Program Files\Microsoft Office\root\Office16\POWERPNT.EXE",
        r"C:\Program Files (x86)\Microsoft Office\root\Office16\POWERPNT.EXE",
        r"C:\Program Files\Microsoft Office\Office16\POWERPNT.EXE",
        r"C:\Program Files (x86)\Microsoft Office\Office16\POWERPNT.EXE",
    ]
    for candidate in candidates:
        if Path(candidate).exists():
            info["executable"] = candidate
            break
    try:
        import winreg

        try:
            winreg.OpenKey(winreg.HKEY_CLASSES_ROOT, "PowerPoint.Application").Close()
            info["com_progid_registered"] = True
        except OSError:
            info["com_progid_registered"] = False
    except ImportError:
        pass
    info["available"] = bool(info["executable"] or info["com_progid_registered"])
    return info


def probe_tools() -> dict[str, Any]:
    soffice = find_soffice()
    powerpoint = find_powerpoint()
    return {
        "platform": {
            "os": platform.platform(),
            "machine": platform.machine(),
            "python": platform.python_version(),
        },
        "packages": {
            "pypdf": package_info("pypdf", "pypdf"),
            "pypdfium2": package_info("pypdfium2", "pypdfium2"),
            "python-pptx": package_info("python-pptx", "pptx"),
            "reportlab": package_info("reportlab", "reportlab"),
            "Pillow": package_info("Pillow", "PIL"),
            "lxml": package_info("lxml", "lxml"),
        },
        "external_tools": {
            "libreoffice_soffice": {"present": bool(soffice), "path": soffice},
            "pdftoppm": {"present": bool(shutil.which("pdftoppm")), "path": shutil.which("pdftoppm")},
            "mutool": {"present": bool(shutil.which("mutool")), "path": shutil.which("mutool")},
            "ghostscript": {"present": bool(shutil.which("gs")), "path": shutil.which("gs")},
            "microsoft_powerpoint_com": powerpoint,
            "powershell": {"present": bool(shutil.which("powershell")), "path": shutil.which("powershell")},
        },
        "notes": [
            "LibreOffice/soffice is absent on this host; no headless open-source PPTX renderer was tested.",
            "Microsoft PowerPoint COM is a locally licensed desktop application, used only as a reference baseline for allowlisted fixtures.",
            "PDFium via pypdfium2 is used for PDF page rasterization; it does not execute PDF JavaScript or follow link annotations.",
        ],
    }


def render_policy(fixture: dict[str, Any]) -> tuple[bool, str]:
    if fixture["decision"] == "rejected":
        code = (fixture.get("rejection") or {}).get("code", "unknown")
        return False, f"rejected fixture ({code}); not handed to any renderer"
    kind = fixture["detected"].get("kind")
    security = fixture["security"]
    if security.get("macro_present") or security.get("embedded_ole_present") or security.get("activex_present"):
        return False, "active content present; renderer refused"
    if kind == "pptx":
        if fixture.get("external_links"):
            return False, "PPTX has external relationships; not opened to avoid resolver side effects"
        return True, "allowlisted PPTX fixture"
    if kind == "pdf":
        return True, "PDF fixture; PDFium renders pages without following link annotations"
    return False, f"unsupported render kind: {kind}"


def _page_sort_key(path: Path) -> tuple[int, str]:
    match = re.search(r"(\d+)", path.stem)
    return (int(match.group(1)) if match else 10**9, path.name)


def _rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def _image_stats(path: Path) -> dict[str, Any]:
    with Image.open(path) as image:
        width, height = image.size
        grayscale = image.convert("L")
        stats = ImageStat.Stat(grayscale)
        return {
            "width": width,
            "height": height,
            "mean_luma": round(float(stats.mean[0]), 3),
            "luma_stddev": round(float(stats.stddev[0]), 3),
        }


def render_pdf_fixture(
    fixture: dict[str, Any],
    fixture_path: Path,
    renders_root: Path,
) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "status": "not_rendered",
        "renderer": "PDFium via pypdfium2 (experiment-only reference rasterizer)",
        "pages_expected": len(fixture.get("pages") or []),
        "pages_rendered": 0,
        "outputs": [],
        "limitations": [
            "Rasterizing pages does not prove editable import or reconstruction fidelity.",
            "Link annotations are recorded but never followed; no network fetch is performed.",
        ],
        "notes": [],
    }
    try:
        import pypdfium2 as pdfium
    except Exception as exc:
        entry["reason"] = f"pypdfium2 unavailable: {exc}"
        return entry

    out_dir = renders_root / "pdf" / fixture["id"]
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    try:
        document = pdfium.PdfDocument(str(fixture_path))
    except Exception as exc:
        entry["status"] = "failed"
        entry["reason"] = f"{type(exc).__name__}: {exc}"
        return entry
    try:
        for index in range(len(document)):
            try:
                page = document[index]
                bitmap = page.render(scale=1.5)
                image = bitmap.to_pil()
                out_path = out_dir / f"page-{index + 1:03d}.png"
                image.save(out_path, "PNG")
                stats = _image_stats(out_path)
                entry["outputs"].append(
                    {
                        "kind": "page_png",
                        "page": index + 1,
                        "file": _rel(out_path),
                        "sha256": sha256_file(out_path),
                        "bytes": out_path.stat().st_size,
                        **stats,
                    }
                )
                entry["pages_rendered"] += 1
                try:
                    image.close()
                except Exception:
                    pass
                try:
                    bitmap.close()
                except Exception:
                    pass
                try:
                    page.close()
                except Exception:
                    pass
            except Exception as exc:
                entry["notes"].append(f"page {index + 1} render failed: {type(exc).__name__}: {exc}")
        entry["status"] = "rendered" if entry["pages_rendered"] else "failed"
    finally:
        try:
            document.close()
        except Exception:
            pass

    if fixture.get("missing_fonts"):
        entry["notes"].append(
            "Renderer used font fallback for non-embedded/missing fonts; original glyph metrics are not verified."
        )
    if any(issue["code"] == "no_text_layer" for issue in fixture.get("issues", [])):
        entry["notes"].append(
            "No text layer in the PDF; rendered pixels come from a raster image. OCR was not run."
        )
    if fixture.get("external_links"):
        entry["notes"].append(
            "External link annotations were not followed; rendering uses page content only."
        )
    return entry


def render_pptx_fixture(
    fixture: dict[str, Any],
    fixture_path: Path,
    renders_root: Path,
) -> dict[str, Any]:
    entry: dict[str, Any] = {
        "status": "not_rendered",
        "renderer": "Microsoft PowerPoint COM (locally installed; reference baseline only, not distributable)",
        "pages_expected": len(fixture.get("pages") or []),
        "pages_rendered": 0,
        "outputs": [],
        "limitations": [
            "PowerPoint COM is a locally licensed desktop application; it is not a selected/distributable product renderer.",
            "Rendering does not verify SmartArt, animation playback, audio playback, or font fidelity.",
            "No pixel-diff oracle was applied; this is a visual reference baseline only.",
        ],
        "notes": [],
    }
    powershell_exe = shutil.which("powershell") or shutil.which("pwsh")
    if not powershell_exe:
        entry["reason"] = "PowerShell interpreter not found"
        return entry

    out_dir = renders_root / "pptx" / fixture["id"]
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    result_json = out_dir / "powerpoint-result.json"
    script = SCRIPT_DIR / "render_pptx.ps1"
    before_hash = sha256_file(fixture_path)
    command = [
        powershell_exe,
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        str(script),
        "-InputPath",
        str(fixture_path.resolve()),
        "-OutputDir",
        str(out_dir.resolve()),
        "-ResultJson",
        str(result_json.resolve()),
    ]
    entry["command"] = command
    entry["original_sha256_before"] = before_hash
    try:
        completed = subprocess.run(
            command,
            capture_output=True,
            text=True,
            timeout=240,
            check=False,
        )
        entry["powershell_exit_code"] = completed.returncode
        if completed.stdout:
            entry["stdout_tail"] = completed.stdout[-1000:]
        if completed.stderr:
            entry["stderr_tail"] = completed.stderr[-1000:]
    except subprocess.TimeoutExpired:
        entry["status"] = "failed"
        entry["reason"] = "PowerPoint render probe timed out after 240s"
        entry["original_sha256_after"] = sha256_file(fixture_path)
        entry["original_unchanged"] = entry["original_sha256_after"] == before_hash
        return entry
    except Exception as exc:
        entry["status"] = "failed"
        entry["reason"] = f"{type(exc).__name__}: {exc}"
        entry["original_sha256_after"] = sha256_file(fixture_path)
        entry["original_unchanged"] = entry["original_sha256_after"] == before_hash
        return entry

    entry["original_sha256_after"] = sha256_file(fixture_path)
    entry["original_unchanged"] = entry["original_sha256_after"] == before_hash

    if result_json.exists():
        try:
            script_result = json.loads(result_json.read_text(encoding="utf-8-sig"))
        except Exception as exc:
            script_result = {"status": "failed", "error": f"result JSON parse failed: {exc}"}
        entry["powerpoint"] = script_result
        entry["slide_count"] = script_result.get("slide_count")
        entry["hidden_slides"] = script_result.get("hidden_slides")
        if script_result.get("status") == "rendered":
            entry["status"] = "rendered"
        else:
            entry["status"] = "failed"
            entry["reason"] = script_result.get("error") or "PowerPoint render failed"
    else:
        entry["status"] = "failed"
        entry["reason"] = "render_pptx.ps1 did not produce a result JSON"

    pdf_path = out_dir / "powerpoint-export.pdf"
    if pdf_path.exists():
        entry["outputs"].append(
            {
                "kind": "powerpoint_pdf",
                "file": _rel(pdf_path),
                "sha256": sha256_file(pdf_path),
                "bytes": pdf_path.stat().st_size,
            }
        )
    png_dir = out_dir / "png"
    if png_dir.exists():
        png_files = sorted(
            (path for path in png_dir.iterdir() if path.suffix.lower() == ".png"),
            key=_page_sort_key,
        )
        for index, png_path in enumerate(png_files, start=1):
            stats = _image_stats(png_path)
            entry["outputs"].append(
                {
                    "kind": "slide_png",
                    "page": index,
                    "file": _rel(png_path),
                    "sha256": sha256_file(png_path),
                    "bytes": png_path.stat().st_size,
                    **stats,
                }
            )
        entry["pages_rendered"] = len(png_files)
    if entry.get("hidden_slides"):
        entry["notes"].append(
            f"Hidden slide indexes reported by PowerPoint: {entry['hidden_slides']}. "
            "PNG export happened to include all slides; this is renderer behavior, not a hidden-slide import result."
        )
    if fixture.get("missing_fonts"):
        entry["notes"].append(
            "Requested font was absent; PowerPoint applied its own font fallback. Glyph metrics/fidelity were not verified."
        )
    if entry["status"] == "rendered" and entry["pages_rendered"] == 0:
        entry["status"] = "failed"
        entry["reason"] = "PowerPoint reported success but no PNG pages were produced"
    return entry


def render_all(
    fixtures_dir: Path,
    analysis: dict[str, Any],
    renders_root: Path,
) -> dict[str, Any]:
    tools = probe_tools()
    renders_root.mkdir(parents=True, exist_ok=True)
    pptx_available = tools["external_tools"]["microsoft_powerpoint_com"]["available"]
    fixtures: dict[str, Any] = {}

    for fixture in analysis.get("fixtures", []):
        allowed, reason = render_policy(fixture)
        if not allowed:
            fixtures[fixture["id"]] = {
                "status": "not_rendered",
                "allowed_by_policy": False,
                "policy_reason": reason,
                "outputs": [],
            }
            continue
        kind = fixture["detected"].get("kind")
        fixture_path = fixtures_dir / fixture["file"]
        if kind == "pdf":
            rendered = render_pdf_fixture(fixture, fixture_path, renders_root)
        elif kind == "pptx":
            if not pptx_available:
                rendered = {
                    "status": "not_rendered",
                    "renderer": None,
                    "reason": "Microsoft PowerPoint COM is not available on this host",
                    "outputs": [],
                    "pages_expected": len(fixture.get("pages") or []),
                    "pages_rendered": 0,
                }
            else:
                rendered = render_pptx_fixture(fixture, fixture_path, renders_root)
        else:
            rendered = {
                "status": "not_rendered",
                "reason": f"no renderer for kind {kind}",
                "outputs": [],
            }
        rendered["allowed_by_policy"] = True
        rendered["policy_reason"] = reason
        fixtures[fixture["id"]] = rendered

    pptx_used = any(
        item.get("status") == "rendered" and item.get("renderer", "").startswith("Microsoft PowerPoint")
        for item in fixtures.values()
    )
    pdf_used = any(
        item.get("status") == "rendered" and str(item.get("renderer", "")).startswith("PDFium")
        for item in fixtures.values()
    )
    return {
        "schema_version": SCHEMA_VERSION,
        "experiment": EXPERIMENT_ID,
        "task_ref": TASK_REF,
        "generated_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "tool_probe": tools,
        "renderer_assessment": {
            "pptx": {
                "approved_page_renderer": None,
                "libreoffice_available": bool(
                    tools["external_tools"]["libreoffice_soffice"]["present"]
                ),
                "powerpoint_com_available": pptx_available,
                "reference_baseline_used": pptx_used,
                "full_pptx_support_claimed": False,
                "conclusion": (
                    "No headless, redistributable page renderer is available/selected. "
                    "Locally installed PowerPoint COM rendered only explicitly allowlisted fixtures as a "
                    "reference baseline. Full PPTX support is NOT claimed; SmartArt/animation/audio/font "
                    "fidelity and pixels were not validated against an oracle."
                ),
            },
            "pdf": {
                "approved_page_renderer": None,
                "reference_baseline_used": pdf_used,
                "conclusion": (
                    "PDF page rasterization works with PDFium (pypdfium2) in this experiment. "
                    "This is not a product renderer selection or an editable-import claim."
                ),
            },
            "policy": {
                "macro_ole_activex_fixtures_never_opened": True,
                "external_link_pptx_not_opened": True,
                "rejected_fixtures_not_rendered": True,
                "originals_read_only": True,
            },
        },
        "fixtures": fixtures,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--fixtures-dir",
        type=Path,
        default=ROOT / "fixtures",
    )
    parser.add_argument(
        "--analysis",
        type=Path,
        default=ROOT / "outputs" / "analysis.json",
    )
    parser.add_argument(
        "--renders-dir",
        type=Path,
        default=ROOT / "outputs" / "renders",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=ROOT / "outputs" / "render-probe.json",
    )
    args = parser.parse_args()
    analysis = json.loads(args.analysis.read_text(encoding="utf-8"))
    report = render_all(args.fixtures_dir, analysis, args.renders_dir)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    for fixture_id, rendered in report["fixtures"].items():
        print(
            f"{fixture_id}: status={rendered.get('status')} "
            f"pages={rendered.get('pages_rendered', 0)} reason={rendered.get('reason') or rendered.get('policy_reason') or '-'}"
        )
    print(f"render probe written to {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
