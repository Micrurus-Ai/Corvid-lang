const terminalStates = new Set(["succeeded", "failed"]);
const activeStates = new Set(["queued", "running", "waiting"]);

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

// Internal browser form handler. EventSource retries only the authorized read.
export async function showRunProgress(response, receipt, status, output) {
    if (typeof receipt.run !== "string" || !receipt.run) throw new Error("Missing run ID");
    const progress = runUrl(receipt.progress, response.url);
    const result = runUrl(response.headers.get("Location"), response.url);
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
                if (snapshot.run !== receipt.run || !Array.isArray(snapshot.groups) ||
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
            const reply = await fetch(result, {mode: "same-origin", redirect: "error", cache: "no-store",
                headers: {Accept: "application/json"}});
            if ([401, 403, 404].includes(reply.status)) {
                status.textContent = reply.status === 401 ? "Sign in to read this run." :
                    reply.status === 403 ? "Permission denied. Check your access." : "Run unavailable or expired.";
                return status.textContent;
            }
            if (!reply.ok) throw new Error();
            const value = await reply.json();
            if (value.run !== receipt.run || !terminalStates.has(value.state) ||
                (state !== "closed" && value.state !== state) || !Number.isInteger(value.result?.status) ||
                value.result.status < 100 || value.result.status > 599 || !Object.hasOwn(value.result, "body")) {
                throw new Error();
            }
            status.textContent = ["Action " + value.state + " (HTTP " + value.result.status + ").",
                ...describeGroups(value.groups)].join(" ");
            const body = JSON.stringify(value.result.body);
            (output ?? status).append(document.createTextNode(output ? body : " " + body));
        } catch {
            status.textContent = "The action status is unavailable.";
        }
    }
    return status.textContent;
}
