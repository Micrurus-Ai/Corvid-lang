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
CONFIG = (ROOT / "web/playground/wrangler.toml").read_text(encoding="utf-8")
ADDRESS = "demo.corvid-lang.org"


class Publishing(unittest.TestCase):
    def test_only_a_person_starts_it(self):
        triggers = WORKFLOW.split("\non:", 1)[1].split("\npermissions:", 1)[0]
        self.assertIn("workflow_dispatch:", triggers)
        for other in ("push:", "pull_request:", "schedule:", "workflow_run:", "release:"):
            self.assertNotIn(other, triggers)

    def test_it_cannot_write_to_the_repository(self):
        self.assertIn("contents: read", WORKFLOW)
        self.assertNotIn("contents: write", WORKFLOW)

    def test_nothing_is_built_or_sent_without_the_secrets(self):
        first = WORKFLOW.split("    steps:", 1)[1].split("      - uses: actions/checkout@v4", 1)[0]
        self.assertIn("CLOUDFLARE_API_TOKEN", first)
        self.assertIn("exit 1", first)

    def test_what_is_published_was_built_and_checked_first(self):
        order = [
            "bash scripts/build_playground.sh playground",
            "node scripts/check_playground_bindings.mjs playground",
            "node scripts/check_playground_page.mjs playground",
            "npx playwright test",
            "wrangler@4 deploy --config web/playground/wrangler.toml",
            f"https://{ADDRESS}/",
        ]
        places = [WORKFLOW.index(step) for step in order]
        self.assertEqual(places, sorted(places), "a check comes after publishing, or publishing before a check")
        # The live page must be the page that was checked.
        self.assertIn("cmp live.html playground/index.html", WORKFLOW)

    def test_it_goes_to_the_owners_address_and_serves_the_built_directory(self):
        self.assertIn(f'pattern = "{ADDRESS}"', CONFIG)
        self.assertEqual(CONFIG.count("pattern ="), 1, "the playground is published to one address")
        self.assertIn('directory = "../../playground"', CONFIG)
        # Static files only: there is no script that could do anything else.
        self.assertNotIn("\nmain =", CONFIG)


if __name__ == "__main__":
    unittest.main()
