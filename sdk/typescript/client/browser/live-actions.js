import { csrfToken } from "./csrf.js";
export const liveActionsProtocol = "corvid.live.v2";
export const pageLive = Symbol.for("corvid.live.v1.page");
/** The server may have committed before the connection lost its reply. */
export class ActionOutcomeUnknown extends Error {
    constructor() {
        super("The action outcome is unknown. Check the current state before submitting again.");
        this.name = "ActionOutcomeUnknown";
    }
}
/** The page's live connection, for calls to the page's own server. */
function pageChannel(baseUrl) {
    if (typeof window === "undefined")
        return;
    const base = new URL(baseUrl || "/", location.href);
    if (base.origin !== location.origin || base.pathname !== "/" || base.username || base.password || base.search || base.hash)
        return;
    return window[pageLive];
}
/** Whether `callOnLivePage` would send an action now: the connection opens and closes, so ask each time. */
export function livePageTakesActions(baseUrl) {
    return pageChannel(baseUrl)?.takesActions?.() ?? false;
}
/** Fall back only before sending. A rejected promise must never trigger another mutation. */
export function callOnLivePage(baseUrl, action, input) {
    return pageChannel(baseUrl)?.callIfOpen?.(action, input);
}
/** Calls belong to a socket generation; subscriptions alone are restored after loss. */
export class LiveActionCalls {
    next = 0;
    calls = new Map();
    get pending() { return this.calls.size !== 0; }
    send(socket, action, input) {
        const call = ++this.next;
        const text = JSON.stringify({ type: "call", call, action, input, csrf: csrfToken() });
        return new Promise((resolve, reject) => {
            this.calls.set(call, { resolve, reject });
            try {
                socket.send(text);
            }
            catch {
                this.calls.delete(call);
                reject(new ActionOutcomeUnknown());
            }
        });
    }
    receive(frame) {
        const { call, status, body, run, form_error } = frame;
        if (typeof call !== "number" || !Number.isSafeInteger(call) || typeof status !== "number" ||
            !Number.isInteger(status) || status < 200 || status > 599 || typeof body !== "string" ||
            (run !== null && typeof run !== "string") || (form_error !== undefined && typeof form_error !== "string"))
            throw new Error("Invalid live action reply");
        const request = this.calls.get(call);
        if (!request)
            throw new Error("Unknown live action reply");
        const headers = new Headers({ "content-type": "application/json" });
        if (run !== null)
            headers.set("corvid-run", run);
        const response = new Response(body || null, { status, headers });
        if (form_error !== undefined)
            Object.assign(response, { corvidFormError: form_error });
        this.calls.delete(call);
        request.resolve(response);
    }
    disconnect() {
        for (const pending of this.calls.values())
            pending.reject(new ActionOutcomeUnknown());
        this.calls.clear();
    }
}
