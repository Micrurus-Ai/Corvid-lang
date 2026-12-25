//! Typed-module generation from MCP tool schemas.
//!
//! `corvid add mcp <name>` discovers a server's tools (`tools/list`)
//! and generates `src/mcp/<name>.cor`: one typed public agent per
//! tool, whose parameters come from the tool's JSON `inputSchema`
//! and whose body builds the arguments with the std/json builder
//! (escaping handled by the runtime, never by string concat) before
//! delegating to the governed `mcp_call`. Calls stay inside the
//! moat: untrusted servers remain approval-gated, every call is
//! traced and replay-substituted.
//!
//! Schema mapping (v1): `string` → String, `integer` → Int,
//! `number` → Float, `boolean` → Bool. A tool whose schema has no
//! object properties — or any property outside that set — falls back
//! to a single `args_json: String` parameter, stated in the
//! generated doc comment rather than silently dropped.

/// One discovered MCP tool.
#[derive(Debug, Clone)]
pub struct McpToolDescriptor {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

impl McpToolDescriptor {
    /// Parse a `tools/list` result entry.
    pub fn from_listing(entry: &serde_json::Value) -> Option<Self> {
        Some(Self {
            name: entry.get("name")?.as_str()?.to_string(),
            description: entry
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or_default()
                .to_string(),
            input_schema: entry
                .get("inputSchema")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        })
    }
}

/// Corvid keywords that cannot be identifiers; sanitized names that
/// collide get a `_tool` suffix.
const KEYWORDS: &[&str] = &[
    "agent", "tool", "prompt", "effect", "type", "import", "use", "return", "if", "else",
    "for", "while", "match", "approve", "public", "fn", "test", "mock", "server", "retry",
    "backoff", "store", "extend", "model", "schedule", "true", "false", "nothing", "and",
    "or", "not", "in", "uses", "dangerous",
];

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    let out = if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("t_{out}")
    } else {
        out
    };
    if KEYWORDS.contains(&out.as_str()) || !corvid_syntax::is_plain_name(&out) {
        format!("{out}_tool")
    } else {
        out
    }
}

#[derive(Debug)]
enum ParamKind {
    String,
    Int,
    Float,
    Bool,
}

impl ParamKind {
    fn corvid_type(&self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Bool => "Bool",
        }
    }
}

/// The name of the record that holds a tool's arguments: the wrapper's
/// name in PascalCase, then `Arguments`, kept apart from every name
/// already taken in the module.
fn arguments_type_name(agent_name: &str, taken: &mut std::collections::HashSet<String>) -> String {
    let mut pascal = String::new();
    for part in agent_name.split('_').filter(|part| !part.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            pascal.push(first.to_ascii_uppercase());
            pascal.extend(chars);
        }
    }
    let base = format!("{pascal}Arguments");
    let mut name = base.clone();
    let mut count = 1;
    while !taken.insert(name.clone()) {
        count += 1;
        name = format!("{base}{count}");
    }
    name
}

/// Typed params extracted from an inputSchema, or None when the
/// schema is outside the v1 mapping (→ args_json fallback).
fn typed_params(schema: &serde_json::Value) -> Option<Vec<(String, String, ParamKind)>> {
    let properties = schema.get("properties")?.as_object()?;
    if properties.is_empty() {
        return Some(Vec::new());
    }
    let mut params = Vec::new();
    let mut occurrences = std::collections::HashMap::new();
    for (key, prop) in properties {
        let kind = match prop.get("type").and_then(|t| t.as_str())? {
            "string" => ParamKind::String,
            "integer" => ParamKind::Int,
            "number" => ParamKind::Float,
            "boolean" => ParamKind::Bool,
            _ => return None,
        };
        let mut ident = sanitize_ident(key);
        let count = occurrences.entry(ident.clone()).or_insert(0usize);
        *count += 1;
        if *count > 1 {
            // sanitize_ident collapses repeated underscores, so this suffix
            // cannot collide with another field's original sanitized name.
            ident.push_str(&format!("__{count}"));
        }
        params.push((key.clone(), ident, kind));
    }
    Some(params)
}

/// Generate the full module source for a server's discovered tools.
pub fn generate_mcp_module(server_name: &str, tools: &[McpToolDescriptor]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# GENERATED by `corvid add mcp {server_name}` — one typed wrapper per tool\n\
         # discovered on the `{server_name}` MCP server. Regenerate after the server\n\
         # changes with `corvid mcp regen {server_name}`. Calls go through the\n\
         # governed `mcp_call`: untrusted servers stay approval-gated, every call\n\
         # is traced and replay-substituted.\n\n\
         import \"std:mcp\" use mcp_call\n"
    ));
    let server = corvid_syntax::string_literal(server_name);
    let mut type_names = std::collections::HashSet::new();
    let mut agent_names = std::collections::HashSet::new();
    for tool in tools {
        let tool_name = corvid_syntax::string_literal(&tool.name);
        out.push('\n');
        // Two tools whose names read alike once sanitized get wrappers of
        // their own, so the module still compiles.
        let base = sanitize_ident(&tool.name);
        let mut agent_name = base.clone();
        let mut count = 1;
        while !agent_names.insert(agent_name.clone()) {
            count += 1;
            agent_name = format!("{base}_{count}");
        }
        let mut description = String::new();
        for line in tool.description.lines().take(3) {
            description.push_str(&format!("# {line}\n"));
        }
        match typed_params(&tool.input_schema) {
            Some(params) if !params.is_empty() => {
                // The arguments are a record written with `to_json()`, which
                // runs alike on the interpreter and in native code; a field
                // whose key is not its name carries `@json(key:)`.
                let arguments = arguments_type_name(&agent_name, &mut type_names);
                out.push_str(&format!("type {arguments}:\n"));
                for (key, ident, kind) in &params {
                    if key != ident {
                        out.push_str(&format!("    @json(key: {})\n", corvid_syntax::string_literal(key)));
                    }
                    out.push_str(&format!("    {ident}: {}\n", kind.corvid_type()));
                }
                let signature = params
                    .iter()
                    .map(|(_, ident, kind)| format!("{ident}: {}", kind.corvid_type()))
                    .collect::<Vec<_>>()
                    .join(", ");
                let values = params.iter().map(|(_, ident, _)| ident.as_str()).collect::<Vec<_>>().join(", ");
                out.push_str(&format!(
                    "\n{description}public agent {agent_name}({signature}) -> Result<String, String>:\n    \
                     return mcp_call({server}, {tool_name}, {arguments}({values}).to_json())\n"
                ));
            }
            Some(_) => {
                out.push_str(&format!(
                    "{description}public agent {agent_name}() -> Result<String, String>:\n    return \
                     mcp_call({server}, {tool_name}, \"{{}}\")\n"
                ));
            }
            None => {
                out.push_str(&format!(
                    "{description}# This tool's inputSchema is outside the typed v1 mapping\n\
                     # (string/integer/number/boolean); pass the arguments as a JSON\n\
                     # object string instead.\n\
                     public agent {agent_name}(args_json: String) -> Result<String, String>:\n    \
                     return mcp_call({server}, {tool_name}, args_json)\n"
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(name: &str, schema: serde_json::Value) -> McpToolDescriptor {
        McpToolDescriptor {
            name: name.to_string(),
            description: format!("The {name} tool."),
            input_schema: schema,
        }
    }

    #[test]
    fn generates_typed_wrappers_and_fallbacks() {
        let tools = vec![
            descriptor(
                "search-issues",
                serde_json::json!({
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "limit": {"type": "integer"},
                    },
                }),
            ),
            descriptor(
                "complex",
                serde_json::json!({
                    "type": "object",
                    "properties": {"filters": {"type": "array"}},
                }),
            ),
            descriptor("ping", serde_json::json!({"type": "object", "properties": {}})),
        ];
        let module = generate_mcp_module("github", &tools);
        // serde_json object keys iterate alphabetically — the
        // generated signature order is deterministic.
        assert!(
            module.contains(
                "public agent search_issues(limit: Int, query: String) -> Result<String, String>:"
            ),
            "{module}"
        );
        assert!(
            module.contains("type SearchIssuesArguments:\n    limit: Int\n    query: String\n"),
            "{module}"
        );
        assert!(
            module.contains(
                "mcp_call(\"github\", \"search-issues\", SearchIssuesArguments(limit, query).to_json())"
            ),
            "{module}"
        );
        assert!(!module.contains("json_object"), "the module needs no JSON builder: {module}");
        assert!(
            module.contains("public agent complex(args_json: String) -> Result<String, String>:"),
            "{module}"
        );
        assert!(
            module.contains("public agent ping() -> Result<String, String>:"),
            "{module}"
        );
    }

    #[test]
    fn generated_module_typechecks_with_bundled_imports() {
        let tools = vec![descriptor(
            "search-issues",
            serde_json::json!({
                "type": "object",
                "properties": {
                    "args": {"type": "integer"},
                    "item-id": {"type": "integer"},
                    "item_id": {"type": "string"},
                    "item_id_2": {"type": "boolean"}
                },
            }),
        )];
        let module = generate_mcp_module("github", &tools);
        let project = tempfile::tempdir().unwrap();
        let path = project.path().join("src/mcp/github.cor");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &module).unwrap();
        let checked = crate::analyze_with_config_at_path(&module, &path, None);
        assert!(
            checked.ok(),
            "generated module must typecheck: {:?}\n{module}",
            checked.diagnostics
        );
    }

    #[test]
    fn a_key_that_is_not_a_name_is_written_as_the_server_spells_it() {
        let tools = vec![
            descriptor(
                "list \"open\" items",
                serde_json::json!({
                    "type": "object",
                    "properties": {"per-page": {"type": "integer"}, "Owner": {"type": "string"}},
                }),
            ),
            descriptor("list_open_items", serde_json::json!({"type": "object", "properties": {"x": {"type": "boolean"}}})),
        ];
        let module = generate_mcp_module("git\\hub", &tools);
        assert!(module.contains("    @json(key: \"per-page\")\n    per_page: Int\n"), "{module}");
        assert!(module.contains("    @json(key: \"Owner\")\n    owner: String\n"), "{module}");
        assert!(
            module.contains("mcp_call(\"git\\\\hub\", \"list \\\"open\\\" items\", ListOpenItemsArguments(owner, per_page).to_json())"),
            "{module}"
        );
        assert!(
            module.contains("type ListOpenItems2Arguments:\n    x: Bool\n")
                && module.contains("public agent list_open_items_2(x: Bool)"),
            "two tools never share a wrapper or a record: {module}"
        );
        let project = tempfile::tempdir().unwrap();
        let path = project.path().join("src/mcp/github.cor");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &module).unwrap();
        let checked = crate::analyze_with_config_at_path(&module, &path, None);
        assert!(checked.ok(), "generated module must typecheck: {:?}\n{module}", checked.diagnostics);
    }

    #[test]
    fn keyword_and_hyphen_tool_names_sanitize() {
        assert_eq!(sanitize_ident("search-issues"), "search_issues");
        assert_eq!(sanitize_ident("tool"), "tool_tool");
        assert_eq!(sanitize_ident("42things"), "t_42things");
        // Every word the lexer reads as a keyword, not only the listed ones.
        assert!(corvid_syntax::is_plain_name(&sanitize_ident("while")));
    }
}
