//! The Python host of a server `corvid build --target=server` makes
//! (`docs/proposals/a-built-server-keeps-python-warm.md`): the generated
//! module, filled with the names the runtime reads.

use corvid_runtime::python_host;

/// The generated module, appended to the server's source.
pub(super) fn render_module() -> String {
    let filled = [
        ("__HOST_ENV__", format!("{:?}", python_host::HOST_ENV)),
        ("__ADDRESS_ENV__", format!("{:?}", python_host::ADDRESS_ENV)),
        ("__TOKEN_ENV__", format!("{:?}", python_host::TOKEN_ENV)),
        ("__PORT_ENV__", format!("{:?}", python_host::PORT_ENV)),
    ];
    let mut module = include_str!("python_host_template.rs").to_string();
    for (name, value) in filled {
        module = module.replace(name, &value);
    }
    module
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_name_is_filled_from_the_runtime() {
        let module = super::render_module();
        assert!(!module.contains("__"), "a placeholder is left in the Python host module");
        assert!(module.contains(&format!("const HOST_ENV: &str = {:?};", corvid_runtime::python_host::HOST_ENV)));
    }
}
