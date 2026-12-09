import os
import sys
import unittest
from datetime import datetime, timezone

sys.path.insert(0, os.path.dirname(__file__))
import discord_release as d

LOG = """# Changelog

## Unreleased

### Added
- A new thing that is long
  and wraps over two lines.
- Second thing.

### Fixed
- A bug.

## 0.4.25

### Added
- Old thing.
"""
ASSETS = [
    {"name": "BusManager-Setup-windows-x64.exe", "url": "https://x/w"},
    {"name": "BusManager-Setup-linux-x64.run", "url": "https://x/l"},
    {"name": "SHA256SUMS.txt", "url": "https://x/s"},
]


class Embed(unittest.TestCase):
    def test_section_by_version_and_fallback(self):
        self.assertEqual(d.changelog_section(LOG, "v0.4.25"), {"Added": ["Old thing."]})
        un = d.changelog_section(LOG, "v9.9.9")
        self.assertEqual(un["Added"][0], "A new thing that is long and wraps over two lines.")
        self.assertEqual(un["Fixed"], ["A bug."])

    def test_embed_shape(self):
        e = d.build_embed("v9.9.9", "YOZTeam/BusManager", LOG, ASSETS, datetime(2026, 1, 1, tzinfo=timezone.utc))
        self.assertEqual(e["title"], "Bus Manager v9.9.9 is out!")
        names = [f["name"] for f in e["fields"]]
        self.assertEqual(names, ["✨ New", "🐛 Fixed", "⬇️ Download", "Links"])
        dl = e["fields"][2]["value"]
        self.assertIn("[x64](https://x/w)", dl)
        self.assertIn("[x64](https://x/l)", dl)
        self.assertNotIn("macOS", dl)
        self.assertIn("SHA256SUMS", e["fields"][3]["value"])
        self.assertTrue(e["timestamp"].startswith("2026-01-01T00:00:00"))

    def test_beta_is_marked_and_says_how_to_get_it(self):
        e = d.build_embed("v0.5.0-beta.1", "o/r", LOG, ASSETS, datetime(2026, 1, 1, tzinfo=timezone.utc))
        self.assertIn("(Beta)", e["title"])
        self.assertIn("Update channel", e["description"])
        self.assertEqual(e["color"], d.ORANGE)
        stable = d.build_embed("v0.5.0", "o/r", LOG, ASSETS, datetime(2026, 1, 1, tzinfo=timezone.utc))
        self.assertNotIn("Beta", stable["title"])
        self.assertEqual(stable["color"], d.GREEN)

    def test_no_assets_links_to_the_release(self):
        e = d.build_embed("v1.0.0", "a/b", LOG, [])
        self.assertIn("releases/tag/v1.0.0", e["fields"][-2]["value"])

    def test_limits_hold_for_a_huge_changelog(self):
        big = "## Unreleased\n\n### Added\n" + "".join(f"- Item number {i} " + "word " * 60 + "\n" for i in range(80))
        big += "\n### Changed\n" + "".join(f"- Changed {i} " + "text " * 50 + "\n" for i in range(60))
        e = d.build_embed("v2.0.0", "a/b", big, ASSETS)
        self.assertLessEqual(d.embed_size(e), 6000)
        self.assertLessEqual(len(e["description"]), 4096)
        for f in e["fields"]:
            self.assertLessEqual(len(f["value"]), 1024)
            self.assertLessEqual(len(f["name"]), 256)
        self.assertLessEqual(len(e["fields"]), 25)
        self.assertIn("more in the changelog", e["fields"][0]["value"])

    def test_simpler_embeds_drop_decoration_and_keep_the_text(self):
        e = d.build_embed("v1.2.3", "o/r", LOG, [], now=datetime(2026, 1, 1, tzinfo=timezone.utc))
        s1 = d.simpler(e, 1)
        for k in ("thumbnail", "image", "author", "timestamp"):
            self.assertNotIn(k, s1)
        self.assertIn("footer", s1)
        s2 = d.simpler(e, 2)
        self.assertNotIn("footer", s2)
        self.assertEqual(len(s2["fields"]), len(e["fields"]))
        self.assertTrue(all(set(f) == {"name", "value"} for f in s2["fields"]))

    def test_plain_text_fits_a_normal_message(self):
        e = d.build_embed("v1.2.3", "o/r", LOG, [], now=datetime(2026, 1, 1, tzinfo=timezone.utc))
        t = d.plain_text(e)
        self.assertLessEqual(len(t), 2000)
        self.assertIn("v1.2.3", t)

    def test_nobody_is_pinged(self):
        p = d.payload(d.build_embed("v1.0.0", "a/b", LOG, ASSETS))
        self.assertEqual(p["allowed_mentions"], {"parse": []})


if __name__ == "__main__":
    unittest.main()
