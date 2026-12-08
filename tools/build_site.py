#!/usr/bin/env python3
"""Builds the website pages in docs/ from the Markdown files and the page sources in tools/site/.

    python3 tools/build_site.py

Writes docs/changelog.html and docs/roadmap.html (from CHANGELOG.md and ROADMAP.md), docs/guide.html,
docs/faq.html and docs/modding.html (from tools/site/*.html) and docs/sitemap.xml. The home page,
docs/index.html, is written by hand. Run this before committing changes to those files.
"""
import html
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
DOCS = os.path.join(ROOT, "docs")
SITE = "https://busmanager.yoz-team.online"
REPO = "https://github.com/YOZTeam/BusManager"

NAV = [
    ("index.html", "Home"),
    ("guide.html", "Guide"),
    ("changelog.html", "Changelog"),
    ("roadmap.html", "Roadmap"),
    ("faq.html", "FAQ"),
    ("modding.html", "Bus mods"),
]

PAGE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} | Bus Manager</title>
<meta name="description" content="{desc}">
<link rel="canonical" href="{site}/{file}">
<meta property="og:title" content="{title} | Bus Manager">
<meta property="og:description" content="{desc}">
<meta property="og:image" content="{site}/img/menu.jpg">
<meta property="og:url" content="{site}/{file}">
<link rel="icon" href="favicon.png">
<link rel="stylesheet" href="style.css">
</head>
<body>
<header class="bar"><div class="wrap">
  <a class="brand" href="index.html"><img src="favicon.png" alt=""> Bus Manager</a>
  <nav>{nav}<a class="keep" href="https://github.com/YOZTeam/BusManager">GitHub</a></nav>
</div></header>
<main class="page"><div class="wrap">
{body}
</div></main>
<footer><div class="wrap">
  Bus Manager by YOZ Team · Map data © <a href="https://www.openstreetmap.org/copyright">OpenStreetMap contributors</a> ·
  <a href="https://discord.gg/Ppx7u4g2Wt">Discord</a> · <a href="https://ko-fi.com/adamikhlef">Ko-fi</a> · <a href="https://github.com/YOZTeam/BusManager">GitHub</a> · <a href="https://github.com/YOZTeam/BusManager/blob/main/LICENSE">Licence</a>
</div></footer>
</body>
</html>
"""

# Repository files the Markdown refers to, and where they live on the website or on GitHub.
LOCAL = {"CHANGELOG.md": "changelog.html", "ROADMAP.md": "roadmap.html"}


def link_target(url):
    if url in LOCAL:
        return LOCAL[url]
    if re.match(r"^(https?:|#|mailto:)", url):
        return url
    return f"{REPO}/blob/main/{url}"


def inline(text):
    text = html.escape(text, quote=False)
    text = re.sub(r"`([^`]+)`", r"<code>\1</code>", text)
    text = re.sub(r"\*\*([^*]+)\*\*", r"<b>\1</b>", text)
    text = re.sub(
        r"\[([^\]]+)\]\(([^)]+)\)",
        lambda m: f'<a href="{html.escape(link_target(m.group(2)), quote=True)}">{m.group(1)}</a>',
        text,
    )
    return text


def markdown(md):
    """A small Markdown converter: headings, bullets (with checkboxes), paragraphs, inline styles."""
    out = []
    items = []  # current list: [(checked or None, text)]

    def flush():
        nonlocal items
        if not items:
            return
        checks = any(c is not None for c, _ in items)
        out.append('<ul class="check">' if checks else "<ul>")
        for c, t in items:
            if c is None:
                out.append(f"<li>{inline(t)}</li>")
            else:
                out.append(
                    f'<li class="{"done" if c else ""}"><i class="box">{"✓" if c else ""}</i><span>{inline(t)}</span></li>'
                )
        out.append("</ul>")
        items = []

    para = []

    def flush_para():
        nonlocal para
        if para:
            out.append(f"<p>{inline(' '.join(para))}</p>")
            para = []

    for line in md.splitlines():
        if line.startswith("#"):
            flush(); flush_para()
            level = len(line) - len(line.lstrip("#"))
            title = line[level:].strip()
            slug = re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-")
            out.append(f'<h{level} id="{slug}">{inline(title)}</h{level}>')
        elif line.startswith("- "):
            flush_para()
            body = line[2:]
            m = re.match(r"\[( |x)\] (.*)", body)
            items.append((m.group(1) == "x", m.group(2)) if m else (None, body))
        elif line.startswith("  ") and items and line.strip():
            c, t = items[-1]
            items[-1] = (c, t + " " + line.strip())
        elif not line.strip():
            flush(); flush_para()
        elif re.match(r"^\*\*[^*]+\*\*$", line.strip()):
            flush(); flush_para()
            out.append(f"<h4>{inline(line.strip().strip('*'))}</h4>")
        else:
            flush()
            para.append(line.strip())
    flush(); flush_para()
    return "\n".join(out)


def page(file, title, desc, body):
    nav = "".join(
        f'<a href="{f}"{" class=\"on\"" if f == file else ""}>{n}</a>' for f, n in NAV
    )
    return PAGE.format(title=html.escape(title), desc=html.escape(desc, quote=True), site=SITE, file=file, nav=nav, body=body)


def write(name, text):
    with open(os.path.join(DOCS, name), "w", encoding="utf-8") as f:
        f.write(text)


def read(path):
    with open(os.path.join(ROOT, path), encoding="utf-8") as f:
        return f.read()


def main():
    # Changelog and roadmap straight from the Markdown files.
    log = read("CHANGELOG.md")
    log = re.sub(r"^# .*\n", "", log, count=1)
    body = "<h1>Changelog</h1>\n" + markdown(log).replace("<h2", '<h2', 1)
    write("changelog.html", page("changelog.html", "Changelog", "Every change to Bus Manager, version by version.", body))
    road = re.sub(r"^# .*\n", "", read("ROADMAP.md"), count=1)
    write(
        "roadmap.html",
        page("roadmap.html", "Roadmap", "What is planned for Bus Manager, in order, and what is done.", "<h1>Roadmap</h1>\n" + markdown(road)),
    )
    # Hand-written pages.
    src = os.path.join(ROOT, "tools", "site")
    for name in sorted(os.listdir(src)):
        text = open(os.path.join(src, name), encoding="utf-8").read()
        m = re.match(r"<!-- title: (.*?) \| (.*?) -->\n", text)
        if not m:
            sys.exit(f"{name}: first line must be <!-- title: Title | Description -->")
        write(name, page(name, m.group(1), m.group(2), text[m.end():]))
    pages = ["index.html"] + [n for n, _ in NAV[1:]]
    sm = '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
    for p in pages:
        loc = SITE + "/" + ("" if p == "index.html" else p)
        sm += f"  <url><loc>{loc}</loc></url>\n"
    sm += "</urlset>\n"
    write("sitemap.xml", sm)
    print("Built:", ", ".join(pages))


if __name__ == "__main__":
    main()
