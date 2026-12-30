# On Windows, a library reads what its program declares

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

### A library called through `corvid_call_agent` on Windows ignored its `model` and `traces:` declarations

A library built with `corvid build --target cdylib` on Windows did not export a function its own runtime looks for as it starts, and the runtime went on without a word. When the host called an agent through `corvid_call_agent`:

- a call to a model the program declares failed, saying no adapter was registered for it, though the program names its provider;
- runs were not recorded in the folder `traces:` names, and nothing said so.

Not affected: a value a rule refuses was still refused; a program with `traces: none`, or with no `traces:`, recorded nothing, as it should; and a host that called the exported function of the agent directly got all of its declarations. Linux and macOS were not affected.

**Which versions.** Seen in 0.2.7-beta.2, built from its source on Windows.

**What to do.** Build the library again with this release. Nothing in the program or the host changes. Runs that were not recorded cannot be recovered.

Built again from the current source on Windows, the same libraries reached their model, reported its cost and recorded their runs, whichever way the host called them.

**Not checked, before or after:** a library that reads tables, imports a model file, sends its traces to a collector or deletes old ones by `keep:`.
