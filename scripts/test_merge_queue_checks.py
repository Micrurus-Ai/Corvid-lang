"""The long checks run before a change reaches main.

Main requires every check below. On a pull request without the `full-ci`
label the long ones skip, which GitHub counts as passed; a pull request
labelled `full-ci` runs them, and so do a merge queue, a push to main and
the nightly run. These tests hold that: the long jobs skip on an
unlabelled pull request and on nothing else, and every workflow that
carries a required check runs in a merge queue when main has one.
"""

import re
import sys
import unittest
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_shard  # noqa: E402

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


class EveryTestFileHasOneShard(unittest.TestCase):
    """The matrix in ci.yml names the shards, and workspace-test-shard.sh
    says what each runs. A shard one of them does not know would leave
    tests unrun, or fail every pull request."""

    ROOT = WORKFLOWS.parents[1]

    def script(self):
        return (self.ROOT / ".github/scripts/workspace-test-shard.sh").read_text(encoding="utf-8")

    def test_the_matrix_and_the_script_name_the_same_shards(self):
        matrix = load("ci.yml")["jobs"]["workspace-test-shards"]["strategy"]["matrix"]["shard"]
        parts = int(re.search(r"^cli_parts=(\d+)$", self.script(), re.M).group(1))
        self.assertEqual([shard for shard in matrix if shard.startswith("cli-")], [f"cli-{part + 1}" for part in range(parts)])
        for shard in matrix:
            case = "cli-[1-9]" if shard.startswith("cli-") else shard
            self.assertIn(f"\n  {case})\n", self.script(), f"the script has no case for {shard}")

    def test_each_command_line_test_file_is_in_one_shard(self):
        parts = int(re.search(r"^cli_parts=(\d+)$", self.script(), re.M).group(1))
        files = sorted(path.stem for path in (self.ROOT / "crates/corvid-cli/tests").glob("*.rs"))
        dealt = test_shard.shards([(name, index % 2 == 0) for index, name in enumerate(files)], parts)
        self.assertEqual(sorted(name for shard in dealt for name in shard), files)
        self.assertLessEqual(max(map(len, dealt)) - min(map(len, dealt)), 1)


class ASkippedJobSaysWhy(unittest.TestCase):
    """A draft pull request answers code=false, as documentation alone
    does, so the steps that skip say which it was: a draft's skipped
    native tests once said the change was documentation alone."""

    def test_the_change_classifier_says_when_it_skipped_for_a_draft(self):
        data = load("changed-code.yml")
        outputs = data["on"]["workflow_call"]["outputs"]
        self.assertEqual(outputs["draft"]["value"], "${{ jobs.decide.outputs.draft }}")
        decide = data["jobs"]["decide"]
        self.assertEqual(decide["outputs"]["draft"], "${{ steps.decide.outputs.draft }}")
        script = decide["steps"][0]["run"]
        self.assertIn("draft=true", script)
        self.assertIn('echo "draft=$draft" >> "$GITHUB_OUTPUT"', script)

    def test_each_skip_for_documentation_reads_the_draft_answer(self):
        jobs = load("ci.yml")["jobs"]
        shards = jobs["workspace-test-shards"]
        self.assertEqual(shards["env"]["DRAFT"], "${{ needs.changes.outputs.draft }}")
        skip = shards["steps"][0]["run"]
        self.assertIn('if [ "$DRAFT" = "true" ]', skip)
        self.assertIn("is a draft", skip)
        twin = jobs["platform-parity-for-documentation"]["steps"][0]
        self.assertEqual(twin["env"]["DRAFT"], "${{ needs.changes.outputs.draft }}")
        self.assertIn("is a draft", twin["run"])


if __name__ == "__main__":
    unittest.main()
