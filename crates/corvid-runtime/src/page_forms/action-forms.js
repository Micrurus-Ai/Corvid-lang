import { callOnLivePage, livePageTakesActions } from "./live-actions.js";
import { csrfToken, withCsrf } from "./csrf.js";
import { sayTheRulesWords } from "./form-checks.js";
import { keepWhatIsSent, sayWhatWasSent } from "./sent-notice.js";
import { clearRefusalsAsTheyAreCorrected } from "./refusals-clear.js";
import { clearShownRefusalsAsTheyAreCorrected, markRefusedFields } from "./refusals-shown.js";

// The parts of a region that show a form's answer in place, when it has
// what the script needs to send the form itself.
function answerPlaces(region) {
    const status = region.querySelector("[data-corvid-form-status]");
    const output = region.querySelector("[data-corvid-form-result]");
    return status && (output || region.hasAttribute("data-corvid-form-refresh")) ? {status, output} : null;
}

// Whether the listener below sends `form`, and not the browser: a form in
// a region, or an action's form while the page's live connection takes
// actions. While that connects or is closed, the browser sends the form.
function sendsItself(form) {
    if (form.method.toLowerCase() !== "post") return false;
    const region = form.closest("[data-corvid-form-region]");
    if (region) return answerPlaces(region) !== null;
    return liveFormActions.has(form.dataset.corvidAction) && (form.target || "_self") === "_self" && livePageTakesActions(location.origin);
}

// A form's own check says the server's sentence before anything is sent.
sayTheRulesWords(sendsItself);
// A refused field that is corrected loses its mark and its sentence.
clearRefusalsAsTheyAreCorrected();
clearShownRefusalsAsTheyAreCorrected();
// A form that was sent and accepted says so on the page it comes back to.
sayWhatWasSent();

// Remember the actual submit button, which can override a form's destination.
// Insert the token into this submission's payload, never into reusable HTML.
const submissions = new WeakMap();
document.addEventListener("submit", event => {
    const form = event.target;
    if (!(form instanceof HTMLFormElement)) return;
    if (!form.hasAttribute("data-corvid-action") && !form.hasAttribute("data-corvid-route-form")) return;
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
    // The token goes only where the form was written to send it: its
    // action, or for a form to a route, the route in its own `action`.
    const expected = form.hasAttribute("data-corvid-action")
        ? "/actions/" + encodeURIComponent(form.dataset.corvidAction)
        : new URL(form.getAttribute("action"), location.href).pathname;
    if (method.toLowerCase() === "get" || destination.origin !== location.origin ||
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
    const places = answerPlaces(region);
    if (!places) return;
    const {status, output} = places;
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
            response.ok ? "Action completed." : refusedSaid(value) || value?.detail || "Action refused.");
        // Each refused field is marked and described by its sentence, and
        // a field refused before and not now loses its mark.
        markRefusedFields(form, response.ok ? [] : value?.refused);
    } catch (error) {
        status.textContent = error?.name === "ActionOutcomeUnknown" ? error.message : "Could not read the action reply.";
    }
}

// What a refused input says to a person: each refused field by the label the
// form gives it, then what to write. `detail` names a field as a program
// does, in code marks, so it is used only when the answer lists no field.
function refusedSaid(value) {
    const refused = Array.isArray(value?.refused) ? value.refused : [];
    return refused.map(entry => (entry.label ? entry.label + ": " : "") + entry.message).join(" ");
}

// The list of refused values in a refusal answered as JSON, or none when
// the answer is not one.
async function refusedValues(response) {
    if (response.headers.get("Content-Type")?.split(";")[0] !== "application/json") return [];
    try {
        const value = await response.clone().json();
        return Array.isArray(value?.refused) ? value.refused : [];
    } catch {
        return [];
    }
}

async function submit(form, button, destination, region, status, output, agentInvoked) {
    if (pending.has(form) || pending.has(region)) return "Submission already in progress.";
    pending.add(form);
    const tracksProgress = region.hasAttribute("data-corvid-form-progress");
    if (tracksProgress) pending.add(region);
    const disable = button && !agentInvoked && !button.disabled;
    try {
        const body = new URLSearchParams(new FormData(form, button ?? undefined));
        if (disable) button.disabled = true;
        status.textContent = "Submitting action...";
        const action = form.dataset.corvidAction;
        const prefer = !agentInvoked && tracksProgress && progressCapabilities.get(action)?.prefer;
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
        // An action that ran and returned an error answers with the page
        // that says so, under whatever status its error's case names; the
        // page is marked, and read below as a success's is.
        const returnedError = !response.ok && response.headers.get("Content-Type")?.split(";")[0] === "text/html" &&
            new DOMParser().parseFromString(await response.clone().text(), "text/html")
                .querySelector("[data-corvid-returned-error]") !== null;
        if (!response.ok && !returnedError) {
            // A refused input says what to write, field by field, and
            // each refused field is marked; any other failure says what
            // it always said.
            const refused = response.status === 400 ? await refusedValues(response) : [];
            if (!agentInvoked) markRefusedFields(form, refused);
            status.textContent = refusedSaid({refused}) || (response.status === 403 ? "Permission denied. Check your access." :
                response.status === 401 ? "Sign in to continue." : "Request failed. Try again.");
            return status.textContent;
        }
        if (!agentInvoked) markRefusedFields(form, []);
        if (action && !agentInvoked && response.status === 202 &&
            response.headers.get("Content-Type")?.split(";")[0] === "application/json") {
            const receipt = await response.clone().json();
            if (receipt?.kind === "action_run") {
                const { rememberRun, showRunProgress } = await import("./action-progress.js");
                if (prefer) rememberRun(region, action, receipt.run);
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
        if (tracksProgress) pending.delete(region);
        if (disable) button.disabled = false;
    }
}

// Restore through authorized reads when a named region opted into a reopenable URL.
async function resumeProgress() {
    const fragment = new URLSearchParams(location.hash.slice(1));
    const run = fragment.get("corvid-run");
    if (!run || !/^[A-Za-z0-9_-]+$/.test(run)) return;
    const region = document.getElementById(fragment.get("region"));
    if (!region?.matches("[data-corvid-form-region][data-corvid-form-progress][data-corvid-form-resume]")) return;
    const action = fragment.get("action");
    const form = Array.from(region.querySelectorAll("form[data-corvid-action]"))
        .find(form => form.dataset.corvidAction === action);
    const capability = progressCapabilities.get(action);
    const status = region.querySelector("[data-corvid-form-status]");
    const output = region.querySelector("[data-corvid-form-result]");
    if (!form || !capability || !status || pending.has(region)) return;
    pending.add(region);
    const buttons = Array.from(form.elements).filter(el => el.type === "submit" && !el.disabled);
    for (const button of buttons) button.disabled = true;
    try {
        const { resumeRun } = await import("./action-progress.js");
        await resumeRun(run, action, capability, status, output);
    } catch {
        status.textContent = "The action status is unavailable.";
    } finally {
        pending.delete(region);
        for (const button of buttons) button.disabled = false;
    }
}
resumeProgress();
// After every `submit` listener above: a form a script sends itself is not
// one whose page loads again.
keepWhatIsSent();
window.addEventListener("pageshow", event => { if (event.persisted) resumeProgress(); });
window.addEventListener("hashchange", event => {
    if ([event.oldURL, event.newURL].some(url => new URL(url).hash.startsWith("#corvid-run="))) location.reload();
});

// A box that grows with its text sends on Enter, as a one-line field
// does; Shift+Enter starts a new line. While an input method is composing
// a character, Enter belongs to it.
document.addEventListener("keydown", event => {
    const box = event.target;
    if (!(box instanceof HTMLTextAreaElement) || !box.hasAttribute("data-corvid-grows")) return;
    if (event.key !== "Enter" || event.shiftKey || event.isComposing || !box.form) return;
    event.preventDefault();
    box.form.requestSubmit();
});
