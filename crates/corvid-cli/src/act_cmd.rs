//! `corvid act <action> --field value ...` (B10-4): call a declared
//! action from the command line.
//!
//! The input is read by the same rules as every other caller: flags are
//! text values read like form fields (one per record field when the
//! action takes one record, otherwise one per parameter; a `List`
//! repeats its flag, an `Option` may be left out), or `--json` gives the
//! input as JSON. The result prints as public JSON, the same form an HTTP
//! caller receives. Run here, the command line has no signed-in person,
//! so an action that requires one is refused by name rather than run as
//! no one; `--server` with `--token-file` calls it on a running server
//! with a grant the person made (assistant authority B11-5).

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use corvid_driver::{compile_to_ir_with_config_at_path, load_corvid_config_for, render_all_pretty, run_ir_with_runtime, Value};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;

use crate::action_calls::{catalog, decode_text_input, sent_json_input_or_refusal, TextInputRefusal};

pub(crate) fn cmd_act(file: &Path, action: &str, json: Option<&str>, mode: Option<&str>, remote: Option<crate::act_remote::Remote<'_>>, for_tests: bool, flags: &[String]) -> Result<u8> {
    let connector_mode = crate::run_cmd::parse_connector_mode(mode)?;
    let source = std::fs::read_to_string(file).with_context(|| format!("read {}", file.display()))?;
    let config = load_corvid_config_for(file);
    let ir = match compile_to_ir_with_config_at_path(&source, file, config.as_ref()) {
        Ok(ir) => ir,
        Err(diags) => {
            eprint!("{}", render_all_pretty(&diags, file, &source));
            return Ok(1);
        }
    };
    // Sent to a server, an action the contract marks durable is started as
    // a run and followed to its end (durable action runs DR-1).
    let mut retries_header: Option<String> = None;
    let actions = match remote {
        Some(_) => {
            let generated_at = String::new();
            match corvid_driver::compile_to_application_contract_with_config(&source, &file.display().to_string(), &generated_at, config.as_ref()) {
                Ok(contract) => {
                    // An action the server answers once when retried (RA-2)
                    // gets a key, so the command can safely send the call
                    // again; one that takes no key (it answers a stream, or
                    // needs no sign-in) is sent once, without one.
                    retries_header = contract.actions.iter().find(|declared| declared.callable.name == action).and_then(|declared| declared.retry_key.clone());
                    let durable = contract.durable_action_names();
                    crate::action_calls::catalog_marking_durable(&ir, &|name| durable.iter().any(|d| d == name))?
                }
                Err(diags) => {
                    eprint!("{}", render_all_pretty(&diags, file, &source));
                    return Ok(1);
                }
            }
        }
        None => catalog(&ir)?,
    };
    let Some(endpoint) = actions.iter().find(|a| a.name == action) else {
        let declared: Vec<&str> = actions.iter().map(|a| a.name.as_str()).collect();
        eprintln!(
            "error: `{}` declares no action `{action}`; its actions are: {}",
            file.display(),
            if declared.is_empty() { "none".to_string() } else { declared.join(", ") }
        );
        return Ok(1);
    };
    if endpoint.policy.requires_auth() && remote.is_none() {
        eprintln!(
            "error: action `{action}` requires a signed-in caller, and `corvid act` run here acts as no one. Call it on the running server with a grant you made: `corvid act --server <url> --token-file <file> {action} ...`."
        );
        return Ok(1);
    }

    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|t| (t.id, t)).collect();
    let inputs = match json {
        Some(text) => {
            if !flags.is_empty() {
                eprintln!("error: give the input as `--json` or as flags, not both");
                return Ok(1);
            }
            // Read keeping each number's text, so a refused number is
            // told as it was written.
            // What is wrong is said once, in the words a server's answer
            // says it in, after the name of what was given here.
            let sent = corvid_public_json::sent_json::SentJson::read(text.as_bytes())
                .map_err(|why| anyhow::anyhow!("`--json` is not JSON: {}", why.what()))?;
            match sent_json_input_or_refusal(endpoint, &sent, &types_by_id, crate::action_calls::Rules { ir: &ir, runtime: None }) {
                Ok(inputs) => inputs,
                Err(refused) => {
                    print_refusal(&refused.to_json(), Named::AsSent);
                    return Ok(1);
                }
            }
        }
        None => {
            let given = match flag_values(flags) {
                Ok(given) => given,
                Err(err) => {
                    eprintln!("error: {err}");
                    return Ok(1);
                }
            };
            let flags = flag_names(endpoint, &types_by_id);
            if let Some(unknown) = given.keys().find(|name| !flags.contains(&name.as_str())) {
                let meant = meant_flag(unknown, &flags).map(|flag| format!("; did you mean `--{flag}`?")).unwrap_or_default();
                eprintln!("error: action `{action}` takes no `--{unknown}`{meant}");
                return Ok(1);
            }
            match decode_text_input(endpoint, &given, &types_by_id, corvid_public_json::refused_input::Sent::Flag, crate::action_calls::Rules { ir: &ir, runtime: None }) {
                Ok(inputs) => inputs,
                Err(TextInputRefusal::Unsupported(detail)) => {
                    eprintln!("error: {detail}");
                    return Ok(1);
                }
                // Every refused flag, one line each, whichever rule refused it.
                Err(TextInputRefusal::RefusedFields(refused)) => {
                    print_refusal(&refused.to_json(), Named::AsFlags);
                    return Ok(1);
                }
                Err(TextInputRefusal::RuleRefused(body)) => {
                    print_refusal(&body, Named::AsFlags);
                    return Ok(1);
                }
            }
        }
    };

    // Checked here by the same rules the server applies, then sent there,
    // which checks it again and runs it as the grant allows.
    if let Some(remote) = remote {
        let body = match crate::action_calls::encode_json_input(endpoint, &inputs, &types_by_id) {
            Ok(body) => body,
            Err(reason) => {
                eprintln!("error: {reason}");
                return Ok(1);
            }
        };
        return crate::act_remote::call(&remote, &endpoint.path, &body, endpoint.durable, retries_header.as_deref());
    }

    // Decided before the action runs: a stand-in for the model or a tool
    // is honoured and said, and `CORVID_APPROVE_AUTO` only with
    // `--for-tests`; without the flag the call refuses to start.
    let switches = corvid_runtime::test_switches::decide(&corvid_runtime::test_switches::MadeFor::developer_command("corvid act", for_tests))
        .map_err(|refusal| corvid_driver::refused::refused(refusal.to_string()))?;
    switches.say_line_once();
    // An action run here opens the program's own tables, so it starts only
    // when each is in its database as declared: the check `corvid run` and
    // `corvid serve` make, in the same words. Sent to a server, the server
    // made it when it started.
    if let Some(refusal) = corvid_driver::tables_at_start::refusal_before_a_run("corvid act", &ir, &source, file) {
        eprintln!("error: {refusal}");
        return Ok(1);
    }
    let Some(runtime) = corvid_driver::interpreter_runtime(file, &ir, connector_mode, &switches)? else {
        return Ok(1);
    };
    runtime.emit_host_event("action", serde_json::json!({ "action": endpoint.name, "surface": "cli" }));
    let agent = ir.agents.iter().find(|a| a.name == endpoint.agent).expect("the catalog names a lowered agent");
    let tokio_rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let printed = tokio_rt.block_on(async {
        let value = run_ir_with_runtime(&ir, Some(&endpoint.agent), inputs, &runtime)
            .await
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        print_result(value, &agent.return_ty, &types_by_id).await
    });
    // The action ran and said no: it did not do the work asked, so the
    // command fails, and a script does not go on as if it had.
    let returned_error = printed.as_ref().ok().and_then(|printed| {
        use corvid_runtime::action_status::{cases_in, of_returned_error};
        let answered = of_returned_error(&agent.return_ty, &cases_in(&ir.types))?.of_request_to(&ir, &agent.name);
        let answer = printed.as_ref()?;
        answered.for_answer(answer).map(|_| (answered.refused_input(answer, if json.is_some() { corvid_public_json::refused_input::Sent::ActionJson } else { corvid_public_json::refused_input::Sent::Flag }), answer))
    });
    if let Some((refused, answer)) = returned_error {
        match refused {
            // A field the program refused is said as a refused flag is.
            Some(refused) => print_refusal(&refused.to_json(), if json.is_some() { Named::AsSent } else { Named::AsFlags }),
            None => {
                println!("{}", serde_json::to_string_pretty(answer)?);
                eprintln!("error: the action returned an error: {}", corvid_runtime::browser_answers::returned_error_detail(answer));
            }
        }
        return Ok(1);
    }
    match printed {
        Ok(answer) => {
            if let Some(answer) = answer {
                println!("{}", serde_json::to_string_pretty(&answer)?);
            }
            Ok(0)
        }
        Err(err) => {
            eprintln!("error: {err}");
            Ok(1)
        }
    }
}

/// How a refused value's place is named in the command's error.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    /// As the flag that gave it: `--seats`.
    AsFlags,
    /// As its path in the JSON that was sent: `lines[0].quantity`.
    AsSent,
}

/// The lines `corvid act` prints for a refused input, from the refusal's
/// body: one for each entry of `refused`, naming the place and saying the
/// entry's own sentence (``error: `--date`: Write the date as
/// 2027-03-13.``), whichever rule refused it. A refusal that names no
/// value prints its `detail`.
fn refusal_lines(body: &serde_json::Value, named: Named) -> Vec<String> {
    let entries = body["refused"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if entries.is_empty() {
        return vec![format!("error: {}", body["detail"].as_str().unwrap_or("the input was refused"))];
    }
    entries
        .iter()
        .map(|entry| {
            let path = entry["path"].as_str().unwrap_or("");
            let place = if named == Named::AsFlags && !path.is_empty() { format!("--{path}") } else { path.to_string() };
            format!("error: {}", corvid_public_json::refused_input::one_line(&place, entry["message"].as_str().unwrap_or("")))
        })
        .collect()
}

fn print_refusal(body: &serde_json::Value, named: Named) {
    for line in refusal_lines(body, named) {
        eprintln!("{line}");
    }
}

/// `--name value` and `--name=value` pairs, every value kept under its
/// name in order, so a `List` parameter repeats its flag.
fn flag_values(flags: &[String]) -> Result<HashMap<String, Vec<String>>, String> {
    let mut given: HashMap<String, Vec<String>> = HashMap::new();
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        let Some(name) = flag.strip_prefix("--") else {
            return Err(format!("expected `--name value`, got `{flag}`"));
        };
        let (name, value) = match name.split_once('=') {
            Some((name, value)) => (name.to_string(), value.to_string()),
            None => {
                let value = rest.next().ok_or_else(|| format!("`--{name}` needs a value"))?;
                (name.to_string(), value.clone())
            }
        };
        given.entry(name).or_default().push(value);
    }
    Ok(given)
}

/// The names a flag may have: each part of the action's input, which is
/// a field of the record it takes, or one of its parameters.
fn flag_names<'a>(endpoint: &'a crate::action_calls::ActionEndpoint, types_by_id: &HashMap<DefId, &'a IrType>) -> Vec<&'a str> {
    let record = match &endpoint.whole_input {
        Some(Type::Struct(id)) => types_by_id.get(id),
        Some(Type::ImportedStruct(record)) => types_by_id.get(&record.def_id),
        _ => return endpoint.params.iter().map(|(param, _)| param.as_str()).collect(),
    };
    record.map(|t| t.fields.iter().map(|f| f.name.as_str()).collect()).unwrap_or_default()
}

/// The flag `unknown` most likely stands for: the one it is once each
/// `-` is read as `_` (a flag is the field's name, and a name has no
/// `-`), or else the nearest in spelling, by the measure every "did you
/// mean" in Corvid uses.
fn meant_flag(unknown: &str, flags: &[&str]) -> Option<String> {
    let underscored = unknown.replace('-', "_");
    if flags.contains(&underscored.as_str()) {
        return Some(underscored);
    }
    corvid_ast::spelling::nearest_name(&underscored, flags.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::{meant_flag, refusal_lines, Named};

    /// One line for each refused value, in one style whichever rule
    /// refused it; a flag is named as it was typed.
    #[test]
    fn a_refusal_prints_one_line_for_each_entry_from_the_entry() {
        let body = serde_json::json!({
            "error": "invalid_form",
            "detail": "`date`: Write the date as 2027-03-13. (1 more value was refused.)",
            "refused": [
                { "path": "date", "message": "Write the date as 2027-03-13.", "rule": "is_workshop_date" },
                { "path": "seats", "message": "Write a number between 1 and 6.", "rule": "between(1, 6)" },
            ],
        });
        assert_eq!(
            refusal_lines(&body, Named::AsFlags),
            ["error: `--date`: Write the date as 2027-03-13.", "error: `--seats`: Write a number between 1 and 6."]
        );
        assert_eq!(refusal_lines(&body, Named::AsSent), ["error: `date`: Write the date as 2027-03-13.", "error: `seats`: Write a number between 1 and 6."]);
        // The whole input has no place to name; a refusal with no list says its detail.
        let whole = serde_json::json!({ "refused": [{ "path": "", "message": "Send an object." }] });
        assert_eq!(refusal_lines(&whole, Named::AsFlags), ["error: Send an object."]);
        let no_list = serde_json::json!({ "error": "invalid_input", "detail": "`seat`: This is not a field of what is expected here." });
        assert_eq!(refusal_lines(&no_list, Named::AsSent), ["error: `seat`: This is not a field of what is expected here."]);
    }

    #[test]
    fn a_flag_written_with_a_hyphen_or_misspelt_is_matched_to_the_real_one() {
        let flags = ["name", "days_between"];
        assert_eq!(meant_flag("days-between", &flags).as_deref(), Some("days_between"));
        assert_eq!(meant_flag("days-betwen", &flags).as_deref(), Some("days_between"), "both slips at once");
        assert_eq!(meant_flag("nmae", &flags).as_deref(), Some("name"));
        assert_eq!(meant_flag("colour", &flags), None, "nothing close is not guessed");
    }
}

/// The result as public JSON; a stream prints one JSON value per line as
/// each item arrives.
/// The result in its public JSON, for the caller to print; a stream's
/// items are printed as they come, and leave nothing.
async fn print_result(value: Value, ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Result<Option<serde_json::Value>, anyhow::Error> {
    let encode = |value: &Value, ty: &Type| {
        corvid_vm::encode_public_json(value, ty, types_by_id).map_err(|reason| anyhow::anyhow!("the result has no JSON form: {reason}"))
    };
    match (value, ty) {
        (Value::Stream(stream), Type::Stream(item)) => {
            while let Some(next) = stream.next().await {
                let chunk = next.map_err(|err| anyhow::anyhow!("{err:?}"))?;
                println!("{}", encode(&chunk, item)?);
            }
            Ok(None)
        }
        (value, ty) => Ok(Some(encode(&value, ty)?)),
    }
}
