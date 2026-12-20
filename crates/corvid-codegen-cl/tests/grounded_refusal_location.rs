//! A grounded value native code does not build yet is refused at the
//! statement that uses it, so the build error points at the line to change
//! and not at the start of the file.

use corvid_codegen_cl::unsupported_grounded_number_use;
use corvid_ir::lower;
use corvid_resolve::resolve;
use corvid_syntax::{lex, parse_file};
use corvid_types::typecheck;

fn ir_of(src: &str) -> corvid_ir::IrFile {
    let tokens = lex(src).expect("lex");
    let (file, parse_errors) = parse_file(&tokens);
    assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "type errors: {:?}", checked.errors);
    lower(&file, &resolved, &checked)
}

const SRC: &str = r#"
tool grounded_echo(s: String) -> Grounded<Int>

agent main() -> Int:
    g = grounded_echo("4")
    items = [1, 2, 3, 4, 5]
    if true:
        items[g] = g
    return items[0]
"#;

#[test]
fn a_refused_grounded_number_points_at_the_statement_inside_the_if() {
    let (why, span) = unsupported_grounded_number_use(&ir_of(SRC)).expect("the grounded index is refused");
    assert!(why.contains("grounded index"), "{why}");
    let at = SRC.find("items[g] = g").expect("the statement is in the source");
    assert_eq!(span.start, at, "the refusal points at `{}`", &SRC[span.start..span.end]);
}
