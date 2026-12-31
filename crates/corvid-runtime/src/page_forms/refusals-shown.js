// A refusal the page shows without loading again is marked on its field
// (readiness item 893).
//
// A form the page script sends itself (a form on a live page, a form in a
// region that shows its own result) is answered a refusal as JSON: the
// list of refused values, each with the field's `path`, its `label` and
// the one sentence that says what to write. The page says those sentences
// in its status line, which a screen reader is told. That alone says the
// sentence and not which field it is about, so each refused field is also
// marked as the server marks it on a refused form it draws again
// (`corvid_runtime::browser_forms`): `aria-invalid`, and the sentence
// under the field, which the field is described by. Focus moves to the
// first refused field, where the server's page starts it.
//
// The marks are about the text that was sent. They go when the person
// changes what the field holds, and when the form is sent again and the
// field is not refused.

const SHOWN = "data-corvid-refusal-shown";
let sentences = 0;

// The control of `form` a refused value's `path` names: a field a person
// can see and reach. A value deeper in a record, or one sent in a hidden
// field, has no control of its own and is told in the status line alone.
// A path spells a key that is no plain name as JSON does,
// `["cf-turnstile-response"]`, and the control has the key itself.
function controlNamed(form, path) {
    let name = path;
    if (path.startsWith("[")) {
        try {
            const keys = JSON.parse(path);
            if (typeof keys[0] === "string") name = keys[0];
        } catch {
            // A value deeper in what was sent, such as `["a-b"].c`.
        }
    }
    const named = form.elements.namedItem(name);
    const control = named instanceof RadioNodeList ? named[0] : named;
    return control instanceof HTMLElement && control.type !== "hidden" ? control : null;
}

function describedBy(control) {
    return (control.getAttribute("aria-describedby") ?? "").split(/\s+/).filter(Boolean);
}

function unmark(control) {
    const id = control.getAttribute(SHOWN);
    control.removeAttribute(SHOWN);
    control.removeAttribute("aria-invalid");
    const left = describedBy(control).filter(other => other !== id);
    if (left.length) control.setAttribute("aria-describedby", left.join(" "));
    else control.removeAttribute("aria-describedby");
    document.getElementById(id)?.remove();
}

function mark(control, message) {
    const sentence = document.createElement("p");
    sentence.id = `corvid-refusal-shown-${++sentences}`;
    sentence.className = "corvid-refused";
    sentence.textContent = message;
    // Under the field, as the server writes it: after the label that
    // holds the control.
    (control.closest("label") ?? control).after(sentence);
    control.setAttribute("aria-invalid", "true");
    control.setAttribute("aria-describedby", [...describedBy(control), sentence.id].join(" "));
    control.setAttribute(SHOWN, sentence.id);
}

// Mark the fields of `form` that `refused` names, the list of a refusal's
// answer, and no others: a field marked by an earlier answer and not
// refused now loses its mark. An answer that refuses nothing (the form was
// accepted) clears them all. Focus moves to the first field marked.
export function markRefusedFields(form, refused) {
    for (const control of form.querySelectorAll(`[${SHOWN}]`)) unmark(control);
    let first = null;
    for (const entry of Array.isArray(refused) ? refused : []) {
        if (typeof entry?.path !== "string" || typeof entry?.message !== "string") continue;
        const control = controlNamed(form, entry.path);
        // One sentence under a field: the first refusal of it.
        if (!control || control.hasAttribute(SHOWN)) continue;
        mark(control, entry.message);
        first ??= control;
    }
    first?.focus();
}

// A marked field that is changed loses its mark: the sentence was about
// text that is no longer there.
export function clearShownRefusalsAsTheyAreCorrected() {
    for (const type of ["input", "change"]) {
        document.addEventListener(type, event => {
            const control = event.target;
            if (control instanceof Element && control.hasAttribute(SHOWN)) unmark(control);
        }, true);
    }
}
