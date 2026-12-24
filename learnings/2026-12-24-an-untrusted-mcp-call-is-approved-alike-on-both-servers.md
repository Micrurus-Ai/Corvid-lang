# A built server holds an untrusted MCP call for a reviewer

A route or action behind `@approval` that calls an MCP server `corvid.toml` does not trust holds the request for a reviewer on a built server, as `corvid serve` does. The caller gets `202` with a link to poll. The reviewer sees which outside tool is asked and with what. Once approved, the call is made once and the request is answered.

Before, the built server answered such a request `500`.
