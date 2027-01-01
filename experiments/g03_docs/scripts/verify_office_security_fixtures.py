#!/usr/bin/env python3
"""Verify the checked-in Office macro/encryption security fixtures."""

from __future__ import annotations

import hashlib
import json
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIXTURES = ROOT / "fixtures" / "office_security"
MARKER = b"AUTOV_SECURITY_FIXTURE_MACRO_SHOULD_NOT_RUN"
CFB_MAGIC = bytes.fromhex("d0cf11e0a1b11ae1")


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_macro_package(path: Path, prefix: str) -> dict[str, bool]:
    with zipfile.ZipFile(path, "r") as archive:
        names = set(archive.namelist())
        vba_name = f"{prefix}/vbaProject.bin"
        content_types = archive.read("[Content_Types].xml")
        vba = archive.read(vba_name) if vba_name in names else b""
    return {
        "vba_project_present": vba_name in names and len(vba) > 0,
        "macro_marker_found": MARKER in vba,
        "macro_enabled_content_type": b"macroEnabled" in content_types,
    }


def main() -> int:
    manifest_path = FIXTURES / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    checks: dict[str, object] = {}
    ok = True
    for entry in manifest["files"]:
        path = FIXTURES / entry["file"]
        actual_size = path.stat().st_size
        actual_hash = sha256(path)
        matched = actual_size == entry["bytes"] and actual_hash == entry["sha256"]
        checks[entry["file"]] = {
            "size": actual_size,
            "sha256": actual_hash,
            "manifest_match": matched,
        }
        ok = ok and matched

    pptm = verify_macro_package(FIXTURES / "pptm_executable_macro.pptm", "ppt")
    docm = verify_macro_package(FIXTURES / "docm_executable_macro.docm", "word")
    encrypted = (FIXTURES / "pptx_encrypted_password.pptx").read_bytes()
    checks["macro_packages"] = {"pptm": pptm, "docm": docm}
    checks["encrypted_pptx"] = {
        "is_cfb_container": encrypted.startswith(CFB_MAGIC),
        "byte_len": len(encrypted),
    }
    ok = (
        ok
        and all(pptm.values())
        and all(docm.values())
        and checks["encrypted_pptx"]["is_cfb_container"]
    )
    print(json.dumps({"ok": ok, "checks": checks}, indent=2, ensure_ascii=False))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
