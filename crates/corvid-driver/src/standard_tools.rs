//! Which standard module declares a tool, read from the standard library
//! itself.
//!
//! The interpreter runs a standard tool by its name (`io_read_text`), so a
//! name is what tells a build that a call reaches the standard library and
//! not a tool of the program's own. The answer comes from the bundled
//! `std/` sources the compiler resolves `import "std:io"` against, never
//! from a second list, so a tool added to a standard module is known here
//! the moment it is declared there.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The standard module (`io`, for `import "std:io"`) that declares the tool
/// `name`, or `None` when no standard module declares a tool of that name.
pub(crate) fn standard_module_of_tool(name: &str) -> Option<&'static str> {
    declared_tools().get(name).copied()
}

/// Every tool the standard library declares, with its module, in module
/// order and then the order each module declares them. Only a test reads
/// the whole list (`every_standard_tool_a_build_refuses_names_its_module`);
/// a build asks about one tool at a time, with [`standard_module_of_tool`].
#[cfg(test)]
pub(crate) fn standard_tools() -> Vec<(&'static str, &'static str)> {
    let mut tools: Vec<(&'static str, &'static str)> =
        declared_tools().iter().map(|(name, module)| (name.as_str(), *module)).collect();
    tools.sort_by(|a, b| (a.1, a.0).cmp(&(b.1, b.0)));
    tools
}

fn declared_tools() -> &'static HashMap<String, &'static str> {
    static TOOLS: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools = HashMap::new();
        for (file, bytes) in corvid_std::BUNDLED_STD {
            let (Some(module), Ok(source)) = (file.strip_suffix(".cor"), std::str::from_utf8(bytes)) else {
                continue;
            };
            // The bundled modules are checked by their own tests; one that
            // did not lex is simply not consulted here.
            let Ok(tokens) = corvid_syntax::lex(source) else {
                continue;
            };
            let (parsed, _) = corvid_syntax::parse_file(&tokens);
            for decl in &parsed.decls {
                if let corvid_ast::Decl::Tool(tool) = decl {
                    tools.entry(tool.name.name.clone()).or_insert(module);
                }
            }
        }
        tools
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standard_tool_is_found_in_the_module_that_declares_it() {
        assert_eq!(standard_module_of_tool("io_read_text"), Some("io"));
        assert_eq!(standard_module_of_tool("db_open"), Some("db"));
        assert_eq!(standard_module_of_tool("json_parse"), Some("json"));
        assert_eq!(standard_module_of_tool("time_now"), Some("time"));
        assert_eq!(standard_module_of_tool("charge"), None);
    }

    /// Every bundled module that declares a `tool` line has each one found,
    /// so a declaration the parser skipped cannot hide a tool from a build.
    #[test]
    fn every_tool_line_of_the_standard_library_is_found() {
        for (file, bytes) in corvid_std::BUNDLED_STD {
            let module = file.strip_suffix(".cor").unwrap();
            let source = std::str::from_utf8(bytes).unwrap();
            for line in source.lines() {
                let Some(rest) = line.strip_prefix("public tool ").or_else(|| line.strip_prefix("tool ")) else {
                    continue;
                };
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                assert_eq!(standard_module_of_tool(&name), Some(module), "`{name}` in std/{file}");
            }
        }
    }
}
