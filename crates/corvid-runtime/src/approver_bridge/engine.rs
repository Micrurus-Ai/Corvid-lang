//! The evaluator an approver loaded from source runs on.
//!
//! The runtime reads, checks and lowers the approver, but cannot run it:
//! the interpreter depends on the runtime, so the runtime cannot depend on
//! the interpreter. The interpreter installs itself here instead
//! (`corvid_vm::approver_engine`), through `corvid-native-runtime` in a
//! compiled library and through the driver in `corvid approver`. There is
//! no second, smaller evaluator: with none installed, an approver is
//! refused by name, never run differently
//! (`docs/proposals/one-approver-evaluator.md`).

use super::{ApprovalSiteInput, ApproverLoadError, CorvidApproverLoadStatus};
use std::sync::OnceLock;

/// What an approver decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApproverVerdict {
    pub accepted: bool,
    pub rationale: String,
}

/// Runs an approver's policy agents.
pub trait ApproverEngine: Send + Sync {
    /// Decide with the policy `agent` in `ir`, for the approval at `site`
    /// whose arguments are `args`, each in its public JSON form.
    /// `approve_site` reads them as `ApprovalArgs`, each as its JSON text;
    /// an `approve_<label>` agent reads each as the type it declares, and
    /// one that does not decode, or a count that differs, is an error.
    fn decide(
        &self,
        ir: &corvid_ir::IrFile,
        agent: &str,
        site: &ApprovalSiteInput,
        args: &[serde_json::Value],
    ) -> Result<ApproverVerdict, String>;
}

static ENGINE: OnceLock<&'static dyn ApproverEngine> = OnceLock::new();

/// Install the evaluator approvers run on. The first one installed stays:
/// there is one interpreter, so a second install is the same engine.
pub fn install_approver_engine(engine: &'static dyn ApproverEngine) {
    let _ = ENGINE.set(engine);
}

/// The installed evaluator, or the refusal that names its absence.
pub(super) fn approver_engine() -> Result<&'static dyn ApproverEngine, ApproverLoadError> {
    ENGINE.get().copied().ok_or_else(|| ApproverLoadError {
        status: CorvidApproverLoadStatus::NoEvaluator,
        message: "this build has no evaluator for approvers loaded from source; link `corvid-native-runtime`, which holds the interpreter".into(),
    })
}
