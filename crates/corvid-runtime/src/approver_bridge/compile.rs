use super::*;

pub(super) fn compile_approver_source(
    source_path: &Path,
) -> Result<RegisteredApprover, ApproverLoadError> {
    // Refused before anything is read when nothing could run it.
    super::engine::approver_engine()?;
    let source = std::fs::read_to_string(source_path).map_err(|err| ApproverLoadError {
        status: CorvidApproverLoadStatus::IoError,
        message: format!("read approver source `{}`: {err}", source_path.display()),
    })?;
    let combined = format!("{APPROVER_PRELUDE}\n{source}");
    let tokens = lex(&combined).map_err(|errs| ApproverLoadError {
        status: CorvidApproverLoadStatus::CompileError,
        message: format!("lex approver source: {errs:?}"),
    })?;
    let (file, parse_errors) = parse_file(&tokens);
    if !parse_errors.is_empty() {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::CompileError,
            message: format!("parse approver source: {parse_errors:?}"),
        });
    }
    let resolved = resolve(&file);
    if !resolved.errors.is_empty() {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::CompileError,
            message: format!("resolve approver source: {:?}", resolved.errors),
        });
    }
    let checked = typecheck_with_config(&file, &resolved, None::<&CorvidConfig>);
    if !checked.errors.is_empty() {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::CompileError,
            message: format!("typecheck approver source: {:?}", checked.errors),
        });
    }
    // Every agent named `approve_...` is a policy: `approve_site` for
    // every approval, `approve_<label>` for one approval alone
    // (approvers OA-2). Each is described for the checks below.
    let mut abi_file = file.clone();
    for decl in &mut abi_file.decls {
        if let Decl::Agent(agent) = decl {
            if is_policy_name(&agent.name.name) {
                agent.extern_abi = Some(ExternAbi::C);
            }
        }
    }
    let ir = lower(&abi_file, &resolved, &checked);
    let effect_decls = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let registry = EffectRegistry::from_decls(&effect_decls);
    let policies = emit_abi(
        &abi_file,
        &resolved,
        &checked,
        &ir,
        &registry,
        &EmitOptions {
            source_path: &source_path.to_string_lossy().replace('\\', "/"),
            source_text: &combined,
            compiler_version: env!("CARGO_PKG_VERSION"),
            generated_at: "1970-01-01T00:00:00Z",
        },
    )
    .agents
    .into_iter()
    .filter(|agent| is_policy_name(&agent.name))
    .collect::<Vec<_>>();
    let fallback = policies.iter().find(|agent| agent.name == APPROVER_AGENT_NAME);
    let per_site = policies.iter().filter(|agent| agent.name != APPROVER_AGENT_NAME).collect::<Vec<_>>();
    let Some(listed) = fallback.or(per_site.first().copied()) else {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::MissingAgent,
            message: format!(
                "no `{APPROVER_AGENT_NAME}` agent, and no `approve_<label>` agent for any one approval, found in approver source"
            ),
        });
    };
    if let Some(fallback) = fallback {
        verify_approver_signature(fallback)?;
    }
    for agent in &per_site {
        verify_per_site_shape(agent)?;
    }
    // In a library, each per-site agent is checked against the approval it
    // decides, and every approval must have a policy. Outside one, as in
    // `corvid approver simulate`, there are no sites to check against, and
    // each argument is still read as its declared type when it arrives.
    if let Ok(labels) = crate::catalog::catalog_approval_labels() {
        check_against_library(&per_site, fallback.is_some(), &labels)?;
    }
    let mut overlay_abi = listed.clone();
    overlay_abi.name = "__corvid_approver".to_string();
    overlay_abi.symbol = "__corvid_approver".to_string();
    overlay_abi.attributes.pub_extern_c = false;
    overlay_abi.attributes.dangerous = false;
    overlay_abi.approval_contract.required = false;
    overlay_abi.approval_contract.labels.clear();
    let signature_json =
        serde_json::to_string_pretty(&overlay_abi).map_err(|err| ApproverLoadError {
            status: CorvidApproverLoadStatus::CompileError,
            message: format!("serialize approver overlay ABI: {err}"),
        })?;
    Ok(RegisteredApprover {
        source_path: source_path.to_path_buf(),
        per_site: per_site.iter().map(|agent| agent.name.clone()).collect(),
        has_fallback: fallback.is_some(),
        policies: policies.clone(),
        abi: overlay_abi,
        ir,
        display_budget_usd: f64::NAN,
        signature_json: signature_json.clone(),
        name_c: CString::new("__corvid_approver").expect("valid approver overlay name"),
        symbol_c: CString::new("__corvid_approver").expect("valid approver overlay symbol"),
        source_file_c: CString::new(source_path.to_string_lossy().replace('\\', "/"))
            .expect("valid approver overlay source path"),
        signature_json_c: CString::new(signature_json).expect("valid approver overlay signature"),
    })
}

/// Whether an approver's agent named `name` is a policy.
fn is_policy_name(name: &str) -> bool {
    name.starts_with("approve_")
}

fn verify_approver_signature(abi: &AbiAgent) -> Result<(), ApproverLoadError> {
    if abi.params.len() != 3 {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::BadSignature,
            message: format!(
                "`{APPROVER_AGENT_NAME}` must take exactly 3 params, got {}",
                abi.params.len()
            ),
        });
    }
    verify_struct(&abi.name, &abi.params[0].ty, "ApprovalSite", "parameter 1 `site`")?;
    verify_struct(&abi.name, &abi.params[1].ty, "ApprovalArgs", "parameter 2 `args`")?;
    verify_struct(&abi.name, &abi.params[2].ty, "ApprovalContext", "parameter 3 `ctx`")?;
    verify_struct(&abi.name, &abi.return_type, "ApprovalDecision", "return type")?;
    Ok(())
}

/// A per-site agent takes `site`, the approval's own arguments, then
/// `ctx`, and returns an `ApprovalDecision`.
fn verify_per_site_shape(abi: &AbiAgent) -> Result<(), ApproverLoadError> {
    let Some((first, rest)) = abi.params.split_first() else {
        return Err(bad_signature(format!(
            "`{}` must take `site: ApprovalSite`, the approval's arguments, then `ctx: ApprovalContext`",
            abi.name
        )));
    };
    let Some(last) = rest.last() else {
        return Err(bad_signature(format!(
            "`{}` must end with `ctx: ApprovalContext`, after the approval's arguments",
            abi.name
        )));
    };
    verify_struct(&abi.name, &first.ty, "ApprovalSite", "parameter 1 `site`")?;
    verify_struct(&abi.name, &last.ty, "ApprovalContext", "its last parameter `ctx`")?;
    verify_struct(&abi.name, &abi.return_type, "ApprovalDecision", "return type")?;
    Ok(())
}

/// Each per-site agent decides an approval the library asks for, taking
/// that approval's arguments by name, order and type; and with no
/// `approve_site`, every approval has an agent of its own.
fn check_against_library(
    per_site: &[&AbiAgent],
    has_fallback: bool,
    labels: &[corvid_abi::AbiApprovalLabel],
) -> Result<(), ApproverLoadError> {
    for agent in per_site {
        let decided = labels
            .iter()
            .filter(|label| corvid_types::approver_agent_for_label(&label.label) == agent.name)
            .collect::<Vec<_>>();
        if decided.is_empty() {
            let mut known = labels.iter().map(|label| label.label.as_str()).collect::<Vec<_>>();
            known.dedup();
            return Err(bad_signature(format!(
                "`{}` decides no approval this library asks for; its approvals are: {}",
                agent.name,
                if known.is_empty() { "none".to_string() } else { known.join(", ") }
            )));
        }
        let takes = &agent.params[1..agent.params.len() - 1];
        for label in decided {
            let same = takes.len() == label.args.len()
                && takes.iter().zip(&label.args).all(|(mine, theirs)| mine.name == theirs.name && mine.ty == theirs.ty);
            if !same {
                return Err(bad_signature(format!(
                    "`{}` must take `site: ApprovalSite`, {}, `ctx: ApprovalContext`, as `approve {}` passes them; it takes {}",
                    agent.name,
                    render_params(&label.args),
                    label.label,
                    render_params(takes)
                )));
            }
        }
    }
    if !has_fallback {
        let mut undecided = labels
            .iter()
            .filter(|label| !per_site.iter().any(|agent| corvid_types::approver_agent_for_label(&label.label) == agent.name))
            .map(|label| label.label.as_str())
            .collect::<Vec<_>>();
        undecided.dedup();
        if !undecided.is_empty() {
            return Err(ApproverLoadError {
                status: CorvidApproverLoadStatus::MissingAgent,
                message: format!(
                    "no policy decides {}: write `{}` for it, or `{APPROVER_AGENT_NAME}` for every approval with no agent of its own",
                    undecided.join(", "),
                    corvid_types::approver_agent_for_label(undecided[0])
                ),
            });
        }
    }
    Ok(())
}

fn render_params(params: &[corvid_abi::AbiParam]) -> String {
    if params.is_empty() {
        return "no arguments".to_string();
    }
    params.iter().map(|param| format!("`{}: {}`", param.name, render_type(&param.ty))).collect::<Vec<_>>().join(", ")
}

fn render_type(ty: &TypeDescription) -> String {
    match ty {
        TypeDescription::Scalar { scalar } => format!("{scalar:?}"),
        TypeDescription::Struct { name } => name.clone(),
        TypeDescription::List { list } => format!("List<{}>", render_type(&list.element)),
        TypeDescription::Option { option } => format!("Option<{}>", render_type(&option.inner)),
        TypeDescription::Result { result } => format!("Result<{}, {}>", render_type(&result.ok), render_type(&result.err)),
        other => format!("{other:?}"),
    }
}

fn bad_signature(message: String) -> ApproverLoadError {
    ApproverLoadError { status: CorvidApproverLoadStatus::BadSignature, message }
}

fn verify_struct(
    agent: &str,
    ty: &TypeDescription,
    expected: &str,
    where_: &str,
) -> Result<(), ApproverLoadError> {
    match ty {
        TypeDescription::Struct { name } if name == expected => Ok(()),
        other => Err(bad_signature(format!("`{agent}` {where_} must be `{expected}`, got `{}`", render_type(other)))),
    }
}

pub(super) fn validate_approver_safety(
    abi: &AbiAgent,
    max_budget_usd_per_call: f64,
) -> Result<(), ApproverLoadError> {
    if abi.attributes.dangerous {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::Unsafe,
            message: "approver may not be `@dangerous`".to_string(),
        });
    }
    if abi
        .effects
        .trust_tier
        .as_deref()
        .map(|tier| tier != "autonomous")
        .unwrap_or(false)
    {
        return Err(ApproverLoadError {
            status: CorvidApproverLoadStatus::Unsafe,
            message: "approver trust tier must be `autonomous`".to_string(),
        });
    }
    if max_budget_usd_per_call > 0.0 {
        // Compared exactly: the host's ceiling crosses the C interface as
        // a number and is read as the amount it was written as (exact
        // money XM-3b); a ceiling that is not an amount holds to nothing.
        let ceiling = corvid_decimal::Decimal::from_float(max_budget_usd_per_call).unwrap_or(corvid_decimal::Decimal::ZERO);
        let budget = abi
            .budget
            .as_ref()
            .map(|budget| budget.usd_per_call)
            .or_else(|| abi.effects.cost.as_ref().map(|cost| cost.projected_usd))
            .unwrap_or(corvid_decimal::Decimal::ZERO);
        if budget > ceiling {
            return Err(ApproverLoadError {
                status: CorvidApproverLoadStatus::OverBudget,
                message: format!("approver budget ${budget} exceeds host ceiling ${ceiling}"),
            });
        }
    }
    Ok(())
}
