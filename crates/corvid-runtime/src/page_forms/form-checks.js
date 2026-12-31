// A generated form's own check says, before anything is sent, the sentence
// the server's refusal says for the same text. Each control `form_for`
// draws carries those sentences (`corvid_runtime::browser_forms`): the one
// its rule is refused with, and the one for text that is no value of its
// kind. This gives the browser the one that fits why it refused, so the
// message a person reads in the browser's own check, and a screen reader
// says, is the server's. The browser's checks are kept: with no script the
// form refuses the same text, in the browser's words.

const RULE = "data-corvid-refused";
const UNREADABLE = "data-corvid-unreadable";
const READABLE = "data-corvid-readable";
const WHOLE = "data-corvid-pattern";
const CHECKED = `[${RULE}],[${UNREADABLE}]`;

// Whether `text` is the whole of what `pattern` matches, as a browser reads
// a control's `pattern`: with the `v` flag where the browser has it.
function matchesWhole(pattern, text) {
    for (const flags of ["v", "u"]) {
        try {
            return new RegExp(`^(?:${pattern})$`, flags).test(text);
        } catch {
            // This browser does not read the pattern with these flags.
        }
    }
    return true;
}

// A box of several lines has no `pattern` in HTML, so the pattern its
// rule gives the whole of its text (its length, and that it is not blank)
// comes in `data-corvid-pattern` and is checked here, as a browser checks
// a `pattern`: only when the box holds something. The text is measured as
// it is sent, which is how the server counts it: a browser sends each line
// end as two characters, and the page script as the one it holds.
function brokenByItsWholeText(control) {
    const whole = control.getAttribute(WHOLE);
    if (whole === null || control.value === "") return false;
    const lineEnd = control.form && sentByTheScript(control.form) ? "\n" : "\r\n";
    return !matchesWhole(whole, control.value.replace(/\r\n|\r|\n/g, lineEnd));
}

// Whether the page script sends a form itself, told by the script that does.
let sentByTheScript = () => false;

// What the server would say for what `control` holds now, or "" when the
// browser does not refuse it.
function said(control) {
    const validity = control.validity;
    const rule = control.getAttribute(RULE);
    if (validity.valid) return brokenByItsWholeText(control) ? rule ?? "" : "";
    const unreadable = control.getAttribute(UNREADABLE);
    // Letters in a number, or a number with a fraction where a whole one goes.
    if (validity.badInput || validity.stepMismatch || validity.typeMismatch) return unreadable ?? "";
    // Blank: text is held to its rule; a number, a choice or a time has no blank value.
    if (validity.valueMissing) return unreadable ?? rule ?? "";
    if (validity.patternMismatch) {
        // An amount's pattern holds its places too: an amount with too many
        // is the rule's to refuse, and text that is no amount the kind's.
        const readable = control.getAttribute(READABLE);
        if (readable !== null) return (matchesWhole(readable, control.value) ? rule : unreadable) ?? "";
        return rule ?? unreadable ?? "";
    }
    // Under `min`, over `max`, or shorter than `minlength`.
    return rule ?? "";
}

function sayFor(control) {
    control.setCustomValidity("");
    control.setCustomValidity(said(control));
}

function checkedControl(target) {
    return target instanceof Element && target.matches(CHECKED) ? target : null;
}

// Every checked control on the page says the server's sentence from the
// start (a form drawn again after a refusal may hold a refused value), and
// again whenever what it holds changes or the browser checks it.
// `sendsItself` says whether the page script, and not the browser, sends a
// form. It is asked each time, since a page's connection opens and closes.
export function sayTheRulesWords(sendsItself) {
    sentByTheScript = sendsItself;
    for (const control of document.querySelectorAll(CHECKED)) sayFor(control);
    for (const type of ["input", "change", "invalid"]) {
        document.addEventListener(type, event => {
            const control = checkedControl(event.target);
            if (control) sayFor(control);
        }, true);
    }
    // A form is held or sent by what its controls said last, and who sends
    // it may have changed since. So each says it again as the form is about
    // to be sent: a press of its button, which Enter in a field is too, or
    // Enter in a box the page script sends on.
    const again = form => { for (const control of form?.elements ?? []) if (checkedControl(control)) sayFor(control); };
    document.addEventListener("click", event => {
        const button = event.target instanceof Element ? event.target.closest("button, input") : null;
        if (button?.type === "submit" || button?.type === "image") again(button.form);
    }, true);
    document.addEventListener("keydown", event => { if (event.key === "Enter") again(event.target?.form); }, true);
}
