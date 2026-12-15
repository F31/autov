"""Tests for the G03 synthetic document fixtures and analysis harness.

Run from the repository root:
  experiments/g03_docs/.venv/Scripts/python.exe -m unittest discover \
      -s experiments/g03_docs/tests -v
"""

from __future__ import annotations

import hashlib
import json
import socket
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

import analyze  # noqa: E402
import generate_fixtures  # noqa: E402
import render_probe  # noqa: E402
from g03_common import LIMITS  # noqa: E402

FIXTURES = ROOT / "fixtures"


def load_manifest() -> dict:
    return json.loads((FIXTURES / "manifest.json").read_text(encoding="utf-8"))


class G03AnalysisTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.manifest = load_manifest()
        cls.installed_fonts, _ = analyze.read_installed_font_names()
        cls.report = analyze.analyze_directory(FIXTURES)
        cls.by_id = {item["id"]: item for item in cls.report["fixtures"]}

    def test_manifest_hashes_match_files(self) -> None:
        for spec in self.manifest["fixtures"]:
            data = (FIXTURES / spec["file"]).read_bytes()
            self.assertEqual(len(data), spec["bytes"], spec["file"])
            self.assertEqual(hashlib.sha256(data).hexdigest(), spec["sha256"], spec["file"])

    def test_all_declared_fixtures_analyzed_with_expected_decisions(self) -> None:
        self.assertEqual(set(self.by_id), {spec["id"] for spec in self.manifest["fixtures"]})
        for spec in self.manifest["fixtures"]:
            result = self.by_id[spec["id"]]
            self.assertEqual(result["decision"], spec["expected_decision"], spec["id"])
            if result["decision"] == "rejected":
                self.assertIsNotNone(result["rejection"], spec["id"])
                self.assertIn(result["rejection"]["code"], spec["expected_codes"], spec["id"])
                self.assertEqual(result["pages"], [], spec["id"])

    def test_pptx_content_slide_structure_and_losses(self) -> None:
        result = self.by_id["pptx-content"]
        self.assertEqual(result["decision"], "accepted")
        self.assertEqual(result["page_status_summary"], {"mixed": 2, "editable": 1})
        for feature in (
            "chart",
            "audio",
            "notes",
            "animation",
            "transition",
            "hidden_slide",
            "table",
            "image",
            "text",
        ):
            self.assertIn(feature, result["features"])
        self.assertEqual([page["hidden"] for page in result["pages"]], [False, False, True])
        self.assertIn("Speaker notes (slide 1)", result["pages"][0]["notes"])
        self.assertIn("中文文本：文档导入实验与损失报告。", result["pages"][0]["text"])
        self.assertEqual(result["pages"][0]["shape_counts"]["tables"], 1)
        self.assertEqual(len(result["pages"][0]["chart_parts"]), 1)
        self.assertEqual(result["pages"][0]["audio_shapes"], 1)
        self.assertTrue(result["pages"][0]["animation"]["has_transition"])
        self.assertEqual(result["pages"][0]["animation"]["transition_type"], "fade")
        self.assertEqual(result["pages"][0]["animation"]["effect_count"], 0)
        self.assertGreaterEqual(result["pages"][0]["animation"]["media_timing_nodes"], 1)
        self.assertEqual(result["pages"][1]["animation"]["effect_count"], 1)
        self.assertTrue(any(m["kind"] == "audio" for m in result["media"]))
        self.assertTrue(
            any(
                item["classification"] == "embedded_spreadsheet_package"
                for item in result["embedded_parts"]
            )
        )
        loss_objects = {item["object"] for item in result["loss_report"]}
        for expected in ("chart", "audio", "animation", "transition", "hidden_slide"):
            self.assertIn(expected, loss_objects)
        self.assertEqual(result["missing_fonts"], [])
        self.assertEqual(result["external_links"], [])
        self.assertFalse(result["security"]["macro_present"])

    def test_pptx_missing_font_reported(self) -> None:
        result = self.by_id["pptx-missing-font"]
        self.assertEqual(result["decision"], "accepted_with_warnings")
        self.assertEqual(result["missing_fonts"], ["G03 Missing Font"])
        font = next(item for item in result["fonts"] if item["name"] == "G03 Missing Font")
        self.assertFalse(font["embedded_in_package"])
        self.assertFalse(font["installed_system_font_heuristic"])
        self.assertTrue(font["missing"])
        self.assertEqual(font["declared_pages"], [1])
        self.assertIn("missing_font", {issue["code"] for issue in result["issues"]})
        self.assertIn("font", {item["object"] for item in result["loss_report"]})
        self.assertEqual(result["page_status_summary"], {"editable": 1})

    def test_pptx_external_links_are_redacted_and_not_fetched(self) -> None:
        result = self.by_id["pptx-external-link"]
        self.assertEqual(result["decision"], "accepted_with_warnings")
        self.assertEqual(len(result["external_links"]), 2)
        self.assertEqual(
            {link["rel_type"] for link in result["external_links"]}, {"hyperlink", "image"}
        )
        for link in result["external_links"]:
            self.assertFalse(link["fetched"])
            self.assertTrue(link["has_query"])
            self.assertTrue(link["target"].endswith("?[redacted]"))
            self.assertEqual(link["host"], "example.invalid")
        serialized = json.dumps(result, ensure_ascii=False)
        self.assertNotIn("session_id", serialized)
        self.assertNotIn("g03-synthetic-demo", serialized)
        self.assertIn("external_links", {issue["code"] for issue in result["issues"]})
        self.assertEqual(result["page_status_summary"], {"mixed": 1})

    def test_pptx_embedded_ole_and_macro_are_rejected(self) -> None:
        ole = self.by_id["pptx-embedded-ole"]
        self.assertEqual(ole["decision"], "rejected")
        self.assertTrue(ole["security"]["embedded_ole_present"])
        self.assertEqual(ole["rejection"]["code"], "embedded_ole")
        macro = self.by_id["pptm-macro-indicator"]
        self.assertEqual(macro["decision"], "rejected")
        self.assertTrue(macro["security"]["macro_present"])
        self.assertEqual(macro["rejection"]["code"], "macro")
        self.assertFalse(render_probe.render_policy(ole)[0])
        self.assertFalse(render_probe.render_policy(macro)[0])

    def test_pptx_corrupt_is_rejected(self) -> None:
        result = self.by_id["pptx-corrupt"]
        self.assertEqual(result["decision"], "rejected")
        self.assertEqual(result["rejection"]["code"], "corrupt")
        self.assertTrue(result["security"]["corrupt"])
        self.assertEqual(result["pages"], [])

    def test_zip_bomb_and_path_traversal_are_rejected_without_extraction(self) -> None:
        bomb = self.by_id["pptx-zip-bomb"]
        self.assertEqual(bomb["rejection"]["code"], "zip_bomb")
        self.assertTrue(bomb["security"]["zip_bomb"])
        traversal = self.by_id["pptx-path-traversal"]
        self.assertEqual(traversal["rejection"]["code"], "path_traversal")
        self.assertTrue(traversal["security"]["path_traversal"])
        self.assertIn("../../../../g03_traversal_probe.txt", traversal["rejection"]["detail"])
        for name in ("g03_traversal_probe.txt", "escape.txt"):
            for base in (ROOT, ROOT.parent, ROOT.parent.parent, ROOT.parent.parent.parent):
                self.assertFalse((base / name).exists(), f"unexpected extracted file: {base / name}")

    def test_malicious_xml_is_rejected_before_parse(self) -> None:
        result = self.by_id["pptx-malicious-xml"]
        self.assertEqual(result["decision"], "rejected")
        self.assertEqual(result["rejection"]["code"], "xml_dtd_entity")
        self.assertTrue(result["security"]["xml_dtd_entity"])
        self.assertEqual(result["detected"]["kind"], "ooxml_unsafe_xml")
        self.assertEqual(result["pages"], [])
        self.assertEqual(result["metadata"], {})

    def test_pdf_text_layer_and_vector_graphics(self) -> None:
        result = self.by_id["pdf-text"]
        self.assertEqual(result["decision"], "accepted")
        self.assertEqual(len(result["pages"]), 2)
        self.assertEqual(result["page_status_summary"], {"visual_only": 2})
        self.assertIn("G03 Synthetic Text PDF", result["pages"][0]["text"])
        self.assertIn("Two-column text page", result["pages"][1]["text"])
        self.assertIn("text_layer", result["features"])
        self.assertIn("vector_graphics", result["features"])
        self.assertEqual(result["metadata"]["Title"], "G03 synthetic text PDF")
        self.assertEqual(result["metadata"]["page_count"], 2)
        self.assertEqual(result["missing_fonts"], [])
        self.assertTrue(any(font["name"] == "Helvetica" for font in result["fonts"]))
        self.assertTrue(all(font["standard_14"] for font in result["fonts"]))
        loss_objects = {item["object"] for item in result["loss_report"]}
        self.assertIn("page", loss_objects)
        self.assertIn("text_layer", loss_objects)
        self.assertIn("vector_graphics", loss_objects)

    def test_pdf_scanned_page_requires_ocr(self) -> None:
        result = self.by_id["pdf-scanned-image"]
        self.assertEqual(result["decision"], "accepted_with_warnings")
        self.assertEqual(result["page_status_summary"], {"visual_only": 1})
        page = result["pages"][0]
        self.assertFalse(page["has_text_layer"])
        self.assertEqual(page["text"], "")
        self.assertEqual(page["image_count"], 1)
        self.assertEqual(result["text"]["total_chars"], 0)
        issue_codes = {issue["code"] for issue in result["issues"]}
        self.assertIn("no_text_layer", issue_codes)
        self.assertIn("ocr_required", issue_codes)
        for feature in ("image_only", "scanned_image_like", "no_text_layer"):
            self.assertIn(feature, result["features"])

    def test_pdf_missing_font_reported(self) -> None:
        result = self.by_id["pdf-missing-font"]
        self.assertEqual(result["decision"], "accepted_with_warnings")
        self.assertEqual(result["missing_fonts"], ["G03MissingFont"])
        font = result["fonts"][0]
        self.assertFalse(font["embedded"])
        self.assertFalse(font["standard_14"])
        self.assertTrue(font["missing"])
        self.assertIn("missing-font PDF", result["pages"][0]["text"])
        self.assertIn("missing_font", {issue["code"] for issue in result["issues"]})

    def test_pdf_external_links_are_redacted_and_not_fetched(self) -> None:
        result = self.by_id["pdf-external-links"]
        self.assertEqual(result["decision"], "accepted_with_warnings")
        self.assertEqual(len(result["external_links"]), 2)
        for link in result["external_links"]:
            self.assertEqual(link["kind"], "uri")
            self.assertFalse(link["fetched"])
            self.assertTrue(link["target"].endswith("?[redacted]"))
            self.assertEqual(link["host"], "example.invalid")
        serialized = json.dumps(result, ensure_ascii=False)
        self.assertNotIn("session_id", serialized)
        self.assertNotIn("g03-synthetic-demo", serialized)
        self.assertTrue(
            all(
                item["disposition"] == "blocked_not_fetched"
                for item in result["loss_report"]
                if item["object"] in ("external_link", "link_annotation")
            )
        )

    def test_pdf_encrypted_and_over_limit_are_rejected(self) -> None:
        encrypted = self.by_id["pdf-encrypted"]
        self.assertEqual(encrypted["decision"], "rejected")
        self.assertEqual(encrypted["rejection"]["code"], "encrypted")
        self.assertTrue(encrypted["security"]["encrypted"])
        self.assertEqual(encrypted["pages"], [])
        over = self.by_id["pdf-over-limit"]
        self.assertEqual(over["decision"], "rejected")
        self.assertEqual(over["rejection"]["code"], "over_limit_pages")
        self.assertTrue(over["security"]["over_limit"])
        self.assertEqual(over["pages"], [])

    def test_pdf_corrupt_is_rejected(self) -> None:
        result = self.by_id["pdf-corrupt"]
        self.assertEqual(result["decision"], "rejected")
        self.assertEqual(result["rejection"]["code"], "corrupt")
        self.assertTrue(result["security"]["corrupt"])
        self.assertEqual(result["pages"], [])

    def test_analyzer_does_not_use_network_for_external_link_fixtures(self) -> None:
        entry_pptx = next(
            spec for spec in self.manifest["fixtures"] if spec["id"] == "pptx-external-link"
        )
        entry_pdf = next(
            spec for spec in self.manifest["fixtures"] if spec["id"] == "pdf-external-links"
        )
        with mock.patch.object(socket, "socket", side_effect=AssertionError("network used")):
            with mock.patch("urllib.request.urlopen", side_effect=AssertionError("network used")):
                pptx_result = analyze.analyze_file(
                    FIXTURES / entry_pptx["file"],
                    entry_pptx["id"],
                    entry_pptx,
                    self.installed_fonts,
                )
                pdf_result = analyze.analyze_file(
                    FIXTURES / entry_pdf["file"],
                    entry_pdf["id"],
                    entry_pdf,
                    self.installed_fonts,
                )
        self.assertEqual(pptx_result["decision"], "accepted_with_warnings")
        self.assertEqual(pdf_result["decision"], "accepted_with_warnings")
        self.assertTrue(all(link["fetched"] is False for link in pptx_result["external_links"]))
        self.assertTrue(all(link["fetched"] is False for link in pdf_result["external_links"]))

    def test_helper_security_functions(self) -> None:
        redacted = analyze.sanitize_url(
            "https://user:pass@example.invalid/g03/path?session_id=secret#fragment"
        )
        self.assertEqual(redacted["sanitized"], "https://example.invalid/g03/path?[redacted]#[redacted]")
        self.assertTrue(redacted["has_query"])
        self.assertTrue(redacted["has_fragment"])
        self.assertTrue(redacted["has_userinfo"])
        self.assertNotIn("secret", json.dumps(redacted))
        self.assertNotIn("user:pass", json.dumps(redacted))

        for unsafe in (
            "../x",
            "a/../../x",
            "..\\x",
            "/absolute/x",
            "C:/x",
            "a\\b",
            "a\x00b",
        ):
            self.assertTrue(analyze.unsafe_member_name(unsafe), unsafe)
        for safe in ("ppt/slides/slide1.xml", "[Content_Types].xml", "ppt/media/image1.png"):
            self.assertFalse(analyze.unsafe_member_name(safe), safe)

        self.assertTrue(analyze.xml_has_dtd(b'<!DOCTYPE x [<!ENTITY y SYSTEM "file:///x">]>'))
        self.assertTrue(analyze.xml_has_dtd(b"<root><!ENTITY y></root>"))
        self.assertFalse(analyze.xml_has_dtd(b"<?xml version='1.0'?><root/>"))
        utf16 = '<!DOCTYPE x SYSTEM "y">'.encode("utf-16")
        self.assertTrue(analyze.xml_has_dtd(utf16))

    def test_render_policy_blocks_untrusted_fixtures(self) -> None:
        self.assertTrue(render_probe.render_policy(self.by_id["pptx-content"])[0])
        self.assertTrue(render_probe.render_policy(self.by_id["pptx-missing-font"])[0])
        self.assertTrue(render_probe.render_policy(self.by_id["pdf-text"])[0])
        self.assertTrue(render_probe.render_policy(self.by_id["pdf-external-links"])[0])
        self.assertFalse(render_probe.render_policy(self.by_id["pptx-external-link"])[0])
        self.assertFalse(render_probe.render_policy(self.by_id["pptx-malicious-xml"])[0])
        self.assertFalse(render_probe.render_policy(self.by_id["pdf-encrypted"])[0])

    def test_manifest_limits_and_fixture_contents(self) -> None:
        self.assertEqual(self.manifest["limits"], LIMITS)
        bomb_size = (FIXTURES / "pptx_zip_bomb.pptx").stat().st_size
        self.assertLess(bomb_size, LIMITS["max_zip_uncompressed_bytes"])
        fixture_names = {spec["file"] for spec in self.manifest["fixtures"]}
        for path in FIXTURES.iterdir():
            if path.is_file() and path.name != "manifest.json":
                self.assertIn(path.name, fixture_names)
            self.assertNotIn(path.suffix.lower(), {".ttf", ".otf", ".ttc", ".woff", ".woff2"})
        for spec in self.manifest["fixtures"]:
            self.assertIn("synthetic", spec["origin"].lower())
            self.assertIn("project-owned synthetic", spec["license"].lower())

    def test_regeneration_is_deterministic(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            temp_path = Path(temp)
            regenerated = generate_fixtures.generate(
                temp_path / "fixtures", temp_path / "outputs"
            )
            self.assertEqual(len(regenerated["fixtures"]), len(self.manifest["fixtures"]))
            current = {spec["file"]: spec["sha256"] for spec in self.manifest["fixtures"]}
            for spec in regenerated["fixtures"]:
                self.assertEqual(spec["sha256"], current[spec["file"]], spec["file"])

    def test_render_probe_evidence_if_present(self) -> None:
        probe_path = ROOT / "outputs" / "render-probe.json"
        if not probe_path.exists():
            self.skipTest("render_probe.py has not been run in this workspace")
        probe = json.loads(probe_path.read_text(encoding="utf-8"))
        assessment = probe["renderer_assessment"]
        self.assertIsNone(assessment["pptx"]["approved_page_renderer"])
        self.assertFalse(assessment["pptx"]["full_pptx_support_claimed"])
        self.assertFalse(probe["tool_probe"]["external_tools"]["libreoffice_soffice"]["present"])
        never_rendered = [
            "pptx-embedded-ole",
            "pptm-macro-indicator",
            "pptx-corrupt",
            "pptx-zip-bomb",
            "pptx-path-traversal",
            "pptx-malicious-xml",
            "pptx-external-link",
            "pdf-encrypted",
            "pdf-corrupt",
            "pdf-over-limit",
        ]
        for fixture_id in never_rendered:
            self.assertEqual(probe["fixtures"][fixture_id]["status"], "not_rendered", fixture_id)
        for fixture_id in ("pptx-content", "pptx-missing-font"):
            rendered = probe["fixtures"][fixture_id]
            if rendered["status"] == "rendered":
                self.assertTrue(rendered.get("original_unchanged"), fixture_id)
                self.assertGreaterEqual(rendered.get("pages_rendered", 0), 1, fixture_id)
        for fixture_id in ("pdf-text", "pdf-scanned-image", "pdf-missing-font", "pdf-external-links"):
            rendered = probe["fixtures"][fixture_id]
            self.assertEqual(rendered["status"], "rendered", fixture_id)
            self.assertGreaterEqual(rendered["pages_rendered"], 1, fixture_id)
        # The unsupported third-party renderer must be recorded as absent, not silently assumed.
        self.assertFalse(probe["renderer_assessment"]["pptx"]["libreoffice_available"])


if __name__ == "__main__":
    unittest.main()
