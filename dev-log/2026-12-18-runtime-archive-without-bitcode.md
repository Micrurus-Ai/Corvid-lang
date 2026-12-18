### The runtime archive is built without LLVM bitcode, on every platform

This follows the smaller macOS release on the same day. The Windows runtime library could not be stripped after the build: `llvm-objcopy` refuses it, and re-archiving it loses members (market readiness 206). So the bitcode is not put there in the first place. The proposal is [smaller-installed-release.md](../docs/proposals/smaller-installed-release.md#the-runtime-built-without-bitcode-2026-12-18).

**Changed.**
- `Cargo.toml` adds the profile `native-runtime`: the release profile with LTO off. With LTO off, Cargo passes `-C embed-bitcode=no` to every crate. A verbose build of a small static library shows it for both the dependency and the library, and shows it absent with `lto = "thin"`.
- The release builds the runtime with that profile on all six targets: `release.yml` on macOS and Windows, and `install/build_linux_release.sh` on Linux. `package_release.sh` copies the archive from `target/<target>/native-runtime/`. Windows' two performance steps point `CORVID_RUNTIME_STATICLIB_OVERRIDE` there.
- `install.sh` and `install.ps1`, when they build from source, use the profile when the cloned `Cargo.toml` declares it. A tag from before it builds with `release`, as it always did.
- The Linux and macOS packaging still strips the archive, now only the standard library's share (below).
- New `install/windows_archive.py` reads a Windows `.lib` member by member: GNU and COFF long names, import members, big objects and raw bitcode files. `test_release_archive.py` calls it on the installed Windows runtime. It refuses bitcode in any object except the Rust standard library's, and the allowed names are read from the toolchain's own standard-library `.rlib` files when the check runs. It also refuses an archive with no machine code. `install/test_windows_archive.py` holds it with six tests on archives built in the test, and `test-installers.yml` runs them.

**Why only the runtime.** Only the runtime archive was measured. `corvid` and `corvid-lsp` keep thin LTO.

**Measured: archive size.** Built on this Mac (Apple silicon) from `main` at a2acc09ba with Rust 1.98, default features:

| Runtime archive | Bytes |
| --- | --- |
| release profile (thin LTO) | 232,736,568 |
| LTO off, no bitcode | 81,383,568 |

With LTO off, 247 objects in the archive still carry bitcode. All 247 are standard-library objects, and each name matches one read from the toolchain's `.rlib` files: `compiler_builtins`, `std`, `core`, `alloc`, `hashbrown`, `gimli`, `object` and their kin, about 9.3 MB. rustup ships them that way.

**Measured: speed.** Five programs were each built twice with the same `corvid`, once linked to each archive. Each binary ran seven times, interleaved, on this Mac. Medians:

| Program | What it does | Thin LTO | LTO off |
| --- | --- | --- | --- |
| text | 200,000 string builds, `to_upper`, `replace` | 63.3 ms | 63.4 ms |
| lists | 200 lists of 5,000 appends | 4.6 ms | 4.6 ms |
| maps | 200,000 map updates over 997 keys | 535.7 ms | 533.9 ms |
| json | 50,000 records to JSON and back | 81.9 ms | 81.2 ms |
| decimal | 200,000 `Decimal` multiply-adds | 44.5 ms | 44.0 ms |

LTO off ran at 0.99 to 1.00 of thin LTO's time. Every answer matched `corvid run`'s. A Corvid program is a call into the runtime, never inlined across it, so cross-crate LTO within the runtime had little to optimize on these paths.

<details><summary>The five programs</summary>

```corvid
# text
agent main() -> Int:
    total = 0
    i = 0
    while i < 200000:
        word = "item-" + i.to_string()
        line = word.to_upper() + ":" + word.replace("-", "_")
        total += line.length()
        i += 1
    return total

# lists
agent main() -> Int:
    total = 0
    round = 0
    while round < 200:
        xs: List<Int> = []
        i = 0
        while i < 5000:
            xs.append(i * round)
            i += 1
        total += xs.length() + xs[round]
        round += 1
    return total

# maps
agent main() -> Int:
    counts: Map<String, Int> = {}
    i = 0
    while i < 200000:
        key = "k" + (i % 997).to_string()
        counts[key] = counts.get(key).unwrap_or(0) + 1
        i += 1
    return counts.length()

# json
type Card:
    title: String
    points: Int
    tags: List<String>

agent main() -> Int:
    total = 0
    i = 0
    while i < 50000:
        card = Card("card " + i.to_string(), i, ["a", "b"])
        text = card.to_json()
        back = Card.from_json(text)
        total += match back:
            Ok(c) -> c.points % 7
            Err(_) -> 0
        i += 1
    return total

# decimal
agent main() -> String:
    total: Decimal = 0
    price: Decimal = 1.25
    rate: Decimal = 3.10
    i = 0
    while i < 200000:
        total = total + price * rate
        i += 1
    return total.to_string()
```

</details>

**Found while here.** The standard library's bitcode cannot be turned off from Cargo, because rustup ships it compiled. On Windows it stays until the `.lib` can be rewritten member by member, so it is filed as market readiness 207. The check allows exactly those objects, by name.

**Tested.**
- `python -m unittest install/test_windows_archive.py`: six tests pass.
- `windows_archive.py` on the published v0.2.4 Windows runtime library: it reads all members in 1.3 seconds and names 678 objects carrying bitcode, Corvid's own crates among them, so the release check would refuse that archive.
- The standard-library names read from this toolchain's `.rlib` files cover all 247 bitcode-carrying objects of the LTO-off macOS archive, with none left over.
- Cargo's `-C embed-bitcode=no` under the new profile, from a verbose build.
- `cargo metadata` accepts the profile.
- `install/test_source_install.py`, which builds a fixture tag from source with the real installer and Cargo, now covers both cases. Through the API, the tag declares the profile, and the test asserts the runtime came from `native-runtime/`. Through the redirect, the tag predates it and the runtime comes from `release/`. With the old `install.sh`, the first case fails: "the runtime was not built with the native-runtime profile". It passes on this Mac with the new one. test-installers.yml runs it on Linux, macOS and Windows, which also covers `install.ps1`.

**Not tested.**
- A Windows build. Its first run is the next nightly release, where the Windows archive check is the proof. Item 206 stays open until it passes.
- The installed size of each platform under the new profile. The nightly release builds them; the sizes go on item 206 when it is ticked.
- `install.ps1` on this Mac. Its proof is the test-installers workflow's Windows run.
- Speed on Linux, Windows or Intel macOS. The five programs were measured on Apple silicon only.
