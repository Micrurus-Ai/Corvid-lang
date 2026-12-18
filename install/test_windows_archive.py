"""Tests for the release check that finds bitcode left in the Windows runtime.

The archives here are built in the test, in the layouts the real ones use: a
Windows library with a `//` table of long names, import members and members
that share a name, and a BSD-style `.rlib` as rustup ships for macOS.
Run with `python -m unittest install/test_windows_archive.py`.
"""

import pathlib
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import windows_archive  # noqa: E402

STD = "std-3f21d70fba8f3088.std.5d97c59e5e5fafcc-cgu.0.rcgu.o"
OURS = "corvid_runtime-2e64832b55b709f3.corvid_runtime.12490738bd0625fc-cgu.0.rcgu.o"


def coff_object(*sections):
    header = struct.pack("<HHIIIHH", 0x8664, len(sections), 0, 0, 0, 0, 0)
    table = b"".join(name.encode().ljust(8, b"\0") + bytes(32) for name in sections)
    return header + table


def bigobj(*sections):
    header = struct.pack("<HHHH", 0, 0xFFFF, 2, 0x8664) + bytes(4) + windows_archive.BIGOBJ_CLASS_ID
    header += bytes(16) + struct.pack("<III", len(sections), 0, 0)
    return header + b"".join(name.encode().ljust(8, b"\0") + bytes(32) for name in sections)


def import_member(dll):
    return struct.pack("<HHHHIIHH", 0, 0xFFFF, 0, 0x8664, 0, 8, 0, 0) + b"f\0" + dll.encode() + b"\0"


def member_header(name, size):
    return name.ljust(16) + b"0".ljust(12) + b"0".ljust(6) + b"0".ljust(6) + b"644".ljust(8) + str(size).encode().ljust(10) + b"`\n"


def windows_library(members):
    """A COFF `ar` library: long names live in `//`, ending in a null byte."""
    long_names, entries = b"", []
    for name, payload in members:
        encoded = name.encode()
        if len(encoded) < 16:
            entries.append((encoded + b"/", payload))
        else:
            entries.append((b"/" + str(len(long_names)).encode(), payload))
            long_names += encoded + b"\0"
    out = bytearray(windows_archive.AR_MAGIC)
    for name, payload in [(b"/", b"\0\0\0\0"), (b"/", b"\0\0\0\0"), (b"//", long_names)] + entries:
        out += member_header(name, len(payload)) + payload
        if len(payload) & 1:
            out += b"\n"
    return bytes(out)


def bsd_library(members):
    out = bytearray(windows_archive.AR_MAGIC)
    for name, payload in members:
        encoded = name.encode()
        body = encoded + payload
        out += member_header(b"#1/" + str(len(encoded)).encode(), len(body)) + body
        if len(body) & 1:
            out += b"\n"
    return bytes(out)


class LeftoverBitcode(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.dir.name)

    def tearDown(self):
        self.dir.cleanup()

    def write(self, name, data):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def test_standard_library_bitcode_is_allowed_by_name(self):
        lib = self.write("runtime.lib", windows_library([
            ("OLE32.dll", import_member("OLE32.dll")),
            (STD, coff_object(".text", ".llvmbc")),
            (OURS, coff_object(".text", ".data")),
            (OURS, coff_object(".text$mn")),
        ]))
        self.assertEqual(windows_archive.leftover_bitcode(lib, {STD}), 1)

    def test_bitcode_in_our_own_objects_is_refused_by_name(self):
        lib = self.write("runtime.lib", windows_library([
            (STD, coff_object(".text", ".llvmbc")),
            (OURS, coff_object(".text", ".llvmbc", ".llvmcmd")),
        ]))
        with self.assertRaisesRegex(RuntimeError, "outside the Rust standard library, in 1 objects: corvid_runtime-"):
            windows_archive.leftover_bitcode(lib, {STD})

    def test_bitcode_in_a_big_object_or_a_raw_bitcode_file_is_refused(self):
        for payload in (bigobj(".text", ".llvmbc"), windows_archive.BITCODE_MAGIC + bytes(16)):
            lib = self.write("runtime.lib", windows_library([(STD, coff_object(".text")), (OURS, payload)]))
            with self.assertRaisesRegex(RuntimeError, OURS):
                windows_archive.leftover_bitcode(lib, {STD})

    def test_an_archive_without_machine_code_is_refused(self):
        lib = self.write("runtime.lib", windows_library([("KERNEL32.dll", import_member("KERNEL32.dll"))]))
        with self.assertRaisesRegex(RuntimeError, "no machine code"):
            windows_archive.leftover_bitcode(lib, set())

    def test_standard_library_names_come_from_the_toolchain_rlibs(self):
        self.write("sysroot/lib/rustlib/x86_64-pc-windows-msvc/lib/libstd-3f21d70fba8f3088.rlib",
                   bsd_library([("lib.rmeta", b"meta"), (STD, coff_object(".text"))]))
        names = windows_archive.standard_library_members(self.root / "sysroot")
        self.assertEqual(names, {STD})

    def test_a_toolchain_without_a_standard_library_is_refused(self):
        with self.assertRaisesRegex(RuntimeError, "no standard-library objects"):
            windows_archive.standard_library_members(self.root)


if __name__ == "__main__":
    unittest.main()
