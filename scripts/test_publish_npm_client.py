"""The TypeScript packages are published to npm by a release, and by nothing else.

These tests hold the version and dist-tag a release tag gives, the checks
on package.json, the loud skip without NPM_TOKEN, the order the client and
the React package are published in, and the shape of the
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


def named(folder):
    repository = {"type": "git", "url": "git+https://github.com/Micrurus-Ai/Corvid-lang.git", "directory": f"sdk/typescript/{folder}"}
    return {"name": f"@corvid-lang/{folder}", "repository": repository}


CLIENT = named("client")
REACT = dict(named("react"), peerDependencies={"@corvid-lang/client": "0.1.0", "react": ">=18"})


def write(sdk, client, react):
    for folder, package in {"client": client, "react": react}.items():
        Path(sdk, folder).mkdir()
        Path(sdk, folder, "package.json").write_text(json.dumps(package), encoding="utf-8")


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
        publish.check_package("client", CLIENT)
        publish.check_package("react", REACT)

    def test_both_packages_of_this_repository_can_be_published(self):
        for folder in publish.PACKAGES:
            publish.check_package(folder, publish.manifest(folder))
        self.assertIn(publish.manifest("client")["name"], publish.manifest("react")["peerDependencies"])

    def test_a_react_package_that_does_not_ask_for_the_client_as_a_peer_is_refused(self):
        client = "@corvid-lang/client"
        for changed in [
            {"peerDependencies": {"react": ">=18"}},
            {"peerDependencies": {"react": ">=18"}, "dependencies": {client: "0.1.0"}},
            {"dependencies": {client: "0.1.0"}},
            {"optionalDependencies": {client: "0.1.0"}},
        ]:
            with self.subTest(changed=changed), self.assertRaises(publish.Refused) as refused:
                publish.check_packages({"client": CLIENT, "react": dict(REACT, **changed)})
            self.assertIn(f"must list `{client}` under `peerDependencies`", str(refused.exception))

    def test_a_package_without_its_repository_is_told_the_line_to_add(self):
        with self.assertRaises(publish.Refused) as refused:
            publish.check_package("client", {"name": "@corvid-lang/client"})
        self.assertIn('"directory": "sdk/typescript/client"', str(refused.exception))

    def test_a_package_with_no_name_or_a_private_package_is_refused(self):
        for package in [{k: v for k, v in CLIENT.items() if k != "name"}, dict(CLIENT, private=True)]:
            with self.subTest(package=package), self.assertRaises(publish.Refused):
                publish.check_package("client", package)


class WithoutTheTokenNothingIsPublished(unittest.TestCase):
    def run_without_token(self, client, react):
        with tempfile.TemporaryDirectory() as dir:
            write(dir, client, react)
            summary = Path(dir, "summary.md")
            env = {k: v for k, v in os.environ.items() if k != "NODE_AUTH_TOKEN"}
            env["GITHUB_STEP_SUMMARY"] = str(summary)
            out = io.StringIO()
            with mock.patch.object(publish, "SDK", Path(dir)), mock.patch.dict(os.environ, env, clear=True), \
                    mock.patch.object(publish.subprocess, "run", side_effect=AssertionError("nothing is run")), redirect_stdout(out):
                publish.main("v0.2.7")
            return out.getvalue(), summary.read_text(encoding="utf-8"), json.loads(Path(dir, "client", "package.json").read_text())

    def test_the_skip_is_a_warning_on_the_run_and_in_its_summary(self):
        printed, summary, package = self.run_without_token(CLIENT, REACT)
        self.assertIn("::warning title=The TypeScript packages were not published::", printed)
        self.assertIn("NPM_TOKEN is not set", summary)
        self.assertIn("without @corvid-lang/client and @corvid-lang/react", summary)
        self.assertNotIn("version", package, "package.json is left as it is")

    def test_the_skip_also_names_what_would_stop_the_publish(self):
        printed, _, _ = self.run_without_token(CLIENT, {"name": "@corvid-lang/react"})
        self.assertIn("Before then:", printed)
        self.assertIn("sdk/typescript/react/package.json must name its repository", printed)


    def test_the_skip_names_a_react_package_that_does_not_ask_for_the_client(self):
        printed, _, _ = self.run_without_token(CLIENT, dict(REACT, peerDependencies={"react": ">=18"}))
        self.assertIn("Before then: sdk/typescript/react/package.json must list `@corvid-lang/client`", printed)


class TheClientGoesFirst(unittest.TestCase):
    """What npm is asked, in order, when the token is there."""

    def publish(self, on_npm=(), fails=None, react=REACT):
        asked, sent = [], {}
        with tempfile.TemporaryDirectory() as dir:
            write(dir, CLIENT, react)

            def run(command, cwd, check=False, **_):
                folder = Path(cwd).name
                if command[1] == "view":
                    version = command[2].rsplit("@", 1)[1]
                    return mock.Mock(returncode=0, stdout=version) if command[2] in on_npm else mock.Mock(returncode=1, stdout="")
                asked.append((folder, command[1]))
                if command[1] == "publish":
                    sent[folder] = json.loads(Path(cwd, "package.json").read_text(encoding="utf-8"))
                if (folder, command[1]) == fails:
                    self.assertTrue(check, "a failure is not passed over")
                    raise publish.subprocess.CalledProcessError(1, command)

            env = {"NODE_AUTH_TOKEN": "not-a-token"}
            stopped = False
            with mock.patch.object(publish, "SDK", Path(dir)), mock.patch.dict(os.environ, env), \
                    mock.patch.object(publish.subprocess, "run", side_effect=run), redirect_stdout(io.StringIO()):
                try:
                    publish.main("v0.2.7")
                except (publish.subprocess.CalledProcessError, publish.Refused):
                    stopped = True
        return asked, sent, stopped

    BUILT = [("client", "ci"), ("client", "run"), ("react", "ci"), ("react", "run")]

    def test_both_are_built_and_then_the_client_is_published_first(self):
        asked, _, stopped = self.publish()
        self.assertEqual(asked, [*self.BUILT, ("client", "publish"), ("react", "publish")])
        self.assertFalse(stopped)

    def test_the_react_package_asks_for_exactly_the_client_published_with_it(self):
        _, sent, _ = self.publish()
        self.assertEqual([sent[folder]["version"] for folder in ("client", "react")], ["0.2.7", "0.2.7"])
        self.assertEqual(sent["react"]["peerDependencies"], {"@corvid-lang/client": "0.2.7", "react": ">=18"})

    def test_a_client_that_is_not_published_stops_the_react_package_and_the_job(self):
        asked, sent, stopped = self.publish(fails=("client", "publish"))
        self.assertTrue(stopped)
        self.assertEqual(asked[-1], ("client", "publish"))
        self.assertNotIn("react", sent)

    def test_a_react_package_that_does_not_ask_for_the_client_publishes_neither(self):
        react = dict(REACT, peerDependencies={"react": ">=18"})
        self.assertEqual(self.publish(react=react), ([], {}, True))

    def test_a_package_that_does_not_build_publishes_neither(self):
        _, sent, stopped = self.publish(fails=("react", "run"))
        self.assertTrue(stopped)
        self.assertEqual(sent, {})

    def test_a_job_run_again_publishes_only_what_npm_does_not_have(self):
        _, sent, _ = self.publish(on_npm=("@corvid-lang/client@0.2.7",))
        self.assertEqual(list(sent), ["react"])
        both = ("@corvid-lang/client@0.2.7", "@corvid-lang/react@0.2.7")
        self.assertEqual(self.publish(on_npm=both), ([], {}, False))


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
