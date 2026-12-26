const terminalStates = new Set(["succeeded", "returned", "failed", "cancelled"]);
const activeStates = new Set(["queued", "running", "waiting"]);

// A case's name as a person reads it. The same function as the activity
// panel's (activity-history.js), so a run and its record name a case in the
// same words; the two scripts are served as separate files with no shared
// module, and a test in page_scripts.rs holds the copies equal.
const humanize = name => {
    const words = name.replaceAll("_", " ").replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase();
    return words.charAt(0).toUpperCase() + words.slice(1);
};

// The line for a run that ended. A run that returned one of its declared
// error cases says "Not done", as the activity panel says of its record:
// the action answered, and nothing failed. The case is named when the reply
// carries a choice's variant, as the panel names it.
function endedLine(value) {
    const code = value.result.status;
    if (value.state === "returned") {
        const variant = value.result.body?.err?.variant;
        return typeof variant === "string" ? "Not done: " + humanize(variant) + "." : "Not done (HTTP " + code + ").";
    }
    return "Action " + value.state + " (HTTP " + code + ").";
}

// Both read URLs come from this invocation's authorized POST receipt.
function runUrl(value, base) {
    if (typeof value !== "string" || !value.trim()) throw new Error("Missing run URL");
    const url = new URL(value, base);
    if (url.origin !== location.origin || url.username || url.password) throw new Error("Invalid run URL");
    return url;
}

function describeGroups(groups) {
    const byId = new Map();
    for (const group of groups) {
        const {id, label, total, running, completed, errored, cancelled, closed} = group;
        const counts = [total, running, completed, errored, cancelled];
        if (typeof id !== "string" || !id || byId.has(id) || typeof label !== "string" ||
            typeof closed !== "boolean" || !counts.every(n => Number.isSafeInteger(n) && n >= 0)) {
            throw new Error("Invalid progress group");
        }
        const finished = completed + errored + cancelled;
        const pending = total - finished - running;
        if (pending < 0 || (closed && finished !== total)) throw new Error("Invalid progress counts");
        byId.set(id, {group, description: label + " (" + id + "): " + finished + " of " + total +
            " finished, " + completed + " succeeded, " + errored + " errored, " + cancelled +
            " cancelled, " + running + " running, " + pending + " pending."});
    }
    return Array.from(byId.values(), ({group, description}) => {
        if (group.parent === null) return description;
        const parent = byId.get(group.parent.group);
        const index = group.parent.index;
        if (!parent || !Number.isSafeInteger(index) || index < 0 || index >= parent.group.total) {
            throw new Error("Invalid parent branch");
        }
        return "Item " + (index + 1) + " of " + parent.group.id + " — " + description;
    });
}

function refusedRead(status) {
    return {401: "Sign in to read this run.", 403: "Permission denied. Check your access.",
        404: "Run unavailable or expired."}[status];
}

export function rememberRun(region, action, run) {
    if (!region.id || !region.hasAttribute("data-corvid-form-resume")) return;
    const url = new URL(location.href);
    url.hash = new URLSearchParams({"corvid-run": run, action, region: region.id});
    history.replaceState(history.state, "", url);
}

export async function resumeRun(run, action, capability, status, output) {
    const result = runUrl(capability.status.replace("{run}", run), location.href);
    const progress = runUrl(capability.stream.replace("{run}", run), location.href);
    output?.replaceChildren();
    status.textContent = "Reading action progress.";
    const reply = await readStatus(result);
    const refusal = refusedRead(reply.status);
    if (refusal) {
        status.textContent = refusal;
        return;
    }
    if (!reply.ok) throw new Error("Status unavailable");
    const snapshot = await reply.json();
    if (snapshot.run !== run || snapshot.action !== action) throw new Error("Unexpected action run");
    return followRun(run, progress, result, status, output);
}

function readStatus(url) {
    return fetch(url, {mode: "same-origin", redirect: "error", cache: "no-store",
        headers: {Accept: "application/json"}});
}

// Internal browser form handler. EventSource retries only the authorized read.
export async function showRunProgress(response, receipt, status, output) {
    if (typeof receipt.run !== "string" || !receipt.run) throw new Error("Missing run ID");
    const progress = runUrl(receipt.progress, response.url);
    const result = runUrl(response.headers.get("Location"), response.url);
    return followRun(receipt.run, progress, result, status, output);
}

async function followRun(run, progress, result, status, output) {
    const source = new EventSource(progress);
    let cursor = -1n;
    let lastSnapshot = "";
    output?.replaceChildren();
    status.textContent = "Waiting for progress.";
    const state = await new Promise(resolve => {
        function stop(value) {
            source.close();
            window.removeEventListener("pagehide", leave);
            resolve(value);
        }
        const leave = () => stop(null);
        window.addEventListener("pagehide", leave);
        source.onerror = () => {
            if (source.readyState === EventSource.CLOSED) {
                stop("closed");
            } else {
                status.textContent = ("Reconnecting to action progress. " + lastSnapshot).trimEnd();
            }
        };
        source.onopen = () => { status.textContent = lastSnapshot || "Waiting for progress."; };
        source.addEventListener("progress", event => {
            try {
                if (event.origin !== location.origin || !/^\d+$/.test(event.lastEventId)) throw new Error();
                const id = BigInt(event.lastEventId);
                if (id <= cursor) return;
                const snapshot = JSON.parse(event.data);
                if (snapshot.run !== run || !Array.isArray(snapshot.groups) ||
                    (!activeStates.has(snapshot.state) && !terminalStates.has(snapshot.state))) throw new Error();
                const groups = describeGroups(snapshot.groups);
                cursor = id;
                lastSnapshot = ["Action " + snapshot.state + ".", ...groups].join(" ");
                status.textContent = lastSnapshot;
                if (terminalStates.has(snapshot.state)) stop(snapshot.state);
            } catch {
                status.textContent = "Invalid action progress.";
                stop(null);
            }
        });
    });
    if (state) {
        try {
            const reply = await readStatus(result);
            const refusal = refusedRead(reply.status);
            if (refusal) {
                status.textContent = refusal;
                return status.textContent;
            }
            if (!reply.ok) throw new Error();
            const value = await reply.json();
            if (value.run !== run || !terminalStates.has(value.state) ||
                (state !== "closed" && value.state !== state) || !Number.isInteger(value.result?.status) ||
                value.result.status < 100 || value.result.status > 599 || !Object.hasOwn(value.result, "body")) {
                throw new Error();
            }
            status.textContent = [endedLine(value),
                ...describeGroups(value.groups)].join(" ");
            const body = JSON.stringify(value.result.body);
            (output ?? status).append(document.createTextNode(output ? body : " " + body));
        } catch {
            status.textContent = "The action status is unavailable.";
        }
    }
    return status.textContent;
}
