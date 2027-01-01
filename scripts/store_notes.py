#!/usr/bin/env python3
"""The Microsoft Store's "What's new" for a version: its CHANGELOG.md section
as plain text, as much as the Store allows, and a link to the rest. The Store
workflow runs it with the draft submission's JSON, to put the text in there.

    python scripts/store_notes.py v0.8.1                    # print it
    python scripts/store_notes.py v0.8.1 submission.json    # write it into a submission
"""

import json
import re
import sys
from pathlib import Path

from release_notes import ROOT, section

# The Store's limit for "What's new in this version".
LIMIT = 1500
RELEASE = "https://github.com/tuffinmuffin/raptaboard/releases/tag/v{v}"


def plain(text: str) -> str:
    """One paragraph without its Markdown: links, bold and code marks."""
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = text.replace("**", "").replace("`", "")
    return re.sub(r"\s+", " ", text).strip()


def blocks(markdown: str) -> list[str]:
    """The section's paragraphs, headings and list items, in order. Tables are left out."""
    found: list[str] = []
    open_block = False
    for line in markdown.splitlines():
        text = line.strip()
        if not text or text.startswith("|"):
            open_block = False
        elif text.startswith("#"):
            found.append(text.lstrip("# "))
            open_block = False
        elif text.startswith(("- ", "* ")):
            found.append("• " + text[2:])
            open_block = True
        elif open_block:
            found[-1] += " " + text
        else:
            found.append(text)
            open_block = True
    return [plain(block) for block in found]


def store_notes(changelog: str, version: str) -> str:
    """Whole paragraphs and items from the start, up to the Store's limit."""
    end = "Everything that changed: " + RELEASE.format(v=version)
    room = LIMIT - len(end) - 1
    notes = ""
    for block in blocks(section(changelog, version)):
        if len(notes) + len(block) + 1 > room:
            if not notes:
                notes = block[: room - 2].rsplit(" ", 1)[0] + "…\n"
            break
        notes += block + "\n"
    return notes + end


def put_in(submission: dict, notes: str) -> None:
    """Sets the notes in each language of a submission, as `msstore submission get` gives it."""
    listings = submission.get("Listings")
    if not listings:
        sys.exit("The submission has no listings, so it isn't a copy of the published one")
    for language, listing in listings.items():
        if not listing.get("BaseListing"):
            sys.exit(f"The submission's listing for {language} is empty")
        listing["BaseListing"]["ReleaseNotes"] = notes


def main() -> None:
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    notes = store_notes(changelog, sys.argv[1].removeprefix("v"))
    print(notes)
    if len(sys.argv) == 3:
        path = Path(sys.argv[2])
        submission = json.loads(path.read_text(encoding="utf-8-sig"))
        put_in(submission, notes)
        path.write_text(json.dumps(submission, indent=2), encoding="utf-8")


if __name__ == "__main__":
    main()
