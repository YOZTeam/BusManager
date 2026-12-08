#!/usr/bin/env python3
"""Scans the files of a GitHub release with VirusTotal and adds the scan log to the release text.

Usage (the Build workflow does this after a version tag was published):

    VT_API_KEY=... GH_TOKEN=... python3 .github/scripts/virustotal_release.py v0.5.0 YOZTeam/BusManager
    python3 .github/scripts/virustotal_release.py v0.5.0 YOZTeam/BusManager --dry-run   # scan, print, do not edit the release

Every release file is looked up by its SHA-256 first (VirusTotal may know it already); unknown files are
uploaded. The log (one row per file: detections, engines, link to the full report) is written between
two marker comments in the release text, so running the script again replaces the old log.
If the release text is empty it is filled from the matching CHANGELOG.md section first.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

API = "https://www.virustotal.com/api/v3"
GUI = "https://www.virustotal.com/gui/file"
BEGIN = "<!-- virustotal:begin -->"
END = "<!-- virustotal:end -->"
SMALL_FILE = 32 * 1024 * 1024  # larger files need a special upload address
# The free API allows 4 requests per minute; pause between calls so a release of ~12 files fits.
PAUSE = float(os.environ.get("VT_PAUSE", "16"))
POLL_EVERY = 30
POLL_MAX = 40  # about 20 minutes per file


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def multipart(name, filename, data):
    """Body and content type for a one-file multipart/form-data upload."""
    boundary = uuid.uuid4().hex
    head = (
        f"--{boundary}\r\n"
        f'Content-Disposition: form-data; name="{name}"; filename="{filename}"\r\n'
        "Content-Type: application/octet-stream\r\n\r\n"
    ).encode()
    tail = f"\r\n--{boundary}--\r\n".encode()
    return head + data + tail, f"multipart/form-data; boundary={boundary}"


def call(key, method, url, body=None, content_type=None):
    """One VirusTotal request. Returns (status, json or None); waits and retries when rate limited."""
    for attempt in range(6):
        req = urllib.request.Request(url, data=body, method=method)
        req.add_header("x-apikey", key)
        req.add_header("accept", "application/json")
        if content_type:
            req.add_header("content-type", content_type)
        try:
            with urllib.request.urlopen(req, timeout=300) as r:
                return r.status, json.loads(r.read() or b"null")
        except urllib.error.HTTPError as e:
            if e.code == 429:
                time.sleep(60)
                continue
            if e.code == 404:
                return 404, None
            raise RuntimeError(f"VirusTotal {method} {url} failed: HTTP {e.code} {e.read()[:200]!r}")
        except urllib.error.URLError as e:
            if attempt == 5:
                raise RuntimeError(f"VirusTotal {method} {url} failed: {e}")
            time.sleep(10)
    raise RuntimeError(f"VirusTotal {method} {url}: rate limit did not clear")


def known_report(key, digest):
    status, js = call(key, "GET", f"{API}/files/{digest}")
    time.sleep(PAUSE)
    if status == 200 and js and js["data"]["attributes"].get("last_analysis_results"):
        return js["data"]["attributes"]
    return None


def upload(key, path):
    size = os.path.getsize(path)
    url = f"{API}/files"
    if size > SMALL_FILE:
        _, js = call(key, "GET", f"{API}/files/upload_url")
        time.sleep(PAUSE)
        url = js["data"]
    with open(path, "rb") as f:
        body, ctype = multipart("file", os.path.basename(path), f.read())
    _, js = call(key, "POST", url, body, ctype)
    time.sleep(PAUSE)
    return js["data"]["id"]


def wait_for(key, analysis_id, digest):
    """Waits until the analysis is complete, then returns the file's attributes."""
    for _ in range(POLL_MAX):
        _, js = call(key, "GET", f"{API}/analyses/{analysis_id}")
        if js["data"]["attributes"].get("status") == "completed":
            break
        time.sleep(POLL_EVERY)
    else:
        return None
    _, js = call(key, "GET", f"{API}/files/{digest}")
    time.sleep(PAUSE)
    return js["data"]["attributes"] if js else None


def summarise(attrs):
    """(malicious, suspicious, engines that gave a verdict, names of the flagging engines)."""
    results = attrs.get("last_analysis_results") or {}
    stats = attrs.get("last_analysis_stats") or {}
    bad = sorted(n for n, r in results.items() if r.get("category") == "malicious")
    sus = sorted(n for n, r in results.items() if r.get("category") == "suspicious")
    verdicts = sum(stats.get(k, 0) for k in ("malicious", "suspicious", "harmless", "undetected"))
    return stats.get("malicious", len(bad)), stats.get("suspicious", len(sus)), verdicts, bad + sus


def render_log(tag, rows, today):
    """Markdown block for the release text. rows: (file, sha256, summary or None)."""
    out = [BEGIN, "### VirusTotal scan", ""]
    out.append(
        f"Every file of {tag} was scanned with [VirusTotal](https://www.virustotal.com) on {today}. "
        "The links open the full reports; the SHA-256 matches `SHA256SUMS.txt`."
    )
    out += ["", "| File | Result | SHA-256 |", "|---|---|---|"]
    flagged = False
    for name, digest, s in rows:
        link = f"{GUI}/{digest}"
        if s is None:
            result = f"[not finished]({link})"
        else:
            mal, sus, total, names = s
            if mal or sus:
                flagged = True
            icon = "OK" if not (mal or sus) else "FLAGGED"
            result = f"[{icon}: {mal + sus}/{total}]({link})"
            if names:
                result += " " + ", ".join(names[:6]) + (" ..." if len(names) > 6 else "")
        out.append(f"| `{name}` | {result} | `{digest[:16]}...` |")
    out.append("")
    if flagged:
        out.append(
            "A few engines flag some unsigned programs by mistake (\"false positives\"). Bus Manager is built "
            "in the open by GitHub Actions from the source in this repository; compare the checksums above."
        )
    else:
        out.append("No engine flagged any file.")
    out += ["", END]
    return "\n".join(out)


def merge_into_body(body, block):
    """Replaces an earlier scan log in the release text, or appends the new one."""
    pattern = re.compile(re.escape(BEGIN) + r".*?" + re.escape(END), re.S)
    if pattern.search(body):
        return pattern.sub(lambda _m: block, body)
    return (body.rstrip() + "\n\n" if body.strip() else "") + block + "\n"


def changelog_section(text, version):
    """The notes under '## <version>' (or '## Unreleased'), or ''."""
    for heading in (version, "Unreleased"):
        m = re.search(rf"^## {re.escape(heading)}\s*$(.*?)(?=^## |\Z)", text, re.S | re.M)
        if m and m.group(1).strip():
            return m.group(1).strip()
    return ""


def gh(*args):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout


def main(argv):
    args = [a for a in argv[1:] if not a.startswith("--")]
    dry = "--dry-run" in argv
    if len(args) != 2:
        print(__doc__)
        return 2
    tag, repo = args
    key = os.environ.get("VT_API_KEY", "")
    if not key:
        print("VT_API_KEY is not set: skipping the VirusTotal scan (see docs/VIRUSTOTAL.md).")
        return 0
    with tempfile.TemporaryDirectory() as tmp:
        gh("release", "download", tag, "--repo", repo, "--dir", tmp, "--clobber")
        files = sorted(f for f in os.listdir(tmp) if not f.startswith("SHA256SUMS"))
        rows = []
        for name in files:
            path = os.path.join(tmp, name)
            digest = sha256_of(path)
            print(f"{name}: {digest}", flush=True)
            attrs = known_report(key, digest)
            if attrs is None:
                attrs = wait_for(key, upload(key, path), digest)
            rows.append((name, digest, summarise(attrs) if attrs else None))
            print(f"  -> {rows[-1][2]}", flush=True)
    block = render_log(tag, rows, time.strftime("%Y-%m-%d", time.gmtime()))
    if dry:
        print(block)
        return 0
    info = json.loads(gh("release", "view", tag, "--repo", repo, "--json", "body"))
    body = info.get("body") or ""
    if not body.strip() and os.path.exists("CHANGELOG.md"):
        with open("CHANGELOG.md", encoding="utf-8") as f:
            body = changelog_section(f.read(), tag.lstrip("v"))
    notes = os.path.join(tempfile.gettempdir(), "release-notes.md")
    with open(notes, "w", encoding="utf-8") as f:
        f.write(merge_into_body(body, block))
    gh("release", "edit", tag, "--repo", repo, "--notes-file", notes)
    print("Scan log added to the release text.")
    if any(r[2] and (r[2][0] or r[2][1]) for r in rows):
        print("::warning::VirusTotal engines flagged at least one file; see the release text.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
