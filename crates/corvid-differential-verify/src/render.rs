use corvid_ast::{
    AgentDecl, Backoff, BackpressurePolicy, BinaryOp, Block, Decl, DimensionValue, Effect,
    EffectConstraint, EvalAssert, Expr, ExtendMethod, ExtendMethodKind, File, FixtureDecl,
    ImportSource, Literal, MockDecl, Param, PromptDecl, Stmt, ToolDecl, TypeRef, UnaryOp,
    Visibility,
};
use std::collections::BTreeSet;

use crate::{DataCategory, DivergenceClass, DivergenceReport, LatencyLevel, TrustLevel};

pub fn render_file(file: &File) -> String {
    let mut out = String::new();
    for (index, decl) in file.decls.iter().enumerate() {
        if index > 0 {
            out.push_str("\n\n");
        }
        render_decl(decl, 0, &mut out);
    }
    out.push('\n');
    out
}

fn render_decl(decl: &Decl, indent: usize, out: &mut String) {
    match decl {
        Decl::Table(_) | Decl::Database(_) | Decl::Traces(_) => {
            // Never synthesized by rewrite passes; placeholder keeps
            // the renderer total.
            push_indent(indent, out);
            out.push_str("<table or database decl>\n");
        }
        Decl::Fn(_) => {
            // Never synthesized by rewrite passes; placeholder keeps
            // the renderer total.
            push_indent(indent, out);
            out.push_str("<fn decl>
");
        }
        Decl::Import(import) => {
            push_indent(indent, out);
            out.push_str("import ");
            out.push_str(match import.source {
                ImportSource::Python => "python ",
                ImportSource::Model => "model ",
                ImportSource::Corvid | ImportSource::RemoteCorvid | ImportSource::PackageCorvid => {
                    ""
                }
            });
            out.push_str(&render_string_literal(&import.module));
            if let Some(hash) = &import.content_hash {
                out.push_str(" hash:");
                out.push_str(&hash.algorithm);
                out.push(':');
                out.push_str(&hash.hex);
            }
            if let Some(alias) = &import.alias {
                out.push_str(" as ");
                out.push_str(&alias.name);
            }
            if !import.effect_row.effects.is_empty() {
                out.push_str(" effects: ");
                for (index, effect) in import.effect_row.effects.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&effect.name.name);
                }
            }
        }
        Decl::Type(ty) => {
            push_indent(indent, out);
            out.push_str("type ");
            out.push_str(&ty.name.name);
            out.push_str(":\n");
            for (index, field) in ty.fields.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&field.name.name);
                out.push_str(": ");
                out.push_str(&render_type_ref(&field.ty));
            }
        }
        Decl::Store(store) => {
            push_indent(indent, out);
            out.push_str(store.kind.as_str());
            out.push(' ');
            out.push_str(&store.name.name);
            out.push_str(":\n");
            for (index, field) in store.fields.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&field.name.name);
                out.push_str(": ");
                out.push_str(&render_type_ref(&field.ty));
            }
            for (index, policy) in store.policies.iter().enumerate() {
                if !store.fields.is_empty() || index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str("policy ");
                out.push_str(&policy.name.name);
                out.push_str(": ");
                out.push_str(&render_dimension_value(&policy.value));
            }
        }
        Decl::Tool(tool) => render_tool(tool, indent, out),
        Decl::Prompt(prompt) => render_prompt(prompt, indent, out),
        Decl::Agent(agent) => render_agent(agent, indent, out),
        Decl::Eval(eval) => {
            push_indent(indent, out);
            out.push_str("eval ");
            out.push_str(&eval.name.name);
            out.push_str(":\n");
            render_check_approvals(eval.approvals, indent + 1, out);
            render_block(&eval.body, indent + 1, out);
            if !eval.assertions.is_empty() {
                out.push('\n');
            }
            for (index, assertion) in eval.assertions.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&render_eval_assert(assertion));
            }
        }
        Decl::Test(test) => {
            push_indent(indent, out);
            out.push_str("test ");
            out.push_str(&test.name.name);
            if let Some(path) = &test.trace_fixture {
                out.push_str(" from_trace ");
                out.push_str(&format!("{path:?}"));
            }
            out.push_str(":\n");
            render_check_approvals(test.approvals, indent + 1, out);
            render_test_caller(test.caller.as_ref(), indent + 1, out);
            render_block(&test.body, indent + 1, out);
            if !test.assertions.is_empty() {
                out.push('\n');
            }
            for (index, assertion) in test.assertions.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&render_eval_assert(assertion));
            }
        }
        Decl::Fixture(fixture) => render_fixture(fixture, indent, out),
        Decl::Mock(mock) => render_mock(mock, indent, out),
        Decl::Extend(extend) => {
            push_indent(indent, out);
            out.push_str("extend ");
            out.push_str(&extend.type_name.name);
            out.push_str(":\n");
            for (index, method) in extend.methods.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                render_extend_method(method, indent + 1, out);
            }
        }
        Decl::Effect(effect) => {
            push_indent(indent, out);
            out.push_str("effect ");
            out.push_str(&effect.name.name);
            out.push_str(":\n");
            for (index, dimension) in effect.dimensions.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&dimension.name.name);
                out.push_str(": ");
                out.push_str(&render_dimension_value(&dimension.value));
            }
        }
        Decl::Model(model) => {
            push_indent(indent, out);
            out.push_str("model ");
            out.push_str(&model.name.name);
            out.push_str(":\n");
            for (index, field) in model.fields.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                out.push_str(&field.name.name);
                out.push_str(": ");
                out.push_str(&render_dimension_value(&field.value));
            }
        }
        Decl::Server(server) => {
            push_indent(indent, out);
            out.push_str("server ");
            out.push_str(&server.name.name);
            out.push_str(":\n");
            for (index, route) in server.routes.iter().enumerate() {
                if index > 0 {
                    out.push('\n');
                }
                push_indent(indent + 1, out);
                if route.is_live() {
                    // `live "/path" -> Row`, the form it was written in.
                    out.push_str("live ");
                    out.push_str(&render_string_literal(&written_path(route)));
                    out.push_str(" -> ");
                    out.push_str(&route.response.live_row().map(render_type_ref).unwrap_or_default());
                    if let Some(policy) = &route.policy {
                        render_route_policy(policy, out);
                    }
                    out.push_str(":
");
                    render_block(&route.body, indent + 2, out);
                    continue;
                }
                out.push_str("route ");
                out.push_str(route.method.as_str());
                out.push(' ');
                out.push_str(&render_string_literal(&written_path(route)));
                if let Some(query_ty) = &route.query_ty {
                    out.push_str(" query ");
                    out.push_str(&render_type_ref(query_ty));
                }
                if let Some(body_ty) = &route.body_ty {
                    out.push_str(if route.form_encoded { " form " } else { " body " });
                    out.push_str(&render_type_ref(body_ty));
                }
                match route.response.kind {
                    corvid_ast::RouteResponseKind::Html => out.push_str(" -> html"),
                    corvid_ast::RouteResponseKind::Media(media) => {
                        out.push_str(&format!(" -> {} {}", media.kind().word(), media.format().name));
                    }
                    corvid_ast::RouteResponseKind::Json | corvid_ast::RouteResponseKind::Live => {
                        out.push_str(" -> json ");
                        out.push_str(&render_type_ref(&route.response.ty));
                    }
                }
                if !route.effect_row.effects.is_empty() {
                    out.push_str(" uses ");
                    out.push_str(&render_effect_row_names(&route.effect_row.effects));
                }
                if let Some(policy) = &route.policy {
                    render_route_policy(policy, out);
                }
                out.push_str(":\n");
                render_block(&route.body, indent + 2, out);
            }
        }
        Decl::Schedule(schedule) => {
            push_indent(indent, out);
            out.push_str("schedule ");
            out.push_str(&render_string_literal(&schedule.cron));
            out.push_str(" zone ");
            out.push_str(&render_string_literal(&schedule.zone));
            out.push_str(" -> ");
            out.push_str(&schedule.target.name);
            out.push('(');
            for (index, arg) in schedule.args.iter().enumerate() {
                if index > 0 {
                    out.push_str(", ");
                }
                out.push_str(&render_expr(arg));
            }
            out.push(')');
            if !schedule.effect_row.effects.is_empty() {
                out.push_str(" uses ");
                out.push_str(&render_effect_row_names(&schedule.effect_row.effects));
            }
        }
        Decl::Identity(identity) => render_identity(identity, indent, out),
        Decl::Connector(connector) => render_connector(connector, indent, out),
    }
}

fn render_route_policy(policy: &corvid_ast::RoutePolicy, out: &mut String) {
    let mut items = Vec::new();
    if policy.authenticated {
        items.push("authenticated".to_string());
    }
    for role in &policy.roles {
        items.push(format!("role({})", render_string_literal(role)));
    }
    for perm in &policy.permissions {
        items.push(format!("permission({})", render_string_literal(perm)));
    }
    if !items.is_empty() {
        out.push_str(" requires ");
        out.push_str(&items.join(" and "));
    }
}

fn render_identity(identity: &corvid_ast::IdentityDecl, indent: usize, out: &mut String) {
    use corvid_ast::ProviderKind;
    push_indent(indent, out);
    out.push_str("identity ");
    out.push_str(&identity.name.name);
    out.push_str(":\n");
    for provider in &identity.providers {
        push_indent(indent + 1, out);
        match &provider.kind {
            ProviderKind::Oidc { discovery_url, alias } => {
                out.push_str("provider oidc ");
                out.push_str(&render_string_literal(discovery_url));
                out.push_str(" as ");
                out.push_str(&alias.name);
            }
            other => {
                out.push_str("provider ");
                out.push_str(&other.wire_name());
            }
        }
        out.push('\n');
    }
    if let Some(provisioning) = &identity.provisioning {
        use corvid_ast::{FirstLoginPolicy, TenantAssignment};
        push_indent(indent + 1, out);
        out.push_str("provisioning:\n");
        push_indent(indent + 2, out);
        let first_login = match provisioning.first_login {
            FirstLoginPolicy::Open => "open",
            FirstLoginPolicy::Invited => "invited",
            FirstLoginPolicy::ApprovalRequired => "approval_required",
        };
        out.push_str(&format!("first_login: {first_login}\n"));
        push_indent(indent + 2, out);
        match &provisioning.tenant {
            TenantAssignment::Fixed(id) => {
                out.push_str(&format!("tenant: fixed({})\n", render_string_literal(id)));
            }
            TenantAssignment::FromInvitation => {
                out.push_str("tenant: from_invitation\n");
            }
            TenantAssignment::ClaimMapping { claim, allowlist } => {
                out.push_str(&format!(
                    "tenant: from_claim({}) allow {}\n",
                    render_string_literal(claim),
                    render_string_literal(&allowlist.join(", "))
                ));
            }
        }
        if let Some(default_role) = &provisioning.default_role {
            push_indent(indent + 2, out);
            out.push_str(&format!("default_role: {default_role}\n"));
        }
    }
    if !identity.roles.is_empty() {
        push_indent(indent + 1, out);
        out.push_str("roles:\n");
        for role in &identity.roles {
            push_indent(indent + 2, out);
            out.push_str(&format!(
                "{}: {}\n",
                role.name,
                render_string_literal(&role.permissions.join(", "))
            ));
        }
    }
    if let Some(session) = &identity.session {
        push_indent(indent + 1, out);
        out.push_str("session:\n");
        if let Some(secs) = session.lifetime_secs {
            push_indent(indent + 2, out);
            out.push_str(&format!("lifetime: {secs}s\n"));
        }
        push_indent(indent + 2, out);
        out.push_str(&format!("same_site: {}\n", session.cookie.same_site.wire_name()));
        push_indent(indent + 2, out);
        out.push_str(&format!("secure: {}\n", session.cookie.secure));
        push_indent(indent + 2, out);
        out.push_str(&format!("http_only: {}\n", session.cookie.http_only));
        push_indent(indent + 2, out);
        out.push_str(&format!(
            "rotate_on_privilege_change: {}\n",
            session.rotate_on_privilege_change
        ));
        if session.cookie.insecure_opt_out {
            push_indent(indent + 2, out);
            out.push_str("insecure_opt_out: true\n");
        }
    }
    if let Some(linking) = &identity.linking {
        push_indent(indent + 1, out);
        out.push_str("linking:\n");
        push_indent(indent + 2, out);
        out.push_str(&format!("email_match: {}\n", linking.email_match.wire_name()));
        if !linking.verified_domains.is_empty() {
            push_indent(indent + 2, out);
            out.push_str(&format!(
                "verified_domains: {}\n",
                render_string_literal(&linking.verified_domains.join(", "))
            ));
        }
    }
}

fn render_fixture(fixture: &FixtureDecl, indent: usize, out: &mut String) {
    push_indent(indent, out);
    out.push_str("fixture ");
    out.push_str(&fixture.name.name);
    out.push_str(&render_params(&fixture.params));
    out.push_str(" -> ");
    out.push_str(&render_type_ref(&fixture.return_ty));
    out.push_str(":\n");
    render_block(&fixture.body, indent + 1, out);
}

fn render_mock(mock: &MockDecl, indent: usize, out: &mut String) {
    push_indent(indent, out);
    out.push_str("mock ");
    out.push_str(&mock.written_target());
    out.push_str(&render_params(&mock.params));
    out.push_str(" -> ");
    out.push_str(&render_type_ref(&mock.return_ty));
    if !mock.effect_row.effects.is_empty() {
        out.push_str(" uses ");
        out.push_str(&render_effect_row_names(&mock.effect_row.effects));
    }
    out.push_str(":\n");
    render_block(&mock.body, indent + 1, out);
}

fn render_tool(tool: &ToolDecl, indent: usize, out: &mut String) {
    push_indent(indent, out);
    out.push_str("tool ");
    out.push_str(&tool.name.name);
    out.push_str(&render_params(&tool.params));
    out.push_str(" -> ");
    out.push_str(&render_type_ref(&tool.return_ty));
    if matches!(tool.effect, Effect::Dangerous) {
        out.push_str(" dangerous");
    }
    if !tool.effect_row.effects.is_empty() {
        out.push_str(" uses ");
        out.push_str(&render_effect_row_names(&tool.effect_row.effects));
    }
}

fn render_prompt(prompt: &PromptDecl, indent: usize, out: &mut String) {
    push_indent(indent, out);
    out.push_str("prompt ");
    out.push_str(&prompt.name.name);
    out.push_str(&render_params(&prompt.params));
    out.push_str(" -> ");
    out.push_str(&render_type_ref(&prompt.return_ty));
    if !prompt.effect_row.effects.is_empty() {
        out.push_str(" uses ");
        out.push_str(&render_effect_row_names(&prompt.effect_row.effects));
    }
    out.push_str(":\n");
    if let Some(min_confidence) = prompt.stream.min_confidence {
        push_indent(indent + 1, out);
        out.push_str("with min_confidence ");
        out.push_str(&render_float(min_confidence));
        out.push('\n');
    }
    if let Some(max_tokens) = prompt.stream.max_tokens {
        push_indent(indent + 1, out);
        out.push_str("with max_tokens ");
        out.push_str(&max_tokens.to_string());
        out.push('\n');
    }
    if let Some(policy) = &prompt.stream.backpressure {
        push_indent(indent + 1, out);
        out.push_str("with backpressure ");
        out.push_str(&render_backpressure(policy));
        out.push('\n');
    }
    push_indent(indent + 1, out);
    out.push_str(&render_string_literal(&prompt.template));
}

fn render_agent(agent: &AgentDecl, indent: usize, out: &mut String) {
    for constraint in &agent.constraints {
        push_indent(indent, out);
        out.push_str(&render_constraint(constraint));
        out.push('\n');
    }
    push_indent(indent, out);
    out.push_str("agent ");
    out.push_str(&agent.name.name);
    out.push_str(&render_params(&agent.params));
    out.push_str(" -> ");
    out.push_str(&render_type_ref(&agent.return_ty));
    if !agent.effect_row.effects.is_empty() {
        out.push_str(" uses ");
        out.push_str(&render_effect_row_names(&agent.effect_row.effects));
    }
    out.push_str(":\n");
    render_block(&agent.body, indent + 1, out);
}

fn render_extend_method(method: &ExtendMethod, indent: usize, out: &mut String) {
    push_indent(indent, out);
    match method.visibility {
        Visibility::Private => {}
        Visibility::Public => out.push_str("public "),
        Visibility::PublicPackage => out.push_str("public(package) "),
    }
    match &method.kind {
        ExtendMethodKind::Tool(tool) => render_tool(tool, 0, out),
        ExtendMethodKind::Prompt(prompt) => render_prompt(prompt, 0, out),
        ExtendMethodKind::Agent(agent) => render_agent(agent, 0, out),
    }
}

fn render_block(block: &Block, indent: usize, out: &mut String) {
    for (index, stmt) in block.stmts.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        render_stmt(stmt, indent, out);
    }
}

fn render_stmt(stmt: &Stmt, indent: usize, out: &mut String) {
    match stmt {
        Stmt::Assign {
            target, op, value, ..
        } => {
            push_indent(indent, out);
            out.push_str(&render_expr(target));
            out.push_str(match op {
                Some(corvid_ast::BinaryOp::Add) => " += ",
                Some(corvid_ast::BinaryOp::Sub) => " -= ",
                Some(corvid_ast::BinaryOp::Mul) => " *= ",
                Some(corvid_ast::BinaryOp::Div) => " /= ",
                Some(corvid_ast::BinaryOp::Mod) => " %= ",
                _ => " = ",
            });
            out.push_str(&render_expr(value));
            out.push('\n');
        }
        Stmt::Let {
            name, ty, value, ..
        } => {
            push_indent(indent, out);
            out.push_str(&name.name);
            if let Some(ty) = ty {
                out.push_str(": ");
                out.push_str(&render_type_ref(ty));
            }
            out.push_str(" = ");
            out.push_str(&render_expr(value));
        }
        Stmt::Return { value, .. } => {
            push_indent(indent, out);
            out.push_str("return");
            if let Some(value) = value {
                out.push(' ');
                out.push_str(&render_expr(value));
            }
        }
        Stmt::Yield { value, .. } => {
            push_indent(indent, out);
            out.push_str("yield ");
            out.push_str(&render_expr(value));
        }
        Stmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            push_indent(indent, out);
            out.push_str("if ");
            out.push_str(&render_expr(cond));
            out.push_str(":\n");
            render_block(then_block, indent + 1, out);
            if let Some(block) = else_block {
                out.push('\n');
                push_indent(indent, out);
                out.push_str("else:\n");
                render_block(block, indent + 1, out);
            }
        }
        Stmt::For {
            var, iter, body, ..
        } => {
            push_indent(indent, out);
            out.push_str("for ");
            out.push_str(&var.name);
            out.push_str(" in ");
            out.push_str(&render_expr(iter));
            out.push_str(":\n");
            render_block(body, indent + 1, out);
        }
        Stmt::Atomic { body, .. } => {
            push_indent(indent, out);
            out.push_str("atomic:\n");
            render_block(body, indent + 1, out);
        }
        Stmt::While { cond, body, .. } => {
            push_indent(indent, out);
            out.push_str("while ");
            out.push_str(&render_expr(cond));
            out.push_str(":\n");
            render_block(body, indent + 1, out);
        }
        Stmt::Destructure { .. } => {
            push_indent(indent, out);
            out.push_str("<destructure>\n");
        }
        Stmt::Parallel { .. } => {
            push_indent(indent, out);
            out.push_str("<parallel>\n");
        }
        Stmt::Break { .. } => {
            push_indent(indent, out);
            out.push_str("break\n");
        }
        Stmt::Continue { .. } => {
            push_indent(indent, out);
            out.push_str("continue\n");
        }
        Stmt::Pass { .. } => {
            push_indent(indent, out);
            out.push_str("pass\n");
        }
        Stmt::Approve { action, .. } => {
            push_indent(indent, out);
            out.push_str("approve ");
            out.push_str(&render_expr(action));
        }
        Stmt::Expr { expr, .. } => {
            push_indent(indent, out);
            out.push_str(&render_expr(expr));
        }
    }
}

fn render_expr(expr: &Expr) -> String {
    match expr {
        Expr::Literal { value, .. } => render_literal(value),
        Expr::Ident { name, .. } => name.name.clone(),
        Expr::Call { callee, args, .. } => format!(
            "{}({})",
            render_expr(callee),
            args.iter().map(render_expr).collect::<Vec<_>>().join(", ")
        ),
        Expr::FieldAccess { target, field, .. } => {
            format!("{}.{}", render_expr(target), field.name)
        }
        Expr::Index { target, index, .. } => {
            format!("{}[{}]", render_expr(target), render_expr(index))
        }
        Expr::BinOp {
            op, left, right, ..
        } => format!(
            "({} {} {})",
            render_expr(left),
            render_binary_op(*op),
            render_expr(right)
        ),
        Expr::UnOp { op, operand, .. } => {
            format!("({}{})", render_unary_op(*op), render_expr(operand))
        }
        Expr::List { items, .. } => format!(
            "[{}]",
            items.iter().map(render_expr).collect::<Vec<_>>().join(", ")
        ),
        Expr::Match { .. } => {
            // Differential rewrite passes never synthesize or mutate
            // match expressions; a placeholder keeps the renderer
            // total (the verifier skips programs containing match).
            "<match>".to_string()
        }
        Expr::Lambda { .. } => {
            // Same treatment as match: never synthesized by rewrite
            // passes; the placeholder keeps the renderer total.
            "<fn>".to_string()
        }
        // Same treatment as match: rewrite passes never synthesize a fan-out.
        Expr::ParallelFor { .. } => "<parallel for>".to_string(),
        Expr::StructLiteral { .. } => "<struct_literal>".to_string(),
        Expr::MapLiteral { entries, .. } => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(k, v)| format!("{}: {}", render_expr(k), render_expr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Expr::TryPropagate { inner, .. } => format!("{}?", render_expr(inner)),
        Expr::TrustBoundary { inner, .. } => format!("trusted({})", render_expr(inner)),
        Expr::TryRetry {
            body,
            attempts,
            backoff,
            timeout_ms,
            fallback,
            failure,
            ..
        } => {
            // Render every clause the parser reads, in its order:
            // `try X [timeout <ms>] [on error retry ...] [else [name ->] Y]`.
            let mut text = format!("try {}", render_expr(body));
            if let Some(ms) = timeout_ms {
                text.push_str(&format!(" timeout {ms}"));
            }
            if *attempts > 0 {
                text.push_str(&format!(
                    " on error retry {} times backoff {}",
                    attempts,
                    render_backoff(*backoff)
                ));
            }
            if let Some(fallback) = fallback {
                text.push_str(" else ");
                if let Some(failure) = failure {
                    text.push_str(&format!("{} -> ", failure.name));
                }
                text.push_str(&render_expr(fallback));
            }
            text
        }
        Expr::Replay {
            trace,
            arms,
            else_body,
            ..
        } => {
            // One-line rendering for shrink output. Indented
            // multi-line form can land with a dedicated pretty
            // printer later — the shrink harness only needs the
            // shape to be parseable and faithful, not beautiful.
            let mut text = format!("replay {}:", render_expr(trace));
            for arm in arms {
                let capture_tail = match &arm.capture {
                    Some(ident) => format!(" as {}", ident.name),
                    None => String::new(),
                };
                text.push_str(&format!(
                    " when {}{} -> {};",
                    render_replay_pattern(&arm.pattern),
                    capture_tail,
                    render_expr(&arm.body)
                ));
            }
            text.push_str(&format!(" else {}", render_expr(else_body)));
            text
        }
    }
}

fn render_replay_pattern(pattern: &corvid_ast::ReplayPattern) -> String {
    match pattern {
        corvid_ast::ReplayPattern::Llm { prompt, .. } => {
            format!("llm(\"{prompt}\")")
        }
        corvid_ast::ReplayPattern::Tool { tool, arg, .. } => {
            format!("tool(\"{tool}\", {})", render_replay_tool_arg(arg))
        }
        corvid_ast::ReplayPattern::Approve { label, .. } => {
            format!("approve(\"{label}\")")
        }
    }
}

fn render_replay_tool_arg(arg: &corvid_ast::ToolArgPattern) -> String {
    match arg {
        corvid_ast::ToolArgPattern::Wildcard { .. } => "_".into(),
        corvid_ast::ToolArgPattern::StringLit { value, .. } => format!("\"{value}\""),
        corvid_ast::ToolArgPattern::Capture { name, .. } => name.name.clone(),
    }
}

/// A test's or an eval's `approvals:` line, as written.
fn render_check_approvals(approvals: Option<corvid_ast::CheckApprovals>, indent: usize, out: &mut String) {
    let Some(approvals) = approvals else { return };
    push_indent(indent, out);
    out.push_str(match approvals {
        corvid_ast::CheckApprovals::ApproveAll => "approvals: approve all\n",
        corvid_ast::CheckApprovals::DenyAll => "approvals: deny all\n",
    });
}

/// A test's `caller:` line, as written.
fn render_test_caller(caller: Option<&corvid_ast::TestCaller>, indent: usize, out: &mut String) {
    let Some(caller) = caller else { return };
    push_indent(indent, out);
    let person = match &caller.who {
        corvid_ast::TestCallerWho::SignedOut => {
            out.push_str("caller: signed_out\n");
            return;
        }
        corvid_ast::TestCallerWho::Person(person) => person,
    };
    out.push_str("caller:\n");
    let list = |items: Vec<&str>| format!("[{}]", items.iter().map(|item| format!("{item:?}")).collect::<Vec<_>>().join(", "));
    let mut fields = vec![
        format!("id: {:?}", person.id),
        format!("display_name: {:?}", person.display_name),
        format!("permissions: {}", list(person.permissions.iter().map(String::as_str).collect())),
    ];
    if !person.roles.is_empty() {
        fields.push(format!("roles: {}", list(person.roles.iter().map(|role| role.name.as_str()).collect())));
    }
    if let Some(tenant) = &person.tenant {
        fields.push(format!("tenant: {tenant:?}"));
    }
    for field in fields {
        push_indent(indent + 1, out);
        out.push_str(&field);
        out.push('\n');
    }
}

fn render_eval_assert(assertion: &EvalAssert) -> String {
    match assertion {
        // Never synthesized by rewrite passes (46h).
        EvalAssert::Similar { .. } | EvalAssert::Judged { .. } => "<judge assert>".to_string(),
        EvalAssert::Value {
            expr,
            confidence,
            runs,
            ..
        } => {
            let mut text = format!("assert {}", render_expr(expr));
            if let (Some(confidence), Some(runs)) = (confidence, runs) {
                text.push_str(&format!(
                    " with confidence {} over {} runs",
                    render_float(*confidence),
                    runs
                ));
            }
            text
        }
        EvalAssert::Snapshot { expr, .. } => format!("assert_snapshot {}", render_expr(expr)),
        EvalAssert::Called { tool, .. } => format!("assert called {}", tool.name),
        EvalAssert::Approved { label, .. } => format!("assert approved {}", label.name),
        EvalAssert::StopsAt { call, label, .. } => format!("assert {} stops at {}", render_expr(call), label.name),
        EvalAssert::Refused { call, because, .. } => format!("assert refused {} because {}", render_expr(call), because.word()),
        EvalAssert::Cost { op, bound, .. } => {
            format!(
                "assert cost {} ${}",
                render_binary_op(*op),
                // Exact, as written (exact money XM-3b).
                bound
            )
        }
        EvalAssert::Ordering { before, after, .. } => {
            format!("assert called {} before {}", before.name, after.name)
        }
    }
}

fn render_connector(connector: &corvid_ast::ConnectorDecl, indent: usize, out: &mut String) {
    use corvid_ast::{BodyEncoding, ConnectorAuth, Effect, HttpMethod};
    push_indent(indent, out);
    out.push_str("connector ");
    out.push_str(&connector.name.name);
    out.push_str(":\n");

    push_indent(indent + 1, out);
    match &connector.base_url {
        Some(base_url) => out.push_str(&format!("base_url: {}\n", render_string_literal(base_url))),
        None => out.push_str("hosts: allowed_hosts\n"),
    }
    let secret = |s: &corvid_ast::SecretRef| format!("secret({})", render_string_literal(&s.name));
    if let Some(auth) = &connector.auth {
        push_indent(indent + 1, out);
        match auth {
            ConnectorAuth::Bearer(s) => out.push_str(&format!("auth: bearer({})\n", secret(s))),
            ConnectorAuth::Header { name, value } => out.push_str(&format!(
                "auth: header({}, {})\n",
                render_string_literal(name),
                secret(value)
            )),
            ConnectorAuth::Basic { username, password } => out.push_str(&format!(
                "auth: basic({}, {})\n",
                secret(username),
                secret(password)
            )),
        }
    }
    if let Some(secs) = connector.timeout_secs {
        push_indent(indent + 1, out);
        out.push_str(&format!("timeout: {secs}s\n"));
    }
    if let Some(redirects) = connector.redirects {
        push_indent(indent + 1, out);
        out.push_str(&format!("redirects: {}\n", redirects.as_str()));
    }
    if let Some(published) = connector.published {
        push_indent(indent + 1, out);
        out.push_str(if published { "published: yes\n" } else { "published: no\n" });
    }
    if let Some(retry) = connector.retry {
        push_indent(indent + 1, out);
        out.push_str(&format!("retry: {retry}\n"));
    }
    if let Some(rate) = &connector.rate_limit {
        push_indent(indent + 1, out);
        out.push_str(&format!("rate_limit: {} per {}s\n", rate.limit, rate.window_secs));
    }
    if let Some(cb) = connector.circuit_breaker {
        push_indent(indent + 1, out);
        out.push_str(&format!("circuit_breaker: {cb}\n"));
    }
    if !connector.modes.is_empty() {
        push_indent(indent + 1, out);
        let names: Vec<&str> = connector.modes.iter().map(|m| m.as_str()).collect();
        out.push_str(&format!("modes: [{}]\n", names.join(", ")));
    }

    for op in &connector.operations {
        push_indent(indent + 1, out);
        out.push_str("operation ");
        out.push_str(&op.name.name);
        out.push_str(&render_params(&op.params));
        out.push_str(" -> ");
        out.push_str(&render_type_ref(&op.return_ty));
        if matches!(op.effect, Effect::Dangerous) {
            out.push_str(" dangerous");
        }
        if !op.effect_row.effects.is_empty() {
            out.push_str(" uses ");
            out.push_str(&render_effect_row_names(&op.effect_row.effects));
        }
        out.push_str(":\n");
        push_indent(indent + 2, out);
        let method = match op.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
            HttpMethod::Options => "OPTIONS",
        };
        out.push_str(method);
        out.push(' ');
        match &op.url_param {
            Some(url) => out.push_str(&url.name),
            None => out.push_str(&render_string_literal(&op.path)),
        }
        if let Some(query) = &op.query {
            out.push_str(&format!(" query {}", query.name));
        }
        if let Some(body) = &op.body {
            match body.encoding {
                BodyEncoding::Json => out.push_str(&format!(" body {}", body.param.name)),
                BodyEncoding::Form => out.push_str(&format!(" form {}", body.param.name)),
                BodyEncoding::Multipart => out.push_str(&format!(" multipart {}", body.param.name)),
            }
        }
        out.push('\n');
        if op.response_text {
            push_indent(indent + 2, out);
            out.push_str("response: text\n");
        }
        if let Some(format) = op.streams {
            push_indent(indent + 2, out);
            match &op.stream_until {
                Some(until) => out.push_str(&format!("streams: {} until {}\n", format.as_str(), render_string_literal(until))),
                None => out.push_str(&format!("streams: {}\n", format.as_str())),
            }
        }
        if let Some(variant) = &op.on_failure {
            push_indent(indent + 2, out);
            out.push_str(&format!("on failure -> {}\n", variant.name));
        }
        if let Some(corvid_ast::OperationAuth::Bearer(param)) = &op.auth {
            push_indent(indent + 2, out);
            out.push_str(&format!("auth: bearer({})\n", param.name));
        }
        for header in &op.headers {
            push_indent(indent + 2, out);
            let value = match &header.value {
                corvid_ast::OperationHeaderValue::Param(param) => param.name.clone(),
                corvid_ast::OperationHeaderValue::Literal(text) => render_string_literal(text),
            };
            out.push_str(&format!("header {}: {value}\n", render_string_literal(&header.name)));
        }
        if let Some(secs) = op.timeout_secs {
            push_indent(indent + 2, out);
            out.push_str(&format!("timeout: {secs}s\n"));
        }
        for mapping in &op.error_map {
            push_indent(indent + 2, out);
            out.push_str(&format!(
                "on status {} -> {}\n",
                mapping.status, mapping.variant.name
            ));
        }
        if let Some(mock) = &op.mock {
            push_indent(indent + 2, out);
            out.push_str(&format!("mock: {}\n", render_expr(mock)));
        }
        if let Some(protocol) = &op.protocol {
            push_indent(indent + 2, out);
            out.push_str("async:\n");
            push_indent(indent + 3, out);
            out.push_str(&format!("statuses: [{}]\n", protocol.statuses.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")));
            push_indent(indent + 3, out);
            out.push_str(&format!("initial: {}\n", protocol.initial.name));
            push_indent(indent + 3, out);
            out.push_str(&format!("terminal: [{}]\n", protocol.terminal.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")));
            push_indent(indent + 3, out);
            out.push_str(&format!("deadline: {}s\n", protocol.deadline_secs));
            push_indent(indent + 3, out);
            out.push_str(&format!("deadline_target: {}\n", protocol.deadline_target.name));
            push_indent(indent + 3, out);
            // The transport round-trips: without it the rendered source
            // no longer parses, since the declaration is required.
            match &protocol.idempotency.transport {
                corvid_ast::ProtocolIdempotencyTransport::Header(name) => out.push_str(&format!(
                    "idempotency: intent via header {}\n",
                    render_string_literal(name)
                )),
            }
            push_indent(indent + 3, out);
            out.push_str(&format!("poll {} {}\n", protocol.poll.method.as_str(), render_string_literal(&protocol.poll.path)));
            // Slice 52h-3: the optional cancel endpoint round-trips too —
            // its presence is what distinguishes compensation from
            // detach, so dropping it would silently change semantics.
            if let Some(cancel) = &protocol.cancel {
                push_indent(indent + 3, out);
                out.push_str(&format!(
                    "cancel {} {}\n",
                    cancel.method.as_str(),
                    render_string_literal(&cancel.path)
                ));
            }
            push_indent(indent + 3, out);
            match protocol.interval {
                corvid_ast::ProtocolPollInterval::FixedSeconds(seconds) => out.push_str(&format!("every: {seconds}s\n")),
                corvid_ast::ProtocolPollInterval::Adaptive => out.push_str("every: adaptive\n"),
            }
            // The resume posture round-trips. It decides what
            // happens to a real in-flight provider job, so dropping it
            // would both fail to re-parse and silently change semantics.
            push_indent(indent + 3, out);
            out.push_str(&format!(
                "on_protocol_change: {}\n",
                protocol.on_protocol_change.as_str()
            ));
            for state in &protocol.states {
                push_indent(indent + 3, out);
                out.push_str(&format!("state {}:\n", state.name.name));
                for transition in &state.transitions {
                    push_indent(indent + 4, out);
                    out.push_str(&format!("on {} -> {}\n", transition.status.name, transition.target.name));
                }
            }
        }
    }
}

fn render_params(params: &[Param]) -> String {
    let rendered: Vec<String> = params
        .iter()
        .map(|param| format!("{}: {}", param.name.name, render_type_ref(&param.ty)))
        .collect();
    format!("({})", rendered.join(", "))
}

fn render_type_ref(ty: &TypeRef) -> String {
    ty.source_text()
}

fn render_literal(literal: &Literal) -> String {
    match literal {
        Literal::Int(value) => value.to_string(),
        Literal::Float { value, .. } => render_float(*value),
        Literal::String(value) => render_string_literal(value),
        Literal::Bool(value) => value.to_string(),
        Literal::Nothing => "nothing".into(),
        Literal::Duration { count, unit } => format!("{count} {unit}"),
    }
}

fn render_constraint(constraint: &EffectConstraint) -> String {
    match &constraint.value {
        Some(value) => format!(
            "@{}({})",
            constraint.dimension.name,
            render_dimension_value(value)
        ),
        None => format!("@{}", constraint.dimension.name),
    }
}

fn render_dimension_value(value: &DimensionValue) -> String {
    match value {
        DimensionValue::Bool(value) => value.to_string(),
        DimensionValue::Name(name) => name.clone(),
        DimensionValue::Cost(value) => format!("${value}"),
        DimensionValue::Number(value) => render_float(*value),
        DimensionValue::Streaming { backpressure } => {
            format!("streaming({})", render_backpressure(backpressure))
        }
        DimensionValue::ConfidenceGated {
            threshold, above, ..
        } => {
            format!("{above}_if_confident({})", render_float(*threshold))
        }
    }
}

fn render_effect_row_names(effects: &[corvid_ast::EffectRef]) -> String {
    effects
        .iter()
        .map(|effect| effect.name.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_backpressure(policy: &BackpressurePolicy) -> String {
    match policy {
        policy => policy.label(),
    }
}

fn render_backoff(backoff: Backoff) -> String {
    match backoff {
        Backoff::Linear(value) => format!("linear {value}"),
        Backoff::Exponential(value) => format!("exponential {value}"),
    }
}

fn render_binary_op(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::NotEq => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::LtEq => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::GtEq => ">=",
        BinaryOp::And => "and",
        BinaryOp::Or => "or",
    }
}

fn render_unary_op(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Neg => "-",
        UnaryOp::Pos => "+",
        UnaryOp::Not => "not ",
    }
}

/// A `Float` as source writes it: the language's one way of writing a
/// `Float`, which is also a literal for the same number.
fn render_float(value: f64) -> String {
    corvid_ast::float_arith::float_text(value)
}

/// A route's path as its source writes it: the parsed path holds
/// `{board}`, and a typed placeholder is written back as `{board: Int}`.
fn written_path(route: &corvid_ast::HttpRouteDecl) -> String {
    let mut path = route.path.clone();
    for param in &route.path_params {
        let ty = render_type_ref(&param.ty);
        if ty != "String" {
            let plain = format!("{{{}}}", param.name.name);
            path = path.replacen(&plain, &format!("{{{}: {ty}}}", param.name.name), 1);
        }
    }
    path
}

fn render_string_literal(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

fn push_indent(indent: usize, out: &mut String) {
    for _ in 0..indent {
        out.push_str("    ");
    }
}

pub fn render_corpus_grid(reports: &[DivergenceReport]) -> String {
    let mut lines = vec![
        format!(
            "{:<34} {:<7} {:<7} {:<7} {:<7} {:<9}",
            "program", "check", "interp", "native", "replay", "verdict"
        ),
        format!(
            "{:-<34} {:-<7} {:-<7} {:-<7} {:-<7} {:-<9}",
            "", "", "", "", "", ""
        ),
    ];
    for report in reports {
        let interp = &report.reports[1].profile;
        let cells: Vec<_> = report
            .reports
            .iter()
            .map(|tier| {
                if tier.profile == *interp {
                    "agree"
                } else {
                    "diff"
                }
            })
            .collect();
        let verdict = if report.divergences.is_empty() {
            "ok"
        } else {
            "diverges"
        };
        lines.push(format!(
            "{:<34} {:<7} {:<7} {:<7} {:<7} {:<9}",
            report
                .program
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("<unknown>"),
            cells[0],
            cells[1],
            cells[2],
            cells[3],
            verdict
        ));
    }
    lines.join("\n")
}

pub fn render_report(report: &DivergenceReport) -> String {
    let mut lines = vec![format!("{}", report.program.display())];
    for tier in &report.reports {
        lines.push(format!(
            "  {:<11} cost=${:.4} trust={} reversible={} data={} latency={} confidence={:.2}",
            format!("{:?}", tier.tier).to_lowercase(),
            tier.profile.cost,
            render_trust(&tier.profile.trust),
            tier.profile.reversible,
            render_data(&tier.profile.data),
            render_latency(&tier.profile.latency),
            tier.profile.confidence,
        ));
    }
    if report.divergences.is_empty() {
        lines.push("  divergences: none".into());
    } else {
        lines.push(format!("  divergences: {}", report.divergences.len()));
        for divergence in &report.divergences {
            lines.push(format!(
                "    {} [{}]",
                divergence.dimension,
                render_divergence_class(&divergence.classification)
            ));
        }
    }
    lines.join("\n")
}

pub(crate) fn render_trust(level: &TrustLevel) -> String {
    match level {
        TrustLevel::Autonomous => "autonomous".into(),
        TrustLevel::SupervisorRequired => "supervisor_required".into(),
        TrustLevel::HumanRequired => "human_required".into(),
        TrustLevel::Custom(name) => name.clone(),
    }
}

pub(crate) fn render_data(data: &BTreeSet<DataCategory>) -> String {
    if data.is_empty() {
        "none".into()
    } else {
        data.iter()
            .map(|category| category.0.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }
}

pub(crate) fn render_latency(latency: &LatencyLevel) -> String {
    match latency {
        LatencyLevel::Instant => "instant".into(),
        LatencyLevel::Fast => "fast".into(),
        LatencyLevel::Medium => "medium".into(),
        LatencyLevel::Slow => "slow".into(),
        LatencyLevel::Streaming { backpressure } => match backpressure {
            policy => format!("streaming({})", policy.label()),
        },
        LatencyLevel::Custom(name) => name.clone(),
    }
}

fn render_divergence_class(class: &DivergenceClass) -> &'static str {
    match class {
        DivergenceClass::StaticOverapproximated => "static-overapprox",
        DivergenceClass::StaticTooLoose => "static-too-loose",
        DivergenceClass::TierMismatch => "tier-mismatch",
    }
}
