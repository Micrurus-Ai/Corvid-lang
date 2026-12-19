"""corvid-lang.org's docs follow releases, never main.

A stable tag, once published, sends the website a repository dispatch
naming that tag, and nothing else does: not a nightly, not a beta, not a
release that failed to publish. These tests hold that shape of the
`site-docs` job in release.yml.
"""

import unittest
from pathlib import Path

import yaml

RELEASE = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "release.yml"


class SiteDocsFollowReleases(unittest.TestCase):
    def setUp(self):
        self.jobs = yaml.safe_load(RELEASE.read_text(encoding="utf-8"))["jobs"]
        self.job = self.jobs["site-docs"]

    def test_it_runs_only_after_a_stable_release_is_published(self):
        self.assertEqual(self.job["needs"], ["prepare", "publish"])
        condition = self.job["if"]
        self.assertIn("needs.publish.result == 'success'", condition)
        self.assertIn("needs.prepare.outputs.channel == 'stable'", condition)

    def test_it_sends_the_dispatch_the_website_listens_for_with_the_tag(self):
        script = self.job["steps"][0]["run"]
        self.assertIn("repos/Micrurus-Ai/corvid-website/dispatches", script)
        self.assertIn("event_type=corvid-lang-docs-changed", script)
        self.assertIn('client_payload[ref]=$RELEASE_TAG', script)
        env = self.job["steps"][0]["env"]
        self.assertEqual(env["RELEASE_TAG"], "${{ needs.prepare.outputs.release_tag }}")

    def test_a_missing_token_fails_loudly_and_the_job_holds_no_repository_permission(self):
        self.assertEqual(self.job["permissions"], {})
        script = self.job["steps"][0]["run"]
        self.assertIn('if [ -z "$GH_TOKEN" ]', script)
        self.assertIn("exit 1", script)

    def test_no_other_job_tells_the_website(self):
        others = [name for name, job in self.jobs.items() if name != "site-docs" and "corvid-website" in str(job)]
        self.assertEqual(others, [])


if __name__ == "__main__":
    unittest.main()
