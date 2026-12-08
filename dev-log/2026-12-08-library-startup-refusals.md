### A library returns a refused configuration to its host, and installs its declarations before it starts (LF-2b)

**Refusals.** A library's runtime starts on its first call. A configuration it refuses exited there and ended the host:
- a model catalog that does not read;
- connectors without `CORVID_CONNECTOR_MODE`, or without `CORVID_HTTP_ALLOW` in `real` mode;
- a `traces:` export whose collector variable is not set.

The runtime builders (`build_corvid_runtime`, `build_embedded_corvid_runtime`, `install_connectors`, `build_tracer_from_env_or_default`) now return the refusal instead of exiting.
- A binary's `corvid_runtime_init` prints it and stops, exactly as before.
- A library's `embedded_start` returns it, and each call returns it as `CORVID_CALL_RUNTIME_ERROR`. Nothing is started, so no call runs on a half-started runtime, and once the host fixes the configuration the next call starts it.
- The embedded path also gained the unread-catalog check the binary already made. It used to price calls as if the file were absent, a silent cost default.

**Found and fixed: a library ignored its own declarations.** Each exported wrapper installed the program's model declarations and `traces:` block just before starting the runtime. But `corvid_call_agent` starts the runtime in `begin_catalog_run`, before the wrapper runs, so the runtime was built without them: a library called through the catalog ignored its declared models' prices and where its `traces:` said to record. The new test caught it: its first call ran instead of refusing the unset collector.
- **Fix:** the compiler emits one exported function, `corvid_library_declare` (`lowering/library_declare.rs`), which installs both. `embedded_start` looks it up in the library it runs in and calls it before building the runtime. Each wrapper calls it too, for a host calling the symbol directly. One copy of the registration serves every path.

**Not yet:** a host calling an exported symbol directly still stops on a refusal, since it has no status to read. That is LF-2c.

**Proof:** `a_library_records_where_its_traces_say_and_returns_a_refused_configuration`:
- with the collector unset, two calls each return the refusal naming `CORVID_TEST_LIBRARY_COLLECTOR`;
- with it set, the call answers `1`;
- the run is recorded in the `traces:` location.
