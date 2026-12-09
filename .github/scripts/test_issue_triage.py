#!/usr/bin/env python3
"""Tests for issue_triage.py (no network)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import issue_triage as t

PANIC = "thread 'main' panicked at /home/u/.cargo/registry/src/index.crates.io-abc/wgpu-hal-29.0.4/src/gles/device.rs:87:5:\nindex out of bounds: the len is 3 but the index is 7\n```"


def form(area, extra="", bug=True):
    head = "### What happened?\n\nIt broke\n\n" if bug else "### What problem would this solve?\n\nx\n\n"
    return head + f"### What is it about?\n\n{area}\n\n" + extra


def issue(body, number=5, title="x", labels=("bug",), milestone=None):
    return {"number": number, "title": title, "body": body, "labels": [{"name": l} for l in labels], "milestone": milestone}


class Tests(unittest.TestCase):
    def test_section_reads_a_form_answer(self):
        self.assertEqual(t.section(form("Bus mods"), "What is it about?"), "Bus mods")
        self.assertEqual(t.section("### A\n\n_No response_\n", "A"), "")

    def test_bug_gets_area_label_and_milestone(self):
        p = t.plan(issue(form("Lines, timetables and shifts")), "opened", [])
        self.assertEqual((p["add"], p["milestone"]), (["area: lines"], "gameplay"))

    def test_request_milestone_differs_from_bug_milestone(self):
        p = t.plan(issue(form("Performance (FPS, stutter, loading)", bug=False), labels=("enhancement",)), "opened", [])
        self.assertEqual(p["milestone"], "world")
        p = t.plan(issue(form("Performance (FPS, stutter, loading)")), "opened", [])
        self.assertEqual(p["milestone"], "bugs")

    def test_regression_goes_to_bugs(self):
        body = form("Lines, timetables and shifts", "### Did it work in an earlier version?\n\nYes, 0.4.20\n")
        p = t.plan(issue(body), "opened", [])
        self.assertIn("regression", p["add"])
        self.assertEqual(p["milestone"], "bugs")

    def test_never_worked_is_not_a_regression(self):
        for a in ("No", "never", "I don't know", ""):
            self.assertFalse(t.worked_before(a), a)
        for a in ("0.4.20", "yes", "It worked in the last one"):
            self.assertTrue(t.worked_before(a), a)

    def test_existing_milestone_is_kept_and_edits_do_not_set_one(self):
        self.assertIsNone(t.plan(issue(form("Bus mods"), milestone={"number": 1}), "opened", [])["milestone"])
        self.assertIsNone(t.plan(issue(form("Bus mods")), "edited", [])["milestone"])

    def test_changed_answer_swaps_the_area_label(self):
        p = t.plan(issue(form("Bus mods"), labels=("bug", "area: lines")), "edited", [])
        self.assertEqual((p["add"], p["remove"]), (["area: modding"], ["area: lines"]))

    def test_panic_key_ignores_folders_and_numbers(self):
        k = t.panic_key(PANIC)
        self.assertEqual(k, "wgpu-hal-29.0.4/src/gles/device.rs:87 index out of bounds: the len is # but the index is #")
        self.assertEqual(k, t.panic_key(PANIC.replace("/home/u", "C:\\Users\\x").replace("3 but", "9 but")))

    def test_crash_report_is_labelled_and_matched_to_an_earlier_one(self):
        body = form("Something else") + "### Crash log\n\n```text\n" + PANIC
        old = {"number": 2, "state": "OPEN", "body": "x " + PANIC}
        closed = {"number": 1, "state": "CLOSED", "body": PANIC}
        p = t.plan(issue(body), "opened", [closed, old])
        self.assertIn("crash", p["add"])
        self.assertEqual((p["milestone"], p["same_crash"]["number"]), ("bugs", 2))
        self.assertEqual(t.plan(issue(body), "opened", [closed])["same_crash"]["number"], 1)

    def test_every_area_points_at_a_known_milestone(self):
        for label, bug, feat in t.AREAS.values():
            for m in (bug, feat):
                self.assertTrue(m is None or m in t.MILESTONES)


if __name__ == "__main__":
    unittest.main()
