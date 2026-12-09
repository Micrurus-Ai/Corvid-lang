//! Which of a program's tools a host implements: the one rule native
//! lowering, the native ability scan and the job workers share.

use corvid_ir::{IrFile, IrTool};

/// Whether `tool` is one a host implements, a Rust `#[tool]` or an
/// embedding host's: not one of the runtime's own tools, and not a
/// connector operation, which the runtime performs.
pub fn is_host_tool(ir: &IrFile, tool: &IrTool) -> bool {
    !corvid_runtime::runtime::is_native_runtime_tool(&tool.name)
        && !ir.connectors.iter().any(|connector| connector.operations.iter().any(|op| op.tool_id == tool.id))
}

/// The names of the tools a host must implement for `ir`, in declaration
/// order.
pub fn host_tool_names(ir: &IrFile) -> Vec<String> {
    ir.tools.iter().filter(|tool| is_host_tool(ir, tool)).map(|tool| tool.name.clone()).collect()
}
