# 2026-12-02: A running program reads the configuration it was given (config location CL-1, CL-2)

**What was wrong.** With no configuration root named, `RuntimeBuilder::build` looked for `corvid.toml` in the working directory and every parent up to the root. Only `corvid run` named a root. So `corvid serve`, every native executable and every embedded library priced calls from whichever `corvid.toml` sat nearest the directory they were started in: a binary started in a home directory could charge another project's prices without saying so. And a `corvid.toml` that failed to parse was ignored for pricing. Its error surfaced only when a model was chosen, so calls were charged as if the file were absent.

**What shipped.** [Proposal](../docs/proposals/config-location.md)
- **`RuntimeBuilder` discovers nothing by itself.** A runner names a root (`model_catalog_root`, walked up as before) or a file (`model_catalog_file`, read when it exists). `CORVID_CONFIG=<file>` overrides both, and must name a file that exists.
- **Each runner names its own:**
  - `corvid run` and `corvid serve` use the program's project;
  - a native executable uses the `corvid.toml` beside it;
  - an embedded library uses only `CORVID_CONFIG`.
- **`corvid build --target native` copies the project's `corvid.toml` beside the binary,** or removes a stale copy when the project has none, so a built program carries the configuration it was built with.
- **A configuration that cannot be read stops the program at start,** naming it: `corvid run`, `corvid serve` and a native executable all refuse. Every priced call also fails with the error (`model_call_cost_for`), so an embedded library, which cannot refuse its host, never prices a call as if the file were absent.
- **Tests:**
  - `runtime::a_runtime_reads_only_the_configuration_its_runner_names`;
  - `config_location.rs`: a missing `CORVID_CONFIG` stops the run, a broken project file stops it, and a broken file in a parent of the working directory is not read;
  - `carried_config_tests`.

**Found and strengthened.** The broken-catalog case above: it was a separate silent fallback on the same path, and it is now loud everywhere.
