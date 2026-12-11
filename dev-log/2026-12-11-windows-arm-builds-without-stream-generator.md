### The runtime builds on Windows Arm again

**Why.** The nightly release build failed on `aarch64-pc-windows-msvc` on 2026-12-09 and 2026-12-10, so no nightly has been published since 2026-12-08. The runtime did not compile:

```text
error[E0432]: unresolved import `super::arm_scheduler`
  --> crates\corvid-runtime\src\ffi_bridge\generator_stream.rs:35
error[E0432]: unresolved import `corosensei`
```

A streaming agent's body runs as a coroutine (NS-6b), built on corosensei and the arm scheduler. corosensei has no backend for Windows on Arm or WebAssembly, so the dependency and `arm_scheduler` are left out on those targets, where native code is refused by name. `generator_stream` was added without that condition.

**Why nothing caught it.** Pull-request CI builds for Linux, macOS and Windows x64. Windows Arm is built only by the release workflow.

**What changed.** Where corosensei has no backend, `generator_stream` is a stand-in: the `Step` type, and a `GeneratorStream` of which no value can be made. The stream object names those types in its own definition, so it compiles unchanged, and the one export that would start a generator, `corvid_stream_generate`, is left out on those targets. This is the pattern `ffi_bridge/waiting.rs` already uses for the same two targets.

**Decisions.**
- *A type with no values, not a function that fails when called.* Nothing can reach it, and the compiler now knows that, so the stream object's `match` arms need no cases that can never run.
- *Nothing else is changed.* The streaming agent work is another session's (the Mac session's). That session could not be reached when this was found, the nightly was already two days unpublished, and the change is confined to the two conditions and the stand-in.

**Proof.**
- The runtime compiles on Linux as before.
- With the Windows-Arm condition forced on locally (every `all(windows, target_arch = "aarch64")` in the runtime read as `unix`), the runtime compiles: the stand-in and the gated export are what that configuration needs.

**Not tested.** A real build for Windows Arm: this machine cannot compile for that target. The proof that counts is the release workflow's Windows Arm job. Whether that job has a further failure behind this one is not known until it runs.

**To file.** No pull-request check builds for Windows Arm, so the next change that forgets this condition will also be found by a nightly.
