"""`CORVID_VERSION=nightly` installs the newest nightly by publish time.

GitHub lists releases by tag name, so on a day with several nightlies the
first one listed is the alphabetically last commit hash, not the newest
(found by the Linux first-hour audit on 2026-11-29: `nightly` installed the
day's oldest build). This runs the installer's own selection, the part of
install.sh between its `newest-nightly` markers, on a release list shaped
like GitHub's.
"""

import json
import pathlib
import subprocess
import unittest

INSTALL_SH = pathlib.Path(__file__).with_name("install.sh")


def selection_script() -> str:
    text = INSTALL_SH.read_text(encoding="utf-8")
    start = text.index("# BEGIN newest-nightly")
    end = text.index("# END newest-nightly")
    return text[start:end] + '\nprintf "%s" "$nightly_tag"\n'


def newest(releases: list) -> str:
    # Pretty-printed as GitHub sends it: one field per line, assets nested.
    api_body = json.dumps(releases, indent=2)
    result = subprocess.run(
        ["sh", "-c", selection_script()],
        env={"api_body": api_body, "PATH": "/usr/bin:/bin"},
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout


def release(tag: str, published: str) -> dict:
    asset = {"name": "corvid.tar.gz", "created_at": "2026-12-31T00:00:00Z", "updated_at": "2026-12-31T00:00:00Z"}
    return {"tag_name": tag, "prerelease": True, "created_at": published, "published_at": published, "assets": [asset]}


class NewestNightly(unittest.TestCase):
    def test_the_newest_of_one_days_nightlies_wins_over_tag_order(self):
        # GitHub's order: by tag name, newest-looking hash first.
        listed = [
            release("nightly-2026-11-29-eda7782", "2026-11-29T11:11:22Z"),
            release("nightly-2026-11-29-a814d39", "2026-11-29T16:50:03Z"),
            release("nightly-2026-11-29-9d7d4ec", "2026-11-29T19:15:55Z"),
            release("v0.0.1", "2026-12-01T00:00:00Z"),
        ]
        self.assertEqual(newest(listed), "nightly-2026-11-29-9d7d4ec")

    def test_a_later_day_wins(self):
        listed = [release("nightly-2026-11-28-ffffff1", "2026-11-28T23:00:00Z"), release("nightly-2026-11-29-0000001", "2026-11-29T01:00:00Z")]
        self.assertEqual(newest(listed), "nightly-2026-11-29-0000001")

    def test_no_nightly_gives_nothing(self):
        self.assertEqual(newest([release("v0.0.1", "2026-11-29T01:00:00Z")]), "")


if __name__ == "__main__":
    unittest.main()
