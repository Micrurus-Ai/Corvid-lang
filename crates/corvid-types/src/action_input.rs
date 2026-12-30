//! The shape of an action's input, as every caller outside Corvid code
//! sends it: a form, a JSON client, an assistant, the CLI.
//!
//! A parameter of type `Caller` is the caller, filled from the verified
//! session and never part of the input. Of the other parameters: one of
//! a declared type is the whole input, so `action move_card(move:
//! MoveCard, by: Caller)` reads a `MoveCard` and a form posts `card`, `to`
//! and `position`. Anything else reads an object with one field per
//! parameter: `action rename(card: Int, title: String)` reads `{"card":
//! 3, "title": "..."}`.
//!
//! The contract, the OpenAPI document and `corvid serve` all decide the
//! shape here, so a client is never told one shape and sent through
//! another.

use crate::types::Type;

/// Where actions are served: `POST /actions/<name>`.
pub const ACTIONS_PATH: &str = "/actions/";

/// The hidden form field that carries the CSRF token of a form posted to
/// an action (B10-2b-5). A plain HTML form cannot set the `X-CSRF-Token`
/// header, so `form_for` and `button_for` render this field, the page
/// script fills it from the `corvid_csrf` cookie on submit, and `corvid
/// serve` checks it with the same double-submit rule when the header is
/// absent. It is reserved: no action input may use the name.
pub const CSRF_FORM_FIELD: &str = "corvid_csrf";

/// The hidden form field a form says which `form_for` call drew it in:
/// the number the compiler gave that call
/// (docs/proposals/a-refused-form-keeps-its-buttons-words.md). A form
/// that is refused comes back with the button its source gave it, found
/// by this number among the program's own forms; nothing else is read
/// from the field. It is reserved as [`CSRF_FORM_FIELD`] is.
pub const FORM_NUMBER_FIELD: &str = "corvid_form";

/// The hidden field a form drawn again after a refusal says the page it
/// first came from in
/// (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
/// A refused form is drawn at the address it was posted to, so when it is
/// corrected and sent again the browser's `Referer` names that address,
/// which is no page: without this field the person was sent "back" to
/// `/actions/add_item` and met `405`. It holds a path of this server and
/// is read only from a form posted from the address it is posted to. It
/// is reserved as [`CSRF_FORM_FIELD`] is.
pub const FORM_BACK_FIELD: &str = "corvid_back";

/// Every field a form carries for the server and not for the program,
/// each with what it carries, as an error says it. No input of a form may
/// take one of these names, and every reader of a posted form leaves them
/// out of the input. They are also the only fields a form may carry that
/// the program did not declare: any other is refused by its name
/// (`corvid_public_json::request_text::undeclared_fields`). This list is
/// the one place all three rules read.
pub const FORM_OWN_FIELDS: [(&str, &str); 3] = [(CSRF_FORM_FIELD, "its CSRF token"), (FORM_NUMBER_FIELD, "its own number"), (FORM_BACK_FIELD, "the page it came from")];

/// What a form carries under `name`, when the name is one of the form's
/// own ([`FORM_OWN_FIELDS`]) and so no input may take it.
pub fn form_own_field(name: &str) -> Option<&'static str> {
    FORM_OWN_FIELDS.iter().find(|(reserved, _)| *reserved == name).map(|(_, carries)| *carries)
}

/// A posted form's values without the form's own fields: what is left is
/// the input the program reads.
pub fn leave_out_form_own_fields<V>(given: &mut std::collections::HashMap<String, V>) {
    for (name, _) in FORM_OWN_FIELDS {
        given.remove(name);
    }
}

/// The attribute on a form that posts to a route (not an action) and
/// carries [`CSRF_FORM_FIELD`]. It is how the page script finds the form to
/// fill the field, and how `corvid serve` knows a page needs that script.
pub const ROUTE_FORM_MARK: &str = "data-corvid-route-form";

/// A parameter the server fills with the signed-in caller.
pub fn is_caller(ty: &Type) -> bool {
    *ty == Type::actor()
}

/// The declared type that is the whole input, or `None` when the input
/// is an object with one field per parameter. Caller parameters are not
/// part of the input.
pub fn whole_input_type<'a>(param_types: impl IntoIterator<Item = &'a Type>) -> Option<&'a Type> {
    let mut inputs = param_types.into_iter().filter(|ty| !is_caller(ty));
    match (inputs.next(), inputs.next()) {
        (Some(only), None) if matches!(only, Type::Struct(_) | Type::ImportedStruct(_)) => Some(only),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_resolve::DefId;

    #[test]
    fn one_declared_type_is_the_whole_input() {
        let record = Type::Struct(DefId(4));
        assert_eq!(whole_input_type([&record]), Some(&record));
        let caller = Type::actor();
        assert_eq!(whole_input_type([&record, &caller]), Some(&record), "the caller is not input");
    }

    #[test]
    fn a_forms_own_fields_are_named_once_and_left_out_of_the_input() {
        assert_eq!(form_own_field("corvid_csrf"), Some("its CSRF token"));
        assert_eq!(form_own_field("corvid_form"), Some("its own number"));
        assert_eq!(form_own_field("title"), None);
        let mut given: std::collections::HashMap<String, Vec<String>> =
            ["title", "corvid_csrf", "corvid_form"].into_iter().map(|name| (name.to_string(), vec!["x".to_string()])).collect();
        leave_out_form_own_fields(&mut given);
        assert_eq!(given.keys().collect::<Vec<_>>(), ["title"]);
    }

    #[test]
    fn anything_else_is_one_field_per_parameter() {
        let record = Type::Struct(DefId(4));
        assert_eq!(whole_input_type([&Type::Int]), None);
        assert_eq!(whole_input_type([&record, &Type::Int]), None);
        assert_eq!(whole_input_type(std::iter::empty()), None);
        assert_eq!(whole_input_type([&Type::actor()]), None);
    }
}
