import { withCsrf } from "./csrf.js";
import { isReturnedError } from "./returned-error.js";

// The signed-in person's activity (agent activity AA-3): what was done in
// their name, by them or by an assistant, read from `GET /__activity`.
// Each entry keeps the person's confirmation, a reviewer's approval and
// what happened when it ran apart, so a confirmed call that failed never
// reads as approved. A waiting request can be confirmed or declined, and a
// reversible change undone, each through the server's own routes, which
// check the person's authority afresh. Nothing is decided here.
//
// The page marks the panel with `data-corvid-activity`; `ui.activity_history`
// writes it. The panel tells the page when a decision changed something
// (`corvid:activity-changed`) and reloads when the page reports an action
// (`corvid:action-completed`).

const panel = document.querySelector("[data-corvid-activity]");
const list = panel?.querySelector("ol");
const outcome = panel?.querySelector("[role=status]");
const shown = Number(panel?.dataset.corvidActivity) || 20;
let busy = false;
let generation = 0;
let snapshot;

// `move_card` reads "Move card"; a choice's `InProgress` reads "In progress".
const humanize = name => {
    const words = name.replaceAll("_", " ").replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase();
    return words.charAt(0).toUpperCase() + words.slice(1);
};

// An input as a person reads it: a choice by its variant, a record by its
// fields. A row's revision is how the server spots a concurrent edit, not
// something a person asked for, so it is left out.
function describeValue(value) {
    if (value === null || value === undefined) return "none";
    if (Array.isArray(value)) return value.map(describeValue).join(", ");
    if (typeof value === "object") {
        if (typeof value.variant === "string") {
            const fields = Array.isArray(value.fields) && value.fields.length
                ? " (" + value.fields.map(describeValue).join(", ") + ")" : "";
            return humanize(value.variant) + fields;
        }
        return describeInputs(value);
    }
    return String(value);
}

function describeInputs(inputs) {
    if (!inputs || typeof inputs !== "object") return "";
    const parts = [];
    for (const [name, value] of Object.entries(inputs)) {
        if (name === "revision") continue;
        if (value && typeof value === "object" && !Array.isArray(value) && typeof value.variant !== "string") {
            const inner = describeInputs(value);
            if (inner) parts.push(inner);
        } else {
            // A name and its value are told apart: "message Launch the
            // newsletter" read as one phrase.
            parts.push(name.replaceAll("_", " ") + ": " + describeValue(value));
        }
    }
    return parts.join(", ");
}

// An entry's inputs as a line of their own, starting with a capital.
function inputsLine(inputs) {
    const said = describeInputs(inputs);
    return said.charAt(0).toUpperCase() + said.slice(1);
}

const time = ms => new Date(ms).toLocaleTimeString([], {hour: "2-digit", minute: "2-digit"});

function who(entry) {
    if (entry.requested_by?.kind === "assistant") return entry.requested_by.label || "An assistant";
    return "You";
}

const CONFIRMATION = {
    pending: "Waiting for you", confirmed: "You confirmed it", declined: "You declined it",
    expired: "Expired before you decided", revoked: "The assistant's access was revoked first"
};
const APPROVAL = {pending: "Waiting for a reviewer", approved: "Approved", denied: "Denied", expired: "Expired", not_needed: "Not needed"};

function errorText(error) {
    if (!error) return "";
    if (typeof error.public === "string") return error.public;
    if (typeof error.variant === "string") return humanize(error.variant);
    return "the action's declared error";
}

// How many items a call that answered a stream sent, when it did.
function itemsSent(execution) {
    const n = execution.items_sent;
    if (typeof n !== "number") return "";
    return " (" + n + (n === 1 ? " item" : " items") + " sent)";
}

function result(execution) {
    switch (execution?.status) {
        case "succeeded": return "Done" + itemsSent(execution);
        // The action answered with an error case it declares: not done, by
        // its own answer, and nothing failed.
        case "returned": return "Not done: " + errorText(execution.error);
        case "failed": return "Failed: " + errorText(execution.error) + itemsSent(execution);
        case "refused": return "Not run: " + execution.reason;
        case "cancelled": return "Stopped: " + execution.reason + itemsSent(execution);
        default: return "Not run yet";
    }
}

function undoText(undo) {
    if (undo?.status === "undone") return "Undone";
    if (undo?.status === "conflict") return "Undo refused: a newer edit was kept";
    // A change undo cannot put back says why, so the person knows before
    // looking for a button that is not there.
    if (undo?.available === false && typeof undo.detail === "string") return undo.detail;
    return null;
}

// What a call's runs spent on models: "$0.0042", "No cost" when nothing
// was spent, and the calls whose cost nobody knows, never counted as $0.
// An amount comes as a number, or as decimal text where a number would not
// read back exactly. Nothing is shown before a run has ended.
function costText(entry) {
    const usd = entry.cost_usd;
    if (typeof usd !== "number" && typeof usd !== "string") return null;
    const unknown = Number(entry.unknown_cost_calls) || 0;
    // Written out in full, never as "1e-7".
    const amount = typeof usd === "number"
        ? usd.toLocaleString("en-US", {useGrouping: false, maximumFractionDigits: 20}) : usd;
    const known = Number(usd) === 0 ? null : "$" + amount;
    const calls = unknown === 1 ? "1 model call of unknown cost" : unknown + " model calls of unknown cost";
    if (!unknown) return known ?? "No cost";
    return known ? known + ", and " + calls : calls;
}

function element(tag, text, attributes = {}) {
    const node = document.createElement(tag);
    if (text !== undefined) node.textContent = text;
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    return node;
}

function button(label, entry, decision) {
    const control = element("button", label, {type: "button"});
    control.dataset.entry = entry.id;
    control.dataset.decision = decision;
    return control;
}

function render(entries) {
    const items = entries.map(entry => {
        const item = element("li");
        const article = element("article", undefined, {"aria-labelledby": "activity-" + entry.id});
        const heading = element("h3", who(entry) + ": " + humanize(entry.action), {id: "activity-" + entry.id});
        // Focus returns here when a decision removes the button that had it.
        heading.tabIndex = -1;
        article.append(heading);
        const inputs = inputsLine(entry.inputs);
        if (inputs) article.append(element("p", inputs));
        const parts = element("dl");
        const part = (term, detail) => parts.append(element("dt", term), element("dd", detail));
        part("Asked", time(entry.requested_ms));
        // The assistant's own words, set as text and quoted, so they read
        // as what it said, never as what the app found.
        if (typeof entry.assistant_said === "string") part("The assistant said", "“" + entry.assistant_said + "”");
        if (entry.confirmation) part("Your decision", CONFIRMATION[entry.confirmation.status] ?? entry.confirmation.status);
        if (entry.approval) part("Review", APPROVAL[entry.approval.status] ?? entry.approval.status);
        part("Result", result(entry.execution));
        const cost = costText(entry);
        if (cost) part("Cost", cost);
        const undone = undoText(entry.undo);
        if (undone) part("Undo", undone);
        article.append(parts);
        const actions = [];
        if (entry.confirmation?.status === "pending" && entry.confirmation.id) {
            actions.push(button("Confirm", entry, "confirm"), button("Decline", entry, "decline"));
        }
        if (entry.undo?.available === true) actions.push(button("Undo", entry, "undo"));
        if (actions.length) {
            const group = element("p");
            group.append(...actions);
            article.append(group);
        }
        item.append(article);
        return item;
    });
    if (!items.length) items.push(element("li", "Nothing has been done in your name yet."));
    const focused = document.activeElement;
    const focus = list.contains(focused) && focused.dataset.entry
        ? {entry: focused.dataset.entry, decision: focused.dataset.decision} : null;
    list.replaceChildren(...items);
    if (focus) {
        const again = list.querySelector(`button[data-entry="${CSS.escape(focus.entry)}"][data-decision="${focus.decision}"]`);
        (again ?? list.querySelector(`#activity-${CSS.escape(focus.entry)}`))?.focus();
    }
}

async function reload() {
    const version = ++generation;
    const response = await fetch(`/__activity?limit=${shown}`, {cache: "no-store", mode: "same-origin", redirect: "error"});
    if (version !== generation) return;
    if ([401, 403].includes(response.status)) {
        list.replaceChildren(element("li", "Sign in to see what was done in your name."));
        snapshot = undefined;
        return;
    }
    if (!response.ok) throw new Error("Activity unavailable");
    const text = await response.text();
    if (version !== generation || text === snapshot) return;
    snapshot = text;
    render(JSON.parse(text).activity ?? []);
}

async function decide(control) {
    const {entry, decision} = control.dataset;
    const record = JSON.parse(snapshot ?? "{}").activity?.find(item => item.id === entry);
    if (!record) return "That request is no longer listed.";
    const path = decision === "undo"
        ? `/__activity/${encodeURIComponent(entry)}/undo`
        : `/__confirmations/${encodeURIComponent(record.confirmation.id)}/${decision}`;
    const response = await fetch(path, {
        method: "POST", mode: "same-origin", redirect: "error",
        headers: withCsrf("POST", {Accept: "application/json", "Content-Type": "application/json"}),
        body: "{}"
    });
    const what = humanize(record.action);
    // An action the confirmation ran may return its error under any status
    // its case names, a 404 too, so the body is read before the server's
    // own refusals are told by their status.
    const reply = await response.clone().json().catch(() => undefined);
    if (decision === "confirm" && isReturnedError(reply)) return what + " confirmed, but it was not done: " + errorText(reply.err) + ".";
    if (response.status === 401) return "Sign in to decide this.";
    if (response.status === 403) return "Permission denied.";
    if (response.status === 404) return "That request was already decided.";
    if (response.status === 410) {
        const reply = await response.json().catch(() => ({}));
        return reply.error === "grant_revoked" ? "The assistant's access was revoked, so it was not run."
            : "That request expired, so it was not run.";
    }
    if (decision === "undo") {
        if (response.status === 409) return "Undo refused: the change was edited since. The newer edit was kept.";
        if (response.status === 422) return "That change cannot be undone.";
        return response.ok ? what + " undone." : "Undo failed.";
    }
    if (decision === "decline") return response.ok ? what + " declined." : "Decline failed.";
    if (!response.ok) return "Confirm failed.";
    // A confirmation is the person's; a reviewer's approval is separate and
    // may still be needed (202 with the queued approval).
    if (response.status === 202) return what + " confirmed. It now waits for a reviewer's approval.";
    return what + " confirmed and done.";
}

if (panel && list) {
    list.addEventListener("click", async event => {
        const control = event.target.closest("button[data-decision]");
        if (!control || busy) return;
        busy = true;
        let said;
        try {
            said = await decide(control);
        } catch {
            // A decision may already have reached the server. Never repeat it here.
        }
        outcome.textContent = said ?? "Outcome unknown. Check the current activity.";
        try {
            await reload();
        } catch {
            outcome.textContent += " Could not refresh the activity.";
        } finally {
            busy = false;
        }
        document.dispatchEvent(new CustomEvent("corvid:activity-changed"));
    });
    document.addEventListener("corvid:action-completed", () => {
        if (!busy) reload().catch(() => {});
    });
    // An assistant's request can arrive at any time; serialize reads and
    // keep the last authorized history on a transient failure.
    const poll = async () => {
        try {
            if (!busy) await reload();
        } catch {
        } finally {
            setTimeout(poll, 2000);
        }
    };
    poll();
}
