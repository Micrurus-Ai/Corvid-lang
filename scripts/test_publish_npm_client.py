"""The TypeScript client is published to npm by a release, and by nothing else.

These tests hold the version and dist-tag a release tag gives, the checks
on package.json, the loud skip without NPM_TOKEN, and the shape of the
`npm-client` job in release.yml: after a stable or beta release is
published, never for a nightly, with npm's provenance.
"""

import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publish_npm_client as publish  # noqa: E402

RELEASE = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "release.yml"
NAMED = {
    "name": "@corvid-lang/client",
    "repository": {"type": "git", "url": "git+https://github.com/Micrurus-Ai/Corvid-lang.git", "directory": "sdk/typescript/client"},
}


class TheVersionIsTheReleases(unittest.TestCase):
    def test_a_stable_release_is_the_latest(self):
        self.assertEqual(publish.version_and_dist_tag("v0.2.7"), ("0.2.7", "latest"))

    def test_a_beta_does_not_move_latest(self):
        self.assertEqual(publish.version_and_dist_tag("v0.2.7-beta.3"), ("0.2.7-beta.3", "beta"))

    def test_a_nightly_or_other_name_is_refused(self):
        for tag in ["nightly-2026-12-24-abc1234", "v0.2", "v01.2.3", "0.2.7", "v0.2.7-rc.1", "v0.2.7-beta"]:
            with self.subTest(tag=tag), self.assertRaises(publish.Refused):
                publish.version_and_dist_tag(tag)


class ThePackageNamesItself(unittest.TestCase):
    def test_a_package_naming_this_repository_passes(self):
        publish.check_package(NAMED)

    def test_a_package_without_its_repository_is_told_the_line_to_add(self):
        with self.assertRaises(publish.Refused) as refused:
            publish.check_package({"name": "@corvid-lang/client"})
        self.assertIn('"directory": "sdk/typescript/client"', str(refused.exception))

    def test_a_package_with_no_name_or_a_private_package_is_refused(self):
        for package in [{k: v for k, v in NAMED.items() if k != "name"}, dict(NAMED, private=True)]:
            with self.subTest(package=package), self.assertRaises(publish.Refused):
                publish.check_package(package)


class WithoutTheTokenNothingIsPublished(unittest.TestCase):
    def run_without_token(self, package):
        with tempfile.TemporaryDirectory() as dir:
            Path(dir, "package.json").write_text(json.dumps(package), encoding="utf-8")
            summary = Path(dir, "summary.md")
            env = {k: v for k, v in os.environ.items() if k != "NODE_AUTH_TOKEN"}
            env["GITHUB_STEP_SUMMARY"] = str(summary)
            out = io.StringIO()
            with mock.patch.object(publish, "PACKAGE", Path(dir)), mock.patch.dict(os.environ, env, clear=True), \
                    mock.patch.object(publish.subprocess, "run", side_effect=AssertionError("nothing is run")), redirect_stdout(out):
                publish.main("v0.2.7")
            return out.getvalue(), summary.read_text(encoding="utf-8"), json.loads(Path(dir, "package.json").read_text())

    def test_the_skip_is_a_warning_on_the_run_and_in_its_summary(self):
        printed, summary, package = self.run_without_token(NAMED)
        self.assertIn("::warning title=The TypeScript client was not published::", printed)
        self.assertIn("NPM_TOKEN is not set", summary)
        self.assertNotIn("version", package, "package.json is left as it is")

    def test_the_skip_also_names_what_would_stop_the_publish(self):
        printed, _, _ = self.run_without_token({"name": "@corvid-lang/client"})
        self.assertIn("Before then:", printed)
        self.assertIn('"repository"', printed)


class TheNameIsThePackages(unittest.TestCase):
    """The name is read from package.json, so a rename needs no change here."""

    def test_the_script_writes_in_no_package_name(self):
        self.assertNotIn("@corvid", Path(publish.__file__).read_text(encoding="utf-8"))

    def test_the_published_check_asks_npm_for_the_packages_own_name(self):
        seen = []
        def run(command, **_):
            seen.append(command)
            return mock.Mock(returncode=0, stdout="0.2.7\n")
        with mock.patch.object(publish.subprocess, "run", side_effect=run):
            self.assertTrue(publish.published("@corvid-lang/client", "0.2.7"))
        self.assertEqual(seen, [["npm", "view", "@corvid-lang/client@0.2.7", "version"]])


class TheJobRunsOnlyForARelease(unittest.TestCase):
    def setUp(self):
        workflow = yaml.safe_load(RELEASE.read_text(encoding="utf-8"))
        self.jobs = workflow["jobs"]
        self.job = self.jobs["npm-client"]

    def test_it_runs_only_after_a_stable_or_beta_release_is_published(self):
        self.assertEqual(self.job["needs"], ["prepare", "publish"])
        condition = self.job["if"]
        self.assertIn("needs.publish.result == 'success'", condition)
        self.assertIn("needs.prepare.outputs.channel != 'nightly'", condition)
        self.assertIn("startsWith(github.ref, 'refs/tags/v')", condition)

    def test_it_publishes_with_provenance_and_no_more_permission_than_that(self):
        self.assertEqual(self.job["permissions"], {"contents": "read", "id-token": "write"})
        publish_step = next(step for step in self.job["steps"] if "publish_npm_client.py" in step.get("run", ""))
        self.assertEqual(publish_step["env"]["NODE_AUTH_TOKEN"], "${{ secrets.NPM_TOKEN }}")
        self.assertIn("${{ needs.prepare.outputs.release_tag }}", publish_step["env"]["RELEASE_TAG"])
        self.assertIn("--provenance", Path(publish.__file__).read_text(encoding="utf-8"))
        setup = next(step for step in self.job["steps"] if step.get("uses", "").startswith("actions/setup-node"))
        self.assertEqual(setup["with"]["registry-url"], "https://registry.npmjs.org")

    def test_no_other_job_holds_the_npm_token(self):
        others = [name for name, job in self.jobs.items() if name != "npm-client" and "NPM_TOKEN" in str(job)]
        self.assertEqual(others, [])


if __name__ == "__main__":
    unittest.main()
