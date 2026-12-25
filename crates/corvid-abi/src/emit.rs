use crate::approval_contract::{analyze_agent_approval_contract, collect_all_approval_sites};
use crate::effect_emit::{dim_to_json, emit_effects_from_composed, emit_effects_from_effect_names};
use crate::provenance_emit::emit_provenance_contract;
use crate::schema::{
    AbiAgent, AbiApprovalContract, AbiAttributes, AbiBudget, AbiCostEnvelope, AbiDestructor,
    AbiDestructorKind, AbiDispatch, AbiEffects, AbiField, AbiOwnership, AbiOwnershipMode, AbiParam,
    AbiProgressiveStage, AbiPrompt, AbiProvenanceContract, AbiRouteArm, AbiSourceSpan, AbiStore,
    AbiStoreAccessor, AbiStoreAccessorKind, AbiStoreEffects, AbiStorePolicy, AbiTool, AbiTypeDecl,
    AbiClaimGuarantee, CorvidAbi,
};
use crate::tool_contract::emit_tool_contract;
use crate::type_description::{emit_type_description, StructNames};
use corvid_ast::{
    AgentAttribute, Decl, DimensionValue, File, OwnershipAnnotation, OwnershipMode, PromptDecl,
    Span, StoreDecl, ToolDecl, TypeRef,
};
use corvid_ir::{
    IrAgent, IrCallKind, IrExpr, IrExprKind, IrFile, IrPrompt, IrRoutePattern, IrTool,
    IrVoteStrategy,
};
use corvid_resolve::Resolved;
use corvid_types::{analyze_effects, Checked, EffectRegistry, Type};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub struct EmitOptions<'a> {
    pub source_path: &'a str,
    pub source_text: &'a str,
    pub compiler_version: &'a str,
    pub generated_at: &'a str,
}

pub fn emit_abi(
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    ir: &IrFile,
    registry: &EffectRegistry,
    opts: &EmitOptions<'_>,
) -> CorvidAbi {
    let summaries = analyze_effects(file, resolved, registry, &checked.method_calls)
        .into_iter()
        .map(|summary| (summary.agent_def_id, summary))
        .collect::<HashMap<_, _>>();
    let prompt_map = ir
        .prompts
        .iter()
        .map(|prompt| (prompt.id, prompt))
        .collect::<HashMap<_, _>>();
    let agent_map = ir
        .agents
        .iter()
        .map(|agent| (agent.id, agent))
        .collect::<HashMap<_, _>>();
    let ast_prompts = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Prompt(prompt) => Some((prompt.name.name.clone(), prompt)),
            _ => None,
        })
        .collect::<HashMap<_, _>>();
    let tool_map = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Tool(tool) => Some((tool.name.name.clone(), tool)),
            _ => None,
        })
        .collect::<HashMap<_, _>>();

    // Authoritative struct-name map: `lower_with_modules` appends
    // imported module types under remapped cross-module `DefId`s, which
    // are out of range for the root file's symbol table. Resolving
    // struct names from the IR avoids an out-of-bounds panic when an
    // app field references an imported type (e.g. `auth.Actor`).
    let type_names: StructNames = ir
        .types
        .iter()
        .map(|ty| (ty.id, ty.name.clone()))
        .collect();

    let exported_agent_ids = collect_exported_agent_closure(ir, &agent_map);

    let agents = ir
        .agents
        .iter()
        .filter(|agent| exported_agent_ids.contains(&agent.id))
        .map(|agent| {
            emit_agent(
                agent,
                file,
                resolved,
                checked,
                registry,
                &summaries,
                &prompt_map,
                opts,
                &type_names,
            )
        })
        .collect();

    let prompts = ir
        .prompts
        .iter()
        .map(|prompt| {
            emit_prompt(
                prompt,
                resolved,
                checked,
                registry,
                ast_prompts.get(&prompt.name).copied(),
                &type_names,
            )
        })
        .collect();

    let tools = ir
        .tools
        .iter()
        .map(|tool| {
            emit_tool(
                tool,
                resolved,
                checked,
                registry,
                tool_map.get(&tool.name).copied(),
                &type_names,
            )
        })
        .collect();

    let types = ir
        .types
        .iter()
        .map(|ty| AbiTypeDecl {
            name: ty.name.clone(),
            kind: "struct".to_string(),
            fields: ty
                .fields
                .iter()
                .map(|field| AbiField {
                    name: field.name.clone(),
                    r#type: emit_type_description(&field.ty, resolved, &type_names),
                })
                .collect(),
        })
        .collect();

    let stores = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Store(store) => Some(emit_store(store, resolved, checked, &type_names)),
            _ => None,
        })
        .collect();

    let mut approval_sites = collect_all_approval_sites(file, resolved, registry);
    for site in &mut approval_sites {
        let span = &site.declared_at.source_span;
        site.declared_at.source_line = source_line(opts.source_text, Span::new(span.start, span.end));
    }

    CorvidAbi {
        corvid_abi_version: crate::schema::CORVID_ABI_VERSION,
        compiler_version: opts.compiler_version.to_string(),
        source_path: normalize_source_path(opts.source_path),
        generated_at: opts.generated_at.to_string(),
        agents,
        prompts,
        tools,
        types,
        stores,
        approval_sites,
        claim_guarantees: emit_claim_guarantees(),
        extra: Default::default(),
    }
}

fn emit_claim_guarantees() -> Vec<AbiClaimGuarantee> {
    corvid_guarantees::signed_cdylib_claim_guarantees()
        .map(|guarantee| AbiClaimGuarantee {
            id: guarantee.id.to_string(),
            kind: guarantee.kind.slug().to_string(),
            class: guarantee.class.slug().to_string(),
            phase: guarantee.phase.slug().to_string(),
        })
        .collect()
}

fn emit_store(store: &StoreDecl, resolved: &Resolved, checked: &Checked, names: &StructNames) -> AbiStore {
    let fields = store
        .fields
        .iter()
        .map(|field| AbiField {
            name: field.name.name.clone(),
            r#type: emit_type_description(
                &resolve_typeref_to_type(&field.ty, checked),
                resolved,
                names,
            ),
        })
        .collect::<Vec<_>>();
    AbiStore {
        name: store.name.name.clone(),
        kind: store.kind.as_str().to_string(),
        accessors: emit_store_accessors(store, &fields),
        fields,
        policies: store
            .policies
            .iter()
            .map(|policy| AbiStorePolicy {
                name: policy.name.name.clone(),
                value: dim_to_json(&policy.value),
            })
            .collect(),
        source_span: source_span(store.span),
        effects: AbiStoreEffects {
            read: store.kind.read_effect().to_string(),
            write: store.kind.write_effect().to_string(),
        },
    }
}

fn emit_store_accessors(store: &StoreDecl, fields: &[AbiField]) -> Vec<AbiStoreAccessor> {
    let mut accessors = Vec::new();
    for field in fields {
        let base = format!("{}.{}", store.name.name, field.name);
        accessors.push(AbiStoreAccessor {
            name: format!("{base}.get"),
            field: field.name.clone(),
            kind: AbiStoreAccessorKind::Get,
            value_type: field.r#type.clone(),
            effect: store.kind.read_effect().to_string(),
        });
        accessors.push(AbiStoreAccessor {
            name: format!("{base}.set"),
            field: field.name.clone(),
            kind: AbiStoreAccessorKind::Set,
            value_type: field.r#type.clone(),
            effect: store.kind.write_effect().to_string(),
        });
        accessors.push(AbiStoreAccessor {
            name: format!("{base}.delete"),
            field: field.name.clone(),
            kind: AbiStoreAccessorKind::Delete,
            value_type: field.r#type.clone(),
            effect: store.kind.write_effect().to_string(),
        });
    }
    accessors
}

pub fn normalize_source_path(path: &str) -> String {
    path.replace('\\', "/")
}

/// The type a type reference stands for, as the checker resolved it
/// (`Checked::type_refs`), with aliases expanded and imported types
/// resolved. The ABI reads the same table IR lowering does, so the
/// descriptor can never disagree with the compiled program about a
/// type. The checker records every signature and field position, so a
/// missing entry is a compiler bug.
pub(crate) fn resolve_typeref_to_type(ty: &TypeRef, checked: &Checked) -> Type {
    checked.type_refs.get(&ty.span()).cloned().unwrap_or_else(|| {
        panic!(
            "internal compiler error: the type checker did not record the type reference at {:?}; \
             add its position to `record_signature_types`",
            ty.span()
        )
    })
}
fn emit_agent(
    agent: &IrAgent,
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    registry: &EffectRegistry,
    summaries: &HashMap<corvid_resolve::DefId, corvid_types::AgentEffectSummary>,
    prompt_map: &HashMap<corvid_resolve::DefId, &IrPrompt>,
    opts: &EmitOptions<'_>,
    names: &StructNames,
) -> AbiAgent {
    let ast_agent = file.decls.iter().find_map(|decl| match decl {
        Decl::Agent(ast_agent) if ast_agent.name.name == agent.name => Some(ast_agent),
        _ => None,
    });
    let Some(ast_agent) = ast_agent else {
        return emit_ir_only_agent(agent, resolved, names);
    };
    let summary = summaries.get(&agent.id);
    let approval = analyze_agent_approval_contract(file, resolved, checked, registry, ast_agent, names);
    let effects = summary
        .map(|summary| emit_effects_from_composed(&summary.composed))
        .unwrap_or_default();
    let required_capability =
        summary.and_then(
            |summary| match summary.composed.dimensions.get("capability") {
                Some(DimensionValue::Name(value)) => Some(value.clone()),
                _ => None,
            },
        );
    let declared_return_ty = resolve_typeref_to_type(&ast_agent.return_ty, checked);
    AbiAgent {
        name: agent.name.clone(),
        symbol: agent.name.clone(),
        source_span: source_span(agent.span),
        source_line: source_line(opts.source_text, agent.span),
        params: ast_agent
            .params
            .iter()
            .map(|param| AbiParam {
                name: param.name.name.clone(),
                ty: emit_type_description(
                    &resolve_typeref_to_type(&param.ty, checked),
                    resolved,
                    names,
                ),
                ownership: if ast_agent.extern_abi.is_some() {
                    Some(emit_param_ownership(
                        &param.ty,
                        param.ownership.as_ref(),
                        checked,
                    ))
                } else {
                    None
                },
            })
            .collect(),
        return_type: emit_type_description(&declared_return_ty, resolved, names),
        return_ownership: if ast_agent.extern_abi.is_some() {
            Some(emit_return_ownership(
                &ast_agent.return_ty,
                ast_agent.return_ownership.as_ref(),
                checked,
            ))
        } else {
            None
        },
        effects,
        attributes: AbiAttributes {
            replayable: AgentAttribute::is_replayable(&ast_agent.attributes),
            deterministic: AgentAttribute::is_deterministic(&ast_agent.attributes),
            dangerous: approval.contract.required,
            pub_extern_c: ast_agent.extern_abi.is_some(),
        },
        budget: extract_budget(&ast_agent.constraints),
        required_capability,
        dispatch: infer_agent_dispatch(agent, prompt_map),
        approval_contract: approval.contract,
        provenance: emit_provenance_contract(ast_agent, &declared_return_ty),
    }
}

fn emit_ir_only_agent(agent: &IrAgent, resolved: &Resolved, names: &StructNames) -> AbiAgent {
    AbiAgent {
        name: agent.name.clone(),
        symbol: format!("corvid_agent_{}", agent.name),
        source_span: source_span(agent.span),
        source_line: 0,
        params: agent
            .params
            .iter()
            .map(|param| AbiParam {
                name: param.name.clone(),
                ty: emit_type_description(&param.ty, resolved, names),
                ownership: None,
            })
            .collect(),
        return_type: emit_type_description(&agent.return_ty, resolved, names),
        return_ownership: None,
        effects: AbiEffects::default(),
        attributes: AbiAttributes {
            replayable: false,
            deterministic: false,
            dangerous: false,
            pub_extern_c: matches!(agent.extern_abi, Some(corvid_ir::IrExternAbi::C)),
        },
        budget: agent
            .cost_budget
            .map(|budget| AbiBudget { usd_per_call: budget }),
        required_capability: None,
        dispatch: None,
        approval_contract: AbiApprovalContract {
            required: false,
            labels: Vec::new(),
        },
        provenance: AbiProvenanceContract {
            returns_grounded: matches!(agent.return_ty, Type::Grounded(_)),
            grounded_param_deps: Vec::new(),
        },
    }
}

fn emit_prompt(
    prompt: &IrPrompt,
    resolved: &Resolved,
    checked: &Checked,
    registry: &EffectRegistry,
    ast_prompt: Option<&PromptDecl>,
    names: &StructNames,
) -> AbiPrompt {
    AbiPrompt {
        name: prompt.name.clone(),
        source_span: source_span(prompt.span),
        params: ast_prompt
            .map(|prompt| {
                prompt
                    .params
                    .iter()
                    .map(|param| AbiParam {
                        name: param.name.name.clone(),
                        ty: emit_type_description(
                            &resolve_typeref_to_type(&param.ty, checked),
                            resolved,
                            names,
                        ),
                        ownership: None,
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                prompt
                    .params
                    .iter()
                    .map(|param| AbiParam {
                        name: param.name.clone(),
                        ty: emit_type_description(&param.ty, resolved, names),
                        ownership: None,
                    })
                    .collect()
            }),
        return_type: ast_prompt
            .map(|prompt| {
                emit_type_description(
                    &resolve_typeref_to_type(&prompt.return_ty, checked),
                    resolved,
                    names,
                )
            })
            .unwrap_or_else(|| emit_type_description(&prompt.return_ty, resolved, names)),
        effects: emit_effects_from_effect_names(&prompt.effect_names, registry),
        required_capability: prompt.capability_required.clone(),
        dispatch: emit_prompt_dispatch(prompt),
        cost_envelope: Some(AbiCostEnvelope {
            min_usd: prompt.effect_cost,
            typical_usd: prompt.effect_cost,
            max_usd: prompt.effect_cost,
        }),
        confidence_floor: if prompt.effect_confidence > 0.0 {
            Some(prompt.effect_confidence)
        } else {
            None
        },
        cited_params: ast_prompt
            .and_then(|prompt| prompt.cites_strictly.clone())
            .into_iter()
            .collect(),
    }
}

fn emit_tool(
    tool: &IrTool,
    resolved: &Resolved,
    checked: &Checked,
    registry: &EffectRegistry,
    ast_tool: Option<&ToolDecl>,
    names: &StructNames,
) -> AbiTool {
    AbiTool {
        name: tool.name.clone(),
        symbol: format!("corvid_tool_{}", tool.name),
        params: ast_tool
            .map(|tool_decl| {
                tool_decl
                    .params
                    .iter()
                    .map(|param| AbiParam {
                        name: param.name.name.clone(),
                        ty: emit_type_description(
                            &resolve_typeref_to_type(&param.ty, checked),
                            resolved,
                            names,
                        ),
                        ownership: None,
                    })
                    .collect()
            })
            .unwrap_or_else(|| {
                tool.params
                    .iter()
                    .map(|param| AbiParam {
                        name: param.name.clone(),
                        ty: emit_type_description(&param.ty, resolved, names),
                        ownership: None,
                    })
                    .collect()
            }),
        return_type: ast_tool
            .map(|tool_decl| {
                emit_type_description(
                    &resolve_typeref_to_type(&tool_decl.return_ty, checked),
                    resolved,
                    names,
                )
            })
            .unwrap_or_else(|| emit_type_description(&tool.return_ty, resolved, names)),
        effects: emit_effects_from_effect_names(&tool.effect_names, registry),
        dangerous: ast_tool
            .map(|tool| tool.effect == corvid_ast::Effect::Dangerous)
            .unwrap_or(false),
        contract: ast_tool
            .map(|tool_decl| emit_tool_contract(tool_decl, registry))
            .unwrap_or_default(),
    }
}

fn emit_prompt_dispatch(prompt: &IrPrompt) -> Option<AbiDispatch> {
    if !prompt.progressive.is_empty() {
        return Some(AbiDispatch::Progressive {
            stages: prompt
                .progressive
                .iter()
                .map(|stage| AbiProgressiveStage {
                    model_requires: stage.model_name.clone(),
                    escalate_below_confidence: stage.threshold,
                })
                .collect(),
        });
    }
    if let Some(rollout) = &prompt.rollout {
        return Some(AbiDispatch::Rollout {
            variant: rollout.variant_name.clone(),
            baseline: rollout.baseline_name.clone(),
            variant_percent: rollout.variant_percent,
        });
    }
    if let Some(ensemble) = &prompt.ensemble {
        return Some(AbiDispatch::Ensemble {
            models: ensemble
                .models
                .iter()
                .map(|model| model.name.clone())
                .collect(),
            vote_strategy: match ensemble.vote {
                IrVoteStrategy::Majority => "majority".into(),
            },
        });
    }
    if let Some(adversarial) = &prompt.adversarial {
        return Some(AbiDispatch::Adversarial {
            propose: adversarial.proposer_name.clone(),
            challenge: adversarial.challenger_name.clone(),
            adjudicate: adversarial.adjudicator_name.clone(),
        });
    }
    if !prompt.route.is_empty() {
        return Some(AbiDispatch::Route {
            route_arms: prompt
                .route
                .iter()
                .map(|arm| AbiRouteArm {
                    model: arm.model_name.clone(),
                    matcher: match &arm.pattern {
                        IrRoutePattern::Wildcard => "_".into(),
                        IrRoutePattern::Guard(_) => "guard".into(),
                    },
                })
                .collect(),
        });
    }
    None
}

fn infer_agent_dispatch(
    agent: &IrAgent,
    prompt_map: &HashMap<corvid_resolve::DefId, &IrPrompt>,
) -> Option<AbiDispatch> {
    let mut found = None;
    walk_ir_block_for_prompt(&agent.body, prompt_map, &mut found);
    found
}

fn collect_exported_agent_closure(
    ir: &IrFile,
    agent_map: &HashMap<corvid_resolve::DefId, &IrAgent>,
) -> BTreeSet<corvid_resolve::DefId> {
    let mut out = BTreeSet::new();
    let mut stack = ir
        .agents
        .iter()
        .filter(|agent| agent.extern_abi.is_some())
        .map(|agent| agent.id)
        .collect::<Vec<_>>();

    while let Some(agent_id) = stack.pop() {
        if !out.insert(agent_id) {
            continue;
        }
        let Some(agent) = agent_map.get(&agent_id) else {
            continue;
        };
        collect_called_agents_from_block(&agent.body, &mut stack);
    }

    out
}

fn collect_called_agents_from_block(
    block: &corvid_ir::IrBlock,
    stack: &mut Vec<corvid_resolve::DefId>,
) {
    for stmt in &block.stmts {
        match stmt {
            corvid_ir::IrStmt::Let { value, .. }
            | corvid_ir::IrStmt::Expr { expr: value, .. }
            | corvid_ir::IrStmt::Return {
                value: Some(value), ..
            }
            | corvid_ir::IrStmt::Yield { value, .. } => {
                collect_called_agents_from_expr(value, stack)
            }
            corvid_ir::IrStmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                collect_called_agents_from_expr(cond, stack);
                collect_called_agents_from_block(then_block, stack);
                if let Some(else_block) = else_block {
                    collect_called_agents_from_block(else_block, stack);
                }
            }
            corvid_ir::IrStmt::For { iter, body, .. } => {
                collect_called_agents_from_expr(iter, stack);
                collect_called_agents_from_block(body, stack);
            }
            _ => {}
        }
    }
}

fn collect_called_agents_from_expr(expr: &IrExpr, stack: &mut Vec<corvid_resolve::DefId>) {
    match &expr.kind {
        IrExprKind::MapLiteral { keys, values } => {
            for e in keys.iter().chain(values) {
                collect_called_agents_from_expr(e, stack);
            }
        }
        IrExprKind::Match { scrutinee, arms } => {
            collect_called_agents_from_expr(scrutinee, stack);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    collect_called_agents_from_expr(g, stack);
                }
                collect_called_agents_from_expr(&arm.body, stack);
            }
        }
        IrExprKind::Lambda { body, .. } => {
            collect_called_agents_from_expr(body, stack);
        }
        IrExprKind::ParallelFor { iterable, limit, body, .. } => {
            collect_called_agents_from_expr(iterable, stack);
            collect_called_agents_from_expr(limit, stack);
            collect_called_agents_from_expr(body, stack);
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            for (_, v) in fields {
                collect_called_agents_from_expr(v, stack);
            }
            if let Some(s) = spread {
                collect_called_agents_from_expr(s, stack);
            }
        }
        IrExprKind::PageNew { items, next_cursor } => {
            collect_called_agents_from_expr(items, stack);
            collect_called_agents_from_expr(next_cursor, stack);
        }
        IrExprKind::TableOp { args, .. } => {
            for arg in args {
                collect_called_agents_from_expr(arg, stack);
            }
        }
        IrExprKind::TableQuery { filter, nearest, take, .. } => {
            for e in corvid_ir::table_query_operands(filter, nearest, take) {
                collect_called_agents_from_expr(e, stack);
            }
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            collect_called_agents_from_expr(receiver, stack);
            for arg in args {
                collect_called_agents_from_expr(arg, stack);
            }
        }
        IrExprKind::Call { kind, args, .. } => {
            if let IrCallKind::Agent { def_id } = kind {
                stack.push(*def_id);
            }
            for arg in args {
                collect_called_agents_from_expr(arg, stack);
            }
        }
        IrExprKind::FieldAccess { target, .. }
        | IrExprKind::UnwrapGrounded { value: target }
        | IrExprKind::UnOp {
            operand: target, ..
        }
        | IrExprKind::WrappingUnOp {
            operand: target, ..
        }
        | IrExprKind::WeakNew { strong: target }
        | IrExprKind::WeakUpgrade { weak: target }
        | IrExprKind::StreamSplitBy { stream: target, .. }
        | IrExprKind::StreamMerge { groups: target, .. }
        | IrExprKind::StreamOrderedBy { stream: target, .. }
        | IrExprKind::StreamResumeToken { stream: target }
        | IrExprKind::ResumeStream { token: target, .. }
        | IrExprKind::ResultOk { inner: target }
        | IrExprKind::ResultErr { inner: target }
        | IrExprKind::OptionSome { inner: target }
        | IrExprKind::Ask { prompt: target, .. }
        | IrExprKind::Choose { options: target }
        | IrExprKind::TryPropagate { inner: target } => {
            collect_called_agents_from_expr(target, stack)
        }
        IrExprKind::Index { target, index }
        | IrExprKind::BinOp {
            left: target,
            right: index,
            ..
        }
        | IrExprKind::WrappingBinOp {
            left: target,
            right: index,
            ..
        } => {
            collect_called_agents_from_expr(target, stack);
            collect_called_agents_from_expr(index, stack);
        }
        IrExprKind::List { items } => {
            for item in items {
                collect_called_agents_from_expr(item, stack);
            }
        }
        IrExprKind::TrustBoundary { inner: body, .. } => {
            collect_called_agents_from_expr(body, stack)
        }
        IrExprKind::Outage(corvid_ir::IrOutage::Checked(body) | corvid_ir::IrOutage::PendingFor(body)) => {
            collect_called_agents_from_expr(body, stack)
        }
        IrExprKind::Outage(_) => {}
        IrExprKind::TryRetry { body, fallback, .. } => {
            collect_called_agents_from_expr(body, stack);
            if let Some(fallback) = fallback {
                collect_called_agents_from_expr(fallback, stack);
            }
        }
        IrExprKind::Replay {
            trace,
            arms,
            else_body,
        } => {
            collect_called_agents_from_expr(trace, stack);
            for arm in arms {
                collect_called_agents_from_expr(&arm.body, stack);
            }
            collect_called_agents_from_expr(else_body, stack);
        }
        IrExprKind::Literal(_)
        | IrExprKind::Local { .. }
        | IrExprKind::Decl { .. }
        | IrExprKind::OptionNone => {}
    }
}

fn walk_ir_block_for_prompt(
    block: &corvid_ir::IrBlock,
    prompt_map: &HashMap<corvid_resolve::DefId, &IrPrompt>,
    found: &mut Option<AbiDispatch>,
) {
    for stmt in &block.stmts {
        match stmt {
            corvid_ir::IrStmt::Let { value, .. }
            | corvid_ir::IrStmt::Expr { expr: value, .. }
            | corvid_ir::IrStmt::Return {
                value: Some(value), ..
            }
            | corvid_ir::IrStmt::Yield { value, .. } => {
                walk_ir_expr_for_prompt(value, prompt_map, found)
            }
            corvid_ir::IrStmt::If {
                cond,
                then_block,
                else_block,
                ..
            } => {
                walk_ir_expr_for_prompt(cond, prompt_map, found);
                walk_ir_block_for_prompt(then_block, prompt_map, found);
                if let Some(else_block) = else_block {
                    walk_ir_block_for_prompt(else_block, prompt_map, found);
                }
            }
            corvid_ir::IrStmt::For { iter, body, .. } => {
                walk_ir_expr_for_prompt(iter, prompt_map, found);
                walk_ir_block_for_prompt(body, prompt_map, found);
            }
            _ => {}
        }
        if found.is_some() {
            return;
        }
    }
}

fn walk_ir_expr_for_prompt(
    expr: &IrExpr,
    prompt_map: &HashMap<corvid_resolve::DefId, &IrPrompt>,
    found: &mut Option<AbiDispatch>,
) {
    if found.is_some() {
        return;
    }
    match &expr.kind {
        IrExprKind::MapLiteral { keys, values } => {
            for e in keys.iter().chain(values) {
                walk_ir_expr_for_prompt(e, prompt_map, found);
            }
        }
        IrExprKind::Match { scrutinee, arms } => {
            walk_ir_expr_for_prompt(scrutinee, prompt_map, found);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    walk_ir_expr_for_prompt(g, prompt_map, found);
                }
                walk_ir_expr_for_prompt(&arm.body, prompt_map, found);
            }
        }
        IrExprKind::Lambda { body, .. } => {
            walk_ir_expr_for_prompt(body, prompt_map, found);
        }
        IrExprKind::ParallelFor { iterable, limit, body, .. } => {
            walk_ir_expr_for_prompt(iterable, prompt_map, found);
            walk_ir_expr_for_prompt(limit, prompt_map, found);
            walk_ir_expr_for_prompt(body, prompt_map, found);
        }
        IrExprKind::StructLiteral { fields, spread, .. } => {
            for (_, v) in fields {
                walk_ir_expr_for_prompt(v, prompt_map, found);
            }
            if let Some(s) = spread {
                walk_ir_expr_for_prompt(s, prompt_map, found);
            }
        }
        IrExprKind::PageNew { items, next_cursor } => {
            walk_ir_expr_for_prompt(items, prompt_map, found);
            walk_ir_expr_for_prompt(next_cursor, prompt_map, found);
        }
        IrExprKind::TableOp { args, .. } => {
            for arg in args {
                walk_ir_expr_for_prompt(arg, prompt_map, found);
            }
        }
        IrExprKind::TableQuery { filter, nearest, take, .. } => {
            for e in corvid_ir::table_query_operands(filter, nearest, take) {
                walk_ir_expr_for_prompt(e, prompt_map, found);
            }
        }
        IrExprKind::BuiltinMethod { receiver, args, .. } => {
            walk_ir_expr_for_prompt(receiver, prompt_map, found);
            for arg in args {
                walk_ir_expr_for_prompt(arg, prompt_map, found);
            }
        }
        IrExprKind::Call { kind, args, .. } => {
            if let IrCallKind::Prompt { def_id, .. } = kind {
                if let Some(prompt) = prompt_map.get(def_id) {
                    *found = emit_prompt_dispatch(prompt);
                    if found.is_some() {
                        return;
                    }
                }
            }
            for arg in args {
                walk_ir_expr_for_prompt(arg, prompt_map, found);
            }
        }
        IrExprKind::FieldAccess { target, .. }
        | IrExprKind::UnwrapGrounded { value: target }
        | IrExprKind::UnOp {
            operand: target, ..
        }
        | IrExprKind::WrappingUnOp {
            operand: target, ..
        }
        | IrExprKind::WeakNew { strong: target }
        | IrExprKind::WeakUpgrade { weak: target }
        | IrExprKind::StreamSplitBy { stream: target, .. }
        | IrExprKind::StreamMerge { groups: target, .. }
        | IrExprKind::StreamOrderedBy { stream: target, .. }
        | IrExprKind::StreamResumeToken { stream: target }
        | IrExprKind::ResumeStream { token: target, .. }
        | IrExprKind::ResultOk { inner: target }
        | IrExprKind::ResultErr { inner: target }
        | IrExprKind::OptionSome { inner: target }
        | IrExprKind::Ask { prompt: target, .. }
        | IrExprKind::Choose { options: target }
        | IrExprKind::TryPropagate { inner: target } => {
            walk_ir_expr_for_prompt(target, prompt_map, found)
        }
        IrExprKind::Index { target, index }
        | IrExprKind::BinOp {
            left: target,
            right: index,
            ..
        }
        | IrExprKind::WrappingBinOp {
            left: target,
            right: index,
            ..
        } => {
            walk_ir_expr_for_prompt(target, prompt_map, found);
            walk_ir_expr_for_prompt(index, prompt_map, found);
        }
        IrExprKind::List { items } => {
            for item in items {
                walk_ir_expr_for_prompt(item, prompt_map, found);
            }
        }
        IrExprKind::TrustBoundary { inner: body, .. } => {
            walk_ir_expr_for_prompt(body, prompt_map, found)
        }
        IrExprKind::Outage(corvid_ir::IrOutage::Checked(body) | corvid_ir::IrOutage::PendingFor(body)) => {
            walk_ir_expr_for_prompt(body, prompt_map, found)
        }
        IrExprKind::Outage(_) => {}
        IrExprKind::TryRetry { body, fallback, .. } => {
            walk_ir_expr_for_prompt(body, prompt_map, found);
            if let Some(fallback) = fallback {
                walk_ir_expr_for_prompt(fallback, prompt_map, found);
            }
        }
        IrExprKind::Replay {
            trace,
            arms,
            else_body,
        } => {
            walk_ir_expr_for_prompt(trace, prompt_map, found);
            for arm in arms {
                walk_ir_expr_for_prompt(&arm.body, prompt_map, found);
            }
            walk_ir_expr_for_prompt(else_body, prompt_map, found);
        }
        IrExprKind::Literal(_)
        | IrExprKind::Local { .. }
        | IrExprKind::Decl { .. }
        | IrExprKind::OptionNone => {}
    }
}

fn extract_budget(constraints: &[corvid_ast::EffectConstraint]) -> Option<AbiBudget> {
    constraints.iter().find_map(|constraint| {
        if constraint.dimension.name == "budget" || constraint.dimension.name == "cost" {
            match &constraint.value {
                Some(DimensionValue::Cost(value)) => Some(AbiBudget { usd_per_call: *value }),
                // A plain number, read exactly as the shortest decimal
                // that reads back as it.
                Some(DimensionValue::Number(value)) => corvid_decimal::Decimal::from_float(*value).ok().map(|usd_per_call| AbiBudget { usd_per_call }),
                _ => None,
            }
        } else {
            None
        }
    })
}

fn source_span(span: Span) -> AbiSourceSpan {
    AbiSourceSpan {
        start: span.start,
        end: span.end,
    }
}

fn source_line(source: &str, span: Span) -> u32 {
    let mut line = 1u32;
    for (index, ch) in source.char_indices() {
        if index >= span.start {
            break;
        }
        if ch == '\n' {
            line += 1;
        }
    }
    line
}

fn emit_param_ownership(
    ty: &TypeRef,
    declared: Option<&OwnershipAnnotation>,
    checked: &Checked,
) -> AbiOwnership {
    if let Some(declared) = declared {
        return emit_declared_ownership(declared, None);
    }
    match resolve_typeref_to_type(ty, checked) {
        Type::String | Type::TraceId => AbiOwnership {
            mode: AbiOwnershipMode::Borrowed,
            lifetime: Some("call".to_string()),
            destructor: None,
        },
        _ => AbiOwnership {
            mode: AbiOwnershipMode::Owned,
            lifetime: None,
            destructor: None,
        },
    }
}

fn emit_return_ownership(
    ty: &TypeRef,
    declared: Option<&OwnershipAnnotation>,
    checked: &Checked,
) -> AbiOwnership {
    let inferred_destructor = match resolve_typeref_to_type(ty, checked) {
        Type::String | Type::TraceId => Some(AbiDestructor {
            kind: AbiDestructorKind::Drop,
            symbol: "corvid_free_string".to_string(),
        }),
        Type::Grounded(_) => Some(AbiDestructor {
            kind: AbiDestructorKind::Release,
            symbol: "corvid_grounded_release".to_string(),
        }),
        _ => None,
    };
    if let Some(declared) = declared {
        return emit_declared_ownership(declared, inferred_destructor);
    }
    AbiOwnership {
        mode: AbiOwnershipMode::Owned,
        lifetime: None,
        destructor: inferred_destructor,
    }
}

fn emit_declared_ownership(
    declared: &OwnershipAnnotation,
    inferred_destructor: Option<AbiDestructor>,
) -> AbiOwnership {
    AbiOwnership {
        mode: match declared.mode {
            OwnershipMode::Owned => AbiOwnershipMode::Owned,
            OwnershipMode::Borrowed => AbiOwnershipMode::Borrowed,
            OwnershipMode::Shared => AbiOwnershipMode::Shared,
            OwnershipMode::Static => AbiOwnershipMode::Static,
        },
        lifetime: declared.lifetime.clone().or_else(|| {
            if matches!(declared.mode, OwnershipMode::Borrowed) {
                Some("call".to_string())
            } else {
                None
            }
        }),
        destructor: match declared.mode {
            OwnershipMode::Owned | OwnershipMode::Shared => inferred_destructor,
            OwnershipMode::Borrowed | OwnershipMode::Static => None,
        },
    }
}
