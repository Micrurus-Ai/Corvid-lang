    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    const OK_SRC: &str = r#"
tool get_order(id: String) -> Order
type Order:
    id: String

agent fetch(id: String) -> Order:
    return get_order(id)
"#;

    const BAD_EFFECT_SRC: &str = r#"
tool issue_refund(id: String, amount: Float) -> Receipt dangerous
type Receipt:
    id: String

agent bad(id: String, amount: Float) -> Receipt:
    return issue_refund(id, amount)
"#;

    fn serve_once(path: &'static str, body: impl Into<String>) -> String {
        let body = body.into();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let n = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..n]);
            let status = if request.starts_with(&format!("GET {path} ")) {
                "HTTP/1.1 200 OK"
            } else {
                "HTTP/1.1 404 Not Found"
            };
            let body = if status.contains("200") {
                body.as_str()
            } else {
                "not found"
            };
            write!(
                stream,
                "{status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.as_bytes().len(),
                body
            )
            .unwrap();
        });
        format!("http://{addr}{path}")
    }

    #[test]
    fn clean_source_checks() {
        let r = compile(OK_SRC);
        assert!(r.ok(), "diagnostics: {:?}", r.diagnostics);
    }

    #[test]
    fn analyze_pipeline_accepts_stdlib_tool_calls() {
        // `corvid check` is a TYPE-CHECK command: a program calling
        // stdlib executing tools is valid Corvid (the interpreter
        // tier runs it), so the analyze pipeline must accept what
        // the transpile pipeline refuses. Pins the regression where
        // check rode the transpile pipeline and rejected every
        // stdlib-calling program.
        let src = "\
tool time_now_utc() -> Int

agent main() -> Int:
    return time_now_utc()
";
        let r = super::analyze_with_config_at_path(src, std::path::Path::new("main.cor"), None);
        assert!(
            r.diagnostics.is_empty(),
            "analyze must accept stdlib tool calls; got {:?}",
            r.diagnostics
        );
    }

    /// The retired Python target refused programs that call the
    /// standard library's executing tools or typed Python imports; the
    /// check pipeline accepts both, since the interpreter and native
    /// code run them.
    #[test]
    fn check_accepts_what_only_the_python_target_refused() {
        let r = compile("tool time_now_utc() -> Int\n\nagent main() -> Int:\n    return time_now_utc()\n");
        assert!(r.ok(), "diagnostics: {:?}", r.diagnostics);
    }

    #[test]
    fn missing_approve_surfaces_as_diagnostic() {
        let r = compile(BAD_EFFECT_SRC);
        assert!(!r.ok());
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.message.contains("dangerous") && d.message.contains("issue_refund")),
            "diagnostics: {:?}",
            r.diagnostics
        );
        let hint = r
            .diagnostics
            .iter()
            .find_map(|d| d.hint.clone())
            .expect("expected a hint for the UnapprovedDangerousCall");
        assert!(hint.contains("approve IssueRefund"), "hint was: {hint}");
    }

    #[test]
    fn compile_to_ir_at_path_resolves_imported_struct_signatures() {
        let tmp = tempfile::tempdir().unwrap();
        let types_path = tmp.path().join("types.cor");
        std::fs::write(
            &types_path,
            "\
public type Receipt:
    id: String
",
        )
        .unwrap();
        let main_src = "\
import \"./types\" as t

agent read(r: t.Receipt) -> String:
    return r.id
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("file-backed compile should resolve imported struct");
        let read = ir.agents.iter().find(|agent| agent.name == "read").unwrap();
        match &read.params[0].ty {
            corvid_types::Type::ImportedStruct(imported) => {
                assert_eq!(imported.name, "Receipt");
                assert!(imported.module_path.ends_with("types.cor"));
            }
            other => panic!("expected imported struct param, got {other:?}"),
        }
    }

    #[test]
    fn imported_struct_def_id_keys_the_ir_types_layout_table() {
        // Slice G0-1: the imported-struct *type* must carry the same
        // cross-module-remapped DefId that keys `ir.types` (where
        // `lower_with_modules` appends the imported type's field
        // layout). Before the remap the type carried the original
        // per-module id, missed the table, and native codegen could not
        // resolve the struct's layout.
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("types.cor"),
            "\
public type Receipt:
    id: String
",
        )
        .unwrap();
        let main_src = "\
import \"./types\" as t

agent read(r: t.Receipt) -> String:
    return r.id
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("file-backed compile should resolve imported struct");
        let read = ir.agents.iter().find(|agent| agent.name == "read").unwrap();
        let imported = match &read.params[0].ty {
            corvid_types::Type::ImportedStruct(imported) => imported,
            other => panic!("expected imported struct param, got {other:?}"),
        };
        assert!(
            ir.types
                .iter()
                .any(|ty| ty.id == imported.def_id && ty.name == "Receipt"),
            "imported-struct def_id {:?} must key an ir.types layout entry; ir.types = {:?}",
            imported.def_id,
            ir.types
                .iter()
                .map(|t| (t.id, t.name.clone()))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn compile_to_ir_at_path_reports_private_imported_type() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("hidden.cor"),
            "\
type Internal:
    secret: String
",
        )
        .unwrap();
        let main_src = "\
import \"./hidden\" as h

agent bad(x: h.Internal) -> String:
    return \"no\"
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("private imported type should fail");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("declaration `Internal` in the module imported as `h` is private")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_lowers_qualified_imported_agent_call() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent apply_policy_default() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" as p

agent main() -> Bool:
    return p.apply_policy_default()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("qualified imported agent call should compile");
        let imported = ir
            .agents
            .iter()
            .find(|agent| agent.name == "apply_policy_default")
            .expect("imported agent should be appended to IR");
        let main = ir
            .agents
            .iter()
            .find(|agent| agent.name == "main")
            .expect("main agent");
        let corvid_ir::IrStmt::Return {
            value: Some(value), ..
        } = &main.body.stmts[0]
        else {
            panic!("expected return call");
        };
        let corvid_ir::IrExprKind::Call { kind, .. } = &value.kind else {
            panic!("expected call expression");
        };
        assert!(matches!(
            kind,
            corvid_ir::IrCallKind::Agent { def_id } if *def_id == imported.id
        ));
    }

    #[test]
    fn compile_to_ir_at_path_lowers_import_use_agent_call() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent apply_policy_default() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" use apply_policy_default as apply_policy

agent main() -> Bool:
    return apply_policy()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("import-use agent call should compile");
        let imported = ir
            .agents
            .iter()
            .find(|agent| agent.name == "apply_policy_default")
            .expect("imported agent should be appended to IR");
        let main = ir.agents.iter().find(|agent| agent.name == "main").unwrap();
        let corvid_ir::IrStmt::Return {
            value: Some(value), ..
        } = &main.body.stmts[0]
        else {
            panic!("expected return call");
        };
        let corvid_ir::IrExprKind::Call {
            kind,
            callee_name,
            ..
        } = &value.kind
        else {
            panic!("expected call expression");
        };
        assert_eq!(callee_name, "apply_policy_default");
        assert!(matches!(
            kind,
            corvid_ir::IrCallKind::Agent { def_id } if *def_id == imported.id
        ));
    }

    #[test]
    fn compile_to_ir_at_path_resolves_import_use_type_alias() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("types.cor"),
            "\
public type Receipt:
    id: String
",
        )
        .unwrap();
        let main_src = "\
import \"./types\" use Receipt as ReviewReceipt

agent read(r: ReviewReceipt) -> String:
    return r.id
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("import-use type alias should compile");
        let read = ir.agents.iter().find(|agent| agent.name == "read").unwrap();
        match &read.params[0].ty {
            corvid_types::Type::ImportedStruct(imported) => {
                assert_eq!(imported.name, "Receipt");
                assert!(imported.module_path.ends_with("types.cor"));
            }
            other => panic!("expected imported struct param, got {other:?}"),
        }
    }

    #[test]
    fn compile_to_ir_at_path_rejects_unknown_import_use_member() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent apply_policy_default() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" use missing_policy

agent main() -> Bool:
    return true
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("unknown import-use member should fail");
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("has no declaration named `missing_policy`")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_rejects_import_use_shadowing_local_decl() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("types.cor"),
            "\
public type Receipt:
    id: String
",
        )
        .unwrap();
        let main_src = "\
import \"./types\" use Receipt

type Receipt:
    local_id: String

agent main(r: Receipt) -> String:
    return r.local_id
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("import-use names must not silently shadow local declarations");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("duplicate declaration `Receipt`")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_accepts_import_requires_deterministic() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public @deterministic
agent safe() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @deterministic as p

agent main() -> Bool:
    return p.safe()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("deterministic import contract should accept deterministic public exports");
    }

    #[test]
    fn compile_to_ir_at_path_rejects_import_requires_deterministic_for_agent_export() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent unsafe_policy() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @deterministic as p

agent main() -> Bool:
    return true
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("non-deterministic public export should violate import contract");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("exported agent is not marked `@deterministic`")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_rejects_import_requires_deterministic_for_prompt_export() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public prompt decide() -> Bool:
    \"true\"
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @deterministic as p

agent main() -> Bool:
    return true
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("prompt export should violate deterministic import contract");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("which is not deterministic at a module boundary")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_checks_import_required_budget() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
effect paid:
    cost: $1.00

tool pay() -> String uses paid

public agent expensive() -> String:
    return pay()
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @budget($0.50) as p

agent main() -> String:
    return p.expensive()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("import budget contract should reject expensive exported agent");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("dimension `cost`: constraint requires $0.500, but composed value is $1.000")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_accepts_import_required_budget_within_bound() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
effect paid:
    cost: $1.00

tool pay() -> String uses paid

public agent expensive() -> String:
    return pay()
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @budget($2.00) as p

agent main() -> String:
    return p.expensive()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("import budget contract should accept exported agent within budget");
    }

    #[test]
    fn compile_to_ir_at_path_accepts_import_requires_replayable() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public @replayable
agent replay_safe() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @replayable as p

agent main() -> Bool:
    return p.replay_safe()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("replayable import contract should accept replayable exported agents");
    }

    #[test]
    fn compile_to_ir_at_path_rejects_import_requires_replayable_for_agent_export() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent ordinary() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @replayable as p

agent main() -> Bool:
    return true
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("ordinary exported agent should violate replayable import contract");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("exported agent is not marked `@replayable` or `@deterministic`")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_rejects_import_requires_wrapping_as_noop_contract() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent ordinary() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" requires @wrapping as p

agent main() -> Bool:
    return true
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("wrapping import requirement should be rejected instead of ignored");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("`@wrapping` is an agent execution mode")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_rejects_hash_pinned_import_drift() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent safe() -> Bool:
    return true
",
        )
        .unwrap();
        let wrong = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let main_src = format!(
            "\
import \"./policy\" hash:sha256:{wrong} as p

agent main() -> Bool:
    return true
"
        );
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, &main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(&main_src, &main_path, None)
            .expect_err("drifted pinned import should fail compilation");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("failed content-hash verification")),
            "diagnostics: {diagnostics:?}"
        );
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("review the imported source before updating the pin"))),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn compile_to_ir_at_path_lowers_remote_hash_pinned_import() {
        let tmp = tempfile::tempdir().unwrap();
        let policy_src = "\
public type RemoteReceipt:
    id: String
";
        let digest = crate::import_integrity::sha256_hex(policy_src.as_bytes());
        let url = serve_once("/policy.cor", policy_src);
        let main_src = format!(
            "\
import \"{url}\" hash:sha256:{digest} as p

agent main(r: p.RemoteReceipt) -> String:
    return r.id
"
        );
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, &main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(&main_src, &main_path, None)
            .expect("remote pinned import should compile after hash verification");
        assert!(ir.types.iter().any(|ty| ty.name == "RemoteReceipt"));
        assert!(matches!(
            ir.imports[0].source,
            corvid_ir::IrImportSource::RemoteCorvid
        ));
    }

    #[test]
    fn compile_to_ir_at_path_lowers_package_import_from_lockfile() {
        let tmp = tempfile::tempdir().unwrap();
        let policy_src = "\
public type PackageReceipt:
    id: String
";
        let digest = crate::import_integrity::sha256_hex(policy_src.as_bytes());
        let url = serve_once("/safety-baseline-v2.3.cor", policy_src);
        std::fs::write(
            tmp.path().join("Corvid.lock"),
            format!(
                "\
[[package]]
uri = \"corvid://@anthropic/safety-baseline/v2.3\"
url = \"{url}\"
sha256 = \"{digest}\"
registry = \"https://packages.example.test/index.toml\"
signature = \"unsigned:test-fixture\"
"
            ),
        )
        .unwrap();
        let main_src = "\
import \"corvid://@anthropic/safety-baseline/v2.3\" as safety

agent main(r: safety.PackageReceipt) -> String:
    return r.id
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("locked package import should compile after hash verification");
        assert!(ir.types.iter().any(|ty| ty.name == "PackageReceipt"));
        assert!(matches!(
            ir.imports[0].source,
            corvid_ir::IrImportSource::PackageCorvid
        ));
    }

    #[test]
    fn import_semantic_summary_reports_effect_approval_grounding_and_replayability() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
effect paid:
    cost: $1.00
    trust: human_required

tool lookup() -> String uses retrieval
public tool refund() -> String uses paid

public @replayable
agent summarize() -> Grounded<String>:
    return lookup()
",
        )
        .unwrap();
        let main_path = tmp.path().join("main.cor");
        std::fs::write(
            &main_path,
            "\
import \"./policy\" as p

agent main() -> String:
    return p.refund()
",
        )
        .unwrap();

        let summaries = inspect_import_semantics(&main_path).expect("import summary");
        assert_eq!(summaries.len(), 1);
        let summary = &summaries[0].summary;
        let refund = summary.exports.get("refund").expect("refund export");
        assert!(refund.approval_required);
        assert_eq!(refund.effect_names, vec!["paid".to_string()]);
        let summarize = summary.exports.get("summarize").expect("agent export");
        assert!(summarize.replayable);
        assert!(summarize.grounded_return);
        let agent = summary.agents.get("summarize").expect("agent summary");
        assert!(agent.replayable);
        assert!(agent.grounded_return);
        assert!(agent
            .composed_dimensions
            .contains_key("data"));
    }

    #[test]
    fn render_import_semantic_summaries_includes_developer_flags() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
effect paid:
    cost: $0.25
    trust: human_required

public tool refund() -> String uses paid
",
        )
        .unwrap();
        let main_path = tmp.path().join("main.cor");
        std::fs::write(
            &main_path,
            "\
import \"./policy\" as p

agent main() -> Bool:
    return true
",
        )
        .unwrap();

        let summaries = inspect_import_semantics(&main_path).expect("import summary");
        let rendered = render_import_semantic_summaries(&summaries);
        assert!(rendered.contains("import ./policy ->"));
        assert!(rendered.contains("refund (Tool)"));
        assert!(rendered.contains("approval_required"));
        assert!(rendered.contains("effects=[paid]"));
    }

    #[tokio::test]
    async fn run_with_runtime_executes_qualified_imported_agent_call() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent apply_policy_default() -> Bool:
    return true
",
        )
        .unwrap();
        let main_path = tmp.path().join("main.cor");
        std::fs::write(
            &main_path,
            "\
import \"./policy\" as p

agent main() -> Bool:
    return p.apply_policy_default()
",
        )
        .unwrap();

        let rt = Runtime::builder().build();
        let value = run_with_runtime(&main_path, Some("main"), vec![], &rt)
            .await
            .expect("imported agent call should run");
        assert_eq!(value, Value::Bool(true));
    }

    #[tokio::test]
    async fn run_with_runtime_executes_import_use_agent_call() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
public agent apply_policy_default() -> Bool:
    return true
",
        )
        .unwrap();
        let main_path = tmp.path().join("main.cor");
        std::fs::write(
            &main_path,
            "\
import \"./policy\" use apply_policy_default as apply_policy

agent main() -> Bool:
    return apply_policy()
",
        )
        .unwrap();

        let rt = Runtime::builder().build();
        let value = run_with_runtime(&main_path, Some("main"), vec![], &rt)
            .await
            .expect("import-use agent call should run");
        assert_eq!(value, Value::Bool(true));
    }

    #[test]
    fn compile_to_ir_at_path_lowers_qualified_imported_tool_call() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("tools.cor"),
            "\
public tool lookup() -> String
",
        )
        .unwrap();
        let main_src = "\
import \"./tools\" as t

agent main() -> String:
    return t.lookup()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("qualified imported tool call should compile");
        let imported = ir
            .tools
            .iter()
            .find(|tool| tool.name == "lookup")
            .expect("imported tool should be appended to IR");
        let main = ir.agents.iter().find(|agent| agent.name == "main").unwrap();
        let corvid_ir::IrStmt::Return {
            value: Some(value), ..
        } = &main.body.stmts[0]
        else {
            panic!("expected return call");
        };
        let corvid_ir::IrExprKind::Call { kind, .. } = &value.kind else {
            panic!("expected call expression");
        };
        assert!(matches!(
            kind,
            corvid_ir::IrCallKind::Tool { def_id, .. } if *def_id == imported.id
        ));
    }

    #[test]
    fn compile_to_ir_at_path_lowers_qualified_imported_type_constructor() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("types.cor"),
            "\
public type Receipt:
    id: String
",
        )
        .unwrap();
        let main_src = "\
import \"./types\" as t

agent main() -> t.Receipt:
    return t.Receipt(\"r_1\")
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let ir = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect("qualified imported type constructor should compile");
        let imported = ir
            .types
            .iter()
            .find(|ty| ty.name == "Receipt")
            .expect("imported type should be appended to IR");
        let main = ir.agents.iter().find(|agent| agent.name == "main").unwrap();
        let corvid_ir::IrStmt::Return {
            value: Some(value), ..
        } = &main.body.stmts[0]
        else {
            panic!("expected return call");
        };
        let corvid_ir::IrExprKind::Call { kind, .. } = &value.kind else {
            panic!("expected call expression");
        };
        assert!(matches!(
            kind,
            corvid_ir::IrCallKind::StructConstructor { def_id } if *def_id == imported.id
        ));
    }

    #[test]
    fn compile_to_ir_at_path_reports_private_imported_callable() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("policy.cor"),
            "\
agent hidden() -> Bool:
    return true
",
        )
        .unwrap();
        let main_src = "\
import \"./policy\" as p

agent main() -> Bool:
    return p.hidden()
";
        let main_path = tmp.path().join("main.cor");
        std::fs::write(&main_path, main_src).unwrap();

        let diagnostics = compile_to_ir_with_config_at_path(main_src, &main_path, None)
            .expect_err("private imported callable should fail");
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic
                    .message
                    .contains("declaration `hidden` in the module imported as `p` is private")),
            "diagnostics: {diagnostics:?}"
        );
    }

    #[test]
    fn scaffold_new_creates_expected_structure() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scaffold_new_in(tmp.path(), "my_bot").unwrap();
        assert!(root.join("corvid.toml").exists());
        assert!(root.join("src/main.cor").exists());
        assert!(root.join(".gitignore").exists());
        // Slice 47a: the DEFAULT scaffold is pure Corvid — no
        // Python glue in the first minute. The starter agent runs
        // an executing stdlib surface instead.
        assert!(
            !root.join("tools.py").exists(),
            "default scaffold must not ship Python glue"
        );
        let main = std::fs::read_to_string(root.join("src/main.cor")).unwrap();
        assert!(
            main.contains("time_now_utc"),
            "starter agent uses an executing stdlib surface"
        );
        assert!(
            main.contains("agent main()"),
            "starter has a zero-arg entrypoint so `corvid run` works immediately"
        );
    }

    /// Slice 47b: refresh reports added / updated / unchanged
    /// precisely, and actually rewrites stale modules.
    #[test]
    fn refresh_vendored_std_reports_and_rewrites() {
        let tmp = tempfile::tempdir().unwrap();
        // A fake INSTALL std with two modules.
        let install_std = tmp.path().join("install").join("std");
        std::fs::create_dir_all(&install_std).unwrap();
        std::fs::write(install_std.join("effects.cor"), b"# v2 effects
").unwrap();
        std::fs::write(install_std.join("time.cor"), b"# v1 time
").unwrap();
        // A project vendored from an OLDER install: stale effects,
        // missing time.
        let proj = tmp.path().join("proj");
        std::fs::create_dir_all(proj.join("src").join("std")).unwrap();
        std::fs::write(
            proj.join("src").join("std").join("effects.cor"),
            b"# v1 effects
",
        )
        .unwrap();

        // Drive through CORVID_HOME (the documented source hook).
        // SAFETY-ish: env vars are process-global; this test sets a
        // unique value and the assertion reads back through the
        // same code path immediately.
        std::env::set_var("CORVID_HOME", tmp.path().join("install"));
        let report = crate::refresh_vendored_std(&proj).unwrap();
        std::env::remove_var("CORVID_HOME");

        assert_eq!(report.added, vec!["time.cor".to_string()]);
        assert_eq!(report.updated, vec!["effects.cor".to_string()]);
        let refreshed =
            std::fs::read(proj.join("src").join("std").join("effects.cor")).unwrap();
        assert_eq!(refreshed, b"# v2 effects
");
    }

    /// Slice 47a: `--with-python-tools` is the OPT-IN home for the
    /// Python tool template.
    #[test]
    fn scaffold_python_template_is_opt_in() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scaffold_new_in(tmp.path(), "my_bot").unwrap();
        crate::scaffold::write_python_tool_template(&root).unwrap();
        assert!(root.join("tools.py").exists());
        let example = root.join("src/python_tools_example.cor");
        assert!(example.is_file());
        #[cfg(feature = "python")]
        {
            let status = run_with_target(&example, RunTarget::Auto, None, &["Hello".into()], None)
                .expect("run the generated Python tool example");
            assert_eq!(status, 0);
        }
    }

    /// Slice 33S2b — `corvid new` must scaffold the two
    /// security-boundary sections (`[io] root = "."` and
    /// `[http] allow = []`) so a fresh project's
    /// executing-I/O surfaces are explicit-by-default. The
    /// file-I/O surface works out of the box (root = ".");
    /// the HTTP egress surface fails closed until the
    /// developer names a host. This is a load-bearing UX
    /// promise — the corresponding loader rules in
    /// `run.rs::load_http_egress_policy` /
    /// `load_io_tool_policy` produce fail-closed policies for
    /// missing sections, so the scaffold must produce both
    /// sections (or the very first `corvid run` of any HTTP-
    /// using sample would fail with a confusing
    /// "missing `[http] allow`" diagnostic).
    #[test]
    fn scaffold_corvid_toml_declares_io_and_http_security_boundaries() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scaffold_new_in(tmp.path(), "boundary_check").unwrap();
        let toml = std::fs::read_to_string(root.join("corvid.toml"))
            .expect("scaffolded corvid.toml must be readable");
        assert!(
            toml.contains("[io]") && toml.contains("root = \".\""),
            "scaffolded corvid.toml must declare [io] root = \".\"; got:\n{toml}"
        );
        assert!(
            toml.contains("[http]") && toml.contains("allow = []"),
            "scaffolded corvid.toml must declare [http] allow = [] \
             (fail-closed-by-default); got:\n{toml}"
        );
        // Also assert the corvid.toml parses cleanly so a fresh
        // project doesn't fail at config-load time.
        let parsed: corvid_types::CorvidConfig =
            toml::from_str(&toml).expect("scaffolded corvid.toml must parse");
        assert_eq!(parsed.io.root.as_deref(), Some("."));
        assert!(parsed.http.allow.is_empty());
    }

    #[test]
    fn scaffold_rejects_existing_dir() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join("already_there")).unwrap();
        let err = scaffold_new_in(tmp.path(), "already_there").unwrap_err();
        assert!(err.to_string().contains("already exists"));
    }

    #[test]
    fn vendor_std_from_copies_directory_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src_std");
        std::fs::create_dir_all(src.join("nested")).unwrap();
        std::fs::write(src.join("a.cor"), b"agent a()\n").unwrap();
        std::fs::write(src.join("nested").join("b.cor"), b"agent b()\n").unwrap();

        let dst = tmp.path().join("dst");
        vendor_std_from(&src, &dst).unwrap();

        assert_eq!(std::fs::read(dst.join("a.cor")).unwrap(), b"agent a()\n");
        assert_eq!(
            std::fs::read(dst.join("nested").join("b.cor")).unwrap(),
            b"agent b()\n"
        );
    }

    #[test]
    fn vendor_std_skips_when_destination_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        // Vendor target is `proj/src/std/` per the corvid-installer
        // maintainer's `LIVE-TEST-GAPS.md` Gap #1 fix — see
        // `vendor_std` doc comment for the import-resolver rationale.
        std::fs::create_dir_all(proj.join("src").join("std")).unwrap();
        std::fs::write(
            proj.join("src").join("std").join("preexisting.cor"),
            b"keep\n",
        )
        .unwrap();

        // The dst-exists guard is the primary check we care
        // about: it must never overwrite a user's existing std/.
        let result = vendor_std(&proj).unwrap();
        assert!(matches!(result, crate::VendorOutcome::AlreadyPresent));
        assert_eq!(
            std::fs::read(proj.join("src").join("std").join("preexisting.cor")).unwrap(),
            b"keep\n"
        );
    }

    /// `LIVE-TEST-GAPS.md` Gap #1 regression guard — the
    /// corvid-installer maintainer caught that `vendor_std` was
    /// dropping `std/` into `<project>/std/` instead of
    /// `<project>/src/std/`, breaking every fresh `corvid new`
    /// project's first `import "./std/foo"` because Corvid's import
    /// resolver is purely relative to the importing file. The fix
    /// is a one-line path change; this test runs the full scaffold
    /// + import + check round-trip the maintainer named so the
    /// regression can't quietly come back through a future scaffold
    /// refactor.
    #[test]
    fn vendor_std_from_corvid_new_scaffold_lets_src_main_import_std_effects() {
        // Set up: a fake `src_std` directory that masquerades as the
        // system stdlib for the duration of this test. We don't
        // exercise `find_std_source`'s `$CORVID_HOME` /
        // `<exe-dir>/../std` lookup here (both are process-global
        // and racy under parallel tests); we drive `vendor_std_from`
        // directly with a known source, which is what `vendor_std`
        // calls internally after the lookup.
        let tmp = tempfile::tempdir().unwrap();
        let std_src = tmp.path().join("src_std");
        std::fs::create_dir_all(&std_src).unwrap();
        // A minimal stdlib module the scaffold's main.cor can import.
        // Use `effects.cor` because that's the module the maintainer's
        // gap report cited (`import "./std/effects" use EffectEnvelope`).
        // Use `public type` — Corvid requires the `public` visibility
        // marker for a top-level declaration to be importable from
        // another module. A plain `type` here will resolve the file
        // but fail with "no declaration named `EffectEnvelope`",
        // which would falsely look like Gap #1 still being broken.
        std::fs::write(
            std_src.join("effects.cor"),
            b"public type EffectEnvelope:\n    name: String\n",
        )
        .unwrap();
        // Slice 47a: the scaffold's starter agent imports
        // `./std/time`, so the synthetic stdlib must ship a
        // compatible module for the round-trip to typecheck.
        std::fs::write(
            std_src.join("time.cor"),
            b"public type TimeInstant:\n    epoch_ms: Int\n    iso: String\n\npublic effect time_wall:\n    reversible: true\n\npublic tool time_now_utc() -> TimeInstant uses time_wall\n",
        )
        .unwrap();

        // Scaffold a fresh project just like `corvid new` does.
        let proj = scaffold_new_in(tmp.path(), "triage_bot").unwrap();

        // Vendor the stdlib in (mirrors what `corvid new` does after
        // scaffold_new_in returns).
        let dst = proj.join("src").join("std");
        vendor_std_from(&std_src, &dst).unwrap();

        // The vendored module MUST be findable from src/main.cor's
        // `import "./std/effects"` path resolution, which is
        // src-relative — so the file must live at
        // `proj/src/std/effects.cor`, NOT at `proj/std/effects.cor`.
        // This assertion is the actual gap regression guard.
        let expected = proj.join("src").join("std").join("effects.cor");
        assert!(
            expected.is_file(),
            "Gap #1 regression — vendored stdlib didn't land at `{}`. The \
             `corvid new` import resolver looks for `./std/effects` from \
             `src/main.cor` at `src/std/effects.cor`, so vendor_std MUST \
             write to `<project>/src/std/`, not `<project>/std/`. See the \
             vendor_std doc comment + the LIVE-TEST-GAPS.md handoff \
             at `docs/meta/corvid-installer-sync-handoff.md` Finding 3.",
            expected.display()
        );

        // Adversarial: the WRONG path (`proj/std/effects.cor`) must
        // NOT exist. If both paths exist (e.g. some future refactor
        // ships a defensive both-locations vendor), this test fails
        // and forces a re-think.
        let wrong = proj.join("std").join("effects.cor");
        assert!(
            !wrong.exists(),
            "vendor_std wrote to `{}` — that path is the pre-fix shape \
             the import resolver CAN'T see. The fix must vendor ONLY to \
             `src/std/`, not both.",
            wrong.display()
        );

        // Now exercise the actual import resolution by appending the
        // `import "./std/effects"` statement to main.cor and running
        // the full check pipeline. This is the "scaffold + import +
        // check round-trip" the maintainer named.
        let main_cor = proj.join("src").join("main.cor");
        let original = std::fs::read_to_string(&main_cor).unwrap();
        let with_import = format!(
            "import \"./std/effects\" use EffectEnvelope\n\n{original}",
        );
        std::fs::write(&main_cor, &with_import).unwrap();

        // Compile-only pipeline: the scaffold's starter agent calls a
        // stdlib executing tool, which the Python TRANSPILE pipeline
        // rightly refuses — this test is about import resolution +
        // typechecking, which the IR pipeline exercises identically.
        let result = super::compile_to_ir_with_config_at_path(&with_import, &main_cor, None);
        assert!(
            result.is_ok(),
            "Gap #1 — import './std/effects' from `src/main.cor` failed \
             to resolve / typecheck after vendor_std landed the module at \
             `src/std/effects.cor`. Diagnostics:\n{:#?}",
            result.err(),
        );
    }

    #[test]
    fn line_col_translation() {
        let src = "abc\ndef\nghi";
        assert_eq!(corvid_ast::line_column(src, 0), (1, 1));
        assert_eq!(corvid_ast::line_column(src, 2), (1, 3));
        assert_eq!(corvid_ast::line_column(src, 4), (2, 1));
        assert_eq!(corvid_ast::line_column(src, 8), (3, 1));
    }

    // ----------------------------------------------------------
    // Native run integration: drive the compiler + runtime end-to-end
    // ----------------------------------------------------------

    use serde_json::json;
    use std::sync::Arc;

    const REFUND_BOT_SRC: &str = r#"
type Ticket:
    order_id: String
    reason: String

type Order:
    id: String
    amount: Float

type Decision:
    should_refund: Bool

type Receipt:
    refund_id: String

tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

prompt decide_refund(ticket: Ticket, order: Order) -> Decision:
    """Decide whether to refund: ticket={ticket} order={order}."""

agent refund_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)
    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)
        issue_refund(order.id, order.amount)
    return decision
"#;

    fn refund_bot_runtime(trace_dir: &Path) -> Runtime {
        Runtime::builder()
            .tool("get_order", |args| async move {
                let id = args[0].as_str().unwrap_or("");
                Ok(json!({ "id": id, "amount": 49.99 }))
            })
            .tool("issue_refund", |args| async move {
                let id = args[0].as_str().unwrap_or("");
                Ok(json!({ "refund_id": format!("rf_{id}") }))
            })
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .llm(Arc::new(
                MockAdapter::new("mock-1")
                    .reply("decide_refund", json!({ "should_refund": true })),
            ))
            .default_model("mock-1")
            .trace_to(trace_dir)
            .build()
    }

    #[tokio::test]
    async fn refund_bot_runs_end_to_end_via_driver() {
        let tmp = tempfile::tempdir().unwrap();
        let src_path = tmp.path().join("refund_bot.cor");
        std::fs::write(&src_path, REFUND_BOT_SRC).unwrap();
        let trace_dir = tmp.path().join("trace");

        let rt = refund_bot_runtime(&trace_dir);

        // Build a Ticket struct as the agent's input.
        let ir = compile_to_ir(REFUND_BOT_SRC).expect("clean compile");
        let ticket_id = ir.types.iter().find(|t| t.name == "Ticket").unwrap().id;
        let ticket = corvid_vm::build_struct(
            ticket_id,
            "Ticket",
            [
                ("order_id".to_string(), Value::String(Arc::from("ord_42"))),
                ("reason".to_string(), Value::String(Arc::from("damaged"))),
            ],
        );

        let v = run_with_runtime(&src_path, Some("refund_bot"), vec![ticket], &rt)
            .await
            .expect("run");

        match v {
            Value::Struct(s) => {
                assert_eq!(s.type_name(), "Decision");
                assert_eq!(s.get_field("should_refund").unwrap(), Value::Bool(true));
            }
            other => panic!("expected Decision struct, got {other:?}"),
        }

        // A trace file should have been written.
        let traces: Vec<_> = std::fs::read_dir(&trace_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .map(|x| x == "jsonl")
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(traces.len(), 1, "expected exactly one .jsonl trace file");
        let body = std::fs::read_to_string(traces[0].path()).unwrap();
        assert!(body.contains("\"kind\":\"run_started\""));
        assert!(body.contains("\"kind\":\"tool_call\""));
        assert!(body.contains("\"kind\":\"approval_response\""));
        assert!(body.contains("\"approved\":true"));
        assert!(body.contains("\"kind\":\"run_completed\""));
    }

    #[tokio::test]
    async fn run_errors_when_no_agent_selected_among_many() {
        let src = "agent a() -> Int:\n    return 1\nagent b() -> Int:\n    return 2\n";
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("two.cor");
        std::fs::write(&path, src).unwrap();
        let rt = Runtime::builder().build();
        let err = run_with_runtime(&path, None, vec![], &rt).await.unwrap_err();
        assert!(matches!(err, RunError::AmbiguousAgent { .. }));
    }

    /// `corvid run` in a program with a server listed every agent, the
    /// compiler's own `__route__GET___` and about two hundred functions of
    /// `std:ui`, and never said that `corvid serve` runs the program.
    #[tokio::test]
    async fn run_in_a_program_with_a_server_says_so_and_lists_only_its_own_agents() {
        let src = "import \"std:ui\" as ui\n\nagent greeting() -> String:\n    return \"hello\"\n\nagent home() -> String:\n    return ui.page(\"Home\", [ui.h1(greeting())])\n\ntraces: none\n\nserver site:\n    route GET \"/\" -> html:\n        return home()\n";
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("site.cor");
        std::fs::write(&path, src).unwrap();
        let rt = Runtime::builder().build();
        let err = run_with_runtime(&path, None, vec![], &rt).await.unwrap_err();
        let said = err.to_string();
        assert_eq!(
            said,
            "this program declares a server. Serve it with:\n    corvid serve\n`corvid run` starts with an agent named `main`, and this program has none. Its agents: greeting, home"
        );

        let err = run_with_runtime(&path, Some("nobody"), vec![], &rt).await.unwrap_err();
        assert_eq!(err.to_string(), "no agent named `nobody`. available: greeting, home");
    }

    #[tokio::test]
    async fn run_among_several_agents_with_no_server_names_them() {
        let src = "agent a() -> Int:\n    return 1\nagent b() -> Int:\n    return 2\n";
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("two.cor");
        std::fs::write(&path, src).unwrap();
        let rt = Runtime::builder().build();
        let err = run_with_runtime(&path, None, vec![], &rt).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "this program has several agents and none is named `main`, so `corvid run` has no agent to start with. Name one of them `main`. Its agents: a, b"
        );
    }

    #[tokio::test]
    async fn run_picks_main_when_present() {
        let src = "agent helper() -> Int:\n    return 1\nagent main() -> Int:\n    return 99\n";
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("main.cor");
        std::fs::write(&path, src).unwrap();
        let rt = Runtime::builder().build();
        let v = run_with_runtime(&path, None, vec![], &rt).await.unwrap();
        assert_eq!(v, Value::Int(99));
    }

    #[tokio::test]
    async fn run_rejects_agent_needing_args_with_clear_error() {
        let src = "agent needs(n: Int) -> Int:\n    return n + 1\n";
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("needs.cor");
        std::fs::write(&path, src).unwrap();
        let rt = Runtime::builder().build();
        let err = run_with_runtime(&path, None, vec![], &rt).await.unwrap_err();
        match err {
            RunError::NeedsArgs { agent, params } => {
                assert_eq!(agent, "needs");
                assert_eq!(params, ["n"]);
            }
            other => panic!("expected NeedsArgs, got {other:?}"),
        }
    }

    // ========================================================
    // Native-tier dispatch plus compile cache.
    // ========================================================

    const NATIVE_ABLE_SRC: &str = "agent main() -> Int:\n    return 7 * 6\n";

    const TOOL_USING_SRC: &str = r#"
tool lookup(id: String) -> Int
agent main(id: String) -> Int:
    return lookup(id)
"#;

    const PYTHON_IMPORT_SRC: &str = r#"
import python "math" as math effects: unsafe

agent main() -> Int:
    return 1
"#;

    const PROMPT_USING_SRC: &str = r#"
prompt greet(name: String) -> String:
    """
    Say hi to {name}.
    """

agent main() -> String:
    return greet("world")
"#;

    const NULLABLE_OPTION_STRING_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<String>:
    if flag:
        return Some("hi")
    return None

agent main() -> Bool:
    return maybe(true) != None
"#;

    const WIDE_OPTION_INT_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<Int>:
    if flag:
        return Some(7)
    return None

agent main() -> Bool:
    return maybe(true) != None
"#;

    const WIDE_OPTION_INT_TRY_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<Int>:
    if flag:
        return Some(7)
    return None

agent unwrap(flag: Bool) -> Option<Int>:
    value = maybe(flag)?
    return Some(value + 1)

agent main() -> Bool:
    return unwrap(true) != None
"#;

    const WIDE_OPTION_INT_TRY_WIDEN_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<Int>:
    if flag:
        return Some(7)
    return None

agent widen(flag: Bool) -> Option<Bool>:
    value = maybe(flag)?
    return Some(value > 0)

agent main() -> Bool:
    return widen(true) != None
"#;

    const NULLABLE_OPTION_TRY_WIDEN_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<String>:
    if flag:
        return Some("hi")
    return None

agent widen(flag: Bool) -> Option<Bool>:
    value = maybe(flag)?
    return Some(value == "hi")

agent main() -> Bool:
    return widen(true) != None
"#;

    const NULLABLE_OPTION_TRY_SRC: &str = r#"
agent maybe(flag: Bool) -> Option<String>:
    if flag:
        return Some("hi")
    return None

agent unwrap(flag: Bool) -> Option<String>:
    value = maybe(flag)?
    return Some(value)

agent main() -> Bool:
    return unwrap(true) != None
"#;

    const NATIVE_RESULT_STRING_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<String, String>:
    if flag:
        return Ok("hi")
    return Err("no")

agent main() -> Bool:
    first = fetch(true)
    second = fetch(false)
    return true
"#;

    const NATIVE_RESULT_TRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<String, String>:
    if flag:
        return Ok("hi")
    return Err("no")

agent forward(flag: Bool) -> Result<String, String>:
    value = fetch(flag)?
    return Ok(value)

agent main() -> Bool:
    first = forward(true)
    second = forward(false)
    return true
"#;

    const NATIVE_RESULT_TRY_WIDEN_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<String, String>:
    if flag:
        return Ok("hi")
    return Err("no")

agent widen(flag: Bool) -> Result<Bool, String>:
    value = fetch(flag)?
    return Ok(true)

agent main() -> Bool:
    first = widen(true)
    second = widen(false)
    return true
"#;

    const NATIVE_RESULT_RETRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<String, String>:
    if flag:
        return Ok("hi")
    return Err("no")

agent retrying(flag: Bool) -> Result<String, String>:
    return try fetch(flag) on error retry 3 times backoff linear 0

agent main() -> Bool:
    first = retrying(true)
    second = retrying(false)
    return true
"#;

    const NATIVE_OPTION_RETRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Option<Int>:
    if flag:
        return Some(7)
    return None

agent retrying(flag: Bool) -> Option<Int>:
    return try fetch(flag) on error retry 3 times backoff linear 0

agent main() -> Bool:
    first = retrying(true)
    second = retrying(false)
    return true
"#;

    const NATIVE_NESTED_OPTION_INT_SRC: &str = r#"
agent fetch(mode: Int) -> Option<Option<Int>>:
    if mode == 0:
        return None
    if mode == 1:
        return Some(None)
    return Some(Some(7))

agent main() -> Bool:
    first = fetch(0)
    second = fetch(1)
    third = fetch(2)
    return first == None and second != None and third != None
"#;

    const NATIVE_NESTED_OPTION_INT_TRY_SRC: &str = r#"
agent fetch(mode: Int) -> Option<Option<Int>>:
    if mode == 0:
        return None
    if mode == 1:
        return Some(None)
    return Some(Some(7))

agent inspect(mode: Int) -> Option<Bool>:
    value = fetch(mode)?
    return Some(value == None or value != None)

agent main() -> Bool:
    return inspect(0) == None and inspect(1) != None and inspect(2) != None
"#;

    const NATIVE_RESULT_OPTION_INT_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<Option<Int>, String>:
    if flag:
        return Ok(Some(7))
    return Err("no")

agent main() -> Bool:
    first = fetch(true)
    second = fetch(false)
    return true
"#;

    const NATIVE_RESULT_OPTION_INT_TRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<Option<Int>, String>:
    if flag:
        return Ok(Some(7))
    return Err("no")

agent forward(flag: Bool) -> Result<Option<Int>, String>:
    value = fetch(flag)?
    return Ok(value)

agent main() -> Bool:
    first = forward(true)
    second = forward(false)
    return true
"#;

    const NATIVE_RESULT_OPTION_INT_RETRY_SRC: &str = r#"
prompt probe() -> String:
    """
    Probe
    """

agent fetch() -> Result<Option<Int>, String>:
    value = probe()
    if value == "ok":
        return Ok(Some(7))
    return Err(value)

agent retrying() -> Result<Option<Int>, String>:
    return try fetch() on error retry 3 times backoff linear 0

agent main() -> Bool:
    first = retrying()
    return probe() == "marker"
"#;

    const NATIVE_RESULT_STRUCT_SRC: &str = r#"
type Boxed:
    value: Int

agent fetch(flag: Bool) -> Result<Boxed, String>:
    if flag:
        return Ok(Boxed(7))
    return Err("no")

agent main() -> Bool:
    first = fetch(true)
    second = fetch(false)
    return true
"#;

    const NATIVE_RESULT_STRUCT_TRY_SRC: &str = r#"
type Boxed:
    value: Int

agent fetch(flag: Bool) -> Result<Boxed, String>:
    if flag:
        return Ok(Boxed(7))
    return Err("no")

agent forward(flag: Bool) -> Result<Boxed, String>:
    value = fetch(flag)?
    return Ok(value)

agent main() -> Bool:
    first = forward(true)
    second = forward(false)
    return true
"#;

    const NATIVE_RESULT_LIST_INT_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<List<Int>, String>:
    if flag:
        return Ok([1, 2, 3])
    return Err("no")

agent main() -> Bool:
    first = fetch(true)
    second = fetch(false)
    return true
"#;

    const NATIVE_RESULT_LIST_INT_TRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<List<Int>, String>:
    if flag:
        return Ok([1, 2, 3])
    return Err("no")

agent forward(flag: Bool) -> Result<List<Int>, String>:
    value = fetch(flag)?
    return Ok(value)

agent main() -> Bool:
    first = forward(true)
    second = forward(false)
    return true
"#;

    const NATIVE_RESULT_NESTED_OK_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<Result<Int, String>, String>:
    if flag:
        return Ok(Ok(7))
    return Err("no")

agent main() -> Bool:
    first = fetch(true)
    second = fetch(false)
    return true
"#;

    const NATIVE_RESULT_NESTED_OK_TRY_SRC: &str = r#"
agent fetch(flag: Bool) -> Result<Result<Int, String>, String>:
    if flag:
        return Ok(Ok(7))
    return Err("no")

agent forward(flag: Bool) -> Result<Result<Int, String>, String>:
    value = fetch(flag)?
    return Ok(value)

agent main() -> Bool:
    first = forward(true)
    second = forward(false)
    return true
"#;

    const NATIVE_RESULT_NESTED_ERR_TRY_SRC: &str = r#"
agent inner_error() -> Result<String, Bool>:
    return Err(false)

agent fetch(flag: Bool) -> Result<Int, Result<String, Bool>>:
    if flag:
        return Ok(7)
    return Err(inner_error())

agent widen(flag: Bool) -> Result<Bool, Result<String, Bool>>:
    value = fetch(flag)?
    return Ok(value == 7)

agent main() -> Bool:
    first = widen(true)
    second = widen(false)
    return true
"#;

    const NATIVE_STRING_RETRY_REJECTED_SRC: &str = r#"
prompt lookup(id: String) -> String:
    """
    Lookup {id}
    """

agent load(id: String) -> String:
    return try lookup(id) on error retry 3 times backoff exponential 40
"#;

    #[test]
    fn native_ability_accepts_pure_computation() {
        let ir = compile_to_ir(NATIVE_ABLE_SRC).expect("compile");
        assert!(native_ability(&ir).is_ok());
    }

    #[test]
    fn native_ability_rejects_tool_call() {
        let ir = compile_to_ir(TOOL_USING_SRC).expect("compile");
        match native_ability(&ir) {
            Err(NotNativeReason::ToolCall { name }) => assert_eq!(name, "lookup"),
            other => panic!("expected ToolCall rejection, got {other:?}"),
        }
    }

    /// Grounded methods GM-2: a builtin method on a grounded heap value
    /// (a string here) runs natively, with its sources attached to the
    /// result. So does one on a grounded number, which is read out of its
    /// heap value (GM-4b).
    #[test]
    fn native_ability_takes_a_method_on_a_grounded_string_and_on_a_grounded_number() {
        let program = |body: &str| {
            format!(
                "prompt summarize(text: String) -> Grounded<String>:\n    \"\"\"Summarize {{text}}\"\"\"\n\nagent main(text: String) -> String:\n    summary = summarize(text)\n    return {body}\n"
            )
        };
        for body in ["summary.to_upper()", "summary.trim().to_upper()", "summary.unwrap_discarding_sources()"] {
            let ir = compile_to_ir(&program(body)).expect("compile");
            assert!(native_ability(&ir).is_ok(), "{body}: {:?}", native_ability(&ir));
        }
        let number = "prompt count(text: String) -> Grounded<Int>:\n    \"\"\"Count {text}\"\"\"\n\nagent main(text: String) -> String:\n    n = count(text)\n    return n.to_string()\n";
        let ir = compile_to_ir(number).expect("compile");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));
    }

    /// Grounded methods GM-4a: a grounded number is a heap value natively,
    /// and the code generator's list says where one may appear. Operators,
    /// conditions, `+=`, an agent argument and a prompt argument are
    /// taken; a grounded number inside another value, or handed to
    /// something that reads a plain number, is refused by name, so no
    /// lowering path can read its pointer as a number.
    #[test]
    fn native_ability_takes_grounded_number_arithmetic_and_refuses_unhandled_uses_by_name() {
        let program = |extra: &str, body: &str| {
            format!(
                "{extra}prompt count(text: String) -> Grounded<Int>:\n    \"\"\"Count {{text}}\"\"\"\n\nprompt label(total: Int) -> String:\n    \"\"\"Label {{total}}\"\"\"\n\nagent twice(n: Grounded<Int>) -> Grounded<Int>:\n    return n + n\n\nagent main(text: String) -> Int:\n    first = count(text)\n    second = count(text)\n{body}"
            )
        };
        let taken = [
            "    return (first + second * 2).unwrap_discarding_sources()\n",
            "    if first > second:\n        return 1\n    return 0\n",
            "    total = first\n    total += second\n    return twice(total).unwrap_discarding_sources()\n",
            "    if label(first + second) == \"big\":\n        return 1\n    return 0\n",
            "    if not (first == second):\n        return 1\n    return 0\n",
        ];
        for body in taken {
            let ir = compile_to_ir(&program("", body)).expect("compile");
            assert!(native_ability(&ir).is_ok(), "{body}: {:?}", native_ability(&ir));
        }
        // GM-4c-1: a list, a record field and an option hold one.
        let stored = [
            ("", "    both = [first, second]\n    return both.length()\n"),
            ("type Tally:\n    seen: Grounded<Int>\n\n", "    tally = Tally(first)\n    return tally.seen.unwrap_discarding_sources()\n"),
            ("", "    kept = Some(first)\n    return 0\n"),
            // Asked whether it holds a value, compared by the numbers.
            ("", "    both = [first, second]\n    if both.contains(first):\n        return 1\n    return 0\n"),
            // Reversed: the items change places, each with its sources.
            ("", "    both = [first, second]\n    both.reverse()\n    return 0\n"),
        ];
        for (extra, body) in stored {
            let ir = compile_to_ir(&program(extra, body)).expect("compile");
            assert!(native_ability(&ir).is_ok(), "{body}: {:?}", native_ability(&ir));
        }
        let refused = [
            ("", "    both = [first, second]\n    both.map(n -> n)\n    return 0\n", "a grounded number inside `(Grounded<Int>) -> Grounded<Int>`"),
            ("", "    kept = {\"a\": first}\n    return 0\n", "a grounded number inside"),
        ];
        for (extra, body, named) in refused {
            let ir = compile_to_ir(&program(extra, body)).expect("compile");
            match native_ability(&ir) {
                Err(reason @ NotNativeReason::GroundedNumber { .. }) => assert!(reason.to_string().contains(named), "{body}: {reason}"),
                other => panic!("{body}: expected GroundedNumber rejection, got {other:?}"),
            }
        }
    }

    /// A program that imports Python builds: its calls are runtime calls,
    /// as on the interpreter. One whose call needs approval is refused by
    /// name until approval of a Python call moves into the runtime.
    #[test]
    fn native_ability_builds_a_python_call_and_refuses_one_that_needs_approval() {
        let ir = compile_to_ir(PYTHON_IMPORT_SRC).expect("compile");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));
        let called = "import python \"statistics\" as stats effects: pure:\n    fn median(values: List<Float>) -> Float\n\nagent main() -> Float:\n    return stats.median([1.0, 2.0, 3.0])\n";
        let ir = compile_to_ir(called).expect("compile");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));
        let approved = "effect reviewed_call:\n    cost: $0.30\n    trust: human_required\n\nimport python \"reviewed\" as host effects: reviewed_call:\n    fn echo(value: String) -> String\n\n@budget($0.30)\nagent main() -> String:\n    approve host.echo(\"hello\")\n    return host.echo(\"hello\")\n";
        let ir = compile_to_ir(approved).expect("compile");
        match native_ability(&ir) {
            Err(reason @ NotNativeReason::PythonApprovalNotNative { .. }) => assert_eq!(
                reason.to_string(),
                "`echo` from the Python module `reviewed` needs approval before it runs; a Python call that needs approval runs on the interpreter for now, and native support is planned"
            ),
            other => panic!("expected the approval refusal, got {other:?}"),
        }
    }

    /// A prompt that takes an image is built: native code sends the picture
    /// as an image part, as the interpreter does, from a plain prompt and
    /// from one that asks an ensemble. One that streams its answer is
    /// opened another way, which does not carry the picture yet, and is
    /// refused by name, never sent without it.
    #[test]
    fn native_ability_builds_a_prompt_that_takes_an_image_and_refuses_a_streamed_one() {
        let source = "import \"std:io\" use PromptImage, io_read_image\n\ntype Caption:\n    label: String\n\nprompt describe(photo: PromptImage) -> Caption:\n    \"Please describe {photo}.\"\n\nagent main() -> String:\n    return match io_read_image(\"photo.png\"):\n        Ok(photo) -> describe(photo).label\n        Err(message) -> message\n";
        let ir = compile_to_ir(source).expect("compile");
        native_ability(&ir).expect("a prompt that takes an image builds");
        let asked_of_several = source.replace("    \"Please describe {photo}.\"\n", "    ensemble [a, b] vote majority\n    \"Please describe {photo}.\"\n").replace("type Caption:", "model a:\n    temperature: 0.1\n\nmodel b:\n    temperature: 0.5\n\ntype Caption:");
        assert!(asked_of_several.contains("ensemble [a, b]"), "{asked_of_several}");
        let ir = compile_to_ir(&asked_of_several).expect("compile");
        native_ability(&ir).expect("an ensemble that takes an image builds");
        let streamed = "import \"std:io\" use PromptImage, io_read_image\n\nprompt describe(photo: PromptImage) -> Stream<String>:\n    \"Please describe {photo}.\"\n\nagent main() -> String:\n    return match io_read_image(\"photo.png\"):\n        Ok(photo) -> describe_all(photo)\n        Err(message) -> message\n\nagent describe_all(photo: PromptImage) -> String:\n    text = \"\"\n    for piece in describe(photo):\n        text = text + piece\n    return text\n";
        let ir = compile_to_ir(streamed).expect("compile");
        let reason = native_ability(&ir).expect_err("a build refuses it").to_string();
        assert!(reason.contains("declares an image parameter (`PromptImage`) with a stream"), "{reason}");
    }

    /// A standard function that runs on the interpreter only is refused by
    /// name, with its module and what runs it, before a `match` on what it
    /// answers is judged. It is never given the advice for a tool of the
    /// program's own (`--with-tools-lib`), which cannot help.
    #[test]
    fn native_ability_names_the_standard_module_a_build_cannot_run() {
        let cases = [
            (
                "import \"std:path\" use path_join\n\nagent main() -> String:\n    return path_join(\"notes\", \"today.txt\")\n",
                "program calls `path_join` from std:path, which runs on the interpreter only - `corvid run` and `corvid serve` run it; a built program cannot call it yet",
            ),
            (
                "import \"std:db\" use db_open, db_query_rows\n\nagent main() -> String:\n    return match db_open(\"notes.sqlite\"):\n        Ok(handle) -> match db_query_rows(handle, \"select 1\", []):\n            Ok(rows) -> \"read\"\n            Err(reason) -> reason\n        Err(reason) -> reason\n",
                "program calls `db_query_rows` from std:db, which runs on the interpreter only - `corvid run` and `corvid serve` run it; in a built program, a declared `table` reads and writes SQLite and PostgreSQL natively",
            ),
            (
                "import \"std:json\" use json_parse\n\nagent main() -> String:\n    return match json_parse(\"{}\"):\n        Ok(value) -> \"parsed\"\n        Err(reason) -> reason\n",
                "program calls `json_parse` from std:json, whose JSON values run on the interpreter only - `T.from_json(text)` reads JSON into a declared type and builds natively",
            ),
        ];
        let mut wrong = Vec::new();
        for (source, expected) in cases {
            let ir = compile_to_ir(source).expect("compile");
            let reason = native_ability(&ir).expect_err("a build refuses it").to_string();
            if reason != expected {
                wrong.push(format!("{source}\n  said: {reason}\n  want: {expected}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    }

    /// Every standard function a build refuses is refused by its module's
    /// name: each tool the standard library declares either runs natively
    /// (the runtime implements it for native code) or its refusal says
    /// which module it comes from and that it runs on the interpreter.
    #[test]
    fn every_standard_tool_a_build_refuses_names_its_module() {
        let mut refused = Vec::new();
        for (name, module) in crate::standard_tools::standard_tools() {
            if corvid_runtime::runtime::is_native_runtime_tool(name) {
                continue;
            }
            let reason = NotNativeReason::StandardToolNotNative { name: name.to_string(), module }.to_string();
            assert!(reason.contains(&format!("`{name}` from std:{module}")), "{reason}");
            assert!(reason.contains("interpreter only") && !reason.contains("--with-tools-lib"), "{reason}");
            refused.push(format!("std:{module}"));
        }
        // The modules a build refuses today; a module that becomes native
        // leaves this list on purpose.
        refused.dedup();
        assert_eq!(refused, ["std:browser", "std:cache", "std:db", "std:json", "std:path", "std:rag"]);
    }

    /// A standard tool's refusal is placed at its call, in its agent.
    #[test]
    fn a_standard_refusal_is_placed_at_its_call() {
        let source = "import \"std:path\" use path_join\n\nagent main() -> String:\n    return path_join(\"a\", \"b\")\n";
        let ir = compile_to_ir(source).expect("compile");
        let refusal = crate::native_ability::native_refusal(&ir, false).expect_err("a build refuses it");
        assert_eq!(
            refusal.reason.to_string(),
            "program calls `path_join` from std:path, which runs on the interpreter only - `corvid run` and `corvid serve` run it; a built program cannot call it yet"
        );
        assert_eq!(refusal.agent_name(&ir), Some("main"));
        assert!(refusal.span.is_some());
    }


    #[test]
    fn native_ability_accepts_prompt_calls() {
        // Prompt calls compile and run natively against the runtime's
        // bundled LLM adapters.
        let ir = compile_to_ir(PROMPT_USING_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "prompt support is native now; scan should accept prompt-using IRs"
        );
    }

    #[test]
    fn native_ability_accepts_nullable_option_with_refcounted_payload() {
        let ir = compile_to_ir(NULLABLE_OPTION_STRING_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "nullable-pointer Option<String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_wide_scalar_option_payloads() {
        let ir = compile_to_ir(WIDE_OPTION_INT_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "wide scalar Option<Int> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_nullable_option_try_propagation() {
        let ir = compile_to_ir(NULLABLE_OPTION_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "nullable Option<String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_wide_scalar_option_try_propagation() {
        let ir = compile_to_ir(WIDE_OPTION_INT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "wide scalar Option<Int> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_wide_scalar_option_try_with_different_payload_type() {
        let ir = compile_to_ir(WIDE_OPTION_INT_TRY_WIDEN_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Option<Int> `?` inside Option<Bool> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_nullable_option_try_with_wide_outer_payload() {
        let ir = compile_to_ir(NULLABLE_OPTION_TRY_WIDEN_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Option<String> `?` inside Option<Bool> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_subset() {
        let ir = compile_to_ir(NATIVE_RESULT_STRING_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "one-word Result<String, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_try_propagation() {
        let ir = compile_to_ir(NATIVE_RESULT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "same-shape Result<String, String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_try_with_different_ok_type() {
        let ir = compile_to_ir(NATIVE_RESULT_TRY_WIDEN_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<A, E> `?` inside Result<B, E> should now compile natively when the error type matches"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_retry_subset() {
        let ir = compile_to_ir(NATIVE_RESULT_RETRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "retry over the native Result<T, E> subset should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_option_retry_subset() {
        let ir = compile_to_ir(NATIVE_OPTION_RETRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "retry over the native Option<T> subset should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_nested_option_payloads() {
        let ir = compile_to_ir(NATIVE_NESTED_OPTION_INT_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Option<Option<Int>> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_nested_option_try_propagation() {
        let ir = compile_to_ir(NATIVE_NESTED_OPTION_INT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Option<Option<Int>> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_wide_option_payload() {
        let ir = compile_to_ir(NATIVE_RESULT_OPTION_INT_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Option<Int>, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_wide_option_try_propagation() {
        let ir = compile_to_ir(NATIVE_RESULT_OPTION_INT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Option<Int>, String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_wide_option_retry() {
        let ir = compile_to_ir(NATIVE_RESULT_OPTION_INT_RETRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "retry over Result<Option<Int>, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_struct_payload() {
        let ir = compile_to_ir(NATIVE_RESULT_STRUCT_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Struct, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_struct_try_propagation() {
        let ir = compile_to_ir(NATIVE_RESULT_STRUCT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Struct, String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_list_payload() {
        let ir = compile_to_ir(NATIVE_RESULT_LIST_INT_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<List<Int>, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_list_try_propagation() {
        let ir = compile_to_ir(NATIVE_RESULT_LIST_INT_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<List<Int>, String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_nested_ok_payload() {
        let ir = compile_to_ir(NATIVE_RESULT_NESTED_OK_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Result<Int, String>, String> should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_nested_ok_try_propagation() {
        let ir = compile_to_ir(NATIVE_RESULT_NESTED_OK_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<Result<Int, String>, String> `?` should now compile natively"
        );
    }

    #[test]
    fn native_ability_accepts_native_result_with_nested_error_try_widening() {
        let ir = compile_to_ir(NATIVE_RESULT_NESTED_ERR_TRY_SRC).expect("compile");
        assert!(
            native_ability(&ir).is_ok(),
            "Result<A, Result<B, C>> `?` inside Result<D, Result<B, C>> should now compile natively"
        );
    }

    #[test]
    fn retry_over_non_result_or_option_errors_before_native_scan() {
        let diagnostics = compile_to_ir(NATIVE_STRING_RETRY_REJECTED_SRC)
            .expect_err("retry over plain String should fail typecheck");
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("can only be used on `Result` or `Option`")),
            "diagnostics: {diagnostics:?}"
        );
    }

    /// Second compilation of the same source hits the cache: no
    /// recompile, binary is the same path, mtime doesn't advance.
    #[test]
    fn native_cache_hits_on_second_call() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("hello.cor");
        std::fs::write(&src_path, NATIVE_ABLE_SRC).expect("write");
        let ir = compile_to_ir(NATIVE_ABLE_SRC).expect("compile");

        let first = build_or_get_cached_native(&src_path, NATIVE_ABLE_SRC, &ir, None).expect("first");
        assert!(!first.from_cache, "first call must compile (not cached yet)");
        assert!(first.path.exists(), "first build should produce a binary");
        let first_mtime = std::fs::metadata(&first.path).unwrap().modified().unwrap();

        let second = build_or_get_cached_native(&src_path, NATIVE_ABLE_SRC, &ir, None).expect("second");
        assert!(second.from_cache, "second call must reuse cached binary");
        assert_eq!(first.path, second.path, "same cache key => same path");
        let second_mtime = std::fs::metadata(&second.path).unwrap().modified().unwrap();
        assert_eq!(
            first_mtime, second_mtime,
            "cache hit must not rewrite the binary"
        );
    }

    /// Auto-dispatch on a native-able program runs via native and
    /// produces the binary under `target/cache/native/`. The exit code
    /// from `run_with_target` comes from the spawned binary itself.
    #[test]
    fn run_with_target_auto_uses_native_for_pure_program() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("pure.cor");
        std::fs::write(&src_path, NATIVE_ABLE_SRC).expect("write");

        let code = run_with_target(&src_path, RunTarget::Auto, None, &[], None).expect("run");
        assert_eq!(code, 0, "pure program should exit 0");
        // Cache populated under <tmpdir>/target/cache/native/.
        let cache_dir = tmp.path().join("target").join("cache").join("native");
        assert!(
            cache_dir.exists(),
            "native cache dir should exist after auto-run, got missing: {}",
            cache_dir.display()
        );
        let entries: Vec<_> = std::fs::read_dir(&cache_dir).unwrap().collect();
        assert!(
            !entries.is_empty(),
            "native cache dir should contain at least one binary"
        );
    }

    /// `--target=native` on a tool-using program must NOT silently fall
    /// back — it must exit non-zero with the reason printed to stderr.
    /// Verified by checking `run_with_target` returns exit 1 and the
    /// program never runs. We don't capture stderr here (Rust tests
    /// don't expose a clean way without a process boundary), but the
    /// exit code is the contract this helper promises.
    #[test]
    fn run_with_target_native_required_errors_on_tool_use() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("tooly.cor");
        std::fs::write(&src_path, TOOL_USING_SRC).expect("write");

        let code = run_with_target(&src_path, RunTarget::Native, None, &[], None).expect("run");
        assert_eq!(
            code, 1,
            "native-required on a tool-using program must exit 1"
        );
    }

    /// Slice 33Q17a — `corvid run src/main.cor world 42` forwards
    /// positional args to the entry agent. Pre-33Q17a, clap rejected
    /// trailing args with "unexpected argument 'world' found"; the
    /// reviewer couldn't run the scaffold's `greet(name: String)`
    /// agent from the CLI at all. Post-33Q17a, the args are parsed
    /// against the agent's parameter types and forwarded — strings to
    /// String, parseable digits to Int, etc.
    #[test]
    fn run_with_target_interp_forwards_positional_args_to_parameterized_agent() {
        const PARAMETERIZED_SRC: &str = "agent echo(n: Int) -> Int:\n    return n + 1\n";
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("echo.cor");
        std::fs::write(&src_path, PARAMETERIZED_SRC).expect("write");

        // Interpreter tier is the most portable to test — native tier
        // also works (entry.rs decodes argv) but requires the runtime
        // staticlib which the cargo-test environment doesn't always
        // resolve cleanly.
        let args = vec!["41".to_string()];
        let code = run_with_target(&src_path, RunTarget::Interpreter, None, &args, None).expect("run");
        assert_eq!(
            code, 0,
            "agent must run cleanly with the CLI-supplied Int arg"
        );
    }

    /// Slice 33Q17a — bad parse → exit 1 with a crisp error rather
    /// than a panic deep in the VM. The error message names the
    /// offending parameter so the operator can fix the call.
    #[test]
    fn run_with_target_rejects_unparseable_positional_arg_cleanly() {
        const PARAMETERIZED_SRC: &str = "agent echo(n: Int) -> Int:\n    return n\n";
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("echo.cor");
        std::fs::write(&src_path, PARAMETERIZED_SRC).expect("write");

        let args = vec!["not_a_number".to_string()];
        let code = run_with_target(&src_path, RunTarget::Interpreter, None, &args, None).expect("run");
        assert_eq!(
            code, 1,
            "unparseable Int arg must exit 1 (not panic / crash)"
        );
    }

    /// Slice 33Q17a — arity mismatch is caught at the driver level
    /// with a clean diagnostic, before the VM gets the call.
    #[test]
    fn run_with_target_rejects_wrong_arg_count_cleanly() {
        const PARAMETERIZED_SRC: &str = "agent echo(a: Int, b: Int) -> Int:\n    return a + b\n";
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_path = tmp.path().join("echo.cor");
        std::fs::write(&src_path, PARAMETERIZED_SRC).expect("write");

        let args = vec!["1".to_string()]; // only one arg for two-param agent
        let code = run_with_target(&src_path, RunTarget::Interpreter, None, &args, None).expect("run");
        assert_eq!(code, 1, "wrong arg count must exit 1");
    }
