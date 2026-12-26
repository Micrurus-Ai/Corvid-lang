# What a contract's `generated_at` means

**Status:** built 2026-12-26 for `corvid serve`, `corvid contract` and `corvid dev`. A built server's contract (readiness item 348, being built on its own branch) follows the same rule by calling the same function.
**Roadmap:** readiness item 354.

## The problem

Every Application Contract carries `generated_at`. The commands that publish one (`corvid serve` at `/.well-known/corvid`, `corvid contract app`, `corvid contract corvid-ai`, `corvid dev`) filled it from the environment variable `CORVID_BUILD_DATE`. That variable is set only while the `corvid` binary itself is compiled (`crates/corvid-cli/build.rs` bakes it in with `env!`); a running `corvid` never has it. So every served contract said `"generated_at": "unknown"`, silently, when the real value was known to the process that made it.

## What the field means

**`generated_at` is when this contract was made from the program's source**, as an RFC 3339 UTC time to the second, such as `2026-12-26T09:14:03Z`:

- `corvid serve` makes its contract once, as it starts, so the field is the server's start time and is the same in every answer the server gives.
- `corvid contract app` makes it when the command runs.
- A built server's contract is made by `corvid build`, so its field is the build's time.

**When `SOURCE_DATE_EPOCH` is set**, the field is that time instead of the clock. This is the [reproducible-builds convention](https://reproducible-builds.org/specs/source-date-epoch/): a build that pins it to the commit time gets byte-identical output, so a built server stays reproducible, and a contract written to a file and kept in the repository does not change on every run. A value that is not a whole number of seconds is refused by name, as the convention asks; `corvid serve` does not start and `corvid contract` writes nothing. An empty value counts as unset.

The one rule lives in `corvid_driver::contract_generated_at` (`crates/corvid-driver/src/contract_time.rs`), and every command that publishes a contract calls it.

## Alternatives considered

1. **Drop the field.** It is in a contract clients read; [the stability page](../stability.md) keeps the field names of output meant for programs. Removing it breaks a reader that parses it, and a time a contract was made is useful to someone looking at a deployed server ("is this the build I think it is?").
2. **A content digest in place of a time.** A digest answers "is this the same contract?" better than a time, but putting one in a field named `generated_at` would mislead every reader. A digest is worth adding as its own field when a client needs it; it is not this fix.
3. **Corvid's own version or build date.** That is already `compiler_version`, and it says which compiler made the contract, not when the contract was made. It was what the old code meant to read, and it is the wrong answer to the field's name.
4. **The source file's modification time.** Not reproducible (a checkout sets it to the checkout time) and wrong for a program of several files.
5. **Leave it `"unknown"`, or empty.** A placeholder where a real value is known is the silent degradation the rules forbid.

## What a reader sees change

Before, the field read `"unknown"`. Now it reads a real time. The field's name and type (a string) are unchanged; a reader that compared it to `"unknown"` sees a time instead. It is listed under "what was fixed" in the release notes.

## The three tiers

- **Backend:** the server stamps its contract once at start; nothing per request.
- **Interface:** a generated client and the dev console read the contract they are given; the field is informational there and changes nothing they do.
- **AI:** an assistant reading a deployed app's contract can tell when that description of its actions was made, and `corvid contract corvid-ai` copies the field into the AI metadata document.

## Out of scope

- The ABI descriptor (`corvid build --target=cdylib` and its catalog) keeps the fixed `1970-01-01T00:00:00Z` it always wrote, so a built library stays byte-identical. It is a different document.
- Commands that make a contract only to read something from it (`corvid act`, the compiler's assistant tools, `corvid build`'s internal reads) never show the field and pass an empty one.
