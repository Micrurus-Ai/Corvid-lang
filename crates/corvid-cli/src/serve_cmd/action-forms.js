import { callOnLivePage } from "./live-actions.js";
import { csrfToken, withCsrf } from "./csrf.js";

// Remember the actual submit button, which can override a form's destination.
// Insert the token into this submission's payload, never into reusable HTML.
const submissions = new WeakMap();
document.addEventListener("submit", event => {
    const form = event.target;
    if (!(form instanceof HTMLFormElement) || !form.hasAttribute("data-corvid-action")) return;
    const submission = {button: event.submitter};
    submissions.set(form, submission);
    setTimeout(() => {
        if (submissions.get(form) === submission) submissions.delete(form);
    }, 0);
}, true);

document.addEventListener("formdata", event => {
    const form = event.target;
    const submission = submissions.get(form);
    if (!submission) return;
    const button = submission.button;
    const method = button?.hasAttribute("formmethod") ? button.formMethod : form.method;
    const destination = new URL(button?.hasAttribute("formaction") ? button.formAction : form.action);
    const expected = "/actions/" + encodeURIComponent(form.dataset.corvidAction);
    if (method.toLowerCase() !== "post" || destination.origin !== location.origin ||
        destination.pathname !== expected) return;
    const token = csrfToken();
    if (token) event.formData.set("corvid_csrf", token);
}, true);

// Enhanced forms share one request and receipt for a person or a browser assistant.
const pending = new WeakSet();
document.addEventListener("submit", event => {
    const form = event.target;
    if (!(form instanceof HTMLFormElement) || event.defaultPrevented) return;
    const region = form.closest("[data-corvid-form-region]");
    if (!region && !form.hasAttribute("data-corvid-action")) return;
    const button = event.submitter;
    const method = button?.hasAttribute("formmethod") ? button.formMethod : form.method;
    const destination = new URL(button?.hasAttribute("formaction") ? button.formAction : form.action);
    if (method.toLowerCase() !== "post" || destination.origin !== location.origin) return;
    if (form.hasAttribute("data-corvid-action") &&
        destination.pathname !== "/actions/" + encodeURIComponent(form.dataset.corvidAction)) return;
    if (!region) {
        if (event.agentInvoked || !liveFormActions.has(form.dataset.corvidAction) ||
            (button?.formTarget || form.target || "_self") !== "_self") return;
        const body = new URLSearchParams(new FormData(form, button ?? undefined));
        if (pending.has(form)) { event.preventDefault(); return; }
        const reply = callOnLivePage(location.origin, form.dataset.corvidAction, { form: body.toString() });
        if (!reply) return;
        event.preventDefault();
        pending.add(form);
        showLiveReceipt(form, reply).finally(() => pending.delete(form));
        return;
    }
    const status = region.querySelector("[data-corvid-form-status]");
    const output = region.querySelector("[data-corvid-form-result]");
    if (!status || (!output && !region.hasAttribute("data-corvid-form-refresh"))) return;
    event.preventDefault();
    const response = submit(form, button, destination, region, status, output, event.agentInvoked);
    if (event.agentInvoked) event.respondWith(response);
});

// A plain, generated action form stays on the live page and announces its receipt.
async function showLiveReceipt(form, reply) {
    let status = form.querySelector("[data-live-action-status]");
    if (!status) {
        status = document.createElement("output");
        status.dataset.liveActionStatus = "";
        status.setAttribute("role", "status");
        form.append(status);
    }
    status.textContent = "Submitting action...";
    try {
        const response = await reply;
        const value = await response.json();
        status.textContent = response.corvidFormError ?? (response.status === 202 ? "Waiting for approval: " + value.approval_id :
            response.ok ? "Action completed." : value?.detail || "Action refused.");
    } catch (error) {
        status.textContent = error?.name === "ActionOutcomeUnknown" ? error.message : "Could not read the action reply.";
    }
}

async function submit(form, button, destination, region, status, output, agentInvoked) {
    if (pending.has(form)) return "Submission already in progress.";
    pending.add(form);
    const disable = button && !agentInvoked && !button.disabled;
    try {
        const body = new URLSearchParams(new FormData(form, button ?? undefined));
        if (disable) button.disabled = true;
        status.textContent = "Submitting action...";
        const action = form.dataset.corvidAction;
        const prefer = !agentInvoked && region.hasAttribute("data-corvid-form-progress") && progressPreferences.get(action);
        const call = !prefer && liveFormActions.has(action) && !agentInvoked && form.hasAttribute("data-corvid-receipt-field")
            ? callOnLivePage(location.origin, action, { form: body.toString() }) : undefined;
        const response = await (call ?? fetch(destination, {
            method: "POST", mode: "same-origin", redirect: "error", body,
            headers: withCsrf("POST", prefer ? {Prefer: prefer, Accept: "application/json"} : {})
        }));
        if (response.corvidFormError !== undefined) {
            status.textContent = response.corvidFormError;
            return status.textContent;
        }
        if (!response.ok) {
            status.textContent = response.status === 403 ? "Permission denied. Check your access." :
                response.status === 401 ? "Sign in to continue." : "Request failed. Try again.";
            return status.textContent;
        }
        if (action && !agentInvoked && response.status === 202 &&
            response.headers.get("Content-Type")?.split(";")[0] === "application/json") {
            const receipt = await response.clone().json();
            if (receipt?.kind === "action_run") {
                const { showRunProgress } = await import("./action-progress.js");
                return await showRunProgress(response, receipt, status, output);
            }
        }
        if (form.hasAttribute("data-corvid-receipt-field")) {
            const receipt = await response.json();
            const message = receipt?.[form.dataset.corvidReceiptField];
            if (typeof message !== "string") throw new Error("Invalid receipt");
            status.textContent = message;
            return message;
        }
        const page = new DOMParser().parseFromString(await response.text(), "text/html");
        const failure = page.querySelector('[role="alert"]');
        if (failure) {
            status.textContent = failure.textContent.trim();
            return status.textContent;
        }
        if (region.hasAttribute("data-corvid-form-refresh")) {
            if (!agentInvoked) location.reload();
            return page.body.textContent.trim();
        }
        // A reply contributes its page content. The current document owns its runtime.
        for (const script of page.querySelectorAll("script")) script.remove();
        const target = agentInvoked ? status : output;
        target.replaceChildren(...(page.querySelector("main") ?? page.body).childNodes);
        if (!agentInvoked) status.textContent = "";
        return target.textContent.trim();
    } catch (error) {
        status.textContent = error?.name === "ActionOutcomeUnknown"
            ? error.message : "Request interrupted. Check the current state before retrying.";
        return status.textContent;
    } finally {
        pending.delete(form);
        if (disable) button.disabled = false;
    }
}
