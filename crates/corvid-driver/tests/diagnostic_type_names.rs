//! A checker message names each declared type as the program declares it:
//! ``declared `List<Note>`, but the body returns `List<Other>` ``, never
//! `List<struct>`, which tells the reader nothing.

use corvid_driver::compile_to_ir_with_config_at_path;

const TYPES: &str = "type Note:\n    text: String\n\ntype Other:\n    text: String\n\n";

fn messages(decls: &str) -> Vec<String> {
    let main = format!("{TYPES}{decls}\nagent main() -> Int:\n    return 1\n");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, &main).unwrap();
    match compile_to_ir_with_config_at_path(&main, &file, None) {
        Ok(_) => panic!("expected an error in:\n{main}"),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

#[test]
fn messages_name_declared_types() {
    for (decls, expected) in [
        ("agent f(n: Note) -> Other:\n    return n\n", ["`Other`", "`Note`"]),
        ("agent f(n: List<Note>) -> List<Other>:\n    return n\n", ["`List<Other>`", "`List<Note>`"]),
        ("agent f(n: Note) -> Int:\n    x: Other = n\n    return 1\n", ["Other", "Note"]),
        ("agent g(o: Other) -> Int:\n    return 1\n\nagent f(n: Note) -> Int:\n    return g(n)\n", ["Other", "Note"]),
        ("agent f(n: Ranked<Note>) -> Ranked<Other>:\n    return n\n", ["`Ranked<Other>`", "`Ranked<Note>`"]),
    ] {
        let found = messages(decls);
        assert!(
            found.iter().any(|m| expected.iter().all(|name| m.contains(name)) && !m.contains("struct")),
            "{decls}: {found:#?}"
        );
    }
}
