//! The Model Context Protocol pieces every Corvid MCP server shares: the
//! protocol version it speaks, the `initialize` reply and the JSON-RPC
//! result and error shapes. Used by the served app's assistant endpoint
//! (`POST /mcp`) and by the compiler server (`corvid mcp serve`), so the
//! two cannot disagree on the protocol.

use serde_json::{json, Value};

/// The MCP protocol version Corvid's servers speak when a client names none.
pub(crate) const PROTOCOL_VERSION: &str = "2025-06-18";

/// The `initialize` reply: the client's protocol version when it names
/// one, tools as the one capability, and Corvid as the server.
pub(crate) fn initialize_result(request: &Value) -> Value {
    json!({
        "protocolVersion": request["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION),
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "corvid", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// A JSON-RPC success reply.
pub(crate) fn result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// A JSON-RPC error reply.
pub(crate) fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}
