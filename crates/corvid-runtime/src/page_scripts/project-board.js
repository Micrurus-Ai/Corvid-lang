import { withCsrf } from "./csrf.js";
import { isReturnedError } from "./returned-error.js";

const board = document.getElementById("board-columns");
const status = document.getElementById("move-outcome");
const cardSelector = "section section";
let dragging;
let busy = false;
let generation = 0;
let snapshot = board.innerHTML;

function prepareCards() {
    for (const card of board.querySelectorAll(cardSelector)) {
        card.draggable = Boolean(card.querySelector("form"));
        card.querySelector("h2").tabIndex = -1;
    }
}
prepareCards();

function destination(event) {
    const column = event.target.closest("#board-columns > section");
    if (!column || !dragging) return;
    const label = column.firstElementChild.textContent;
    const control = [...dragging.querySelectorAll("data")].find(item => item.value === label);
    return control?.querySelector("button");
}

function clearDestination() {
    board.querySelector("[data-destination]")?.removeAttribute("data-destination");
}

board.addEventListener("dragstart", event => {
    dragging = event.target.closest(cardSelector);
    if (!dragging?.draggable || busy) {
        dragging = null;
        event.preventDefault();
        return;
    }
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", dragging.querySelector("h2").textContent);
});
board.addEventListener("dragover", event => {
    clearDestination();
    if (!destination(event)) return;
    event.preventDefault();
    event.target.closest("#board-columns > section").setAttribute("data-destination", "");
});
board.addEventListener("dragleave", event => {
    if (!board.contains(event.relatedTarget)) clearDestination();
});
board.addEventListener("drop", event => {
    const button = destination(event);
    if (!button) return;
    event.preventDefault();
    dragging = null;
    clearDestination();
    button.form.requestSubmit(button);
});
board.addEventListener("dragend", () => {
    dragging = null;
    clearDestination();
});

async function refresh(version, movedCard) {
    const response = await fetch(location.href, {cache: "no-store", mode: "same-origin", redirect: "error"});
    if (version !== generation || dragging) return;
    if ([401, 403].includes(response.status)) {
        board.replaceChildren();
        snapshot = "";
        status.textContent = "Access to this board was denied.";
        return;
    }
    if (!response.ok) throw new Error("Board unavailable");
    const page = new DOMParser().parseFromString(await response.text(), "text/html");
    const next = page.getElementById("board-columns");
    if (!next) throw new Error("Board unavailable");
    if (version !== generation || dragging || next.innerHTML === snapshot) return;
    const focused = document.activeElement;
    const focusCard = focused.closest(cardSelector)?.getAttribute("aria-labelledby");
    const focusId = focusCard ?? (focused === document.body ? movedCard : null);
    snapshot = next.innerHTML;
    board.replaceChildren(...next.children);
    prepareCards();
    const heading = focusId && document.getElementById(focusId);
    if (heading) {
        const button = [...heading.parentElement.querySelectorAll("button")]
            .find(item => focused.tagName === "BUTTON" && item.textContent === focused.textContent);
        (button ?? heading).focus();
    }
}

board.addEventListener("submit", async event => {
    if (event.agentInvoked) return;
    const form = event.target;
    if (!form.matches("form[data-corvid-action]")) return;
    event.preventDefault();
    if (busy) return;
    busy = true;
    const version = ++generation;
    const card = form.closest(cardSelector);
    const heading = card.querySelector("h2");
    const label = event.submitter?.textContent ?? "Move";
    let outcome;
    try {
        const response = await fetch(form.action, {
            method: "POST", mode: "same-origin", redirect: "error",
            headers: withCsrf("POST", {Accept: "application/json"}),
            body: new URLSearchParams(new FormData(form))
        });
        // A move the action ran and refused, such as a card changed since
        // it was read, answers with the action's error under its status,
        // whichever status its case names, so the body is read first; the
        // server's own refusals have no such body.
        const reply = await response.clone().json().catch(() => undefined);
        if (isReturnedError(reply)) outcome = "Move refused: " + (reply.err?.variant ?? "the card changed or was deleted") + ".";
        else if (response.status === 403) outcome = "Permission denied.";
        else if (response.status === 401) outcome = "Sign in to move this card.";
        // The card, what was pressed, and that it is done, each a phrase of
        // its own: "Take completed." read as one odd verb.
        else if (response.ok) {
            if (reply?.tag === "ok") outcome = heading.textContent + ": " + label + ". Done.";
        } else outcome = "Move refused.";
    } catch {
        // The write may already have reached the server. Never retry it here.
    }
    status.textContent = outcome ?? "Move outcome unknown. Check the current board.";
    // The activity panel, when the page has one, shows the move in the history.
    document.dispatchEvent(new CustomEvent("corvid:action-completed"));
    try {
        await refresh(version, heading.id);
    } catch {
        status.textContent += " Could not refresh the board.";
    } finally {
        busy = false;
    }
});

// A confirmed request or an undo in the activity panel moved a card.
document.addEventListener("corvid:activity-changed", () => {
    if (!busy && !dragging) refresh(++generation).catch(() => {});
});

// Serialize reads and discard any read overtaken by a move or drag.
async function poll() {
    try {
        if (!busy && !dragging) await refresh(generation);
    } catch {
        // Keep the last authorized snapshot on a transient connection failure.
    } finally {
        setTimeout(poll, 1500);
    }
}
setTimeout(poll, 1500);
