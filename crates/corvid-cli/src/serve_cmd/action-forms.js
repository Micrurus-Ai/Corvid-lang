import { csrfToken } from "./csrf.js";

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
