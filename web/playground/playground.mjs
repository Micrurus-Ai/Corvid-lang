// The playground page: the examples to start with, an editor, and Corvid's
// checker beside it.
//
// The checker runs in this page (WebAssembly). Nothing typed here is sent
// anywhere. It checks a program; it does not run it.
import init, { check, colouredWords, listExamples } from "./corvid_browser.js";
import { asked, describe, examplesByCategory, noteFor, recordedRun, standing, startHere, withEdit, withNames } from "./core.mjs";
import { matching, paint, wordsOf } from "./paint.mjs";

const first = document.getElementById("start");
const all = document.getElementById("all");
const list = document.getElementById("example");
const find = document.getElementById("find");
const title = document.getElementById("title");
const pitch = document.getElementById("pitch");
const edits = document.getElementById("edits");
const file = document.getElementById("file");
const gutter = document.getElementById("gutter");
const painted = document.getElementById("paint");
const panes = painted.closest(".panes");
const source = document.getElementById("source");
const summary = document.getElementById("summary");
const where = document.getElementById("standing");
const problems = document.getElementById("problems");
const run = document.getElementById("run");
const recorded = document.getElementById("recorded");
const steps = document.getElementById("steps");

let catalog = { examples: [] };
let words = new Set();
let current = null;
let pending = 0;

/** An element with a class and text, for the few places that need one. */
function element(tag, className, text) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
}

/** The examples a visitor starts with, and the way to all of them. */
function listStartingExamples() {
  const tabs = startHere(catalog).map(({ example, label }) => {
    const button = element("button", "", label);
    button.type = "button";
    button.setAttribute("aria-current", String(current?.name === example.name));
    button.addEventListener("click", () => show(example));
    return button;
  });
  const every = element("button", "all", `All ${catalog.examples.length} examples`);
  every.type = "button";
  every.setAttribute("aria-expanded", String(!all.hidden));
  every.setAttribute("aria-controls", "all");
  every.addEventListener("click", () => {
    all.hidden = !all.hidden;
    listStartingExamples();
    if (!all.hidden) find.focus();
  });
  first.replaceChildren(...tabs, every);
}

/** A name written in backticks is shown as code; the rest is plain text. */
function named(text) {
  return withNames(text).map((part) => (part.name ? element("code", "", part.text) : part.text));
}

/** Two sentences about the example, with the rest behind one press. */
function describeExample(example) {
  const note = noteFor(example);
  if (!note.more) {
    pitch.replaceChildren(...named(note.text));
    return;
  }
  const more = element("button", "", "More");
  more.type = "button";
  more.addEventListener("click", () => pitch.replaceChildren(...named(`${note.text} ${note.more}`)));
  pitch.replaceChildren(...named(note.text), more);
}

/** The example list, narrowed to what the search box asks for. */
function listExamplesShown() {
  const shown = matching(catalog.examples, find.value);
  const groups = examplesByCategory({ examples: shown });
  if (groups.length === 0) {
    list.replaceChildren(element("p", "", "No example matches."));
    return;
  }
  list.replaceChildren(
    ...groups.flatMap((group) => [
      element("h2", "", group.category),
      ...group.examples.map((example) => {
        const button = element("button", "", example.title);
        button.type = "button";
        button.setAttribute("aria-current", String(current?.name === example.name));
        button.addEventListener("click", () => show(example));
        return button;
      }),
    ]),
  );
}

/** Open an example as it was written. */
function show(example) {
  current = example;
  panes.scrollTop = 0;
  title.textContent = example.title;
  file.textContent = `${example.name}.cor`;
  describeExample(example);
  source.value = example.source;
  offerEdits(null);
  listStartingExamples();
  listExamplesShown();
  answer();
}

/** The example as written, and one press for each suggested edit. */
function offerEdits(made) {
  const offered = current?.edits ?? [];
  if (offered.length === 0) {
    edits.replaceChildren();
    return;
  }
  const buttons = offered.map((edit) => {
    const button = element("button", "", edit.says);
    button.type = "button";
    button.setAttribute("aria-pressed", String(edit === made));
    button.addEventListener("click", () => make(edit));
    return button;
  });
  // "As written" is pressed until an edit is, and again once the text in
  // the box is the example's own.
  const back = element("button", "back", "As written");
  back.type = "button";
  back.setAttribute("aria-pressed", String(made === null && source.value === current.source));
  back.addEventListener("click", () => show(current));
  const choices = element("span", "choices");
  choices.setAttribute("role", "group");
  choices.setAttribute("aria-label", "Try this");
  choices.append(back, ...buttons);
  edits.replaceChildren(element("span", "", "Try this"), choices);
}

/** Make one suggested edit to the example as written. */
function make(edit) {
  const changed = withEdit(current, edit);
  if (changed === null) return;
  source.value = changed;
  offerEdits(edit);
  answer();
  showFirstWrongLine();
}

/** Bring the first line Corvid points at into view, inside the program's own box. */
function showFirstWrongLine() {
  const wrong = painted.querySelector(".wrong");
  if (!wrong) return;
  const top = wrong.getBoundingClientRect().top - painted.getBoundingClientRect().top;
  panes.scrollTop = Math.max(0, top - panes.clientHeight / 2);
}

/** Ask the checker about what is in the editor, and show its answer. */
function answer() {
  const said = describe(check(source.value));
  const wrong = new Set(said.problems.filter((problem) => problem.severity === "error").map((problem) => problem.line));

  const lines = paint(source.value, words);
  painted.replaceChildren(
    ...lines.flatMap((parts, index) => {
      const line = element("span", wrong.has(index + 1) ? "wrong" : "");
      line.append(...parts.map((part) => (part.kind === "plain" ? part.text : element("span", part.kind, part.text))));
      return index + 1 < lines.length ? [line, "\n"] : [line];
    }),
  );
  gutter.replaceChildren(
    ...lines.flatMap((_, index) => {
      const number = wrong.has(index + 1) ? element("b", "", String(index + 1)) : String(index + 1);
      return index + 1 < lines.length ? [number, "\n"] : [number];
    }),
  );
  source.rows = lines.length;

  summary.textContent = said.summary;
  summary.dataset.ok = String(said.ok);
  where.textContent = standing(current, source.value);
  problems.replaceChildren(
    ...said.problems.map((problem) => {
      const item = element("li");
      item.dataset.severity = problem.severity;
      const place = element("button", "", `line ${problem.line}`);
      place.type = "button";
      place.title = `Go to line ${problem.line}`;
      place.addEventListener("click", () => goTo(problem.line, problem.column));
      item.append(place, ...named(problem.message));
      if (problem.help) {
        const help = element("p");
        help.append(...named(problem.help));
        item.append(help);
      }
      return item;
    }),
  );
  showRecordedRun();
}

/** The recorded session, beside the example as written and nothing else. */
function showRecordedRun() {
  const session = recordedRun(current, source.value);
  run.hidden = session === null;
  if (session === null) {
    steps.replaceChildren();
    return;
  }
  recorded.textContent = session.label;
  steps.replaceChildren(
    ...session.steps.map((step) => {
      const item = element("li");
      const reply = element("code", "reply", step.reply);
      reply.dataset.refused = String(step.refused);
      item.append(element("p", "", step.says), element("code", "", step.request), reply);
      return item;
    }),
  );
}

/** Put the caret where a problem is. */
function goTo(line, column) {
  const before = source.value.split("\n").slice(0, line - 1);
  const start = before.reduce((count, text) => count + text.length + 1, 0) + Math.max(0, column - 1);
  source.focus();
  source.setSelectionRange(start, start);
}

async function start() {
  await init();
  catalog = listExamples();
  words = wordsOf(colouredWords());
  find.addEventListener("input", listExamplesShown);
  // Check a moment after the last keystroke, not on every one.
  source.addEventListener("input", () => {
    clearTimeout(pending);
    pending = setTimeout(() => {
      offerEdits(null);
      answer();
    }, 150);
  });
  // Tab types four spaces, as Corvid's blocks are indented.
  source.addEventListener("keydown", (event) => {
    if (event.key !== "Tab" || event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    source.setRangeText("    ", source.selectionStart, source.selectionEnd, "end");
    source.dispatchEvent(new Event("input"));
  });
  // A link may name an example and one of its suggested edits.
  const { example, edit } = asked(catalog, window.location.search);
  if (example) show(example);
  if (example && edit) make(edit);
  document.body.dataset.ready = "true";
}

start().catch((problem) => {
  summary.textContent = "The checker could not be loaded";
  summary.dataset.ok = "false";
  where.textContent = String(problem);
});
