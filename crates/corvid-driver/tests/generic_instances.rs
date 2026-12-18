//! Exercise the boundary after checking, before either engine. Until
//! generic declarations are parsed, an opaque record supplies the
//! definition identity of the formal and ordinary source supplies the
//! already-resolved call sites. Neither stub body may survive.
use corvid_driver::{compile_to_ir, run_ir_with_runtime, Runtime, Value};
use corvid_types::Type;
use std::process::Command;

const PROGRAM: &str = r#"
type Element:
    unused: Bool

type Pair:
    left: Element
    right: Element

calc choose(values: Pair, take_left: Bool) -> Element:
    saved = values.right
    if take_left:
        return values.left
    return saved

type Titles:
    left: String
    right: String

type Prices:
    left: Int
    right: Int

calc title(values: Titles, take_left: Bool) -> String:
    return "stub"

calc price(values: Prices, take_left: Bool) -> Int:
    return -1

agent main() -> String:
    titles = Titles("Dracula", "Emma")
    prices = Prices(520, 700)
    if price(prices, true) == 520 and price(prices, false) == 700:
        return title(titles, false)
    return "wrong price"
"#;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_calculation_and_record_run_at_two_types_in_both_engines() {
    let mut ir = compile_to_ir(PROGRAM).expect("checked template and callers");
    let formal = ir.types.remove(0);
    let pair = ir.types.remove(0);
    let choose = ir.agents.remove(0);
    for (record, calculation, item) in [
        ("Titles", "title", Type::String),
        ("Prices", "price", Type::Int),
    ] {
        let target = ir.types.iter_mut().find(|ty| ty.name == record).unwrap();
        let subst = corvid_ir::specialize::Substitution::new(
            &[formal.id, pair.id],
            &[item.clone(), Type::Struct(target.id)],
        )
        .unwrap();
        *target = subst.record(&pair, target.id, target.name.clone()).unwrap();
        assert!(target.fields.iter().all(|field| field.ty == item));
        let agent = ir
            .agents
            .iter_mut()
            .find(|a| a.name == calculation)
            .unwrap();
        *agent = subst
            .calculation(&choose, agent.id, agent.name.clone())
            .unwrap();
        assert_eq!(agent.params[0].ty, Type::Struct(target.id));
        assert_eq!(agent.return_ty, item);
        let corvid_ir::IrStmt::Let { ty, value, .. } = &agent.body.stmts[0] else {
            panic!("saved local")
        };
        assert_eq!(ty, &item);
        assert_eq!(value.ty, item);
    }
    assert_eq!(choose.return_ty, Type::Struct(formal.id));
    let Value::String(result) = run_ir_with_runtime(&ir, None, vec![], &Runtime::builder().build())
        .await
        .expect("interpret")
    else {
        panic!("expected text")
    };
    corvid_test_paths::linked_test_tools_staticlib();
    let dir = tempfile::tempdir().unwrap();
    let binary =
        corvid_codegen_cl::build_native_to_disk(&ir, "pairs", &dir.path().join("pairs"), &[])
            .expect("compile the same program");
    let out = Command::new(binary).output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), result.as_ref());
    assert_eq!(result.as_ref(), "Emma");
}
