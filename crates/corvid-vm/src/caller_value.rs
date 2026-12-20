//! The `Caller` value a program receives: the person a server verified, or
//! the person a test's `caller:` line names. One shape, built here, so a
//! handler and a test read the same fields.

use crate::value::{ListValue, StructValue, Value};
use corvid_resolve::DefId;
use corvid_runtime::route_policy::CallerFacts;

/// `caller` as the `Caller` record: id, tenant, display name, the roles
/// held and every permission held.
pub fn caller_value(caller: &CallerFacts) -> Value {
    let list = |items: &[String]| Value::List(ListValue::new(items.iter().map(|item| Value::String(item.clone().into()))));
    Value::Struct(StructValue::new(
        DefId(0),
        "actor",
        vec![
            ("id".to_string(), Value::String(caller.id.clone().into())),
            ("tenant".to_string(), Value::String(caller.tenant.clone().into())),
            ("display_name".to_string(), Value::String(caller.display_name.clone().into())),
            ("roles".to_string(), list(&caller.roles)),
            ("permissions".to_string(), list(&caller.permissions)),
        ],
    ))
}
