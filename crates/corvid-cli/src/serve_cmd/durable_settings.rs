//! What a program with durable actions must declare to be served.

/// What a program with durable actions must declare to be served: the
/// retention and the count its servers declare (durable action runs DR-1,
/// DC-1), and each durable action's own count (DC-2). `Ok(None)` when it
/// has no durable action.
pub(super) fn durable_run_settings(
    durable_actions: &[String],
    contract: &corvid_abi::app_contract::ApplicationContract,
    ir: &corvid_ir::IrFile,
    has_data_dir: bool,
) -> Result<Option<DurableSettings>, String> {
    // A count on an action that is not durable would limit nothing: only a
    // durable action's runs wait in the queue.
    if let Some(action) = ir.actions.iter().find(|action| action.runs_at_once.is_some() && !durable_actions.contains(&action.name)) {
        return Err(format!(
            "declares `runs at once:` on the action `{}`, which cannot reach a `with batch` prompt and so does not run as a durable job; only a durable action's runs wait their turn. Remove the line",
            action.name
        ));
    }
    let Some(first) = durable_actions.first() else { return Ok(None) };
    if let Some(open) = contract
        .actions
        .iter()
        .find(|action| durable_actions.contains(&action.callable.name) && action.policy.is_none())
    {
        return Err(format!(
            "has the action `{}`, which can reach a `with batch` prompt and so runs as a durable job, but it requires no sign-in: a durable run runs as the person who starts it. Give it a `requires`",
            open.callable.name
        ));
    }
    if !has_data_dir {
        return Err(format!(
            "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: set `CORVID_SERVE_DATA_DIR` to where its runs are kept, so a restart loses no run and no batch already paid for"
        ));
    }
    let kept = declared_once(ir.servers.iter().filter_map(|server| server.runs_kept_ms), "runs kept:").ok_or_else(|| format!(
        "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: declare how long a finished run's result stays readable, as `runs kept: 168 hours` in a `server` block. Its result can hold a person's data, so it is never kept by default"
    ))??;
    // Durable run concurrency DC-1: how many runs may be busy at once is a
    // load and cost choice, so it is declared, never assumed.
    let at_once = declared_once(ir.servers.iter().filter_map(|server| server.runs_at_once), "runs at once:").ok_or_else(|| format!(
        "has the action `{first}`, which can reach a `with batch` prompt and so runs as a durable job: declare how many of its runs may be busy at once, as `runs at once: 4` in a `server` block, beside `runs kept:`. It is a load and cost choice, so there is no default"
    ))??;
    // Each durable action's own count (DC-2), within the server's; every
    // durable action gets one, so a line removed from the source lifts the
    // limit an earlier start set.
    let mut per_action = Vec::new();
    for name in durable_actions {
        let declared = ir.actions.iter().find(|action| &action.name == name).and_then(|action| action.runs_at_once);
        if let Some(count) = declared.filter(|count| *count > at_once) {
            return Err(format!(
                "declares `runs at once: {count}` on the action `{name}`, more than the server's `runs at once: {at_once}`, so it could never be reached; make it at most {at_once}"
            ));
        }
        per_action.push((name.clone(), declared.unwrap_or(at_once)));
    }
    Ok(Some(DurableSettings { kept_ms: kept, at_once, per_action }))
}

/// The durable-run settings a served program declares.
pub(super) struct DurableSettings {
    pub(super) kept_ms: u64,
    pub(super) at_once: u32,
    /// Each durable action and how many of its runs may be busy at once.
    pub(super) per_action: Vec<(String, u32)>,
}

/// A durable-run setting declared once for the whole program: `None` when
/// no server declares it, an error when two declare it differently.
fn declared_once<T: PartialEq + Copy>(mut declared: impl Iterator<Item = T>, field: &str) -> Option<Result<T, String>> {
    let first = declared.next()?;
    if declared.all(|other| other == first) {
        Some(Ok(first))
    } else {
        Some(Err(format!(
            "declares `{field}` differently in more than one server; it holds once for the whole program's durable runs, so declare it once"
        )))
    }
}
