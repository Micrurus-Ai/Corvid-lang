//! The check a native action that takes a `Caller` makes on entry (shared
//! actions): the caller's roles and permissions
//! against the action's `requires`, by the comparison the interpreter makes
//! on every call (`route_policy::missing_authority`). A caller without the
//! authority stops the run with `insufficient_authority`, which a served
//! route answers as `corvid serve` does: 403 and its sentence.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use serde::Deserialize;

use crate::abi::CorvidString;

/// The action's name and `requires`, as codegen embeds them.
#[derive(Deserialize)]
struct ActionPolicy {
    action: String,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    permissions: Vec<String>,
}

/// Hold `caller` against the action's `requires`, stopping the run when it
/// lacks any of it. Returns 0.
///
/// # Safety
/// `caller` must be a live value of the `Caller` type `plan`, `plan_len`
/// and `typeinfos` describe; `policy` a live Corvid string holding the
/// action's policy as codegen writes it.
#[no_mangle]
pub unsafe extern "C" fn corvid_action_check_caller(caller: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void, policy: CorvidString) -> i64 {
    // SAFETY: the caller promises `policy` is a live Corvid string.
    let policy: ActionPolicy = serde_json::from_str(unsafe { policy.as_str() })
        .unwrap_or_else(|error| super::native_scalar::runtime_trap(&format!("internal compiler error: an action's policy does not read: {error}")));
    // SAFETY: the caller promises `caller` is a live value of the type the
    // plan describes.
    let caller = unsafe { super::typed_json::native_value_to_json(caller, plan, plan_len, typeinfos) }
        .unwrap_or_else(|error| super::native_scalar::runtime_trap(&format!("internal compiler error: a `Caller` does not read: {error}")));
    let held = |field: &str| -> Vec<String> {
        caller.get(field).and_then(|items| items.as_array()).map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect()).unwrap_or_default()
    };
    let requires = corvid_ir::IrRoutePolicy { authenticated: false, roles: policy.roles, permissions: policy.permissions };
    if let Some(missing) = crate::route_policy::missing_authority(&requires, &held("roles"), &held("permissions")) {
        let id = caller.get("id").and_then(|id| id.as_str()).unwrap_or_default();
        super::outage::fail_stop_typed(
            format!("corvid: runtime error: {}", crate::route_policy::lacks_authority(&policy.action, id, &missing)),
            super::outage::LibraryStop::Error,
            Some(crate::public_failure_text::TypedStop::InsufficientAuthority),
        );
    }
    0
}
