"""Tests for store_notes.py: python3 -m unittest discover -s scripts -p 'test_*.py'

Tests written by Claude.
"""

import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import store_notes as sn  # noqa: E402

CHANGELOG = """\
# Changelog

## 0.2.0

A small release,
on two lines.

- **Bold:** see [the book](https://example.com/a) and `code`,
  which goes on here.

  | Old | New |
  | --- | --- |
  | a | b |

### More

- Second.

## 0.1.0

- Older.
"""


class Notes(unittest.TestCase):
    def test_the_section_is_plain_text_with_a_link(self):
        self.assertEqual(
            sn.store_notes(CHANGELOG, "0.2.0"),
            "A small release, on two lines.\n"
            "• Bold: see the book and code, which goes on here.\n"
            "More\n"
            "• Second.\n"
            "Everything that changed: https://github.com/tuffinmuffin/raptaboard/releases/tag/v0.2.0",
        )

    def test_it_stops_at_a_whole_item_within_the_limit(self):
        items = "\n".join(f"- {n} " + "word " * 60 for n in range(20))
        notes = sn.store_notes(f"## 1.0.0\n\n{items}\n", "1.0.0")
        self.assertLessEqual(len(notes), sn.LIMIT)
        self.assertEqual([line[:3] for line in notes.splitlines()[:-1]], ["• 0", "• 1", "• 2", "• 3"])

    def test_one_block_longer_than_the_limit_is_cut(self):
        notes = sn.store_notes("## 1.0.0\n\n" + "word " * 900, "1.0.0")
        self.assertLessEqual(len(notes), sn.LIMIT)
        self.assertIn("word…\nEverything that changed: ", notes)

    def test_every_version_in_the_changelog_fits(self):
        changelog = (sn.ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
        versions = re.findall(r"^## (\d+\.\d+\.\d+)$", changelog, re.M)
        self.assertIn("0.8.1", versions)
        for version in versions:
            with self.subTest(version):
                notes = sn.store_notes(changelog, version)
                self.assertLessEqual(len(notes), sn.LIMIT)
                self.assertGreater(len(notes.splitlines()), 1)


class Submission(unittest.TestCase):
    def test_only_the_notes_change_in_every_language(self):
        submission = {
            "Id": "1",
            "Listings": {
                "en-us": {"BaseListing": {"Title": "Raptaboard", "ReleaseNotes": "old"}},
                "fr-fr": {"BaseListing": {"Title": "Raptaboard", "ReleaseNotes": None}},
            },
        }
        sn.put_in(submission, "new")
        self.assertEqual(
            submission,
            {
                "Id": "1",
                "Listings": {
                    "en-us": {"BaseListing": {"Title": "Raptaboard", "ReleaseNotes": "new"}},
                    "fr-fr": {"BaseListing": {"Title": "Raptaboard", "ReleaseNotes": "new"}},
                },
            },
        )

    def test_a_submission_without_a_listing_is_refused(self):
        for bad in ({}, {"Listings": {}}, {"Listings": {"en-us": {"BaseListing": None}}}):
            with self.subTest(bad), self.assertRaises(SystemExit):
                sn.put_in(bad, "new")


if __name__ == "__main__":
    unittest.main()
