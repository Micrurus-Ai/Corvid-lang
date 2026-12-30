//! Which published types are described twice: once as a request may send
//! them and once as an answer writes them.
//!
//! A server reads more than it writes. A choice whose options carry no
//! data is read from the option's name, `"Summer"`, as well as from the
//! object an answer writes, so its two descriptions differ, and so do
//! those of every type that holds one: a record with such a field, a
//! choice with such a payload. Every other type has one description,
//! shared by requests and answers.
//!
//! Whether a type's own two descriptions differ is asked of the schemas
//! themselves (`corvid_public_json::schema::sum_sent` against `sum`), so
//! this file holds no second idea of what the decoder reads; it only
//! carries the difference to the types that mention such a type.
//! See `docs/proposals/a-plain-choice-is-its-name-in-json.md`, "What the
//! published schema says".

use std::collections::{BTreeMap, BTreeSet};

use crate::app_contract::ContractType;
use crate::sdk_gen::TypeName;

/// What follows a type's name in the name of its description as a request
/// sends it: `Season.request` beside `Season`. A Corvid type's name holds
/// no `.`, so the two never collide, and OpenAPI allows one in a
/// component's name.
pub const REQUEST_SUFFIX: &str = ".request";

/// The types whose description as a request sends them differs from
/// their description as an answer writes them.
#[derive(Debug, Clone, Default)]
pub struct RequestForms {
    differ: BTreeSet<String>,
}

impl RequestForms {
    /// Work out which of `types` are described twice. `differs_itself`
    /// says whether a type's own two descriptions differ before any type
    /// it mentions is considered; the difference then reaches every type
    /// that mentions one, however far.
    pub(super) fn among(types: &[ContractType], differs_itself: impl Fn(&ContractType) -> bool) -> RequestForms {
        // Who mentions whom, turned round: a type, and the types holding it.
        let mut held_by: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for ty in types {
            let fields = ty.fields.iter().chain(ty.variants.iter().flat_map(|variant| &variant.fields));
            for field in fields {
                let mut mentioned = Vec::new();
                names_in(&TypeName::parse(&field.type_name), &mut mentioned);
                for name in mentioned {
                    held_by.entry(name).or_default().push(&ty.name);
                }
            }
        }
        let mut differ = BTreeSet::new();
        let mut waiting: Vec<&str> = types.iter().filter(|ty| differs_itself(ty)).map(|ty| ty.name.as_str()).collect();
        while let Some(name) = waiting.pop() {
            if differ.insert(name.to_string()) {
                waiting.extend(held_by.get(name).into_iter().flatten().copied());
            }
        }
        RequestForms { differ }
    }

    /// Whether the type `name` is described twice.
    pub fn differs(&self, name: &str) -> bool {
        self.differ.contains(name)
    }

    /// The name of `name`'s description as a request sends it.
    pub fn request_name(&self, name: &str) -> String {
        if self.differs(name) {
            format!("{name}{REQUEST_SUFFIX}")
        } else {
            name.to_string()
        }
    }
}

/// Every name in a type as written: `Card` and `Column` in
/// `Map<String, List<Card>>` beside the wrappers' own.
fn names_in(name: &TypeName, into: &mut Vec<String>) {
    into.push(name.head.clone());
    name.args.iter().for_each(|argument| names_in(argument, into));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_contract::{ContractField, ContractVariant};

    fn field(name: &str, type_name: &str) -> ContractField {
        ContractField {
            name: name.into(),
            type_name: type_name.into(),
            bounds: Default::default(),
            ui: Default::default(),
            upload: None,
            label: None,
            json_key: None,
        }
    }

    fn record(name: &str, fields: &[(&str, &str)]) -> ContractType {
        ContractType { name: name.into(), fields: fields.iter().map(|(name, ty)| field(name, ty)).collect(), variants: vec![] }
    }

    fn choice(name: &str, options: &[(&str, &[&str])]) -> ContractType {
        let variants = options
            .iter()
            .map(|(option, payload)| ContractVariant {
                name: (*option).into(),
                fields: payload.iter().map(|ty| field("of", ty)).collect(),
                status: None,
                ui: Default::default(),
            })
            .collect();
        ContractType { name: name.into(), fields: vec![], variants }
    }

    /// The difference reaches a type through a field, a wrapper, a
    /// choice's payload and a type that names itself, and no further.
    #[test]
    fn a_type_is_described_twice_when_it_holds_one_that_is() {
        let types = [
            choice("Season", &[("Spring", &[]), ("Summer", &[])]),
            record("Trip", &[("season", "Option<Season>"), ("days", "Int")]),
            record("Plan", &[("trips", "Map<String, List<Trip>>")]),
            choice("Step", &[("Wait", &[]), ("Go", &["Trip"])]),
            record("Tree", &[("leaf", "Season"), ("under", "List<Tree>")]),
            record("Note", &[("title", "String"), ("next", "Option<Note>")]),
            record("Stay", &[("note", "Note")]),
        ];
        let forms = RequestForms::among(&types, |ty| ty.name == "Season");
        for twice in ["Season", "Trip", "Plan", "Step", "Tree"] {
            assert!(forms.differs(twice), "{twice}");
            assert_eq!(forms.request_name(twice), format!("{twice}.request"));
        }
        for once in ["Note", "Stay", "Int", "Missing"] {
            assert!(!forms.differs(once), "{once}");
            assert_eq!(forms.request_name(once), once);
        }
    }
}
