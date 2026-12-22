"""A scheduled release build that fails says so in an issue.

The `report` job of release.yml opens one issue when a scheduled build
fails, comments on it while the build keeps failing, and closes it when a
build publishes again. These tests run the job's own script, with a
stand-in for `gh` that records what it was asked, for the days the
nightly has had.
"""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

RELEASE = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "release.yml"
TITLE = "The nightly release build is failing"

GH = """#!/bin/sh
printf '%s %s %s\n' "$1" "$2" "$3" >> "$GH_LOG"
case "$1 $2" in
  "issue list") [ -n "$OPEN_ISSUE" ] && echo "$OPEN_ISSUE" ;;
esac
exit 0
"""


class FailingNightlyIssue(unittest.TestCase):
    def setUp(self):
        job = yaml.safe_load(RELEASE.read_text(encoding="utf-8"))["jobs"]["report"]
        self.step = job["steps"][0]
        self.condition = job["if"]

    def report(self, results, fresh, published, open_issue=""):
        """What the job asks of `gh` on a day whose jobs ended `results`."""
        with tempfile.TemporaryDirectory() as work:
            work = Path(work)
            (work / "gh").write_text(GH)
            (work / "gh").chmod(0o755)
            log = work / "gh.log"
            log.write_text("")
            env = dict(os.environ, PATH=f"{work}{os.pathsep}{os.environ['PATH']}", GH_LOG=str(log),
                       OPEN_ISSUE=open_issue, GH_TOKEN="unused", REPO="owner/repo",
                       RUN_URL="https://github.com/owner/repo/actions/runs/42", COMMIT="19d34c3200000",
                       RESULTS=results, FRESH=fresh, PUBLISHED=published, TITLE=self.step["env"]["TITLE"])
            subprocess.run(["bash", "-c", self.step["run"]], env=env, check=True)
            return [line.split(" --")[0].strip() for line in log.read_text().splitlines() if not line.startswith("issue list")]

    def test_it_runs_after_every_scheduled_build_whatever_its_jobs_did(self):
        self.assertIn("always()", self.condition)
        self.assertIn("github.event_name == 'schedule'", self.condition)
        self.assertEqual(self.step["env"]["TITLE"], TITLE)

    def test_a_build_that_failed_opens_the_issue(self):
        self.assertEqual(self.report("success failure skipped skipped", "true", "false"), ["issue create"])

    def test_a_build_that_published_nothing_opens_the_issue_though_no_job_failed(self):
        # 2026-12-17: a macOS leg was never given a runner, nothing was
        # published, and the results the job was handed held no failure.
        self.assertEqual(self.report("success success skipped skipped", "true", "false"), ["issue create"])

    def test_a_failing_build_comments_on_the_open_issue(self):
        self.assertEqual(self.report("success cancelled skipped skipped", "true", "false", open_issue="582"), ["issue comment 582"])

    def test_a_build_that_published_closes_the_open_issue(self):
        self.assertEqual(self.report("success success success success", "true", "true", open_issue="582"), ["issue close 582"])

    def test_a_day_main_did_not_move_says_nothing(self):
        self.assertEqual(self.report("success skipped skipped skipped", "false", "false"), [])
        self.assertEqual(self.report("success skipped skipped skipped", "false", "false", open_issue="582"), [])

    def test_a_build_that_could_not_decide_what_to_build_opens_the_issue(self):
        self.assertEqual(self.report("failure skipped skipped skipped", "", "false"), ["issue create"])


if __name__ == "__main__":
    unittest.main()
