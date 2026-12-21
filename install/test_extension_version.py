"""Tests for the comparison of the editor extension's version with Corvid's.

Run with `python -m unittest install/test_extension_version.py`.
"""

import pathlib
import subprocess
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).parent / "check_extension_version.sh"


def checked(workspace, extension):
    """Run the check on a repository whose workspace and extension carry
    these versions; give its exit status and what it said."""
    with tempfile.TemporaryDirectory() as root:
        root = pathlib.Path(root)
        (root / "Cargo.toml").write_text(
            f'[workspace]\nmembers = []\n\n[workspace.package]\nversion = "{workspace}"\nedition = "2021"\n'
        )
        extension_dir = root / "extensions" / "vscode-corvid"
        extension_dir.mkdir(parents=True)
        (extension_dir / "package.json").write_text(f'{{\n  "name": "corvid",\n  "version": "{extension}",\n  "license": "MIT"\n}}\n')
        ran = subprocess.run(["bash", str(SCRIPT), str(root)], capture_output=True, text=True)
        return ran.returncode, ran.stderr.strip()


class ExtensionVersion(unittest.TestCase):
    def test_a_release_carries_its_own_version(self):
        self.assertEqual(checked("0.2.7", "0.2.7"), (0, ""))

    def test_a_test_release_carries_the_version_of_the_release_it_tests(self):
        self.assertEqual(checked("0.2.7-beta.2", "0.2.7"), (0, ""))

    def test_a_bump_that_leaves_the_extension_behind_is_refused_with_the_fix(self):
        status, said = checked("0.2.7-beta.1", "0.2.6")
        self.assertEqual(status, 1)
        self.assertEqual(
            said,
            'the editor extension is 0.2.6 but Corvid is 0.2.7-beta.1; set "version" in extensions/vscode-corvid/package.json to 0.2.7',
        )

    def test_an_extension_carrying_the_prerelease_part_is_refused(self):
        status, _ = checked("0.2.7-beta.2", "0.2.7-beta.2")
        self.assertEqual(status, 1)

    def test_the_repository_as_it_stands_passes(self):
        root = pathlib.Path(__file__).parent.parent
        ran = subprocess.run(["bash", str(SCRIPT), str(root)], capture_output=True, text=True)
        self.assertEqual((ran.returncode, ran.stderr.strip()), (0, ""))


if __name__ == "__main__":
    unittest.main()
