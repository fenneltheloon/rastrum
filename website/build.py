#!/usr/bin/env python3
"""Fills in the main site's pages: the examples, and the downloads of the latest release.

    python3 website/build.py OUT [--release release.json]

OUT gets the whole main site. The release comes from GitHub, or from a file with
GitHub's answer to /repos/…/releases/latest. Everything is looked up here, when
the site is built, so that a visitor's browser asks nobody but this site.
"""

import argparse
import base64
import html
import json
import os
import re
import shutil
import struct
import urllib.request
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parent
REPOSITORY = "fenneltheloon/rastrum"

# The invitation to the Discord server. It does not expire.
DISCORD = "https://discord.gg/eanTRx9YuY"

EXAMPLES = [
    ("piano", "Piano", "Pitches are relative, durations carry on to the next note, and the key signature applies: <code>f</code> is F♯ here."),
    ("song", "Song and tab", "Lyrics line up under their notes. Tablature is written as fret and string, so <code>2v3</code> is the second fret on the third string."),
    ("leadsheet", "Lead sheet", "Chord symbols go in a line of their own, in step with the melody."),
    ("drums", "Drum kit", "Drums have names, such as <code>sn</code> and <code>hh</code>, and hands and feet get a voice each."),
    ("winds", "Condensed winds", "Two players share a staff. Rastrum decides bar by bar between chords, two voices and a solo."),
    ("bass", "Figured bass", "Figures stand under the bass, and Roman numerals work the same way."),
    ("free", "Free meter", "Music without bars, with tuplets, glissandi and other noteheads."),
]

# In the order of the table. The second name is the one that release 0.1.0 used.
SYSTEMS = [
    ("windows-x64", "x86_64-pc-windows-msvc", "Windows", "most computers"),
    ("windows-arm64", "aarch64-pc-windows-msvc", "Windows on ARM", ""),
    ("macos-apple-silicon", "aarch64-apple-darwin", "macOS, Apple silicon", "M1 and later"),
    ("macos-intel", "x86_64-apple-darwin", "macOS, Intel", ""),
    ("linux-x64", "x86_64-unknown-linux-gnu", "Linux", "most computers"),
    ("linux-arm64", "aarch64-unknown-linux-gnu", "Linux on ARM", ""),
]
EDITOR_FILES = [("-setup.exe", "Installer"), (".dmg", "Disk image"), (".AppImage", "AppImage"), (".deb", ".deb for Debian and Ubuntu")]


def png_size(path):
    return struct.unpack(">II", path.read_bytes()[16:24])


def svg_size(path):
    """In CSS pixels, a little larger than on paper."""
    width, height = re.search(r'width="([\d.]+)pt" height="([\d.]+)pt"', path.read_text()[:500]).groups()
    return round(float(width) * 4 / 3), round(float(height) * 4 / 3)


def engraving(path, alt):
    width, height = svg_size(HERE / f"main/examples/{path}.svg")
    return f'<img src="examples/{path}.svg" width="{width}" height="{height}" loading="lazy" alt="{alt}">'


def pair(path, alt, more=""):
    """The coloured code of an example, and its engraving beside it, with more below that."""
    file = HERE / "main/examples" / path
    return f"""\
      <div class="pair">
        <pre tabindex="0"><code>{file.with_suffix(".html").read_text().rstrip()}</code></pre>
        <div class="sheet">{engraving(path, alt)}{more}</div>
      </div>"""


def typst_examples(docs):
    return f"""\
  <div class="example-wide">
    <h3>Music in a Typst document</h3>
    <p>The package engraves the music in an article, a worksheet or a book, right where it is written. It can also read a score from its file, or only one player’s part. <a href="{docs}/integration/typst.html">Typst package</a></p>
{pair("typst/document", "The document, typeset: a heading, a sentence, the scale engraved, and a remark")}
  </div>
  <div class="example-wide">
    <h3>Typst in a score</h3>
    <p>A block of Typst adds a preface, performance notes or a table, and functions of your own for the score’s text. Typst’s packages work too. <a href="{docs}/guide/typst-blocks.html">Typst in a score</a></p>
{pair("typst/score", "The score, typeset: a title, performance notes with a table, and two staves of music")}
  </div>"""


def cue_example(docs):
    horn = engraving("parts/cue-horn", "The horn’s part score: two bars of rest, then the oboe’s third bar in small notes, written for horn in F")
    return f"""\
  <div class="example-wide">
    <h3>Cues are references</h3>
    <p>A cue names the part it comes from, and Rastrum reads the notes from there each time. Change the oboe, and the horn’s cue changes with it, in small notes and already transposed. <a href="{docs}/guide/cues.html">Cues</a></p>
{pair("parts/cue", "The full score: the oboe plays four bars, and the horn enters in the last", horn)}
  </div>"""


def control_examples(docs):
    return f"""\
  <div class="example-wide">
    <h3>One object</h3>
    <p>Write any sign as a function to give it options. Every object can be scaled, moved, turned, colored or hidden, and many have more: a stem its length, a slur its height. Moving one leaves the rest in place. <a href="{docs}/guide/adjusting.html">Adjusting one object</a></p>
{pair("control/object", "Four bars: a dashed slur, small notes, a large accent, a long stem, a thick blue beam, an accidental in brackets and a red fermata")}
  </div>
  <div class="example-wide">
    <h3>Every object of a kind</h3>
    <p>A set rule changes a setting, and a show rule changes how a text looks: all tempo marks, one word wherever it stands, or only the second verse. The full score and each part can have rules of their own. <a href="{docs}/layout/rules.html">Set and show rules</a></p>
{pair("control/rules", "Four bars of a song: circled rehearsal marks, an italic tempo, thin staff lines, thick beams, pizz. in small capitals and the second verse in italics")}
  </div>"""


def examples(sketch):
    out = []
    for i, (name, title, text) in enumerate(EXAMPLES):
        folder = HERE / "main/examples"
        source = (folder / f"{name}.ras").read_bytes()
        code = base64.urlsafe_b64encode(source).decode().rstrip("=")
        out.append(f"""\
    <input type="radio" name="example" id="example-{name}"{" checked" if i == 0 else ""}>
    <label for="example-{name}">{title}</label>
    <div class="example">
      <p>{text}</p>
{pair(name, "The code beside it, engraved")}
      <p class="open"><a href="{sketch}/#code={code}">Change it in the playground</a></p>
    </div>""")
    return "\n".join(out)


def latest_release(file):
    if file:
        return json.loads(Path(file).read_text())
    request = urllib.request.Request(f"https://api.github.com/repos/{REPOSITORY}/releases/latest")
    if token := os.environ.get("GH_TOKEN"):
        request.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(request, timeout=30) as answer:
        return json.load(answer)


def release_version(release):
    return html.escape(release["tag_name"].removeprefix("v"))


def downloads(release, docs, sketch):
    version = release_version(release)
    urls = {asset["name"]: asset["browser_download_url"] for asset in release["assets"]}
    notes = html.escape(release["html_url"])

    def link(name, kind, what, label):
        size = next(a["size"] for a in release["assets"] if a["name"] == name) / 1e6
        return f'<a href="{html.escape(urls[name])}" data-kind="{kind}" data-what="{what}">{label}</a> <span class="note">{size:.0f} MB</span>'

    rows, has_editor = [], False
    for system, target, title, hint in SYSTEMS:
        editor = [
            link(name, "editor", "The desktop editor", label)
            for end, label in EDITOR_FILES
            if (name := f"rastrum-editor-{version}-{system}{end}") in urls
        ]
        names = [f"rastrum-{part}.{end}" for part in (f"cli-{version}-{system}", f"v{version}-{target}") for end in ("zip", "tar.gz")]
        cli = [link(name, "cli", "The rastrum command", "Command") for name in names if name in urls]
        if editor or cli:
            has_editor = has_editor or bool(editor)
            rows.append((system, title, hint, "<br>".join(editor), "<br>".join(cli)))

    if not rows:
        return f'  <p>The files of version {version} are on <a href="{notes}">its release page</a>.</p>'

    if has_editor:
        intro = f"Version {version}. The desktop editor needs nothing else, and can set up the <code>rastrum</code> command, the Typst package, fonts and your other editors. The installers are not signed yet, so your system warns about them: <a href=\"{docs}/getting-started/installation.html\">how to install</a>."
    else:
        intro = f"Version {version} has the <code>rastrum</code> command, with everything built in. The desktop editor, importing, MusicXML and MIDI export, and the notation in several of the main page’s examples come with the next release. Until then you can <a href=\"{docs}/getting-started/installation.html\">build them from the source</a>, or use the <a href=\"{sketch}\">playground</a>."
    head = "<th>System</th>" + ("<th>Desktop editor</th>" if has_editor else "") + "<th>Terminal</th>"
    body = "\n".join(
        f'      <tr data-system="{system}"><th scope="row">{title}' + (f' <span class="note">{hint}</span>' if hint else "") + "</th>"
        + (f"<td>{editor}</td>" if has_editor else "")
        + f"<td>{cli}</td></tr>"
        for system, title, hint, editor, cli in rows
    )
    package = next((name for name in urls if name.startswith("rastrum-typst-package-")), None)
    more = [f'<a href="{notes}">Release notes and all files</a>']
    if package:
        more.insert(0, f'<a href="{html.escape(urls[package])}">Typst package</a>')
    if "SHA256SUMS.txt" in urls:
        more.append(f'<a href="{html.escape(urls["SHA256SUMS.txt"])}">checksums</a>')
    return f"""\
  <p>{intro}</p>
  <div class="table"><table>
    <thead><tr>{head}</tr></thead>
    <tbody>
{body}
    </tbody>
  </table></div>
  <p>With Rust: <code>cargo install rastrum-cli</code>. Also: {", ".join(more)}.</p>"""


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("out", type=Path)
    options.add_argument("--release", help="a file with the release, as GitHub's API describes it")
    options.add_argument("--docs", default="https://docs.rastrum-engraver.org")
    options.add_argument("--sketch", default="https://sketch.rastrum-engraver.org")
    options = options.parse_args()
    out = options.out

    shutil.rmtree(out, ignore_errors=True)
    shutil.copytree(HERE / "main", out, ignore=shutil.ignore_patterns("*.html", "*.ras", "*.typ"))
    shutil.copytree(HERE / "shared", out / "shared")
    shutil.copytree(ROOT / "assets/logo", out / "logo", ignore=shutil.ignore_patterns("*.md"))
    for theme in ("light", "dark"):
        shutil.copy(ROOT / f"docs/images/desktop-editor-{theme}.png", out / "images")

    github = f"https://github.com/{REPOSITORY}"
    horn = png_size(out / "images/passacaglia-horn.png")
    editor = png_size(out / "images/desktop-editor-light.png")
    release = latest_release(options.release)
    values = {
        "version": release_version(release),
        "docs": options.docs,
        "sketch": options.sketch,
        "github": github,
        "forum": f"{github}/discussions",
        "discord": DISCORD,
        "horn-width": horn[0],
        "horn-height": horn[1],
        "editor-width": editor[0],
        "editor-height": editor[1],
        "examples": examples(options.sketch),
        "cue-example": cue_example(options.docs),
        "control-examples": control_examples(options.docs),
        "typst-examples": typst_examples(options.docs),
        "downloads": downloads(release, options.docs, options.sketch),
    }
    def fill(text):
        return re.sub(r"\{\{([\w-]+)\}\}", lambda m: str(values[m[1]]), text)

    # The parts that every page has, and the pages.
    for part in ("header", "footer"):
        values[part] = fill((HERE / f"main/{part}.html").read_text().rstrip())
    for page, file in (("index", "index.html"), ("404", "404.html"), ("download", "download/index.html")):
        (out / file).parent.mkdir(exist_ok=True)
        (out / file).write_text(fill((HERE / f"main/{page}.html").read_text()).replace(f'<a href="/{page}/">', f'<a href="/{page}/" aria-current="page">'))


if __name__ == "__main__":
    main()
