// On a refused form, a field that is corrected loses its refusal
// (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
//
// The server marked each refused field (`corvid_runtime::browser_forms`):
// `aria-invalid`, a sentence under it, and a line in the list at the top of
// the page. Those are about the text that was sent. Once the person changes
// what the field holds, they are about text that is no longer there, so
// the mark, the sentence and the line go, and the heading counts what is
// left. The new text is checked by the browser's own check, which says the
// server's sentence (`form-checks.js`), and by the server when it is sent.
//
// The heading's words are the server's: the list carries the heading for
// each count the page may come to (`data-corvid-headings`), and this
// chooses among them.

const FIELD = "corvid-field-";
const SENTENCE = "corvid-refused-";

function clear(control) {
    const name = control.id.slice(FIELD.length);
    control.removeAttribute("aria-invalid");
    control.removeAttribute("aria-describedby");
    document.getElementById(SENTENCE + name)?.remove();
    const link = Array.from(document.querySelectorAll("a[href]")).find(link => link.getAttribute("href") === "#" + control.id);
    const line = link?.closest("li");
    const list = line?.parentElement;
    line?.remove();
    const heading = document.querySelector("h1");
    if (!heading || !list?.hasAttribute("data-corvid-headings")) return;
    let headings = [];
    try {
        headings = JSON.parse(list.getAttribute("data-corvid-headings"));
    } catch {
        return;
    }
    const left = list.children.length;
    if (typeof headings[left] === "string") {
        heading.textContent = headings[left];
        document.title = headings[left];
    }
    if (left === 0) list.remove();
}

export function clearRefusalsAsTheyAreCorrected() {
    for (const type of ["input", "change"]) {
        document.addEventListener(type, event => {
            const control = event.target;
            if (control instanceof Element && control.id.startsWith(FIELD) && control.getAttribute("aria-invalid") === "true") clear(control);
        }, true);
    }
}
