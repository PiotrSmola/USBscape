"""Collect the licences of everything that ends up inside the program.

    python3 packaging/licences.py TARGET FILE

Every package needs them: MIT, BSD and Apache ask for their text to travel with
the program. Equal texts are written once, with all crates they belong to.
"""
import collections, json, pathlib, re, subprocess, sys

target, out = sys.argv[1:]
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]))
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}

# Only what is linked in: tools for tests and builds stay with the developer.
todo = [p for p in meta["workspace_members"] if packages[p]["name"] in ("usbscape", "usbscape-cli")]
assert todo, "the workspace has no program"
used = set()
while todo:
    one = todo.pop()
    if one not in used:
        used.add(one)
        todo += [d["pkg"] for d in nodes[one]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
used = sorted((packages[i] for i in used if packages[i]["source"]), key=lambda p: p["name"])

names = re.compile(r"(licen[cs]e|copying|notice|copyright|unlicense|ofl|ufl)", re.I)
texts = collections.defaultdict(list)
lines = []
for p in used:
    crate = f'{p["name"]} {p["version"]}'
    lines.append(f'{crate}: {p["license"] or "see below"}. {p["repository"] or ""}'.rstrip())
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in [*folder.glob("*"), *folder.glob("fonts/*")]
             if f.is_file() and names.search(f.name) and f.suffix.lower() not in (".rs", ".ttf")]
    # With a choice of licences the short one is enough.
    choice = p["license"] and " AND " not in p["license"]
    short = [f for f in files if "mit" in f.name.lower()]
    for f in short if choice and short else files:
        text = f.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
        # Some files only point at another one.
        if len(text) > 200 and crate not in texts[text]:
            texts[text].append(crate)

found = {c for crates in texts.values() for c in crates}
for p in used:
    crate, licence = f'{p["name"]} {p["version"]}', p["license"] or ""
    # The others ask for nothing in a compiled program, or fall under the choice
    # of licences explained at the top.
    if crate in found or "Apache-2.0" in licence or licence in ("BSL-1.0", "CC0-1.0"):
        continue
    assert licence == "MIT", f"{crate}: {licence} without a text"
    who = ", ".join(re.sub(r" *<.*?>", "", a) for a in p["authors"]) or f'the authors of {p["name"]}'
    texts[f"Copyright (c) {who}\n\n{MIT}"].append(crate)

rule = "\n\n" + "=" * 78 + "\n"
with open(out, "w", encoding="utf-8", newline="\n") as f:
    f.write("USBscape is free software under the GNU General Public License, version 3.\n"
            "It contains the work of others, under the licences below. Thank you.\n\n"
            "Where a part offers a choice of licences and brings no text of its own, it is\n"
            "used under the Apache License 2.0, printed below.\n\n"
            "The Inter font: SIL Open Font License 1.1. https://github.com/rsms/inter\n")
    f.write("\n".join(lines))
    ofl = pathlib.Path(__file__).parent.parent / "app/assets/OFL.txt"
    f.write(f"{rule}Inter\n\n{ofl.read_text('utf-8').strip()}")
    for text, crates in sorted(texts.items(), key=lambda t: t[1][0]):
        if crates:
            f.write(f"{rule}{', '.join(crates)}\n\n{text}")
    f.write("\n")
print(f"{out}: {len(used)} crates, {sum(map(bool, texts.values()))} texts")
assert any("Apache License" in t for t in texts), "the Apache licence is missing"
