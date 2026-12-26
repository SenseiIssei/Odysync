"""Builds the website into a folder. Standard library only.

    python site/build.py --out _site [--version 3.4.0]

The number and names of the programs come from the catalog, so the page
cannot fall behind it. --version is the release the download links point to.
"""
import argparse
import html
import json
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
URL = "https://senseiissei.github.io/Odysync/"
REPO = "https://github.com/SenseiIssei/Odysync"
PAGES = {"en": "", "de": "de/"}


def picture(name, lang, alt, base, lazy=True):
    load = ' loading="lazy"' if lazy else ' fetchpriority="high"'
    return (f'<picture><source media="(prefers-color-scheme: dark)" srcset="{base}img/{name}-{lang}-dark.webp">'
            f'<img src="{base}img/{name}-{lang}-light.webp" width="1620" height="1080" alt="{html.escape(alt)}"{load}></picture>')


def page(lang, text, programs, version):
    base = "../" * PAGES[lang].count("/")
    files = f"{REPO}/releases/download/v{version}/"
    link = lambda name, label: f'<a href="{files}{name}">{label}</a>'
    t = {key: value.replace("{count}", str(len(programs))) if isinstance(value, str) else value
         for key, value in text.items()}
    other = next(code for code in PAGES if code != lang)
    alternates = "\n".join(f'<link rel="alternate" hreflang="{code}" href="{URL}{path}">' for code, path in PAGES.items())
    data = json.dumps({
        "@context": "https://schema.org", "@type": "SoftwareApplication", "name": "Odysync",
        "operatingSystem": "Windows 10, Windows 11, macOS, Linux", "applicationCategory": "UtilitiesApplication",
        "softwareVersion": version, "license": f"{REPO}/blob/main/LICENSE", "url": URL + PAGES[lang],
        "downloadUrl": f"{REPO}/releases/latest", "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"},
    }, ensure_ascii=False)
    does = "".join(f"<div><h3>{head}</h3><p>{body}</p></div>" for head, body in t["does"])
    steps = "".join(f"<li><div><h3>{head}</h3><p>{body}</p></div></li>" for head, body in t["steps"])
    questions = "".join(f"<div><h3>{head}</h3><p>{body}</p></div>" for head, body in t["questions"])
    leaves = "".join(f"<li>{item}</li>" for item in t["leaves"])
    names = "".join(f"<li>{html.escape(name)}</li>" for name in programs)
    who, expected, signed, result = t["columns"]
    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{t["title"]}</title>
<meta name="description" content="{t["description"]}">
<link rel="canonical" href="{URL}{PAGES[lang]}">
{alternates}
<link rel="alternate" hreflang="x-default" href="{URL}">
<meta property="og:type" content="website">
<meta property="og:title" content="{t["title"]}">
<meta property="og:description" content="{t["description"]}">
<meta property="og:url" content="{URL}{PAGES[lang]}">
<meta property="og:image" content="{URL}img/preview.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="{base}img/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="{base}style.css">
<script type="application/ld+json">{data}</script>
</head>
<body>
<a class="skip" href="#main">{t["skip"]}</a>
<header class="wrap top">
<a class="brand" href="{base}{PAGES[lang]}"><img src="{base}img/icon.svg" alt="" width="30" height="30">Odysync</a>
<a href="#download">Download</a>
<a href="{REPO}">GitHub</a>
<a href="{base}{PAGES[other]}" lang="{other}" hreflang="{other}">{t["other"]}</a>
</header>
<main id="main">
<div class="wrap hero">
<h1>{t["head"]} <span>{t["head2"]}</span></h1>
<p>{t["lead"]}</p>
<div class="actions">{link(f"Odysync_{version}_x64-setup.exe", t["get"]).replace("<a ", '<a class="button" ', 1)}
<a href="#download">{t["others"]}</a></div>
<p class="small">{t["free"]}</p>
</div>
<div class="wrap" style="padding-bottom:clamp(3rem,7vw,5rem)">
<table class="check">
<caption>{t["caption"]}</caption>
<thead><tr><th>{who}</th><th>{expected}</th><th>{signed}</th><th>{result}</th></tr></thead>
<tbody>
<tr><td class="name">Firefox Setup.exe</td><td data-label="{expected}">Mozilla Corporation</td><td data-label="{signed}">Mozilla Corporation</td><td class="yes">{t["yes"]}</td></tr>
<tr><td class="name">Firefox Setup.exe</td><td data-label="{expected}">Mozilla Corporation</td><td data-label="{signed}">{t["wrong"]}</td><td class="no">{t["no"]}</td></tr>
</tbody>
</table>
</div>
<section><div class="wrap">
<h2>{t["does_head"]}</h2>
<div class="does">{does}</div>
<figure>{picture("home", lang, t["home_alt"], base, lazy=False)}<figcaption>{t["home_note"]}</figcaption></figure>
<div class="pair">
<figure>{picture("updates", lang, t["updates_alt"], base)}<figcaption>{t["updates_note"]}</figcaption></figure>
<figure>{picture("cleanup", lang, t["cleanup_alt"], base)}<figcaption>{t["cleanup_note"]}</figcaption></figure>
</div>
</div></section>
<section><div class="wrap">
<h2>{t["steps_head"]}</h2>
<p class="muted">{t["steps_lead"]}</p>
<ol class="steps">{steps}</ol>
</div></section>
<section><div class="wrap">
<h2>{t["programs_head"]}</h2>
<p class="muted">{t["programs_lead"]}</p>
<ul class="programs">{names}</ul>
<p><a href="{REPO}/issues/new/choose">{t["missing"]}</a></p>
</div></section>
<section><div class="wrap">
<h2>{t["leaves_head"]}</h2>
<ul class="plain">{leaves}</ul>
</div></section>
<section id="download"><div class="wrap">
<h2>Download</h2>
<p class="muted">{t["version"].replace("{version}", version)} <a href="{REPO}/releases/latest">{t["changes"]}</a></p>
<dl class="files">
<div><dt>Windows 10, 11</dt><dd>{link(f"Odysync_{version}_x64-setup.exe", t["setup"])} {link("odysync-windows-x86_64.zip", t["cli"])}</dd></div>
<div><dt>macOS</dt><dd>{link(f"Odysync_{version}_aarch64.dmg", "App, Apple Silicon")} {link("odysync-macos-arm64.tar.gz", t["cli"])} {link("odysync-macos-x86_64.tar.gz", t["cli"] + ", Intel")}</dd></div>
<div><dt>Linux (x64)</dt><dd>{link(f"Odysync_{version}_amd64.deb", ".deb")} {link(f"Odysync-{version}-1.x86_64.rpm", ".rpm")} {link(f"Odysync_{version}_amd64.AppImage", ".AppImage")} {link("odysync-linux-x86_64.tar.gz", t["cli"])}</dd></div>
</dl>
<h3>{t["warn_head"]}</h3>
<p>{t["warn"]}</p>
<p class="command">gh attestation verify Odysync_{version}_x64-setup.exe -R SenseiIssei/Odysync</p>
</div></section>
<section><div class="wrap questions">
<h2>{t["questions_head"]}</h2>
{questions}
</div></section>
</main>
<footer><div class="wrap">
<a href="{REPO}">{t["source"]}</a><a href="{REPO}/blob/main/docs/PRIVACY.md">{t["privacy"]}</a><a href="{REPO}/blob/main/LICENSE">MIT</a><a href="https://ko-fi.com/senseiissei">Ko-fi</a><span>{t["names"]}</span>
</div></footer>
</body>
</html>
"""


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--out", type=Path, required=True)
    options.add_argument("--version")
    given = options.parse_args()
    version = given.version or re.search(r'^version = "([\d.]+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
    version = version.removeprefix("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"not a version: {version}")
    catalog = json.loads((ROOT / "crates/odysync-backends/src/direct/catalog.json").read_text("utf-8"))
    entries = catalog if isinstance(catalog, list) else next(v for v in catalog.values() if isinstance(v, list))
    programs = sorted((entry["name"] for entry in entries), key=str.casefold)
    texts = {lang: json.loads((HERE / f"{lang}.json").read_text("utf-8")) for lang in PAGES}
    if len({frozenset(text) for text in texts.values()}) != 1:
        raise SystemExit("the languages do not have the same texts")

    out = given.out
    (out / "img").mkdir(parents=True, exist_ok=True)
    for lang, path in PAGES.items():
        (out / path).mkdir(exist_ok=True)
        (out / path / "index.html").write_text(page(lang, texts[lang], programs, version), "utf-8", newline="\n")
    shutil.copy(HERE / "style.css", out)
    for image in (HERE / "img").iterdir():
        shutil.copy(image, out / "img")
    shutil.copy(ROOT / "apps/gui/src-tauri/icons/app-icon.svg", out / "img/icon.svg")
    shutil.copy(ROOT / "docs/screenshots/home-light.png", out / "img/preview.png")
    places = "".join(f"<url><loc>{URL}{path}</loc></url>" for path in PAGES.values())
    (out / "sitemap.xml").write_text(
        f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{places}</urlset>\n', "utf-8")
    print(f"{len(programs)} programs, version {version}, {len(PAGES)} pages in {out}")


if __name__ == "__main__":
    main()
