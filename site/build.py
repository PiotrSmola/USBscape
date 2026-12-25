"""Writes index.html from src/page.html and both changelogs.

    python3 site/build.py

[[Polski||English]] becomes a pair of texts, one of which the page shows.
Run it after every new version. The sizes come from the packages in setup/.
"""
import html, pathlib, re

here = pathlib.Path(__file__).parent
root = here.parent
repo = "https://github.com/PiotrSmola/ProjektBezNazwy2"
version = re.search(r'^version = "(.*)"', (root / "Cargo.toml").read_text(), re.M)[1]
files = {
    "exe": f"USBscape-Setup-{version}-x64.exe",
    "zip": f"USBscape-{version}-portable-x64.zip",
    "deb": f"USBscape-{version}-linux-amd64.deb",
    "rpm": f"USBscape-{version}-linux-x86_64.rpm",
    "tar": f"USBscape-{version}-linux-x64.tar.gz",
    "pkg": f"USBscape-{version}-macOS.pkg",
    "mac": f"USBscape-{version}-macOS.zip",
}
# Pictures for versions that changed what one sees: a name in media/ and a caption
# in both languages.
PICTURES = {
    "0.6.0": ("panel", "Panel przy ikonie na pulpicie Xfce", "The panel at the icon on an Xfce desktop"),
    "0.5.0": ("health", "Stan dysku w obudowie USB", "Condition of a disk in a USB case"),
    "0.4.0": ("gear", "Test klawiatury", "Keyboard test"),
    "0.3.0": ("tour", "Samouczek przy pierwszym uruchomieniu", "The tour on the first start"),
}


def tie(s):
    """Polish does not leave a one-letter word at the end of a line."""
    return re.sub(r"(?<![\w&;<])([aiouwzAIOUWZ]) (?=\S)", "\\1\u00a0", s)


def inline(s):
    s = html.escape(s, quote=False)
    s = re.sub(r"`(.+?)`", r"<code>\1</code>", s)
    return re.sub(r"\[(.+?)\]\((.+?)\)", r"\1", s)


def changes(name):
    """A changelog as a list of (version, date, [(title or None, text)])."""
    found = []
    for line in (root / name).read_text().splitlines():
        if m := re.match(r"## (\S+) \((.+)\)", line):
            found.append((*m.groups(), []))
        elif found and line.startswith("**"):
            found[-1][2].append((line.strip("*"), []))
        elif found and line.startswith("- "):
            found[-1][2][-1][1].append(inline(line[2:]))
        elif found and line.strip():
            found[-1][2].append((None, [inline(line)]))
    return found


def body(parts):
    out = []
    for title, items in parts:
        if title is None:
            out.append(f"<p>{items[0]}</p>")
        else:
            out.append(f"<h3>{title}</h3><ul>" + "".join(f"<li>{i}</li>" for i in items) + "</ul>")
    return "".join(out)


def day(date, words):
    y, m, d = map(int, date.split("-"))
    return words(y, m - 1, d)


PL = "stycznia lutego marca kwietnia maja czerwca lipca sierpnia września października listopada grudnia".split()
EN = "January February March April May June July August September October November December".split()

pl, en = changes("CHANGELOG.pl.md"), changes("CHANGELOG.md")
assert [v[:2] for v in pl] == [v[:2] for v in en], "the two changelogs differ"
assert pl[0][0] == version, "the newest version is not in the changelog"
rows = []
for i, (a, b) in enumerate(zip(pl, en)):
    kind = "big" if a[0].endswith(".0") else "small"
    when = f'<time datetime="{a[1]}">[[{day(a[1], lambda y, m, d: f"{d} {PL[m]} {y}")}||{day(b[1], lambda y, m, d: f"{d} {EN[m]} {y}")}]]</time>'
    picture = {"pl": "", "en": ""}
    if a[0] in PICTURES:
        name, *captions = PICTURES[a[0]]
        for lang, say in zip(picture, captions):
            picture[lang] = f'<figure><img src="media/{name}-{lang}.webp" width="1600" height="1000" loading="lazy" alt=""><figcaption>{say}</figcaption></figure>'
    rows.append(
        f'<details class="{kind}" id="v{a[0].replace(".", "-")}"{" open" if i < 2 else ""}><summary><b>{a[0]}</b> {when}</summary>'
        f'<div><div lang="pl">{tie(body(a[2]))}{picture["pl"]}</div><div lang="en">{body(b[2])}{picture["en"]}</div></div></details>'
    )

page = (here / "src/page.html").read_text()
page = page.replace("{versions}", "\n".join(rows)).replace("{version}", version).replace("{repo}", repo)
old = (here / "index.html").read_text() if (here / "index.html").exists() else ""
for key, name in files.items():
    page = page.replace("{" + key + "}", f"{repo}/releases/download/v{version}/{name}")
    if "{" + key + ".size}" in page:
        size = f"{(root / 'setup' / name).stat().st_size / 1e6:.1f} MB"
        page = page.replace("{" + key + ".size}", size)
# Attributes cannot hold two languages. The script puts the right one in.
page = re.sub(r'([\w-]+)="\[\[(.*?)\|\|(.*?)\]\]"', r'\1="\2" data-pl-\1="\2" data-en-\1="\3"', page)
page = re.sub(
    r"\[\[(.*?)\|\|(.*?)\]\]",
    lambda m: f'<span lang="pl">{tie(m[1])}</span><span lang="en">{m[2]}</span>',
    page, flags=re.S,
)
page = re.sub(r'(<span lang="pl">)(\d+)\.(\d) MB', r"\1\2,\3 MB", page)
assert "[[" not in page and "||" not in page
(here / "index.html").write_text(page)
print("index.html", len(page) // 1024, "KB,", version)
