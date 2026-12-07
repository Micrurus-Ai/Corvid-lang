### The release build had failed every day since 2026-12-01

**Found.** Looking for the next launch item, I checked what a newcomer can install. The newest nightly was `nightly-2026-11-30`: the release workflow had failed on its schedule every day since, on five of its six platforms. Nothing built this week could be installed, and the first-hour audit, the launch's critical path, could not have run even with a release approved. Release failures do not gate a pull request, so nothing showed them.

Three separate causes, each the first failure on its platforms. There may be more behind them; only the next release run will say.

**1. Linux: the first `corvid run` failed on stock Ubuntu.** In a clean `ubuntu:22.04` container, `corvid new notes && corvid run` stopped with "`cc` (linker) is not installed … Without one, `corvid run` runs the program with the interpreter". The message promised a fallback the code never made. It went unseen because the starter ran on the interpreter anyway until 2026-12-03, when native code began serving recorded answers and the starter became a native build. `corvid run` now reads that failure (`host_compiler::is_missing_compiler`, on the phrase every missing-compiler error starts with) and runs the program on the interpreter, saying so and what to install. `corvid build` and `--target native` still fail with the same error. Compiler discovery failing now says the same thing, so both forms are caught.

**2. macOS: `corvid build` could not link.** Since the runtime archive was built with the compiler's model engines (5cc23d8d), it holds the GPU engine, which calls Metal, and the link named no Metal framework: `Undefined symbols: _MTLCreateSystemDefaultDevice`. The framework list was also written twice, once for a binary and once for a library. It is now one list (`host_compiler::macos_frameworks`), with Metal when the build has the `metal` feature. **Not tested here:** there is no Mac in this session, so only the macOS release job can show it links.

**3. Every platform: the reading-list example no longer compiled.** `reviews.cor` is a served program that imports `main.cor`, another served program, and both declare `traces: none`. Two rules met: a file with a `server` must declare `traces:` (E0723), and a program refuses an imported module that declares `traces:` too (#156, asked for by frontend development). Together they made "one served file imports another" impossible to write.

The design choice: an imported module that is itself a served program may keep its declaration. Alternatives:

- *Restructure the example* so shared declarations live in a third file. It hides the ceiling instead of removing it, and the next author who splits an app into two served entry points meets it again.
- *Accept any imported `traces:` that agrees with the program's.* It keeps the surprise the rule was written against for a pure library, which has no reason to declare one.

The importing program's declaration is still the only one read, and it is always written, so no policy is taken by silence. A pure library that declares `traces:` is still refused.

**Proof.**

- `a_program_native_code_could_run_is_interpreted_when_there_is_no_c_compiler`: with `CC` pointing nowhere and the runtime archive already built, as an installed Corvid has it, an auto run exits 0 from the interpreter and links nothing, and `--target native` fails with the install hint.
- `a_missing_compiler_is_recognised_as_one` holds the error and its reader together; a compiler that is there but cannot start is still a failure.
- `an_imported_module_that_is_a_served_program_keeps_its_own_traces`, and `the_reading_list_example_compiles`, which compiles the example's two served files on every pull request.
- `metal_is_linked_only_with_the_engines_that_use_it`.

**Filed.** A failing release build is invisible until someone looks. Stronger: the daily release run reports its failure where the sessions read (an issue opened by the workflow), so it is seen the day it breaks. On the roadmap, launch section.

**Three tiers.** Frontend: an app split into two served entry points compiles. Backend: the first hour on a machine with no toolchain works again. AI: none.
