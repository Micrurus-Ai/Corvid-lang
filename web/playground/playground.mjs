// The playground page: an example list, a text box, and Corvid's checker.
//
// The checker runs in this page (WebAssembly). Nothing typed here is sent
// anywhere. It checks a program; it does not run it.
import init, { check, listExamples } from "./corvid_browser.js";
import { describe, examplesByCategory, linesToShow, openingExample, standing, withNames } from "./core.mjs";

const picker = document.getElementById("example");
const source = document.getElementById("source");
const pitch = document.getElementById("pitch");
const summary = document.getElementById("summary");
const problems = document.getElementById("problems");
const where = document.getElementById("standing");

let catalog = { examples: [] };
let current = null;
let pending = 0;

function show(example) {
  current = example;
  picker.value = example.name;
  source.value = example.source;
  source.rows = linesToShow(example.source);
  pitch.replaceChildren(
    ...withNames(example.pitch).map((part) => {
      if (!part.name) return part.text;
      const name = document.createElement("code");
      name.textContent = part.text;
      return name;
    }),
  );
  answer();
}

function answer() {
  const said = describe(check(source.value));
  summary.textContent = said.summary;
  summary.dataset.ok = String(said.ok);
  where.textContent = standing(current, source.value);
  problems.replaceChildren(
    ...said.problems.map((problem) => {
      const item = document.createElement("li");
      item.dataset.severity = problem.severity;
      const place = document.createElement("strong");
      place.textContent = `Line ${problem.line}, column ${problem.column}: `;
      item.append(place, problem.message);
      if (problem.help) {
        const help = document.createElement("p");
        help.textContent = problem.help;
        item.append(help);
      }
      return item;
    }),
  );
}

async function start() {
  await init();
  catalog = listExamples();
  for (const group of examplesByCategory(catalog)) {
    const section = document.createElement("optgroup");
    section.label = group.category;
    for (const example of group.examples) {
      const option = document.createElement("option");
      option.value = example.name;
      option.textContent = example.title;
      section.append(option);
    }
    picker.append(section);
  }
  picker.addEventListener("change", () => {
    const chosen = catalog.examples.find((example) => example.name === picker.value);
    if (chosen) show(chosen);
  });
  // Check a moment after the last keystroke, not on every one.
  source.addEventListener("input", () => {
    clearTimeout(pending);
    pending = setTimeout(answer, 150);
  });
  const first = openingExample(catalog);
  if (first) show(first);
  document.body.dataset.ready = "true";
}

start().catch((problem) => {
  summary.textContent = "The checker could not be loaded.";
  summary.dataset.ok = "false";
  where.textContent = String(problem);
});
