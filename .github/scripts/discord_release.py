#!/usr/bin/env python3
"""Posts a detailed embed about a new release to a Discord webhook.

Usage (the Build workflow does this after a version tag was published):

    DISCORD_WEBHOOK_URL=... python3 .github/scripts/discord_release.py v0.5.0 YOZTeam/BusManager
    python3 .github/scripts/discord_release.py v0.5.0 YOZTeam/BusManager --dry-run   # print only

The changes come from the matching "## <version>" section of CHANGELOG.md (or "## Unreleased" when
the section does not exist yet); the download links come from the files attached to the release.
"""
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone

SITE = "https://busmanager.yoz-team.online"
GREEN = 0x1F9D55
ORANGE = 0xE8A317
# Discord limits.
FIELD_MAX = 1024
DESC_MAX = 4096
TOTAL_MAX = 5800  # the real limit is 6000 characters over the whole embed

SYSTEMS = [
    ("Windows", [("x64", "BusManager-Setup-windows-x64.exe"), ("ARM64", "BusManager-Setup-windows-arm64.exe")]),
    ("macOS", [("Apple silicon", "BusManager-Setup-macos-arm64.app.zip"), ("Intel", "BusManager-Setup-macos-x64.app.zip")]),
    ("Linux", [("x64", "BusManager-Setup-linux-x64.run"), ("ARM64", "BusManager-Setup-linux-arm64.run")]),
]


def changelog_section(text, version):
    """The lines of '## <version>' (or '## Unreleased'), split by '### <group>'."""
    sections = {}
    current = None
    for line in text.splitlines():
        if line.startswith("## "):
            current = line[3:].strip()
            sections[current] = []
        elif current is not None:
            sections[current].append(line)
    body = sections.get(version.lstrip("v"))
    if body is None:
        body = sections.get("Unreleased", [])
    groups = {}
    group = "Changes"
    for line in body:
        if line.startswith("### "):
            group = line[4:].strip()
            continue
        groups.setdefault(group, []).append(line)
    return {g: join_items(lines) for g, lines in groups.items() if join_items(lines)}


def join_items(lines):
    """Joins wrapped bullet lines into single bullets."""
    items = []
    for line in lines:
        if line.startswith("- "):
            items.append(line[2:].strip())
        elif line.strip() and items:
            items[-1] += " " + line.strip()
    return items


def clip(text, limit):
    text = text.strip()
    return text if len(text) <= limit else text[: limit - 1].rstrip() + "…"


def bullets(items, limit):
    """As many '• item' lines as fit into `limit` characters; the rest becomes '+ N more'."""
    out = []
    used = 0
    for i, item in enumerate(items):
        line = "• " + clip(item, 220)
        left = len(items) - i
        reserve = len("\n… and 99 more") if left > 1 else 0
        if used + len(line) + 1 + reserve > limit:
            out.append(f"… and {left} more in the changelog")
            break
        out.append(line)
        used += len(line) + 1
    return "\n".join(out)


def download_field(assets, repo, tag):
    names = {a["name"]: a["url"] for a in assets}
    lines = []
    for system, files in SYSTEMS:
        links = [f"[{label}]({names[f]})" for label, f in files if f in names]
        if links:
            lines.append(f"**{system}**: " + " · ".join(links))
    if not lines:
        lines.append(f"[All files](https://github.com/{repo}/releases/tag/{tag})")
    return "\n".join(lines)


def build_embed(tag, repo, changelog, assets, now=None):
    groups = changelog_section(changelog, tag)
    release_url = f"https://github.com/{repo}/releases/tag/{tag}"
    count = sum(len(v) for v in groups.values())
    added = len(groups.get("Added", []))
    fixed = len(groups.get("Fixed", []))
    summary = f"{count} changes" if count else "A new version"
    if count:
        parts = []
        if added:
            parts.append(f"{added} new")
        if len(groups.get("Changed", [])):
            parts.append(f"{len(groups['Changed'])} changed")
        if fixed:
            parts.append(f"{fixed} fixed")
        summary += " (" + ", ".join(parts) + ")" if parts else ""
    beta = "-" in tag.lstrip("v")  # v0.5.0-beta.1 is a pre-release
    embed = {
        "title": f"Bus Manager {tag} is out!" + (" (Beta)" if beta else ""),
        "url": release_url,
        "description": clip(
            f"{summary}. "
            + (
                "This is a **beta** for testing: choose **Beta** under Options > Update channel in the game to get it. "
                "It may have bugs."
                if beta
                else "Installed copies show an **Update now** button; everyone else can download below."
            ),
            DESC_MAX,
        ),
        "color": ORANGE if beta else GREEN,
        "author": {"name": "Bus Manager", "url": SITE, "icon_url": f"{SITE}/icon.png"},
        "thumbnail": {"url": f"{SITE}/icon.png"},
        "image": {"url": f"{SITE}/img/menu.jpg"},
        "fields": [],
        "footer": {"text": "YOZ Team · Map data © OpenStreetMap contributors"},
        "timestamp": (now or datetime.now(timezone.utc)).strftime("%Y-%m-%dT%H:%M:%S.000Z"),
    }
    fields = embed["fields"]
    icons = {"Added": "✨ New", "Changed": "🔧 Changed", "Fixed": "🐛 Fixed"}
    for group in ["Added", "Changed", "Fixed"] + [g for g in groups if g not in icons]:
        if group in groups:
            fields.append({"name": icons.get(group, group), "value": bullets(groups[group], FIELD_MAX), "inline": False})
    fields.append({"name": "⬇️ Download", "value": clip(download_field(assets, repo, tag), FIELD_MAX), "inline": False})
    extra = []
    if any(a["name"] == "SHA256SUMS.txt" for a in assets):
        extra.append("Checksums: `SHA256SUMS.txt` in the release")
    extra.append(f"[Full changelog](https://github.com/{repo}/blob/main/CHANGELOG.md) · [Website]({SITE}) · [Support on Ko-fi](https://ko-fi.com/adamikhlef)")
    fields.append({"name": "Links", "value": clip("\n".join(extra), FIELD_MAX), "inline": False})
    # Keep the whole embed under Discord's limit: shorten the biggest change lists first.
    while embed_size(embed) > TOTAL_MAX:
        biggest = max((f for f in fields if f["name"] in icons.values()), key=lambda f: len(f["value"]), default=None)
        if biggest is None or len(biggest["value"]) < 120:
            break
        biggest["value"] = clip(biggest["value"], len(biggest["value"]) - 100)
    return embed


def embed_size(embed):
    n = len(embed["title"]) + len(embed["description"]) + len(embed["footer"]["text"]) + len(embed["author"]["name"])
    for f in embed["fields"]:
        n += len(f["name"]) + len(f["value"])
    return n


def payload(embed):
    return {
        "username": "Bus Manager",
        "avatar_url": f"{SITE}/icon.png",
        "embeds": [embed],
        # Never ping anybody from a release post.
        "allowed_mentions": {"parse": []},
    }


def simpler(embed, level):
    """The same embed with less decoration, for when Discord refuses the full one (400).
    level 1: no pictures, no author, no timestamp; level 2: also no footer, fields as plain text."""
    e = {k: v for k, v in embed.items() if k not in ("thumbnail", "image", "author", "timestamp")}
    if level >= 2:
        e.pop("footer", None)
        e["fields"] = [{"name": f["name"][:250], "value": clip(f["value"], 1000)} for f in embed["fields"]]
    return e


def plain_text(embed):
    """The whole announcement as a normal message (2000 characters), the last resort."""
    lines = [f"**{embed['title']}**", embed["description"], embed["url"]]
    for f in embed["fields"]:
        if f["name"].startswith("⬇"):
            lines.append(f["value"])
    return clip("\n".join(lines), 1900)


def post(url, body, tries=4):
    data = json.dumps(body).encode("utf-8")
    for attempt in range(tries):
        req = urllib.request.Request(
            url, data=data, headers={"Content-Type": "application/json", "User-Agent": "BusManager-release-bot"}
        )
        try:
            with urllib.request.urlopen(req, timeout=30):
                return True
        except urllib.error.HTTPError as e:
            if e.code == 429:
                try:
                    wait = float(json.loads(e.read()).get("retry_after", 2))
                except Exception:
                    wait = 2.0
                time.sleep(min(wait, 30))
                continue
            print(f"Discord answered {e.code}: {e.read()[:300]!r}", file=sys.stderr)
            if e.code < 500:
                return False
        except Exception as e:  # network trouble
            print(f"Could not reach Discord: {e}", file=sys.stderr)
        time.sleep(2 * (attempt + 1))
    return False


def release_assets(repo, tag):
    """(name, url) of the files attached to the release, through the GitHub CLI."""
    out = subprocess.run(
        ["gh", "release", "view", tag, "--repo", repo, "--json", "assets"],
        check=True, capture_output=True, text=True,
    ).stdout
    return [{"name": a["name"], "url": a["url"]} for a in json.loads(out)["assets"]]


def main(argv):
    args = [a for a in argv if not a.startswith("--")]
    if len(args) != 2:
        print(__doc__)
        return 2
    tag, repo = args
    dry = "--dry-run" in argv
    with open(os.path.join(os.path.dirname(__file__), "..", "..", "CHANGELOG.md"), encoding="utf-8") as f:
        changelog = f.read()
    try:
        assets = release_assets(repo, tag)
    except Exception as e:
        print(f"Could not list the release files ({e}); the embed links to the release page instead.", file=sys.stderr)
        assets = []
    body = payload(build_embed(tag, repo, changelog, assets))
    if dry:
        print(json.dumps(body, indent=2, ensure_ascii=False))
        return 0
    url = os.environ.get("DISCORD_WEBHOOK_URL", "").strip()
    if not url:
        print("DISCORD_WEBHOOK_URL is not set: nothing to announce.")
        return 0
    embed = body["embeds"][0]
    sent = post(url, body)
    # Discord answers 400 without saying what it dislikes: try again with less decoration.
    for level in (1, 2):
        if sent:
            break
        print(f"Trying again with a simpler embed (level {level}).", file=sys.stderr)
        sent = post(url, payload(simpler(embed, level)))
    if not sent:
        print("Trying again as a plain message.", file=sys.stderr)
        sent = post(url, {"username": "Bus Manager", "content": plain_text(embed), "allowed_mentions": {"parse": []}})
    if not sent:
        print("The announcement could not be sent.", file=sys.stderr)
        print(json.dumps(body, ensure_ascii=False)[:3000], file=sys.stderr)
        return 1
    print("Announced on Discord.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
