# 2026-12-08: a library returns a refused configuration to its host, and honors its declarations

A compiled library's runtime starts on the first call. A configuration it refuses no longer ends the host program. Each call returns `CORVID_CALL_RUNTIME_ERROR` naming the problem, and once the host fixes it the next call runs. Refused configurations are:
- a model catalog that does not read;
- connectors without `CORVID_CONNECTOR_MODE` or `CORVID_HTTP_ALLOW`;
- a `traces:` export whose collector is not set.

A library called through `corvid_call_agent` now honors its declared models' prices and its `traces:` block. Before, its runtime started without them.
