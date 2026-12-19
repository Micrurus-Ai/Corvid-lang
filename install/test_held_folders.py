"""Tests for moving a folder that Windows may still hold for a moment.

Run with `python -m unittest install/test_held_folders.py`.
"""

import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import held_folders  # noqa: E402


class Clock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


def refused_times(count):
    calls = []

    def rename(source, destination):
        calls.append((source, destination))
        if len(calls) <= count:
            raise PermissionError(5, "Access is denied")

    return rename, calls


class RenameWhenReleased(unittest.TestCase):
    def test_a_folder_held_for_a_moment_is_moved_once_released(self):
        clock = Clock()
        rename, calls = refused_times(3)
        held_folders.rename_when_released("notes", "original-notes", rename=rename,
                                          holders=lambda: [], sleep=clock.sleep, clock=clock)
        self.assertEqual(len(calls), 4)
        self.assertLess(clock.now, held_folders.PATIENCE_SECONDS)

    def test_a_folder_still_held_names_the_corvid_processes_alive(self):
        clock = Clock()
        rename, _ = refused_times(10_000)
        with self.assertRaises(PermissionError) as failure:
            held_folders.rename_when_released("notes", "original-notes", rename=rename,
                                              holders=lambda: ["corvid.exe (pid 4120)"],
                                              sleep=clock.sleep, clock=clock)
        message = str(failure.exception)
        self.assertIn("could not be moved to original-notes for 10 seconds", message)
        self.assertIn("Access is denied", message)
        self.assertIn("still running: corvid.exe (pid 4120)", message)

    def test_a_folder_held_by_something_else_says_so(self):
        clock = Clock()
        rename, _ = refused_times(10_000)
        with self.assertRaises(PermissionError) as failure:
            held_folders.rename_when_released("notes", "original-notes", rename=rename,
                                              holders=lambda: [], sleep=clock.sleep, clock=clock)
        self.assertIn("no corvid process is running, so something else holds it", str(failure.exception))

    def test_a_failure_other_than_a_refusal_is_not_waited_on(self):
        clock = Clock()

        def rename(source, destination):
            raise FileNotFoundError(source)

        with self.assertRaises(FileNotFoundError):
            held_folders.rename_when_released("notes", "original-notes", rename=rename,
                                              holders=lambda: [], sleep=clock.sleep, clock=clock)
        self.assertEqual(clock.now, 0.0)


class CorvidProcessesIn(unittest.TestCase):
    def test_tasklist_rows_name_only_corvid(self):
        listing = (
            '"System Idle Process","0","Services","0","8 K"\n'
            '"corvid.exe","4120","Console","1","12,404 K"\n'
            '"main_server.exe","4188","Console","1","9,100 K"\n'
            '"corvid-lsp.exe","4200","Console","1","20,000 K"\n'
        )
        self.assertEqual(held_folders.corvid_processes_in(listing, windows=True),
                         ["corvid.exe (pid 4120)", "corvid-lsp.exe (pid 4200)"])

    def test_ps_rows_name_only_corvid(self):
        listing = "  1 /sbin/launchd\n 812 /Users/a/.corvid/bin/corvid\n 900 zsh\n"
        self.assertEqual(held_folders.corvid_processes_in(listing, windows=False), ["corvid (pid 812)"])


if __name__ == "__main__":
    unittest.main()
