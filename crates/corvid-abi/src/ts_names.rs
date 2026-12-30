//! What a Corvid name is called in the generated TypeScript.
//!
//! A name that is ordinary in Corvid can be a word of TypeScript (`new`,
//! `class`, `default`) or a member the generated `Api` already has
//! (`client`). Such a name gets an underscore after it, as in the
//! generated Python client. Only the name a caller writes changes: the
//! value is still sent under its Corvid name or JSON key, to the same
//! action.

use crate::app_contract::ApplicationContract;

/// The words TypeScript refuses as a parameter's name inside a class of a
/// module.
const RESERVED: &[&str] = &[
    "arguments", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete",
    "do", "else", "enum", "eval", "export", "extends", "false", "finally", "for", "function", "if", "implements",
    "import", "in", "instanceof", "interface", "let", "new", "null", "package", "private", "protected", "public",
    "return", "static", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with",
    "yield",
];

/// `name` with each character TypeScript has no place for in a name made
/// an underscore.
pub(crate) fn identifier(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

/// `name`, with underscores after it until `taken` does not hold it.
fn free(name: String, taken: impl Fn(&str) -> bool) -> String {
    let mut free = name;
    while taken(&free) {
        free.push('_');
    }
    free
}

/// What each parameter of one call is named, in their order. No two are
/// alike: beside a parameter `class_`, `class` is `class__`.
pub(crate) fn parameters<'a>(declared: impl Iterator<Item = &'a str>) -> Vec<String> {
    let declared: Vec<String> = declared.map(identifier).collect();
    declared
        .iter()
        .map(|name| match RESERVED.contains(&name.as_str()) {
            true => free(format!("{name}_"), |other| declared.iter().any(|one| one == other)),
            false => name.clone(),
        })
        .collect()
}

/// The method of `Api` that calls the action `name`.
pub(crate) fn action_method(contract: &ApplicationContract, name: &str) -> String {
    let own = |method: &str| {
        matches!(method, "constructor" | "client")
            || contract.identities.iter().any(|identity| {
                matches!(method, "session" | "logout") || identity.providers.iter().any(|provider| login_method(&provider.name) == method)
            })
    };
    let name = identifier(name);
    if !own(&name) {
        return name;
    }
    free(name, |method| own(method) || contract.actions.iter().any(|action| action.callable.name == method))
}

/// The method of `Api` that starts signing in with `provider`.
pub(crate) fn login_method(provider: &str) -> String {
    format!("loginWith_{}", identifier(provider))
}

/// A property as an object's or a type's: bare when it is a plain
/// identifier, quoted otherwise. A reserved word is a plain property.
pub(crate) fn property(key: &str) -> String {
    if is_plain(key) { key.to_string() } else { quote(key) }
}

/// `object`'s property `key`, read.
pub(crate) fn read_property(object: &str, key: &str) -> String {
    if is_plain(key) { format!("{object}.{key}") } else { format!("{object}[{}]", quote(key)) }
}

/// A string literal.
pub(crate) fn quote(value: &str) -> String {
    serde_json::to_string(value).expect("a string is a JSON literal")
}

fn is_plain(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk_gen::tests::contract_for;

    #[test]
    fn a_reserved_parameter_gets_an_underscore_no_other_parameter_has() {
        let named = |names: &[&str]| parameters(names.iter().copied());
        assert_eq!(named(&["id", "new"]), ["id", "new_"]);
        assert_eq!(named(&["class", "class_", "default"]), ["class__", "class_", "default_"]);
    }

    #[test]
    fn an_action_named_as_a_member_of_the_client_gets_another_method() {
        let source = "action client(id: Int) -> Int requires anyone:\n    return id\n\naction client_(id: Int) -> Int requires anyone:\n    return id\n\naction logout(id: Int) -> Int requires anyone:\n    return id\n";
        let contract = contract_for(source);
        assert_eq!(action_method(&contract, "client"), "client__", "`client_` is the other action's");
        assert_eq!(action_method(&contract, "client_"), "client_");
        assert_eq!(action_method(&contract, "logout"), "logout", "an app nobody signs in to has no `logout` of its own");
        let identity = "identity users:\n    provider google\n    provisioning:\n        first_login: invited\n        tenant: fixed(\"public\")\n    roles:\n        member: \"names.use\"\n\n";
        assert_eq!(action_method(&contract_for(&format!("{identity}{source}")), "logout"), "logout_");
    }

    #[test]
    fn a_key_that_is_no_name_is_quoted_and_a_reserved_word_is_a_plain_property() {
        assert_eq!((property("new"), read_property("v", "new")), ("new".into(), "v.new".into()));
        assert_eq!((property("first-visit"), read_property("v", "first-visit")), ("\"first-visit\"".into(), "v[\"first-visit\"]".into()));
    }
}
