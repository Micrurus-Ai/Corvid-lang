### `--out client.ts` is refused, with what to pass (market readiness, item 22)

**The bug.** `corvid contract ts-client --out client.ts` created a directory called `client.ts` and wrote `types.ts` and `api.ts` inside it. `--out` has always been a directory; someone who expected one file got a folder with a file's name and no word about it.

**Fix.** A generated client is several files, so `--out` stays a directory. A value that reads as a file (ending `.ts`, `.tsx`, `.js`, `.mjs`, `.json`, `.py`, `.swift` or `.kt`) and is not an existing directory is refused before anything is written: "`--out client.ts` names a file, and the generated client is a directory of files (`types.ts` and `api.ts`). Pass a directory, for example `--out client`." The SDK generator's `--out` takes the same check.

**Considered.** Writing one bundled file when `--out` ends `.ts`: a second output shape to keep in step with the first, for a case a clear message handles. An existing directory under a file-like name is still used, so nothing that worked stops working.

**Proof.** `crates/corvid-cli/tests/generated_client_output.rs`: the refusal and its text, nothing created, a plain directory still written, an existing file-like directory still used.

**Not checked.** The SDK generator's refusal has no test of its own; it calls the same function.
