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


def install_nightly(curl_body: str) -> str:
    """What the whole installer says when the release list is fetched by
    a stand-in `curl` running `curl_body`."""
    import os
    import tempfile
    with tempfile.TemporaryDirectory() as work:
        work = pathlib.Path(work)
        (work / "curl").write_text("#!/bin/sh\n" + curl_body + "\n")
        (work / "curl").chmod(0o755)
        env = dict(os.environ, PATH=f"{work}:/usr/bin:/bin", CORVID_VERSION="nightly",
                   CORVID_HOME=str(work / "home"), CORVID_NO_MODIFY_PROFILE="1")
        result = subprocess.run(["sh", str(INSTALL_SH)], env=env, capture_output=True, text=True)
        assert result.returncode != 0, result.stdout + result.stderr
        return result.stderr


class WhenTheListIsNotHad(unittest.TestCase):
    # The words a person can paste must survive the shell: they were once
    # in backquotes inside double quotes, ran as a command, and vanished.
    paste = "`CORVID_VERSION=latest`"

    def test_a_refused_request_is_said_to_be_refused(self):
        said = install_nightly("exit 22")
        self.assertIn("GitHub's API did not answer", said)
        self.assertIn("curl exited 22", said)
        self.assertIn(self.paste, said)
        self.assertNotIn("no nightly release", said)

    def test_a_list_with_no_nightly_says_so(self):
        listed = json.dumps([release("v0.0.1", "2026-11-29T01:00:00Z")])
        said = install_nightly("printf '%s' '" + listed + "'")
        self.assertIn("no nightly release is among the newest 30", said)
        self.assertIn(self.paste, said)


if __name__ == "__main__":
    unittest.main()
