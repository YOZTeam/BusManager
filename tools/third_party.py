#!/usr/bin/env python3
"""Writes THIRD_PARTY_NOTICES.md: the licences of the code and fonts Bus Manager is built from.

    python3 tools/third_party.py        # needs cargo; run it when dependencies change
"""
import json
import os
import subprocess
from collections import defaultdict

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")

HEAD = """# Third-party notices

Bus Manager itself is under the [Bus Manager licence](LICENSE). It is built from the work of many
other people. Each part below stays under its own licence, and the Bus Manager licence takes away
none of the rights those licences give you for that part.

## Data

- Map data © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright), available under
  the [Open Database Licence (ODbL)](https://opendatacommons.org/licenses/odbl/). Cities are
  downloaded from OpenStreetMap servers while you play and are kept in your cache folder.

## Fonts (SIL Open Font License 1.1)

| Font | Files and licence text |
|---|---|
| Inter | `game/assets/fonts/Inter-*.otf`, `game/assets/fonts/LICENSE.txt` |
| Noto Sans Arabic | `game/assets/fonts/NotoSansArabic-*.ttf`, `game/assets/fonts/LICENSE-NotoSansArabic.txt` |
| Dancing Script | `game/assets/fonts/DancingScript-Bold.ttf`, `game/assets/fonts/LICENSE-DancingScript.txt` |

## Rust crates

The game and the installer are written in Rust with the [Bevy](https://bevyengine.org) engine
(MIT or Apache-2.0). Every crate they are built from, with its licence (generated from
`Cargo.lock` by `tools/third_party.py`):

"""


def main():
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
    )
    ws = set(meta["workspace_members"])
    by_license = defaultdict(list)
    for p in meta["packages"]:
        if p["id"] in ws:
            continue
        lic = (p.get("license") or "see the crate").replace("/", " OR ")
        by_license[lic].append(f'{p["name"]} {p["version"]}')
    out = HEAD
    out += f"{sum(len(v) for v in by_license.values())} crates in total.\n\n"
    for lic, crates in sorted(by_license.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        out += f"### {lic} ({len(crates)})\n\n"
        out += ", ".join(sorted(crates, key=str.lower)) + "\n\n"
    with open(os.path.join(ROOT, "THIRD_PARTY_NOTICES.md"), "w", encoding="utf-8") as f:
        f.write(out.rstrip() + "\n")
    print("Wrote THIRD_PARTY_NOTICES.md")


if __name__ == "__main__":
    main()
