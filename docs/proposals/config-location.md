# A running program reads the configuration it was given, not the one it happened to start near

**Problem.** When nothing names a configuration root, `RuntimeBuilder::build` looks for `corvid.toml` in the process's working directory, then in every parent directory up to the root (`ModelCatalog::load_walking(current_dir)`). The model prices in that file override the program's declared ones (MP-1), so a priced call is charged whatever the nearest file says. Only `corvid run` names a root, its program's directory. The other runners do not:
- **`corvid serve`** falls back to the working directory.
- **A native executable** falls back to the working directory, as does a native library embedded in a host.

A binary started from `/home/ada/projects` therefore picks up `/home/ada/corvid.toml`, a file left from another project, and charges its prices. Nothing says it did. That is a consequential choice the source never made: which file sets what a call costs.

## The design

Each runner names exactly where its configuration lives. Nothing walks up from the working directory.

| Runner | Its `corvid.toml` |
| --- | --- |
| `corvid run`, `serve`, `eval`, the REPL | the program's project: its source directory and that directory's parents, as `corvid run` reads it today |
| a native executable | the file beside the executable |
| a native library in a host | none, unless `CORVID_CONFIG` names one |
| any runner | `CORVID_CONFIG=<file>` names the file instead |

- **`RuntimeBuilder` discovers nothing by itself.** Each runner states its root (`model_catalog_root`) or its file (`model_catalog_file`), so a new runner cannot inherit the working-directory walk by omission.
- **`corvid build --target native` copies the project's `corvid.toml` beside the binary,** so the built output carries the configuration it was built with. A binary moved without it charges the declared prices, which always travel inside the binary (MP-1).
- **`CORVID_CONFIG` must name a file that exists.** A path that does not exist stops the program at start, naming it; it never falls back to another file or to none.

## Alternatives considered

- **Keep the working-directory walk and document it.** That is the problem: a stray file decides prices silently.
- **Walk up from the executable's directory.** It is better, but `/usr/local/bin` → `/usr/local` → `/usr` → `/` still reaches files that belong to no program. The file beside the binary is the one a deploy put there.
- **Only the environment variable.** That makes every deploy set it. The file beside the binary is the common case, and the variable is for the rest.

## Across the tiers

- **Backend:** one rule for where prices come from, per runner, so the ledger, `@budget` and the contract's cost bound read the same prices in development and deployment.
- **UI:** the contract's `models[*].prices.priced_by` (`declared` or `configured`) stays true, because `configured` now means the file the deployment named.
- **AI:** an assistant planning within a budget reads prices that do not change with the directory a process was started in.

## Slices

- **CL-1:** `RuntimeBuilder` without discovery, `model_catalog_file`, and `CORVID_CONFIG`. `corvid serve` names its program's root; a native executable names the file beside it; an embedded library names only `CORVID_CONFIG`. Tests: a stray `corvid.toml` in a parent of the working directory is not read, and `CORVID_CONFIG` naming a missing file stops at start.
- **CL-2:** `corvid build --target native` copies the project's `corvid.toml` beside the binary.

## Non-scope

- **Other settings in `corvid.toml`,** such as `[http]` and `[io]`: they already resolve against the program's file in the interpreter, and native reads them from the environment.
