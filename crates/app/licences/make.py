#!/usr/bin/env python3
"""Writes ../assets/licences.json: every crate that ends up in Freshcoat with the text of its licence, from cargo metadata.
Run it after a dependency changed:  python3 crates/app/licences/make.py

Some crates are published without their licence text. For those the text is the MIT one with the crate's authors, and says so,
or the Apache one, which is the same for everybody."""
import json
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FONTS = ROOT / "crates/ui/assets/fonts"
STARTS = ("LICEN", "COPYING", "NOTICE", "UNLICENSE")
BEZEL = (HERE / "bezel.txt").read_text()
MIT = BEZEL.split("\n\n", 2)[2].strip()
REST = """The fonts, the icons, some functions in the shaders and the crates linked in stay under their own licences. They are the
other entries of this list. THIRD_PARTY_NOTICES.md in the source says where each of them lies."""


def metadata():
    command = ["cargo", "metadata", "--format-version", "1", "--offline", "--filter-platform", "aarch64-apple-darwin"]
    return json.loads(subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True, text=True).stdout)


def shipped(meta):
    """What is linked in: no build tools and nothing only tests and the lab use, which metadata can't tell apart."""
    command = ["cargo", "tree", "--offline", "-p", "freshcoat", "-e", "normal", "--target", "aarch64-apple-darwin", "--prefix", "none", "-f", "{p}"]
    tree = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True, text=True).stdout
    names = {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    found = [package for package in meta["packages"] if package["source"] and (package["name"], "v" + package["version"]) in names]
    return sorted(found, key=lambda package: (package["name"], package["version"]))


def choice(expression):
    """The licence Freshcoat uses a crate under, when there is one to choose."""
    if " AND " in expression:
        return expression
    names = [name.strip(" ()") for name in re.split(r" OR |/", expression)]
    return next((name for name in ("MIT", "Apache-2.0", "Zlib") if name in names), names[0])


def text_of(package, licence, apache):
    folder = Path(package["manifest_path"]).parent
    files = sorted(file for file in folder.iterdir() if file.is_file() and file.name.upper().startswith(STARTS))
    notices = [file for file in files if file.name.upper().startswith("NOTICE")]
    texts = [file for file in files if file not in notices]
    if len(texts) > 1 and " AND " not in licence:
        word = licence.split("-")[0].upper()
        texts = [file for file in texts if word in file.name.upper()] or texts
    if texts:
        return "\n\n".join(file.read_text(errors="replace").strip() for file in texts + notices)
    if licence == "Apache-2.0":
        return apache
    if licence == "MIT" and package["name"].startswith("bezel-") and "gpui" not in package["name"]:
        return BEZEL
    if licence == "MIT":
        people = ", ".join(re.sub(r"\s*<.*?>", "", name) for name in package["authors"])
        if not people:
            return f"This crate is published without a licence file and names no authors. This is the standard text.\n\nMIT License\n\n{MIT}"
        remark = "This crate is published without a licence file. This is the standard text, with the names its package gives."
        return f"{remark}\n\nMIT License\n\nCopyright (c) {people}\n\n{MIT}"
    raise SystemExit(f"{package['name']} has no text for {licence}")


def main():
    meta = metadata()
    packages = shipped(meta)
    own = next(package for package in meta["packages"] if package["name"] == "freshcoat")
    gpui = next(package for package in packages if package["name"] == "bezel-gpui")
    apache = (Path(gpui["manifest_path"]).parent / "LICENSE-APACHE").read_text().strip()
    texts, rows = [], []

    def add(name, detail, licence, text, main=False):
        text = "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip().splitlines())
        if text not in texts:
            texts.append(text)
        rows.append({"name": name, "detail": detail, "licence": licence, "text": texts.index(text), "main": main})

    gpl = (ROOT / "LICENSE").read_text()
    notice = gpl[gpl.index("    This program is free software:"):gpl.index("    You should have received a copy")]
    notice = "\n".join(line.strip() for line in notice.strip().splitlines())
    head = f"Freshcoat\nCopyright (C) 2026 gavg0\n\n{notice}\n\nThe source: {own['repository']}\n\n{REST}"
    add("Freshcoat", "The app itself", own["license"], f"{head}\n\n\n{gpl.strip(chr(10))}", True)
    add("bezel", "The controls underneath", "MIT", BEZEL, True)
    changed = "Freshcoat uses bezel-gpui, a modified version of gpui by Zed Industries.\nhttps://github.com/zed-industries/zed\n\n"
    add("gpui", "Draws the window", "Apache-2.0", changed + apache, True)
    add("Lucide", "The icons", "ISC", (HERE / "lucide.txt").read_text(), True)
    add("Anybody", "The large type", "OFL-1.1", (FONTS / "OFL-Anybody.txt").read_text(), True)
    add("IBM Plex", "The small type", "OFL-1.1", (FONTS / "OFL-IBMPlex.txt").read_text(), True)
    add("Hash without Sine", "Grain and noise, by David Hoskins", "MIT", (HERE / "hoskins.txt").read_text(), True)
    add("Inigo Quilez' articles", "Two functions in the shapes", "MIT", (HERE / "quilez.txt").read_text(), True)
    for part in (ROOT / "live/NOTICE.md").read_text().split("\n## ")[1:]:
        name, text = part.split("\n", 1)
        add(name.strip(), "Moving pictures on the lock screen", "MIT", text.split("```text\n")[1].split("\n```")[0], True)
    for package in packages:
        if package["name"] == "bezel":
            continue
        licence = choice(package["license"] or "")
        text = text_of(package, licence, apache)
        if "MPL" in licence:
            text = f"The source of {package['name']} {package['version']}: {package['repository']}\n\n{text}"
        add(package["name"], package["version"], licence, text)
    out = HERE.parent / "assets/licences.json"
    out.write_text(json.dumps({"texts": texts, "rows": rows}, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(f"{len(rows)} entries, {len(texts)} texts, {out.stat().st_size // 1024} KB in {out.relative_to(ROOT)}")


main()
