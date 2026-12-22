//! A `live` route's evaluation in a built server's route runner
//! (`docs/proposals/live-routes-in-a-built-server.md`). The server keeps the
//! rows it last sent each shared evaluation, and the commits it has heard
//! since. With [`LIVE_ENV`] set, it starts the runner on the live entry and
//! writes them on one line of standard input. The runner decides from the
//! commits whether the query needs reading again (the runtime's `Watched`
//! and `WrittenBatch`, as `corvid serve` decides), runs the query, and
//! prints the new rows and the frames that carry a subscriber to them
//! (`live_wire::frames`, as `corvid serve` sends them). The server only
//! moves the frames.
//!
//! When the commits name few enough of the delivered table's rows and the
//! query's order lets the runner place them, the query reads only those
//! rows and the runner merges them into the previous ones
//! (`merge_rechecked`, as `corvid serve` does). A row it cannot place
//! makes it answer `{"whole": true}`, and the server asks again with
//! `whole` set, for the query read whole.

use crate::tables::{live_wire, merge_rechecked, LiveRow, RowOrder, TableCommit, Watched, WrittenBatch, WrittenRows, MOST_ROWS_RECHECKED};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::OnceLock;

/// The server sets it to `1` to ask for a live entry's evaluation.
pub const LIVE_ENV: &str = "CORVID_LIVE";

/// The server sets it to `1` to ask what an action's returned error says to
/// a page that called it with a form over the live socket, writing the
/// action's JSON answer on standard input; the runner prints the text, as
/// `corvid serve` writes it in the call's `form_error`.
pub const FORM_ERROR_ENV: &str = "CORVID_LIVE_FORM_ERROR";

/// When the server asked what a returned error says, answer and end the run.
pub(super) fn form_error_when_asked() {
    if std::env::var(FORM_ERROR_ENV).as_deref() != Ok("1") {
        return;
    }
    let mut body = String::new();
    {
        use std::io::Read;
        let _ = std::io::stdin().read_to_string(&mut body);
    }
    let answer: Value = serde_json::from_str(body.trim()).unwrap_or(Value::Null);
    super::route_runner_exports::print_answer(&crate::browser_answers::returned_error_detail(&answer));
    super::process_end::end_process(0)
}

/// What the route table says of a live entry: the delivered table's key
/// fields, which name each row, and the tables whose commits concern it.
#[derive(Deserialize, Debug, Clone)]
pub(super) struct LiveEntry {
    keys: Vec<String>,
    watched: Watched,
    /// Whether the query reads `actor` (`corvid_ir::reads_actor`): then
    /// each caller's rows are their own, and an evaluation is shared only
    /// among subscribers who are the same caller.
    #[serde(default)]
    reads_actor: bool,
    /// The query's order, when re-checked rows can be placed in it
    /// exactly (`RowOrder::of_live_query`); else every commit reads the
    /// query whole.
    #[serde(default)]
    order: Option<RowOrder>,
}

impl LiveEntry {
    /// The name of every database whose commits concern the query.
    pub(super) fn databases(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.watched.database.as_str()).chain(self.watched.others.iter().map(|(database, _)| database.as_str()))
    }
}

/// What the server asks, on one line of standard input.
#[derive(Deserialize, Default)]
struct Ask {
    /// The rows it last sent, as the runner printed them; absent for the
    /// first evaluation, or when the server wants a fresh snapshot.
    #[serde(default)]
    previous: Option<Vec<Value>>,
    /// Each commit it heard since, as `TableCommit::to_json` writes it.
    #[serde(default)]
    commits: Vec<Value>,
    /// The caller an authorization verified, as the handler's `actor`
    /// record; absent for a query that lets anyone watch. The server keeps
    /// it from the authorization and sends no credentials with an
    /// evaluation.
    #[serde(default)]
    actor: Option<Value>,
    /// Set, with the credentials a page's socket carries, to ask whether
    /// their caller may watch the entry, in place of an evaluation.
    #[serde(default)]
    authorize: Option<super::route_runner_exports::Credentials>,
    /// Set when the runner answered that the rows it re-checked could not
    /// be placed: the query is read whole.
    #[serde(default)]
    whole: bool,
}

/// An evaluation the runner will make: the rows it starts from and what
/// the commits wrote.
#[derive(Debug)]
struct Evaluation {
    keys: Vec<String>,
    previous: Vec<LiveRow>,
    /// `None` for a snapshot.
    batch: Option<WrittenRows>,
    /// Set when the query reads only the written rows: the table they are
    /// in, their keys, and the order that places them.
    recheck: Option<Recheck>,
}

#[derive(Debug)]
struct Recheck {
    table: String,
    keys: Vec<String>,
    order: RowOrder,
}

static EVALUATION: OnceLock<Evaluation> = OnceLock::new();
static ACTOR: OnceLock<Value> = OnceLock::new();

/// What the server's question asks of the query: `None` when none of the
/// commits concerns it, so its rows stand and nothing runs.
fn evaluation(entry: &LiveEntry, ask: Ask) -> Result<Option<Evaluation>, String> {
    let Some(previous) = ask.previous else {
        return Ok(Some(Evaluation { keys: entry.keys.clone(), previous: Vec::new(), batch: None, recheck: None }));
    };
    let previous = previous
        .into_iter()
        .map(|row| LiveRow::from_json(row, &entry.keys).ok_or_else(|| "a row the server sent back has no key or revision".to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut batch = WrittenBatch::default();
    let mut relevant = false;
    for commit in &ask.commits {
        let commit = TableCommit::from_json(commit).ok_or_else(|| format!("a commit the server sent does not read: {commit}"))?;
        if entry.watched.relevant(&commit) {
            relevant = true;
            batch.add(&entry.watched, &commit);
        }
    }
    if !relevant {
        return Ok(None);
    }
    let written = batch.finish();
    let few = !written.is_empty() && written.iter().count() <= MOST_ROWS_RECHECKED;
    let recheck = match (&entry.order, few && !ask.whole) {
        (Some(order), true) => Some(Recheck {
            table: entry.watched.table.clone(),
            keys: written.iter().map(|(key, _)| key.to_string()).collect(),
            order: order.clone(),
        }),
        _ => None,
    };
    Ok(Some(Evaluation { keys: entry.keys.clone(), previous, batch: Some(written), recheck }))
}

/// The keys a query on `table` reads only, when this run is a live
/// evaluation that re-checks that table's written rows.
pub(super) fn rechecked_keys(table: &str) -> Option<&'static [String]> {
    let recheck = EVALUATION.get()?.recheck.as_ref()?;
    (recheck.table == table).then_some(recheck.keys.as_slice())
}

/// What the runner prints once the query ran: the new rows, the snapshot
/// a subscriber who joins now receives (each frame as its text), and the frames that carry every
/// current subscriber from the previous rows to the new. Those frames
/// depend on whether a newer commit was waiting once the read was done
/// (see `live_wire::frames`), which only the server knows then, so both
/// are printed: `frames` for none waiting, `frames_unsettled` for one.
/// `read` is how many rows the query read: only the re-checked ones when
/// it re-checked written rows.
fn answer(evaluation: &Evaluation, rows: Value) -> Result<Value, String> {
    let Value::Array(rows) = rows else {
        return Err("the live query's answer is not a list of rows".into());
    };
    let read = rows.len();
    let rows = rows
        .into_iter()
        .map(|row| LiveRow::from_json(row, &evaluation.keys).ok_or_else(|| "a row of the live query's answer has no key or revision".to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    let next = match (&evaluation.recheck, &evaluation.batch) {
        (Some(recheck), Some(written)) => match merge_rechecked(&evaluation.previous, rows, written, &recheck.order) {
            Some(next) => next,
            None => return Ok(json!({ "whole": true })),
        },
        _ => rows,
    };
    let unsendable = || "a row's revision cannot be sent".to_string();
    // Each frame as the text a subscriber receives after its id, in the
    // field order `corvid serve` writes.
    let text = |frame: &live_wire::Delivery| serde_json::to_string(frame).map_err(|error| error.to_string());
    let texts = |frames: Vec<live_wire::Delivery>| frames.iter().map(text).collect::<Result<Vec<_>, _>>();
    let snapshot = text(&live_wire::snapshot(&next).ok_or_else(unsendable)?)?;
    let frames = texts(live_wire::frames(&evaluation.previous, &next, evaluation.batch.as_ref(), true).ok_or_else(unsendable)?)?;
    let unsettled = texts(live_wire::frames(&evaluation.previous, &next, evaluation.batch.as_ref(), false).ok_or_else(unsendable)?)?;
    Ok(json!({
        "rows": next.into_iter().map(|row| row.row).collect::<Vec<_>>(),
        "snapshot": snapshot,
        "frames": frames,
        "frames_unsettled": unsettled,
        "read": read,
    }))
}

/// When the server asked about a live entry, read its question. An
/// authorization is checked against the entry's policy as `corvid serve`
/// checks a subscription (a refusal is answered as any route's is), its
/// caller printed with the key it shares an evaluation under, and the run
/// ends. An evaluation whose commits do not concern its query says so and
/// ends the run before the handler starts. Returns whether this run is a
/// live evaluation: its caller is the one the question carries, never
/// read from credentials.
pub(super) fn answer_when_asked(table: &super::route_runner_exports::RouteTable, route: usize, label: &str) -> bool {
    use super::route_runner_exports::{authorize, caller_actor, print_answer, stop};
    if std::env::var(LIVE_ENV).as_deref() != Ok("1") {
        return false;
    }
    let Some(entry) = table.live_entry(route) else {
        stop(format!("internal compiler error: the server asked for a live evaluation of `{label}`, which is not live"));
    };
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the live question could not be read: {error}")));
    }
    let mut ask: Ask = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the live question does not read: {error}")));
    if let Some(credentials) = ask.authorize.take() {
        let Some(policy) = table.signed_in_policy(route) else {
            stop(format!("internal compiler error: the server asked who may watch `{label}`, which lets anyone watch"));
        };
        let actor = caller_actor(&authorize(table, policy, label, credentials));
        print_answer(&authorized(entry, actor).to_string());
        super::process_end::end_process(0)
    }
    if let Some(actor) = ask.actor.take() {
        let _ = ACTOR.set(actor);
    }
    match evaluation(entry, ask) {
        Ok(Some(evaluation)) => {
            let _ = EVALUATION.set(evaluation);
        }
        Ok(None) => {
            print_answer(&json!({ "unchanged": true }).to_string());
            super::process_end::end_process(0)
        }
        Err(why) => stop(why),
    }
    true
}

/// The answer to an authorization: the caller, and the key that keeps
/// one caller's rows from another's when the query reads `actor`.
fn authorized(entry: &LiveEntry, actor: Value) -> Value {
    let key = entry.reads_actor.then(|| actor.to_string());
    json!({ "actor": actor, "key": key })
}

/// The caller this live evaluation runs as, when its question carries one.
pub(super) fn actor() -> Option<&'static Value> {
    ACTOR.get()
}

/// The text to print for the query's answer, when this run is a live
/// evaluation.
pub(super) fn answered(rows: &Value) -> Option<String> {
    let evaluation = EVALUATION.get()?;
    Some(answer(evaluation, rows.clone()).unwrap_or_else(|why| super::route_runner_exports::stop(why)).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> LiveEntry {
        LiveEntry {
            keys: vec!["card".into()],
            watched: Watched { database: "main".into(), table: "Card".into(), others: vec![("main".into(), "Board".into())] },
            reads_actor: false,
            order: None,
        }
    }

    fn frame(text: &Value) -> Value {
        serde_json::from_str(text.as_str().expect("a frame is text")).unwrap()
    }

    fn card(card: i64, revision: i64) -> Value {
        json!({ "card": card, "title": format!("card {card}"), "revision": revision })
    }

    fn commit(tables: &[&str], rows: &[(&str, i64)]) -> Value {
        let mut commit = TableCommit::of_tables("main", tables.iter().map(|t| t.to_string()));
        if !rows.is_empty() {
            let mut written = WrittenRows::default();
            for (key, revision) in rows {
                written.note(*key, *revision);
            }
            commit.rows.insert("Card".into(), written);
        }
        commit.to_json()
    }

    #[test]
    fn a_caller_keys_an_evaluation_only_when_the_query_reads_actor() {
        let actor = json!({ "id": "ana", "tenant": "public", "display_name": "ana", "roles": [], "permissions": [] });
        assert_eq!(authorized(&entry(), actor.clone()), json!({ "actor": actor, "key": null }));
        let reads = LiveEntry { reads_actor: true, ..entry() };
        assert_eq!(authorized(&reads, actor.clone())["key"], json!(actor.to_string()));
    }

    #[test]
    fn a_first_evaluation_is_a_snapshot() {
        let evaluation = evaluation(&entry(), Ask::default()).unwrap().unwrap();
        let answer = answer(&evaluation, json!([card(1, 1)])).unwrap();
        assert_eq!(answer["frames"].as_array().unwrap().len(), 1);
        assert_eq!(frame(&answer["frames"][0])["type"], "snapshot");
        assert_eq!(frame(&answer["snapshot"])["rows"][0]["revision"], "1");
        assert!(answer["snapshot"].as_str().unwrap().starts_with("{\"type\":\"snapshot\","), "{}", answer["snapshot"]);
        assert_eq!(answer["rows"], json!([card(1, 1)]));
    }

    #[test]
    fn a_commit_to_no_table_the_query_reads_runs_nothing() {
        let ask = Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Note"], &[])], ..Ask::default() };
        assert!(evaluation(&entry(), ask).unwrap().is_none());
    }

    #[test]
    fn a_commit_that_writes_a_row_sends_its_change() {
        let ask = Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Card"], &[("[2]", 2)])], ..Ask::default() };
        let evaluation = evaluation(&entry(), ask).unwrap().unwrap();
        assert_eq!(evaluation.batch.as_ref().unwrap().revision("[2]"), Some(2));
        let answer = answer(&evaluation, json!([card(1, 1), card(2, 2)])).unwrap();
        assert_eq!(frame(&answer["frames"][0]), json!({ "type": "change", "kind": "added", "index": 1, "revision": "2", "row": card(2, 2) }));
    }

    #[test]
    fn a_commit_to_another_table_the_query_reads_reads_it_whole() {
        let ask = Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Board"], &[])], ..Ask::default() };
        let evaluation = evaluation(&entry(), ask).unwrap().unwrap();
        assert!(evaluation.batch.as_ref().unwrap().is_empty());
        let answer = answer(&evaluation, json!([card(1, 1)])).unwrap();
        assert_eq!(answer["frames"], json!([]));
    }

    #[test]
    fn a_removal_while_a_newer_commit_waits_is_a_snapshot() {
        let ask = Ask { previous: Some(vec![card(1, 1), card(2, 1), card(3, 1)]), commits: vec![commit(&["Card"], &[("[2]", 3)])], ..Ask::default() };
        let evaluation = evaluation(&entry(), ask).unwrap().unwrap();
        let answer = answer(&evaluation, json!([card(1, 1), card(3, 1)])).unwrap();
        assert_eq!(frame(&answer["frames"][0])["kind"], "removed");
        assert_eq!(frame(&answer["frames_unsettled"][0])["type"], "snapshot");
    }

    fn by_card() -> LiveEntry {
        use crate::tables::{ColumnKind, OrderColumn, TableEngine};
        let card = OrderColumn { name: "card", kind: ColumnKind::Integer, nullable: false };
        LiveEntry { order: RowOrder::of_query(TableEngine::Sqlite, None, &[card]), ..entry() }
    }

    #[test]
    fn a_commit_that_writes_few_rows_reads_only_those() {
        let ask = Ask { previous: Some(vec![card(1, 1), card(3, 1)]), commits: vec![commit(&["Card"], &[("[2]", 2)])], ..Ask::default() };
        let evaluation = evaluation(&by_card(), ask).unwrap().unwrap();
        assert_eq!(evaluation.recheck.as_ref().unwrap().keys, vec!["[2]".to_string()]);
        // The query read card 2 alone; it is placed between 1 and 3.
        let answer = answer(&evaluation, json!([card(2, 2)])).unwrap();
        assert_eq!(answer["read"], 1);
        assert_eq!(answer["rows"], json!([card(1, 1), card(2, 2), card(3, 1)]));
        assert_eq!(frame(&answer["frames"][0]), json!({ "type": "change", "kind": "added", "index": 1, "revision": "2", "row": card(2, 2) }));
    }

    #[test]
    fn a_rechecked_row_the_commit_did_not_write_reads_the_query_whole() {
        let ask = Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Card"], &[("[2]", 2)])], ..Ask::default() };
        let evaluation = evaluation(&by_card(), ask).unwrap().unwrap();
        assert_eq!(answer(&evaluation, json!([card(5, 2)])).unwrap(), json!({ "whole": true }));
    }

    #[test]
    fn an_ask_for_the_whole_query_or_a_query_without_an_order_rechecks_nothing() {
        let ask = || Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Card"], &[("[2]", 2)])], ..Ask::default() };
        assert!(evaluation(&by_card(), Ask { whole: true, ..ask() }).unwrap().unwrap().recheck.is_none());
        assert!(evaluation(&entry(), ask()).unwrap().unwrap().recheck.is_none());
        let many: Vec<(String, i64)> = (0..=MOST_ROWS_RECHECKED as i64).map(|n| (format!("[{n}]"), 2)).collect();
        let many: Vec<(&str, i64)> = many.iter().map(|(key, revision)| (key.as_str(), *revision)).collect();
        let crowded = Ask { previous: Some(vec![card(1, 1)]), commits: vec![commit(&["Card"], &many)], ..Ask::default() };
        assert!(evaluation(&by_card(), crowded).unwrap().unwrap().recheck.is_none());
    }

    #[test]
    fn a_row_without_its_revision_is_refused() {
        let evaluation = evaluation(&entry(), Ask::default()).unwrap().unwrap();
        assert!(answer(&evaluation, json!([{ "card": 1 }])).is_err());
    }
}
