//! What a Corvid name is called in the generated TypeScript.
//!
//! A name that is ordinary in Corvid can be a word of TypeScript (`new`,
//! `class`, `default`) or a member the generated `Api` already has
//! (`client`). Such a name gets an underscore after it, as in the
//! generated Python client. Only the name a caller writes changes: the
//! value is still sent under its Corvid name or JSON key, to the same
//! action.
//!
//! A record can also be named as something the generated files use
//! themselves (`Page`, `Api`, `Promise`). It keeps that name, which is the
//! one an app imports, and [`TypeNames`] keeps the two apart.

use crate::app_contract::ApplicationContract;
use std::collections::{BTreeMap, BTreeSet};

/// The words TypeScript refuses as a parameter's name inside a class of a
/// module.
const RESERVED: &[&str] = &[
    "arguments", "await", "break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete",
    "do", "else", "enum", "eval", "export", "extends", "false", "finally", "for", "function", "if", "implements",
    "import", "in", "instanceof", "interface", "let", "new", "null", "package", "private", "protected", "public",
    "return", "static", "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with",
    "yield",
];

/// The words TypeScript refuses as the name of an interface or a type,
/// beside [`RESERVED`]. A namespace can have any of them.
const TYPE_WORDS: &[&str] = &[
    "any", "bigint", "boolean", "never", "number", "object", "string", "symbol", "undefined", "unknown",
];

/// How `types.ts` declares one of the program's names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeclaredAs {
    Interface,
    Type,
    /// A model, whose outputs are inside it.
    Namespace,
}

/// Whether TypeScript refuses `name` for such a declaration. A name it
/// takes is never changed, since an app may import it. Each word was tried
/// with TypeScript 5.9 and 7.1.
fn is_refused(name: &str, declared: DeclaredAs) -> bool {
    match name {
        // Refused as a parameter's name alone.
        "arguments" | "eval" => false,
        "as" => declared == DeclaredAs::Type,
        // TypeScript 5.9 cannot read `readonly.Outputs`, and 7.1 can.
        "infer" | "keyof" | "readonly" | "unique" => true,
        _ => RESERVED.contains(&name) || (declared != DeclaredAs::Namespace && TYPE_WORDS.contains(&name)),
    }
}

/// The names `api.ts` uses for what is not the program's: what it imports
/// from the client's package, what it declares, and TypeScript's own.
const USED_BY_API: &[&str] = &[
    "Api", "ApprovalPending", "Array", "ArrayBuffer", "Blob", "CorvidClient", "File", "Page", "Promise", "ROUTES",
    "Record", "RouteShape", "RouteStream", "Routes", "fillPath",
];

/// `name` with each character TypeScript has no place for in a name made
/// an underscore.
pub(crate) fn identifier(name: &str) -> String {
    name.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

/// `name`, with underscores after it until `taken` does not hold it.
pub(crate) fn free(name: String, taken: impl Fn(&str) -> bool) -> String {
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

/// Which generated file a type is written in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WrittenIn {
    Types,
    Api,
}

/// What each type is called in one generated file: the program's records
/// beside the names the file uses itself.
///
/// `types.ts` declares a record under its own name, and reaches the
/// `Array`, `Record` or `File` it hides through `globalThis`. `api.ts`
/// imports a record whose name it uses itself under that name with a `$`,
/// which no Corvid name holds, so nothing an app imports is renamed.
pub(crate) struct TypeNames<'a> {
    /// The program's names, a model's outputs under the model's.
    declared: BTreeMap<&'a str, DeclaredAs>,
    file: WrittenIn,
}

impl<'a> TypeNames<'a> {
    pub(crate) fn in_types(contract: &'a ApplicationContract) -> Self {
        Self::of(contract, WrittenIn::Types)
    }

    pub(crate) fn in_api(contract: &'a ApplicationContract) -> Self {
        Self::of(contract, WrittenIn::Api)
    }

    fn of(contract: &'a ApplicationContract, file: WrittenIn) -> Self {
        let declared = contract.types.iter().map(|ty| match split(&ty.name) {
            (model, rest) if !rest.is_empty() => (model, DeclaredAs::Namespace),
            (name, _) if ty.variants.is_empty() => (name, DeclaredAs::Interface),
            (name, _) => (name, DeclaredAs::Type),
        });
        Self { declared: declared.collect(), file }
    }

    /// The name `types.ts` exports the program's type `name` under.
    pub(crate) fn exported(&self, name: &str) -> String {
        let (first, rest) = split(name);
        let refused = self.declared.get(first).is_some_and(|declared| is_refused(first, *declared));
        let first = if refused { free(format!("{first}_"), |other| self.declared.contains_key(other)) } else { first.to_string() };
        format!("{first}{rest}")
    }

    /// The program's type `name`, as this file refers to it.
    pub(crate) fn program_type(&self, name: &str) -> String {
        let (first, rest) = split(name);
        if self.file == WrittenIn::Api && USED_BY_API.contains(&first) {
            return format!("{first}${rest}");
        }
        self.exported(name)
    }

    /// One of TypeScript's own types, as this file refers to it.
    pub(crate) fn built_in(&self, name: &str) -> String {
        if self.hides(name) { format!("globalThis.{name}") } else { name.to_string() }
    }

    /// The client package's `Page`, as this file refers to it.
    pub(crate) fn page(&self) -> &'static str {
        if self.hides("Page") { "Page$" } else { "Page" }
    }

    /// Whether a record this file declares takes the name `name`.
    fn hides(&self, name: &str) -> bool {
        self.file == WrittenIn::Types && self.declared.contains_key(name)
    }

    /// What `api.ts` imports from `types.ts`, in the order `types` has.
    pub(crate) fn imported(&self, types: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut seen = BTreeSet::new();
        types
            .map(|name| split(name).0)
            .filter(|name| seen.insert(*name))
            .map(|name| {
                let (exported, here) = (self.exported(name), self.program_type(name));
                if exported == here { exported } else { format!("{exported} as {here}") }
            })
            .collect()
    }
}

/// A type's name before its first dot, and the rest: a model's outputs are
/// `detector.Outputs`, declared in a namespace named after the model.
fn split(name: &str) -> (&str, &str) {
    name.split_at(name.find('.').unwrap_or(name.len()))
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

    /// A caller imports the record by its own name; only the two files keep
    /// it apart from what they use themselves.
    #[test]
    fn a_record_named_as_the_client_uses_keeps_its_name_for_the_caller() {
        let contract = contract_for(
            "public type Page:\n    n: Int\n\npublic type Array:\n    n: Int\n\npublic type string:\n    n: Int\n\npublic type string_:\n    n: Int\n\npublic type Card:\n    n: Int\n",
        );
        let (types, api) = (TypeNames::in_types(&contract), TypeNames::in_api(&contract));
        assert_eq!((types.program_type("Page").as_str(), types.page()), ("Page", "Page$"));
        assert_eq!((api.program_type("Page").as_str(), api.page()), ("Page$", "Page"));
        assert_eq!((types.built_in("Array").as_str(), types.built_in("Record").as_str()), ("globalThis.Array", "Record"));
        assert_eq!((api.program_type("Array").as_str(), api.built_in("Array").as_str()), ("Array$", "Array"));
        assert_eq!(types.exported("string"), "string__", "`string_` is another record's");
        let named = contract.types.iter().map(|ty| ty.name.as_str());
        assert_eq!(api.imported(named), ["Page as Page$", "Array as Array$", "string__", "string_", "Card"]);
        assert_eq!(api.imported(["pair.Outputs", "pair.Inputs"].into_iter()), ["pair"], "a model's records are in its namespace");
    }

    /// An app imports these names today, so they stay.
    #[test]
    fn a_name_typescript_takes_for_a_type_is_never_changed() {
        let refused = |name| [DeclaredAs::Interface, DeclaredAs::Type, DeclaredAs::Namespace].map(|declared| is_refused(name, declared));
        for taken in ["arguments", "eval", "async", "type", "module", "of", "Order"] {
            assert_eq!(refused(taken), [false; 3], "{taken}");
        }
        assert_eq!((refused("class"), refused("readonly")), ([true; 3], [true; 3]));
        assert_eq!(refused("object"), [true, true, false]);
        assert_eq!(refused("as"), [false, true, false]);
        let contract = contract_for("public type arguments:\n    n: Int\n\npublic type readonly:\n    n: Int\n");
        assert_eq!(TypeNames::in_types(&contract).exported("arguments"), "arguments");
        assert_eq!(TypeNames::in_types(&contract).exported("readonly"), "readonly_");
    }

    #[test]
    fn a_key_that_is_no_name_is_quoted_and_a_reserved_word_is_a_plain_property() {
        assert_eq!((property("new"), read_property("v", "new")), ("new".into(), "v.new".into()));
        assert_eq!((property("first-visit"), read_property("v", "first-visit")), ("\"first-visit\"".into(), "v[\"first-visit\"]".into()));
    }
}
