//! The interpreter as the evaluator approvers loaded from source run on.
//!
//! `corvid-runtime` reads, checks and lowers an approver but cannot run
//! it, because this crate depends on the runtime. This engine runs the
//! approver's policy agents, `approve_site` and each `approve_<label>`,
//! with the interpreter every program runs on, so an approver can use the whole language
//! (`docs/proposals/one-approver-evaluator.md`). It is installed by
//! `corvid-native-runtime` in a compiled library and by the driver for
//! `corvid approver`.

use crate::conv::json_to_value;
use crate::interp::{build_struct, run_agent};
use crate::value::{BoxedValue, ListValue, Value};
use corvid_ir::{IrFile, IrType};
use corvid_resolve::DefId;
use std::collections::HashMap;
use corvid_runtime::approver_bridge::{install_approver_engine, ApprovalSiteInput, ApproverEngine, ApproverVerdict};
use corvid_runtime::Runtime;

/// The interpreter as an approver engine.
pub struct InterpreterApprover;

/// Install the interpreter as the engine approvers loaded from source run
/// on. Installing it again changes nothing.
pub fn install() {
    static ENGINE: InterpreterApprover = InterpreterApprover;
    install_approver_engine(&ENGINE);
}

impl ApproverEngine for InterpreterApprover {
    fn decide(&self, ir: &IrFile, agent: &str, site: &ApprovalSiteInput, values: &[serde_json::Value]) -> Result<ApproverVerdict, String> {
        let record = |name: &str, fields: Vec<(&str, Value)>| -> Result<Value, String> {
            let ty = ir
                .types
                .iter()
                .find(|ty| ty.name == name)
                .ok_or_else(|| format!("the approver has no `{name}` type"))?;
            Ok(build_struct(ty.id, name, fields.into_iter().map(|(field, value)| (field.to_string(), value))))
        };
        let policy = ir
            .agents
            .iter()
            .find(|candidate| candidate.name == agent)
            .ok_or_else(|| format!("the approver has no `{agent}` agent"))?;
        let mut args = vec![record(
            "ApprovalSite",
            vec![
                ("label", Value::String(site.site_name.as_str().into())),
                ("agent_context", Value::String(site.agent_context.as_str().into())),
                ("declared_at_file", Value::String(site.declared_at_file.as_str().into())),
                ("declared_at_line", Value::Int(site.declared_at_line)),
            ],
        )?];
        if agent == "approve_site" {
            let texts = values.iter().map(|value| Value::String(value.to_string().into()));
            args.push(record("ApprovalArgs", vec![("values", Value::List(ListValue::new(texts)))])?);
        } else {
            // Each argument read as the type the policy declares, by the
            // one decoder every tool result and model reply goes through.
            let declared = &policy.params[1..policy.params.len().saturating_sub(1).max(1)];
            if declared.len() != values.len() {
                return Err(format!(
                    "`{agent}` takes {}, but `approve {}` passed {}",
                    corvid_ast::counted(declared.len(), "argument"),
                    site.site_name,
                    values.len()
                ));
            }
            let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
            for (param, value) in declared.iter().zip(values) {
                let decoded = json_to_value(value.clone(), &param.ty, &types_by_id).map_err(|err| {
                    format!("`{agent}` reads `{}` as `{}`, but the approval passed {value}: {err}", param.name, ir.type_name(&param.ty))
                })?;
                args.push(decoded);
            }
        }
        let budget_left = match site.budget_left {
            Some(left) => Value::OptionSome(BoxedValue::new(Value::Decimal(left))),
            None => Value::OptionNone,
        };
        args.push(record(
            "ApprovalContext",
            vec![("trace_run_id", Value::String(site.trace_run_id.as_str().into())), ("budget_left", budget_left)],
        )?);
        let decision = run(ir, agent, args)?;
        let Value::Struct(decision) = decision else {
            return Err(format!("`{agent}` must return an `ApprovalDecision`"));
        };
        let accepted = match decision.get_field("accepted") {
            Some(Value::Bool(accepted)) => accepted,
            _ => return Err("`ApprovalDecision.accepted` must be a `Bool`".into()),
        };
        let rationale = match decision.get_field("rationale") {
            Some(Value::String(rationale)) => rationale.to_string(),
            _ => return Err("`ApprovalDecision.rationale` must be a `String`".into()),
        };
        Ok(ApproverVerdict { accepted, rationale })
    }
}

/// Run the policy `agent` on a thread of its own with its own Tokio runtime: a
/// host's approval call may already be inside one, where blocking on
/// another would panic. The approver runs with no tools, models or
/// approver of its own; it decides from what it is given, and anything it
/// would need approval for, or a person's answer to, is refused rather than
/// asked on the terminal.
fn run(ir: &IrFile, agent: &str, args: Vec<Value>) -> Result<Value, String> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let tokio = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|err| format!("start the approver's runtime: {err}"))?;
                let runtime = Runtime::builder()
                    .approver(std::sync::Arc::new(corvid_runtime::ProgrammaticApprover::always_no()))
                    .human_interactor(std::sync::Arc::new(corvid_runtime::human::ProgrammaticHumanInteractor::new([], [])))
                    .build();
                tokio
                    .block_on(run_agent(ir, agent, args, &runtime))
                    .map_err(|err| format!("the approver failed: {err}"))
            })
            .join()
            .unwrap_or_else(|_| Err("the approver panicked".into()))
    })
}
