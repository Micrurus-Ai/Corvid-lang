//! Which builtin methods native code runs, for every receiver type a
//! program commonly holds.
//!
//! Each builtin method the checker gives a receiver is called once, in a
//! small program whose receiver and arguments are the agent's own
//! parameters. The program is asked of the two judges `corvid build`
//! asks: the driver's native scan, then the code generator, compiling
//! to an object (no linking). A call either refuses is refused by name;
//! the refusals are
//! held to `native_builtin_gaps.txt`, one line each. Making a method run
//! natively removes its line, and a new refusal fails here until it is
//! listed, so the list only shrinks and never hides a gap.
//!
//! This checks that a call compiles. That a compiled call gives the
//! interpreter's answer is held by the parity fixtures of
//! `corvid-codegen-cl`.

use corvid_codegen_cl::compile_to_object;
use corvid_driver::{compile_to_ir, native_ability};
use corvid_types::builtin_methods::{builtin_method, BUILTIN_METHOD_NAMES};
use corvid_types::Type;

/// The receiver types probed: the scalars, and the collections and
/// wrappers of them a program commonly builds.
fn receivers() -> Vec<Type> {
    use Type::*;
    let list = |t: Type| List(Box::new(t));
    let option = |t: Type| Option(Box::new(t));
    vec![
        Int,
        Float,
        Decimal,
        Bool,
        String,
        Bytes,
        Duration,
        Instant,
        TimeZone,
        ZonedTime,
        Currency,
        Locale,
        list(Int),
        list(Float),
        list(String),
        list(Bool),
        list(list(Int)),
        Map(Box::new(String), Box::new(Int)),
        Map(Box::new(String), Box::new(String)),
        option(Int),
        option(String),
        Result(Box::new(Int), Box::new(String)),
        Result(Box::new(String), Box::new(String)),
    ]
}

/// A value of `ty` for a lambda's body: a literal where one is plain,
/// otherwise a parameter of the probing agent, captured.
fn value_of(ty: &Type, captured: &mut Vec<(String, Type)>) -> String {
    match ty {
        Type::Int => "1".into(),
        Type::Float => "1.5".into(),
        Type::Bool => "true".into(),
        Type::String => "\"a\"".into(),
        other => {
            let name = format!("c{}", captured.len());
            captured.push((name.clone(), other.clone()));
            name
        }
    }
}

/// The program that calls `receiver.name(...)`, or why none can be
/// written for it.
fn probe(receiver: &Type, name: &str, params: &[Type], ret: &Type) -> Result<String, String> {
    // `show_each` draws each item with a calc, named, that gives a view.
    if name == "show_each" {
        let Some(Type::Function { params: inputs, .. }) = params.first() else { return Err("`show_each` takes a function".into()) };
        return Ok(format!(
            "import \"std:ui\" use View\n\ntraces: none\n\ncalc draw(x: {}) -> View:\n    return View(\"a\")\n\nagent probe(r: {}) -> Int:\n    v = r.show_each(draw)\n    return 0\n\nagent main() -> Int:\n    return 0\n",
            inputs[0].display_name(),
            receiver.display_name()
        ));
    }
    let mut agent_params = vec![("r".to_string(), receiver.clone())];
    let mut captured = Vec::new();
    let mut args = Vec::new();
    for (i, param) in params.iter().enumerate() {
        let param = &settled(param);
        // A regex's pattern must be written in the source, where the
        // checker compiles it.
        if i == 0 && name.ends_with("_regex") {
            args.push("\"a\"".into());
            continue;
        }
        match param {
            Type::Function { params: inputs, ret, .. } => {
                let names: Vec<String> = (0..inputs.len()).map(|j| format!("x{j}")).collect();
                // Return an input of the right type where there is one.
                let body = inputs
                    .iter()
                    .position(|input| input == ret.as_ref())
                    .map(|j| names[j].clone())
                    .unwrap_or_else(|| value_of(ret, &mut captured));
                let head = if names.len() == 1 { names[0].clone() } else { format!("({})", names.join(", ")) };
                args.push(format!("{head} -> {body}"));
            }
            other => {
                agent_params.push((format!("a{i}"), other.clone()));
                args.push(format!("a{i}"));
            }
        }
    }
    agent_params.extend(captured);
    let signature = agent_params
        .iter()
        .map(|(name, ty)| format!("{name}: {}", ty.display_name()))
        .collect::<Vec<_>>()
        .join(", ");
    let call = format!("r.{name}({})", args.join(", "));
    // A method that answers nothing is a statement, as a program writes it.
    let line = if *ret == Type::Nothing { call } else { format!("v = {call}") };
    Ok(format!("traces: none\n\nagent probe({signature}) -> Int:\n    {line}\n    return 0\n\nagent main() -> Int:\n    return 0\n"))
}

/// `ty` with each type the signature leaves open (a generic method's
/// result, a fold's accumulator, an error type) settled as `Int`, the
/// choice the checker then holds the call to.
fn settled(ty: &Type) -> Type {
    match ty {
        Type::Unknown => Type::Int,
        Type::Function { params, ret, effect, has_effects } => Type::Function {
            params: params.iter().map(settled).collect(),
            ret: Box::new(settled(ret)),
            effect: effect.clone(),
            has_effects: *has_effects,
        },
        Type::List(inner) => Type::List(Box::new(settled(inner))),
        Type::Option(inner) => Type::Option(Box::new(settled(inner))),
        Type::Result(ok, err) => Type::Result(Box::new(settled(ok)), Box::new(settled(err))),
        Type::Map(k, v) => Type::Map(Box::new(settled(k)), Box::new(settled(v))),
        other => other.clone(),
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Runs,
    Refused(String),
    NotProbed(String),
}

fn outcome(receiver: &Type, name: &str, params: &[Type], ret: &Type, dir: &std::path::Path) -> Outcome {
    let source = match probe(receiver, name, params, ret) {
        Ok(source) => source,
        Err(why) => return Outcome::NotProbed(why),
    };
    let ir = match compile_to_ir(&source) {
        Ok(ir) => ir,
        Err(diagnostics) => return Outcome::NotProbed(format!("{diagnostics:?}")),
    };
    if let Err(reason) = native_ability(&ir) {
        return Outcome::Refused(format!("native scan: {reason}"));
    }
    match compile_to_object(&ir, "probe", &dir.join("probe.o"), Some("main"), None, None, false) {
        Ok(()) => Outcome::Runs,
        Err(error) => Outcome::Refused(format!("code generator: {error}")),
    }
}

#[test]
fn every_builtin_method_native_code_refuses_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let mut refused = Vec::new();
    let mut not_probed = Vec::new();
    let mut runs = 0;
    for receiver in receivers() {
        for name in BUILTIN_METHOD_NAMES {
            let Some(sig) = builtin_method(&receiver, name) else { continue };
            let call = format!("{}.{name}", receiver.display_name());
            match outcome(&receiver, name, &sig.params, &sig.ret, dir.path()) {
                Outcome::Runs => runs += 1,
                Outcome::Refused(why) => refused.push((call, why)),
                Outcome::NotProbed(why) => not_probed.push(format!("{call}: {why}")),
            }
        }
    }
    let listed = include_str!("native_builtin_gaps.txt");
    let expected: Vec<&str> = listed.lines().filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    let found: Vec<&str> = refused.iter().map(|(call, _)| call.as_str()).collect();
    let newly_refused: Vec<&(String, String)> = refused.iter().filter(|(call, _)| !expected.contains(&call.as_str())).collect();
    let now_running: Vec<&&str> = expected.iter().filter(|call| !found.contains(call)).collect();
    assert!(
        newly_refused.is_empty() && now_running.is_empty(),
        "native_builtin_gaps.txt no longer matches what native code refuses.\n\
         Refused and not listed (native code lost a method, or it was never listed): {newly_refused:#?}\n\
         Listed but now compiled (remove these lines): {now_running:?}\n\
         {runs} calls compile; {} are refused; {} could not be written as a probe: {not_probed:#?}",
        found.len(),
        not_probed.len(),
    );
    // A probe that cannot be written is a hole in this check, not a pass.
    assert!(not_probed.is_empty(), "calls the inventory could not write: {not_probed:#?}");
}
