#!/usr/bin/env python3
"""Tests for virustotal_release.py (no network)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import virustotal_release as vt

D = "a" * 64


def attrs(mal=0, sus=0, ok=70):
    res = {f"E{i}": {"category": "undetected"} for i in range(ok)}
    for i in range(mal):
        res[f"Bad{i}"] = {"category": "malicious"}
    for i in range(sus):
        res[f"Sus{i}"] = {"category": "suspicious"}
    return {
        "last_analysis_results": res,
        "last_analysis_stats": {"malicious": mal, "suspicious": sus, "undetected": ok, "harmless": 0},
    }


class Tests(unittest.TestCase):
    def test_clean_file_summary(self):
        self.assertEqual(vt.summarise(attrs()), (0, 0, 70, []))

    def test_flagging_engines_are_named(self):
        mal, sus, total, names = vt.summarise(attrs(mal=2, sus=1))
        self.assertEqual((mal, sus, total), (2, 1, 73))
        self.assertEqual(names, ["Bad0", "Bad1", "Sus0"])

    def test_log_has_a_row_per_file_and_links(self):
        log = vt.render_log("v1.2.3", [("a.exe", D, vt.summarise(attrs())), ("b.dmg", "b" * 64, None)], "2026-12-08")
        self.assertIn("| `a.exe` | [OK: 0/70](https://www.virustotal.com/gui/file/" + D + ")", log)
        self.assertIn("[not finished]", log)
        self.assertIn("No engine flagged any file.", log)
        self.assertTrue(log.startswith(vt.BEGIN) and log.endswith(vt.END))

    def test_flagged_file_gets_the_false_positive_note(self):
        log = vt.render_log("v1", [("a.exe", D, vt.summarise(attrs(mal=1)))], "2026-12-08")
        self.assertIn("FLAGGED: 1/71", log)
        self.assertIn("false positives", log)

    def test_log_is_appended_then_replaced(self):
        first = vt.merge_into_body("Notes here.", vt.render_log("v1", [("a", D, vt.summarise(attrs()))], "d1"))
        self.assertTrue(first.startswith("Notes here.\n\n" + vt.BEGIN))
        second = vt.merge_into_body(first, vt.render_log("v1", [("a", D, vt.summarise(attrs(mal=1)))], "d2"))
        self.assertEqual(second.count(vt.BEGIN), 1)
        self.assertIn("FLAGGED", second)
        self.assertNotIn("No engine flagged", second)
        self.assertTrue(second.startswith("Notes here."))

    def test_empty_body_just_gets_the_log(self):
        self.assertTrue(vt.merge_into_body("", "X").startswith("X"))

    def test_changelog_section_prefers_the_version(self):
        text = "# Changelog\n\n## Unreleased\n\n- new\n\n## 0.5.0\n\n- five\n\n## 0.4.0\n\n- four\n"
        self.assertEqual(vt.changelog_section(text, "0.5.0"), "- five")
        self.assertEqual(vt.changelog_section(text, "0.9.9"), "- new")

    def test_multipart_body(self):
        body, ctype = vt.multipart("file", "x.bin", b"DATA")
        boundary = ctype.split("boundary=")[1]
        self.assertIn(b'filename="x.bin"', body)
        self.assertIn(b"\r\nDATA\r\n--" + boundary.encode() + b"--", body)

    def test_sha256(self):
        import tempfile

        with tempfile.NamedTemporaryFile(delete=False) as f:
            f.write(b"abc")
        try:
            self.assertEqual(vt.sha256_of(f.name), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        finally:
            os.unlink(f.name)


if __name__ == "__main__":
    unittest.main()
