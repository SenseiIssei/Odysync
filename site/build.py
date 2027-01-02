"""Builds the website into a folder, and the READMEs from the same texts. Standard library only.

    python site/build.py --out _site [--version 3.4.0]
    python site/build.py --readmes [--check]

The number and names of the programs come from the catalog, so the page
cannot fall behind it. --version is the release the download links point to.
"""
import argparse
import html
import json
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
URL = "https://senseiissei.github.io/Odysync/"
WINGET = "winget install SenseiIssei.Odysync"
REPO = "https://github.com/SenseiIssei/Odysync"
# Code in the address, name in the menu, tag for the browser where it differs.
LANGUAGES = {
    "en": "English", "de": "Deutsch", "es": "Español", "fr": "Français", "pt": "Português", "it": "Italiano",
    "nl": "Nederlands", "pl": "Polski", "cs": "Čeština", "ru": "Русский", "uk": "Українська", "tr": "Türkçe",
    "ar": "العربية", "zh": "简体中文", "ja": "日本語", "ko": "한국어", "hi": "हिन्दी", "id": "Bahasa Indonesia",
}
TAGS = {"pt": "pt-BR", "zh": "zh-Hans"}
PAGES = {code: "" if code == "en" else f"{code}/" for code in LANGUAGES}
READMES = ROOT / "docs/readme"
# The comparison with other programs. Its texts and sources are in compare.json.
COMPARISONS = {"en": "compare/", "de": "de/vergleich/"}


def direction(lang):
    return ' dir="rtl"' if lang == "ar" else ""


def picture(name, lang, alt, base, lazy=True):
    load = ' loading="lazy"' if lazy else ' fetchpriority="high"'
    return (f'<picture><source media="(prefers-color-scheme: dark)" srcset="{base}img/{name}-{lang}-dark.webp">'
            f'<img src="{base}img/{name}-{lang}-light.webp" width="1620" height="1080" alt="{html.escape(alt)}"{load}></picture>')


def counted(text, programs):
    return {key: value.replace("{count}", str(len(programs))) if isinstance(value, str) else value
            for key, value in text.items()}


def signatures(lang, t, dark):
    """Two files with a valid signature, and why only one of them may run."""
    text, muted, line, good, bad = (("#e6edf3", "#9198a1", "#3d444d", "#3fb950", "#f85149") if dark else
                                    ("#1f2328", "#59636e", "#d1d9e0", "#1a7f37", "#d1242f"))
    flip = bool(direction(lang))
    at = lambda x: f'x="{900 - x}" text-anchor="end"' if flip else f'x="{x}"'
    cell = lambda x, y, body, more="": f'<text {at(x)} y="{y}"{more}>{html.escape(body)}</text>'
    head = "".join(cell(x, 26, name, f' fill="{muted}" font-size="14"')
                   for x, name in zip((8, 220, 450, 700), t["columns"]))
    rows = ""
    for y, signer, result, colour, name in ((78, "Mozilla Corporation", t["yes"], good, "a"),
                                            (134, t["wrong"], t["no"], bad, "b")):
        rows += (f'<path d="M0 {y - 34}H900" stroke="{line}"/>' + cell(8, y, "Firefox Setup.exe", ' font-weight="600"')
                 + cell(220, y, "Mozilla Corporation")
                 + cell(450, y, signer, f' class="{name}1"' + (f' fill="{bad}"' if name == "b" else ""))
                 + cell(700, y, result, f' class="{name}2" font-weight="600" fill="{colour}"'))
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="900" height="160" viewBox="0 0 900 160" role="img">
<title>{html.escape(t["caption"])}</title>
<style>
text {{ font: 17px -apple-system, "Segoe UI", "Noto Sans", Helvetica, Arial, sans-serif }}
text[font-size] {{ font-size: 14px }}
text[font-weight] {{ font-weight: 600 }}
.a1, .a2, .b1, .b2 {{ animation: 9s ease-out infinite }}
.a1 {{ animation-name: a1 }} .a2 {{ animation-name: a2 }} .b1 {{ animation-name: b1 }} .b2 {{ animation-name: b2 }}
@keyframes a1 {{ 0%, 6% {{ opacity: 0 }} 10%, 96% {{ opacity: 1 }} 100% {{ opacity: 0 }} }}
@keyframes a2 {{ 0%, 16% {{ opacity: 0 }} 20%, 96% {{ opacity: 1 }} 100% {{ opacity: 0 }} }}
@keyframes b1 {{ 0%, 30% {{ opacity: 0 }} 34%, 96% {{ opacity: 1 }} 100% {{ opacity: 0 }} }}
@keyframes b2 {{ 0%, 40% {{ opacity: 0 }} 44%, 96% {{ opacity: 1 }} 100% {{ opacity: 0 }} }}
@media (prefers-reduced-motion: reduce) {{ .a1, .a2, .b1, .b2 {{ animation: none }} }}
</style>
<g fill="{text}">{head}{rows}</g>
</svg>
"""


def readme(lang, text, programs):
    """The README of one language, all from the texts of the website."""
    t = counted(text, programs)
    root = "" if lang == "en" else "../../"
    img = f"{root}site/img"
    links = " · ".join(f"[{name}]({readme_link(lang, code)})" if code != lang else f"**{name}**"
                       for code, name in LANGUAGES.items())
    does = "\n\n".join(f"**{head}**<br>\n{body}" for head, body in t["does"])
    steps = "\n".join(f"{number}. **{head}**: {body}" for number, (head, body) in enumerate(t["steps"], 1))
    leaves = "\n".join(f"- {item}" for item in t["leaves"])
    questions = "\n\n".join(f"**{head}**<br>\n{body}" for head, body in t["questions"])

    def shown(name, alt, kind="webp", still=None):
        # A film is not played to anyone who asked their system for less motion.
        calm = "".join(f'  <source media="(prefers-reduced-motion: reduce) and (prefers-color-scheme: {theme})" '
                       f'srcset="{img}/{still}-{lang}-{theme}.webp">\n' for theme in ("dark", "light")) if still else ""
        return (f'<picture>\n{calm}  <source media="(prefers-color-scheme: dark)" srcset="{img}/{name}-{lang}-dark.{kind}">\n'
                f'  <img src="{img}/{name}-{lang}-light.{kind}" alt="{html.escape(alt)}" width="900">\n</picture>')
    # Right to left, a leading dot or trailing plus would change sides.
    listed = ("، ".join(f'<bdi dir="ltr">{name}</bdi>' for name in programs) if direction(lang)
              else ", ".join(programs))
    unchecked = f'\n<sub>{t["unchecked"]}</sub>\n' if t["unchecked"] and lang != "en" else ""
    return f"""<!-- Written by site/build.py from site/{lang}.json. Change it there. -->
<div{direction(lang)}>

# Odysync

**{t["head"]} {t["head2"]}**

{t["lead"]}

{t["free"]}

**[{t["get"]}]({REPO}/releases/latest)** · [{t["others"]}]({REPO}/releases/latest) · [{t["changes"]}]({REPO}/releases/latest) · [Website]({URL}{PAGES[lang]})

```sh
{WINGET}
```

<sub>{links}</sub>

{shown("care", t["care_alt"], still="home")}

<sub>{t["home_note"]}</sub>

## {t["does_head"]}

{does}

{shown("updates", t["updates_alt"])}

<sub>{t["updates_note"]}</sub>

## {t["steps_head"]}

{t["caption"]}

{shown("signatures", t["caption"], "svg")}

{t["steps_lead"]}

{steps}

## {t["programs_head"]}

{t["programs_lead"]}

<details>
<summary>{t["all"]}</summary>

{listed}

</details>

[{t["missing"]}]({REPO}/issues/new/choose)

## {t["leaves_head"]}

{leaves}

## {t["warn_head"]}

{t["warn"]}

```sh
gh attestation verify <file> -R SenseiIssei/Odysync
```

## {t["questions_head"]}

{questions}

## {t["more"]}

[{t["functions"]}]({root}docs/features.md) · [{t["commands"]}]({root}docs/command-line.md) · [{t["build"]}]({root}docs/building.md) · [{t["privacy"]}]({root}docs/PRIVACY.md) · [MIT]({root}LICENSE) · [GitHub Sponsors](https://github.com/sponsors/SenseiIssei) · [PayPal](https://paypal.me/DevMercySF) · [Ko-fi](https://ko-fi.com/senseiissei)
{unchecked}
<sub>{t["names"]}</sub>

</div>
"""


def readme_file(code):
    return ROOT / "README.md" if code == "en" else READMES / f"README.{code}.md"


def readme_link(here, code):
    if here == "en":
        return f"docs/readme/README.{code}.md"
    return "../../README.md" if code == "en" else f"README.{code}.md"


def comparison(lang, text, compare, programs):
    """The comparison page. "[key]" in a text becomes a link to that source."""
    base = "../" * COMPARISONS[lang].count("/")
    date, numbers = compare["checked"][lang], {key: number for number, key in enumerate(compare["sources"], 1)}
    c = json.loads(json.dumps(compare[lang]).replace("{count}", str(len(programs))).replace("{date}", date))
    cited = lambda value: re.sub(r" \[(\w+)\]", lambda m: f'&nbsp;<a class="source" href="#{m[1]}">[{numbers[m[1]]}]</a>', value)
    menu = "".join(
        f'<li><a href="{base}{path}" lang="{code}" hreflang="{code}"{" aria-current=page" if code == lang else ""}>'
        f'{LANGUAGES[code]}</a></li>' for code, path in COMPARISONS.items())
    alternates = "\n".join(f'<link rel="alternate" hreflang="{code}" href="{URL}{path}">' for code, path in COMPARISONS.items())
    fits = "".join(f"<div><dt>{want}</dt><dd><b>{name}</b><span>{cited(why)}</span></dd></div>" for want, name, why in c["fits"])
    columns = "".join(f'<th scope="col">{name}</th>' if name else "<td></td>" for name in c["columns"])
    rows = "".join(
        f'<tr><th scope="row">{row[0]}</th>' + "".join(
            f'<td data-label="{name}">{cited(cell)}</td>' for name, cell in zip(c["columns"][1:], row[1:], strict=True)) + "</tr>"
        for row in c["rows"])
    items = lambda values: "".join(f"<li>{cited(value)}</li>" for value in values)
    own = "".join(f"<div><h3>{head}</h3><p>{cited(body)}</p></div>" for head, body in c["own"])
    sources = "".join(f'<li id="{key}"><a href="{url}">{name}</a></li>' for key, (name, url) in compare["sources"].items())
    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{c["title"]}</title>
<meta name="description" content="{c["description"]}">
<link rel="canonical" href="{URL}{COMPARISONS[lang]}">
{alternates}
<link rel="alternate" hreflang="x-default" href="{URL}{COMPARISONS["en"]}">
<meta property="og:type" content="website">
<meta property="og:title" content="{c["title"]}">
<meta property="og:description" content="{c["description"]}">
<meta property="og:url" content="{URL}{COMPARISONS[lang]}">
<meta property="og:image" content="{URL}img/preview.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="{base}img/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="{base}style.css">
</head>
<body>
<a class="skip" href="#main">{text["skip"]}</a>
<header class="wrap top">
<a class="brand" href="{base}{PAGES[lang]}"><img src="{base}img/icon.svg" alt="" width="30" height="30">Odysync</a>
<a href="{base}{PAGES[lang]}#download">{text["download"]}</a>
<a href="{REPO}">GitHub</a>
<details class="languages"><summary aria-label="{text["language"]}: {LANGUAGES[lang]}">{LANGUAGES[lang]}</summary><ul class="few">{menu}</ul></details>
</header>
<main id="main">
<div class="wrap hero">
<h1>{c["head"]} <span>{c["head2"]}</span></h1>
<p>{c["lead"]}</p>
<p class="small">{c["checked"]}</p>
</div>
<section><div class="wrap">
<h2>{c["fits_head"]}</h2>
<dl class="files fits">{fits}</dl>
</div></section>
<section><div class="wrap">
<h2>{c["table_head"]}</h2>
<p class="muted">{c["table_lead"]}</p>
<table class="versus"><thead><tr>{columns}</tr></thead><tbody>{rows}</tbody></table>
</div></section>
<section><div class="wrap">
<h2>{c["behind_head"]}</h2>
<ul class="plain">{items(c["behind"])}</ul>
</div></section>
<section><div class="wrap">
<h2>{c["own_head"]}</h2>
<div class="does">{own}</div>
</div></section>
<section><div class="wrap">
<h2>{c["not_head"]}</h2>
<ul class="plain">{items(c["not"])}</ul>
<p><a href="{REPO}/issues/new/choose">{c["wrong"]}</a></p>
</div></section>
<section><div class="wrap">
<h2>{c["sources_head"]}</h2>
<p class="muted">{c["checked"]}</p>
<ol class="plain">{sources}</ol>
</div></section>
</main>
<footer><div class="wrap">
<a href="{REPO}">{text["source"]}</a><a href="{REPO}/blob/main/docs/PRIVACY.md">{text["privacy"]}</a><a href="{REPO}/blob/main/LICENSE">MIT</a><a href="https://paypal.me/DevMercySF">PayPal</a><a href="https://ko-fi.com/senseiissei">Ko-fi</a><span>{text["names"]}</span>
</div></footer>
</body>
</html>
"""


def check_comparison(compare):
    """Every language says the same with the same sources, and uses them all."""
    def shape(value):
        if isinstance(value, dict):
            return {key: shape(item) for key, item in value.items()}
        if isinstance(value, list):
            return [shape(item) for item in value]
        return re.findall(r" \[(\w+)\]", value)
    shapes = [shape(compare[lang]) for lang in COMPARISONS]
    if any(other != shapes[0] for other in shapes):
        raise SystemExit("the comparisons do not have the same texts and sources")
    used = set(re.findall(r" \[(\w+)\]", json.dumps(compare["en"])))
    if used != set(compare["sources"]):
        raise SystemExit(f"sources missing or not used: {used ^ set(compare['sources'])}")


def page(lang, text, programs, version, versus=None):
    base = "../" * PAGES[lang].count("/")
    files = f"{REPO}/releases/download/v{version}/"
    link = lambda name, label: f'<a href="{files}{name}">{label}</a>'
    t = counted(text, programs)
    menu = "".join(
        f'<li><a href="{base}{path or "./"}" lang="{TAGS.get(code, code)}" hreflang="{code}"'
        f'{" aria-current=page" if code == lang else ""}>{LANGUAGES[code]}</a></li>' for code, path in PAGES.items())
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
    unchecked = f'<p class="wrap"><a href="{REPO}/issues/new/choose">{t["unchecked"]}</a></p>' if t["unchecked"] else ""
    names = "".join(f"<li><bdi dir=ltr>{html.escape(name)}</bdi></li>" for name in programs)
    versus = f'\n<p><a href="{base}{COMPARISONS[lang]}">{versus}</a></p>' if versus else ""
    who, expected, signed, result = t["columns"]
    return f"""<!doctype html>
<html lang="{TAGS.get(lang, lang)}"{direction(lang)}>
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
<a href="#download">{t["download"]}</a>
<a href="{REPO}">GitHub</a>
<details class="languages"><summary aria-label="{t["language"]}: {LANGUAGES[lang]}">{LANGUAGES[lang]}</summary><ul>{menu}</ul></details>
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
<ul class="plain">{leaves}</ul>{versus}
</div></section>
<section id="download"><div class="wrap">
<h2>{t["download"]}</h2>
<p class="muted">{t["version"].replace("{version}", version)} <a href="{REPO}/releases/latest">{t["changes"]}</a></p>
<dl class="files">
<div><dt>Windows 10, 11</dt><dd>{link(f"Odysync_{version}_x64-setup.exe", t["setup"])} {link("odysync-windows-x86_64.zip", t["cli"])} <code dir="ltr">{WINGET}</code></dd></div>
<div><dt>macOS</dt><dd>{link(f"Odysync_{version}_aarch64.dmg", "App, Apple Silicon")} {link("odysync-macos-arm64.tar.gz", t["cli"])} {link("odysync-macos-x86_64.tar.gz", t["cli"] + ", Intel")}</dd></div>
<div><dt>Linux (x64)</dt><dd>{link(f"Odysync_{version}_amd64.deb", "<bdi dir=ltr>.deb</bdi>")} {link(f"Odysync-{version}-1.x86_64.rpm", "<bdi dir=ltr>.rpm</bdi>")} {link(f"Odysync_{version}_amd64.AppImage", "<bdi dir=ltr>.AppImage</bdi>")} {link("odysync-linux-x86_64.tar.gz", t["cli"])}</dd></div>
</dl>
<h3>{t["warn_head"]}</h3>
<p>{t["warn"]}</p>
<p class="command" dir="ltr">gh attestation verify Odysync_{version}_x64-setup.exe -R SenseiIssei/Odysync</p>
</div></section>
<section><div class="wrap questions">
<h2>{t["questions_head"]}</h2>
{questions}
</div></section>
</main>
<footer>{unchecked}<div class="wrap">
<a href="{REPO}">{t["source"]}</a><a href="{REPO}/blob/main/docs/PRIVACY.md">{t["privacy"]}</a><a href="{REPO}/blob/main/LICENSE">MIT</a><a href="https://paypal.me/DevMercySF">PayPal</a><a href="https://ko-fi.com/senseiissei">Ko-fi</a><span>{t["names"]}</span>
</div></footer>
</body>
</html>
"""


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--out", type=Path)
    options.add_argument("--readmes", action="store_true")
    options.add_argument("--check", action="store_true", help="only say whether the READMEs are current")
    options.add_argument("--version")
    given = options.parse_args()
    if not given.out and not given.readmes:
        options.error("--out or --readmes")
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
    compare = json.loads((HERE / "compare.json").read_text("utf-8"))
    check_comparison(compare)

    if given.readmes:
        stale = []
        for lang in LANGUAGES:
            wanted = {readme_file(lang): readme(lang, texts[lang], programs)}
            for theme in ("light", "dark"):
                wanted[HERE / f"img/signatures-{lang}-{theme}.svg"] = signatures(lang, texts[lang], theme == "dark")
            for file, content in wanted.items():
                if file.exists() and file.read_text("utf-8") == content:
                    continue
                stale.append(file.name)
                if not given.check:
                    file.parent.mkdir(parents=True, exist_ok=True)
                    file.write_text(content, "utf-8", newline="\n")
        if given.check and stale:
            sys.exit(f"not current, run python site/build.py --readmes: {', '.join(stale)}")
        print(f"{len(LANGUAGES)} READMEs with their pictures, {len(stale)} files written")
    if not given.out:
        return

    out = given.out
    (out / "img").mkdir(parents=True, exist_ok=True)
    for lang, path in PAGES.items():
        (out / path).mkdir(exist_ok=True)
        versus = compare[lang]["link"] if lang in COMPARISONS else None
        (out / path / "index.html").write_text(page(lang, texts[lang], programs, version, versus), "utf-8", newline="\n")
    for lang, path in COMPARISONS.items():
        (out / path).mkdir(exist_ok=True)
        (out / path / "index.html").write_text(comparison(lang, texts[lang], compare, programs), "utf-8", newline="\n")
    shutil.copy(HERE / "style.css", out)
    for image in (HERE / "img").iterdir():
        # The films and tables are only for the READMEs.
        if not image.name.startswith(("care-", "signatures-")):
            shutil.copy(image, out / "img")
    shutil.copy(ROOT / "apps/gui/src-tauri/icons/app-icon.svg", out / "img/icon.svg")
    shutil.copy(ROOT / "docs/screenshots/home-light.png", out / "img/preview.png")
    places = "".join(f"<url><loc>{URL}{path}</loc></url>" for path in [*PAGES.values(), *COMPARISONS.values()])
    (out / "sitemap.xml").write_text(
        f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{places}</urlset>\n', "utf-8")
    print(f"{len(programs)} programs, version {version}, {len(PAGES) + len(COMPARISONS)} pages in {out}")


if __name__ == "__main__":
    main()
