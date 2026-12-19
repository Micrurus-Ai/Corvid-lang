"""The long checks run before a change reaches main.

Main requires every check below. On a pull request without the `full-ci`
label the long ones skip, which GitHub counts as passed; a pull request
labelled `full-ci` runs them, and so do a merge queue, a push to main and
the nightly run. These tests hold that: the long jobs skip on an
unlabelled pull request and on nothing else, and every workflow that
carries a required check runs in a merge queue when main has one.
"""

import unittest
from pathlib import Path

import yaml

WORKFLOWS = Path(__file__).resolve().parents[1] / ".github" / "workflows"

# Job id per workflow for each long check main requires.
LONG_JOBS = {
    "ci.yml": [
        "postgres-tables",
        "llama-cpp",
        "onnxruntime",
        "local-models",
        "windows-runtime-record",
        "platform-parity",
    ],
    "app-deploy-smoke.yml": ["manifest-validation"],
    "demo-verify.yml": ["bundle-demo", "reference-demo-pack"],
    "reproducible-build.yml": ["reproducible-corvid-cli"],
}

LONG = "needs.changes.outputs.long_checks != 'false'"
CODE = "needs.changes.outputs.code != 'false'"


def load(name):
    data = yaml.safe_load((WORKFLOWS / name).read_text(encoding="utf-8"))
    # YAML reads the bare key `on` as true.
    data["on"] = data.pop(True, data.get("on"))
    return data


class LongChecksRunBeforeMain(unittest.TestCase):
    def test_each_long_check_skips_only_on_the_long_checks_answer(self):
        for workflow, jobs in LONG_JOBS.items():
            data = load(workflow)
            for job in jobs:
                condition = data["jobs"][job]["if"]
                self.assertEqual(
                    condition,
                    "${{ !cancelled() && " + CODE + " && " + LONG + " }}",
                    f"{workflow}: {job}",
                )

    def test_the_parity_twin_runs_exactly_when_platform_parity_does_not(self):
        jobs = load("ci.yml")["jobs"]
        twin = jobs["platform-parity-for-documentation"]
        self.assertEqual(twin["name"], jobs["platform-parity"]["name"])
        self.assertEqual(
            twin["strategy"]["matrix"]["os"], jobs["platform-parity"]["strategy"]["matrix"]["os"]
        )
        self.assertEqual(
            twin["if"],
            "${{ needs.changes.outputs.code == 'false' || needs.changes.outputs.long_checks == 'false' }}",
        )

    def test_long_checks_answer_false_only_for_an_unlabelled_pull_request(self):
        step = load("changed-code.yml")["jobs"]["decide"]["steps"][0]
        script = step["run"]
        self.assertIn("long_checks=true\n", script)
        # The label is read from the pull request itself.
        self.assertEqual(step["env"]["FULL_CI_LABEL"], "${{ contains(github.event.pull_request.labels.*.name, 'full-ci') }}")
        # The one place it is set false is guarded by the pull_request
        # event and the absence of the full-ci label.
        self.assertEqual(script.count("long_checks=false"), 1)
        lines = [line.strip() for line in script.splitlines()]
        guarded = lines[lines.index("long_checks=false") - 1 : lines.index("long_checks=false") + 2]
        self.assertEqual(
            guarded,
            ['if [ "$EVENT" = "pull_request" ] && [ "$FULL_CI_LABEL" != "true" ]; then', "long_checks=false", "fi"],
        )
        self.assertIn('echo "long_checks=$long_checks" >> "$GITHUB_OUTPUT"', script)

    def test_every_workflow_with_a_required_check_runs_in_a_merge_queue(self):
        for workflow in LONG_JOBS:
            self.assertIn("merge_group", load(workflow)["on"], workflow)

    def test_the_release_checks_run_in_the_queue_on_main_and_nightly_not_on_a_pull_request(self):
        archive = load("release-archive-check.yml")["on"]
        self.assertNotIn("pull_request", archive)
        for trigger in ("merge_group", "push", "schedule"):
            self.assertIn(trigger, archive)
        rebuild = load("reproducible-build.yml")["on"]
        for trigger in ("merge_group", "push", "schedule"):
            self.assertIn(trigger, rebuild)


if __name__ == "__main__":
    unittest.main()
