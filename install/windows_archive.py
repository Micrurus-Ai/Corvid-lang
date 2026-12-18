"""Find the LLVM bitcode left in a Windows runtime library.

The release check calls `leftover_bitcode` on the installed
`corvid_native_runtime.lib`. The runtime is built with LTO off, so none of
Corvid's own objects carries `.llvmbc` bitcode. The Rust standard library is
the exception: rustup ships it already compiled with bitcode embedded, and its
objects keep that bitcode inside the runtime. Those objects are allowed by
name, and the names come from the toolchain's own standard-library `.rlib`
files. Each name carries its crate's hash, so an object of any other crate
that brings bitcode back is reported by name.

`llvm-objcopy` cannot rewrite this archive (it refuses the import members),
and `lib.exe` and `llvm-ar` both fold members that share a name, so this reads
the archive format directly: an `ar` archive of COFF objects, import members
and, rarely, raw bitcode files.
"""

import mmap
import pathlib
import struct
import subprocess

AR_MAGIC = b"!<arch>\n"
BITCODE_MAGIC = b"BC\xc0\xde"
# The class ID that marks a COFF "big object" header (`/bigobj`).
BIGOBJ_CLASS_ID = bytes.fromhex("c7a1bad1eebaa9cb a07a6d30d3c8f45e".replace(" ", ""))


def archive_members(data):
    """Yield (name, payload) for each file member of an `ar` archive.

    Handles the GNU and COFF layouts (a `//` table of long names, names that
    end in `/`) and the BSD one (`#1/<length>` names stored with the data).
    The symbol tables (`/`, `__.SYMDEF`, `/<ECSYMBOLS>/`) are not members.
    """
    if data[: len(AR_MAGIC)] != AR_MAGIC:
        raise ValueError("not an ar archive")
    offset = len(AR_MAGIC)
    long_names = b""
    while offset + 60 <= len(data):
        header = data[offset : offset + 60]
        if header[58:60] != b"`\n":
            raise ValueError(f"bad member header at byte {offset}")
        raw_name = header[:16].rstrip(b" ")
        size = int(header[48:58])
        start = offset + 60
        payload = data[start : start + size]
        offset = start + size + (size & 1)
        if raw_name == b"//":
            long_names = bytes(payload)
            continue
        if raw_name in (b"/", b"/<ECSYMBOLS>/") or raw_name.startswith(b"__.SYMDEF"):
            continue
        if raw_name.startswith(b"#1/"):
            length = int(raw_name[3:])
            name = bytes(payload[:length]).rstrip(b"\0")
            payload = payload[length:]
        elif raw_name.startswith(b"/") and raw_name[1:].isdigit():
            at = int(raw_name[1:])
            end = len(long_names)
            for terminator in (b"\0", b"/\n"):
                found = long_names.find(terminator, at)
                if found != -1:
                    end = min(end, found)
            name = long_names[at:end]
        else:
            name = raw_name[:-1] if raw_name.endswith(b"/") else raw_name
        yield name.decode("utf-8", "replace"), payload


def section_names(payload):
    """The section names of a COFF object, or None for an import member.

    Long section names (`/<offset>` into the string table) are returned as
    written; `.llvmbc` and `.text` fit in the eight bytes and never are.
    """
    if len(payload) < 20:
        return None
    sig1, sig2, version = struct.unpack_from("<HHH", payload, 0)
    if sig1 == 0 and sig2 == 0xFFFF:
        if version >= 2 and len(payload) >= 56 and bytes(payload[12:28]) == BIGOBJ_CLASS_ID:
            count = struct.unpack_from("<I", payload, 44)[0]
            table = 56
        else:
            return None  # a short import member: no sections
    else:
        count = struct.unpack_from("<H", payload, 2)[0]
        optional = struct.unpack_from("<H", payload, 16)[0]
        table = 20 + optional
    names = []
    for index in range(count):
        at = table + 40 * index
        names.append(bytes(payload[at : at + 8]).rstrip(b"\0").decode("ascii", "replace"))
    return names


def scan(path):
    """Return (names of members carrying bitcode, whether any has machine code)."""
    with open(path, "rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as data:
        carrying = []
        has_code = False
        for name, payload in archive_members(data):
            if payload[:4] == BITCODE_MAGIC:
                carrying.append(name)
                continue
            sections = section_names(payload)
            if sections is None:
                continue
            if ".llvmbc" in sections:
                carrying.append(name)
            if ".text" in sections or any(s.startswith(".text$") for s in sections):
                has_code = True
        return carrying, has_code


def standard_library_members(sysroot=None):
    """The object names inside every standard-library `.rlib` of the toolchain."""
    if sysroot is None:
        sysroot = subprocess.run(["rustc", "--print", "sysroot"], stdout=subprocess.PIPE,
                                 text=True, check=True).stdout.strip()
    names = set()
    for rlib in pathlib.Path(sysroot, "lib", "rustlib").glob("*/lib/*.rlib"):
        with open(rlib, "rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as data:
            names.update(name for name, _ in archive_members(data) if name.endswith(".o"))
    if not names:
        raise RuntimeError(f"no standard-library objects found under {sysroot}")
    return names


def leftover_bitcode(path, allowed):
    """Raise unless every bitcode-carrying member of PATH is in ALLOWED."""
    carrying, has_code = scan(path)
    if not has_code:
        raise RuntimeError(f"{pathlib.Path(path).name} has no machine code")
    unexpected = sorted(set(carrying) - allowed)
    if unexpected:
        shown = ", ".join(unexpected[:5]) + (f" and {len(unexpected) - 5} more" if len(unexpected) > 5 else "")
        raise RuntimeError(
            f"{pathlib.Path(path).name} still carries LLVM bitcode outside the Rust standard library, "
            f"in {len(unexpected)} objects: {shown}. Build the runtime with the native-runtime profile.")
    return len(carrying)


if __name__ == "__main__":
    import sys

    found, code = scan(sys.argv[1])
    print(f"{len(found)} members carry bitcode; machine code: {code}")
    for member in found[:20]:
        print(" ", member)
