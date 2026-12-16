"""Tests of how the playground is published.

    python scripts/test_playground_publishing.py

Publishing puts something on the public internet, so the workflow that
does it is held to a few rules: only a person starts it, it publishes what
it checked, and it goes to the address the owner chose and nowhere else.
"""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = (ROOT / ".github/workflows/publish-playground.yml").read_text(encoding="utf-8")
ADDRESS = "demo.corvid-lang.org"
BUILD = WORKFLOW.split("\n  build:", 1)[1].split("\n  deploy:", 1)[0]
DEPLOY = WORKFLOW.split("\n  deploy:", 1)[1]


class Publishing(unittest.TestCase):
    def test_a_merge_to_main_or_a_person_starts_it_and_nothing_else(self):
        triggers = WORKFLOW.split("\non:", 1)[1].split("\npermissions:", 1)[0]
        self.assertIn("workflow_dispatch:", triggers)
        # A push publishes only from main, and only when the playground changed.
        self.assertIn("push:\n    branches: [main]\n    paths:", triggers)
        for part in ("web/playground/**", "crates/corvid-browser/**", "crates/corvid-tour-catalog/**"):
            self.assertIn(part, triggers)
        # What is live was merged: no pull request, schedule or release publishes.
        for other in ("pull_request:", "pull_request_target:", "schedule:", "workflow_run:", "release:"):
            self.assertNotIn(other, triggers)

    def test_only_the_deploy_job_may_publish_and_nothing_may_write_to_the_repository(self):
        self.assertNotIn("contents: write", WORKFLOW)
        before_jobs = WORKFLOW.split("\njobs:", 1)[0]
        self.assertIn("contents: read", before_jobs)
        self.assertNotIn("pages: write", before_jobs)
        self.assertNotIn("pages: write", BUILD)
        self.assertIn("pages: write", DEPLOY)

    def test_what_is_published_was_built_and_checked_first(self):
        order = [
            "bash scripts/build_playground.sh playground",
            "node scripts/check_playground_bindings.mjs playground",
            "node scripts/check_playground_page.mjs playground",
            "npx playwright test",
            "actions/upload-pages-artifact",
        ]
        places = [BUILD.index(step) for step in order]
        self.assertEqual(places, sorted(places), "the playground is handed over before a check has run")
        # Nothing is published unless the build and its checks passed.
        self.assertIn("needs: build", DEPLOY)
        self.assertIn("actions/deploy-pages", DEPLOY)
        self.assertNotIn("actions/deploy-pages", BUILD)

    def test_the_live_page_must_be_the_page_that_was_checked(self):
        self.assertIn("cmp live.html checked/index.html", DEPLOY)
        self.assertIn("application/wasm", DEPLOY)
        self.assertLess(DEPLOY.index("actions/deploy-pages"), DEPLOY.index("cmp live.html"))

    def test_it_goes_to_the_owners_address(self):
        self.assertIn(f"at=https://{ADDRESS}", DEPLOY)
        self.assertIn(f"url: https://{ADDRESS}/", DEPLOY)
        # One host and no other: nothing is sent to a second place.
        for other in ("wrangler", "CLOUDFLARE", "firebase", "netlify", "vercel"):
            self.assertNotIn(other, WORKFLOW)
        self.assertFalse((ROOT / "web/playground/wrangler.toml").exists())


class TheFrontPage(unittest.TestCase):
    def test_the_readme_links_the_address_that_is_published_and_says_what_it_does(self):
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        self.assertIn(f"https://{ADDRESS}/", readme)
        line = next(line for line in readme.splitlines() if ADDRESS in line)
        # The playground checks a program. The front page must not say it runs one.
        self.assertIn("checks a Corvid program", line)
        self.assertIn("does not run it", line)


    def test_the_recording_at_the_top_is_there(self):
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        shown = "docs/assets/board-demo.gif"
        self.assertIn(f"]({shown})", readme)
        recording = ROOT / shown
        self.assertTrue(recording.is_file() and recording.read_bytes()[:6] in (b"GIF87a", b"GIF89a"), "the README shows a recording that is not there")
        # It comes before the first example. The caption says what the
        # recording shows and nothing about how it was made (the owner,
        # 2026-12-15); the script that makes it is held by its own check.
        self.assertLess(readme.index(shown), readme.index("```corvid"))
        self.assertNotIn("record_board_", readme)


if __name__ == "__main__":
    unittest.main()
