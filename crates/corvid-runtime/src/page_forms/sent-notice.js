// What a page says after a form to an action was sent and accepted
// (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
//
// A plain form is answered `303` back to its page, which loads again. Two
// things together say the send worked: the server's `303` carries the
// fragment `#corvid-done` (`corvid_runtime::browser_answers::SENT_MARK`),
// and this tab kept, when the form was submitted, which form it was, which
// control it was sent from and the words on its button. Neither alone says anything: a fragment can be put
// in any link, and the tab does not know what the server answered.
//
// The words go into the page's live region, which is on the page before
// they arrive so a screen reader says them, and focus returns to the
// control the form was sent from.

const KEPT = "corvid-sent";
const DONE = "#corvid-done";
// What was kept is for the page that loads next; a minute is far longer
// than a send takes and short enough that nothing old is ever said.
const FRESH_MS = 60000;

// The page's live region (`corvid_runtime::page_look::NOTICE_REGION`). A
// page with styling of its own is not sent one, so it is made here.
export function noticeRegion() {
    let region = document.querySelector("[data-corvid-notice]");
    if (!region) {
        region = document.createElement("p");
        region.setAttribute("aria-live", "polite");
        region.setAttribute("aria-atomic", "true");
        region.setAttribute("data-corvid-notice", "");
        region.tabIndex = -1;
        (document.querySelector("main") ?? document.body).prepend(region);
    }
    return region;
}

// Say `words` in the live region. They are written a moment after the
// region is known to be on the page, which is what makes them be said.
export function say(words) {
    const region = noticeRegion();
    region.textContent = "";
    setTimeout(() => { region.textContent = words; }, 100);
}

// What was kept for the form this page draws again because it was refused:
// that page holds the one form, whichever of its page's forms it was.
let refusedBefore = null;

function forgetWhatWasKept() {
    try {
        const kept = JSON.parse(sessionStorage.getItem(KEPT) ?? "null");
        sessionStorage.removeItem(KEPT);
        return kept;
    } catch {
        // No storage in this tab: nothing was kept, and nothing is said.
        return null;
    }
}

// Keep which form is being sent. Called after every other `submit` listener
// is added, so a form a script sends itself (it stops the browser's own
// send) is not kept: its page does not load again.
export function keepWhatIsSent() {
    document.addEventListener("submit", event => {
        const form = event.target;
        if (event.defaultPrevented || !(form instanceof HTMLFormElement) || !form.hasAttribute("data-corvid-action")) return;
        const action = form.dataset.corvidAction;
        const same = Array.from(document.querySelectorAll("form[data-corvid-action]")).filter(other => other.dataset.corvidAction === action);
        // A form drawn again alone is still the one it was on its own page.
        const again = same.length === 1 && refusedBefore?.action === action && Number.isInteger(refusedBefore.nth);
        const controls = Array.from(form.elements);
        const button = event.submitter ?? controls.find(control => control.type === "submit");
        const from = controls.includes(document.activeElement) ? document.activeElement : button;
        const kept = {
            action,
            nth: again ? refusedBefore.nth : same.indexOf(form),
            // A field by its name, which the form has on any page that
            // draws it; the form's button by being the button.
            control: from === button ? null : from?.getAttribute("name"),
            label: (button?.textContent ?? "").trim(),
            at: Date.now(),
        };
        try {
            sessionStorage.setItem(KEPT, JSON.stringify(kept));
        } catch {
            // No storage in this tab: the page loads again with nothing said.
        }
    });
}

// On a page a sent form came back to: say that it was sent, once, and put
// focus back where the form was sent from. What was kept is forgotten on
// every page, used or not, so a send that was refused never says "done".
export function sayWhatWasSent() {
    const kept = forgetWhatWasKept();
    if (location.hash !== DONE) {
        // Only a refusal draws a form with a field marked as refused.
        if (document.querySelector('form[data-corvid-action] [aria-invalid="true"]')) refusedBefore = kept;
        return;
    }
    history.replaceState(history.state, "", location.pathname + location.search);
    if (!kept || typeof kept.label !== "string" || typeof kept.action !== "string" || !(Date.now() - kept.at < FRESH_MS)) return;
    say(kept.label ? kept.label + ": done." : "Done.");
    const form = Array.from(document.querySelectorAll("form[data-corvid-action]")).filter(other => other.dataset.corvidAction === kept.action)[kept.nth];
    const controls = Array.from(form?.elements ?? []).filter(control => !control.disabled && control.type !== "hidden");
    const control = typeof kept.control === "string"
        ? controls.find(control => control.getAttribute("name") === kept.control)
        : controls.find(control => control.type === "submit");
    (control ?? noticeRegion()).focus();
}
