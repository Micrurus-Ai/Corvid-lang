# A build with no `main` lists only the program's own agents

2026-12-16. Fixes issue #708. Found by the testers on 0.2.4 and passed on by Desktop, who fixed the same message for `corvid run` in #679.

## What was wrong

`corvid build` on a program with several agents and none named `main` said:

```text
native codegen failed: [0..0] native codegen does not yet support: multiple agents declared and none is named `main`; available: ...
```

and listed every agent: those of imported modules, and the ones the compiler makes for a route or a `live` declaration. Nothing in it was true of the program: nothing is unsupported, and no place in the source is at `[0..0]`.

## What changed

- The rule for "the program's own agents" is one function, `IrFile::own_agent_names`, moved from `corvid-driver` (where #679 wrote it for `corvid run`) into `corvid-ir`. `corvid run` and the native build both call it.
- The failure has its own kind, `CodegenErrorKind::NoEntryAgent`, shown as its sentence alone, and the build does not put "native codegen failed" in front of it:

```text
error: failed to build `sums.cor` (native): this program has several agents and none is named `main`, so a built program has no agent to start with. Name one of them `main`. Its agents: first, second
```

- A program with no agent of its own is told to write one named `main`.

Which agent a build starts with is unchanged: the only agent, or the one named `main`.

## What was tested and what was not

- `a_build_with_no_main_lists_only_the_programs_own_agents` in `crates/corvid-driver/src/build/mod.rs` builds a program that imports two agents from another file and holds the exact sentence.
- The command itself, run by hand on a two-agent file, prints the line above.
- `cargo check --workspace --all-targets`; the library tests of corvid-driver, corvid-ir and corvid-codegen-cl.
- Not done: the new test was not run against the old code. It could not pass there, since it holds a sentence the old code did not contain, but it was not watched failing.
- Not covered by a test: the message for a program with no agent of its own, and a program whose only extra agents are the compiler's (a server's routes).

## Left as it is

`corvid-differential-verify` has its own "multiple agents declared and none named `main`" with no list. It is a developer's tool, not something an application's author runs; noted here, not changed.
