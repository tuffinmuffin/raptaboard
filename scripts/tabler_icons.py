#!/usr/bin/env python3
"""Pack Tabler Icons (https://tabler.io/icons, MIT) for raptaboard.

Downloads the @tabler/icons package from npm (or reads a .tgz already
downloaded) and writes media/tabler/:

- tabler-icons.zlib: every icon, outline and filled, one per line as
  `style<TAB>name<TAB>words<TAB>svg body`, compressed with zlib. `words` are
  the icon's category and Tabler's tags, for searching. The body is the
  SVG's shapes without the <svg> element (and without Tabler's invisible
  24 by 24 box); raptaboard puts the <svg> back (`crates/app/src/tabler.rs`).
- LICENSE: Tabler's license, shown in the About window.
- VERSION: the package version packed.

    python3 scripts/tabler_icons.py            # the newest version
    python3 scripts/tabler_icons.py 3.60.0     # a given version
    python3 scripts/tabler_icons.py icons.tgz  # a package already downloaded

Written by Claude.
"""

import io
import json
import pathlib
import re
import sys
import tarfile
import urllib.request
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "media" / "tabler"
REGISTRY = "https://registry.npmjs.org/@tabler/icons"


def package_bytes(arg):
    """The package's .tgz bytes: from a file, or npm (a version or latest)."""
    if arg and arg.endswith(".tgz"):
        return pathlib.Path(arg).read_bytes()
    version = arg or "latest"
    with urllib.request.urlopen(f"{REGISTRY}/{version}") as r:
        info = json.load(r)
    with urllib.request.urlopen(info["dist"]["tarball"]) as r:
        return r.read()


def body_of(svg):
    """An icon SVG's shapes, on one line, without the <svg> element and
    Tabler's invisible box."""
    body = re.sub(r"<svg[^>]*>", "", svg, flags=re.S).replace("</svg>", "")
    body = re.sub(r'<path stroke="none" d="M0 0h24v24H0z" fill="none"\s*/>', "", body)
    return re.sub(r"\s+", " ", body).strip()


def main():
    data = package_bytes(sys.argv[1] if len(sys.argv) > 1 else None)
    tar = tarfile.open(fileobj=io.BytesIO(data))
    read = lambda name: tar.extractfile(f"package/{name}").read().decode()
    meta = json.loads(read("icons.json"))
    version = json.loads(read("package.json"))["version"]
    lines = []
    for member in sorted(tar.getnames()):
        m = re.fullmatch(r"package/icons/(outline|filled)/([a-z0-9-]+)\.svg", member)
        if not m:
            continue
        style, name = m.groups()
        info = meta.get(name, {})
        words = " ".join([info.get("category", "")] + [str(t) for t in info.get("tags", [])])
        words = re.sub(r"\s+", " ", words.replace("\t", " ")).strip().lower()
        lines.append(f"{style}\t{name}\t{words}\t{body_of(read(member[len('package/'):]))}")
    OUT.mkdir(parents=True, exist_ok=True)
    packed = zlib.compress("\n".join(lines).encode(), 9)
    (OUT / "tabler-icons.zlib").write_bytes(packed)
    (OUT / "LICENSE").write_text(read("LICENSE"))
    (OUT / "VERSION").write_text(version + "\n")
    print(f"Tabler Icons {version}: {len(lines)} icons, {len(packed) // 1024} KB")


if __name__ == "__main__":
    main()
