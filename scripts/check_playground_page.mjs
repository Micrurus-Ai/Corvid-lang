// Check what the playground page knows, without a browser.
//
//   node scripts/check_playground_page.mjs OUT_DIR
//
// OUT_DIR is what `scripts/build_playground.sh` wrote. The page's own
// logic (`core.mjs`) is given the real checker's answers, as the page
// gives them: the examples are grouped in the catalog's order, each one's
// answer reads "No errors", a wrong program's problem names its line, and
// the page never says an edited program was run.
import { readFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

const dir = process.argv[2];
if (!dir) {
  console.error("usage: node scripts/check_playground_page.mjs OUT_DIR");
  process.exit(2);
}
const load = (file) => import(pathToFileURL(path.resolve(dir, file)).href);

const bindings = await load("corvid_browser.js");
bindings.initSync({ module: await readFile(path.resolve(dir, "corvid_browser_bg.wasm")) });
const core = await load("core.mjs");
const colours = await load("paint.mjs");
// The words to colour come from the checker, never from the page.
const words = colours.wordsOf(bindings.colouredWords());

const failures = [];
const expect = (holds, what) => {
  if (!holds) failures.push(what);
};

const catalog = bindings.listExamples();
const groups = core.examplesByCategory(catalog);
const listed = groups.flatMap((group) => group.examples.map((example) => example.name));
expect(listed.length === catalog.examples.length, "grouping lost or repeated an example");
expect(new Set(groups.map((group) => group.category)).size === groups.length, "a category is listed twice");

const opening = core.openingExample(catalog);
expect(opening && opening.name === "a-small-application", `the page opens on ${opening?.name}`);

for (const example of catalog.examples) {
  const said = core.describe(bindings.check(example.source));
  expect(said.ok && said.summary.startsWith("No errors"), `\`${example.name}\` reads "${said.summary}"`);
  expect(core.standing(example, example.source).includes("as written"), `\`${example.name}\` is not described as written`);
}

const wrong = core.describe(bindings.check("agent main() -> String:\n    return 42\n"));
expect(!wrong.ok && wrong.summary === "1 error", `a wrong program reads "${wrong.summary}"`);
expect(wrong.problems[0]?.line === 2 && wrong.problems[0]?.message.length > 0, `the problem is not on line 2: ${JSON.stringify(wrong.problems[0])}`);

const edited = core.standing(opening, opening.source + "\n# changed\n");
expect(edited.includes("it is not run here") && !edited.includes("as written"), `an edited program is described as: ${edited}`);
expect(core.standing(null, "agent main() -> Int:\n    return 1\n").includes("it is not run here"), "a typed program is not described as checked only");

const named = core.withNames("Rename `title` in `Card`.");
expect(JSON.stringify(named.map((part) => [part.text, part.name])) === JSON.stringify([["Rename ", false], ["title", true], [" in ", false], ["Card", true], [".", false]]), `names are split as ${JSON.stringify(named)}`);
expect(core.linesToShow(opening.source) === opening.source.split("\n").length + 1, "the opening program does not fit the box");
expect(core.linesToShow("x\n".repeat(500)) === 48 && core.linesToShow("") === 8, "the box's height is not kept within reason");

// Each suggested edit, made as the page makes it, is refused with the
// words it promises; an edit whose text is not there changes nothing.
let pressed = 0;
for (const example of catalog.examples) {
  for (const edit of example.edits ?? []) {
    pressed += 1;
    const changed = core.withEdit(example, edit);
    expect(changed !== null && changed !== example.source, `\`${edit.says}\` changes nothing in \`${example.name}\``);
    const said = core.describe(bindings.check(changed ?? ""));
    expect(!said.ok && said.problems.some((problem) => problem.message.includes(edit.shows)), `\`${edit.says}\` reads "${said.summary}": ${JSON.stringify(said.problems.map((p) => p.message))}`);
    expect(core.standing(example, changed ?? "").includes("it is not run here"), `\`${edit.says}\` is not described as an edit`);
  }
}
expect(pressed >= 3 && (opening.edits ?? []).length >= 3, `the opening example offers ${(opening.edits ?? []).length} edits`);
expect(core.withEdit(opening, { find: "no such text", replace: "x" }) === null, "an edit with nothing to replace still changed the program");

// The recorded run is shown beside the example as written, and never
// beside an edit: it is not a run of what the visitor typed.
const session = core.recordedRun(opening, opening.source);
expect(session !== null && session.steps.length >= 3, `the opening example shows ${session?.steps.length} recorded steps`);
expect(session?.label.includes("Recorded") && session.label.includes("not a run of anything you type"), `the recorded run is labelled: ${session?.label}`);
expect(session?.steps.every((step) => step.says.length > 0 && /^(GET|POST) /.test(step.request) && /^[0-9]{3} /.test(step.reply)), `a recorded step is incomplete: ${JSON.stringify(session?.steps)}`);
expect(session?.steps.some((step) => step.refused) && session.steps.some((step) => !step.refused), "the recorded run does not show both a reply and a refusal");
expect(core.recordedRun(opening, opening.source + " ") === null, "a recorded run is shown beside an edited program");
for (const edit of opening.edits ?? []) {
  expect(core.recordedRun(opening, core.withEdit(opening, edit)) === null, `a recorded run is shown beside the edit "${edit.says}"`);
}
expect(core.recordedRun(null, opening.source) === null, "a recorded run is shown beside a typed program");
for (const example of catalog.examples) {
  if (!example.session) expect(core.recordedRun(example, example.source) === null, `"${example.name}" shows a run nobody recorded`);
}

// A link opens an example, and one of its edits; anything unknown opens the page as usual.
const linked = core.asked(catalog, "?example=tables");
expect(linked.example?.name === "tables" && linked.edit === null, `?example=tables opens ${linked.example?.name}`);
const withAnEdit = core.asked(catalog, "?example=a-small-application&edit=2");
expect(withAnEdit.edit?.says === opening.edits[1].says, `&edit=2 picks ${withAnEdit.edit?.says}`);
for (const search of ["", "?example=no-such-example", "?edit=99", "?edit=zero"]) {
  const plain = core.asked(catalog, search);
  expect(plain.example?.name === opening.name && plain.edit === null, `\`${search}\` does not open the page as usual`);
}

// Colouring is for the eye only, and must never change the text: each
// line's parts joined give the line back, for every example.
for (const example of catalog.examples) {
  const lines = colours.paint(example.source, words);
  const back = lines.map((parts) => parts.map((part) => part.text).join("")).join("\n");
  expect(back === example.source, `colouring changes the text of \`${example.name}\``);
}
const kinds = (text) => colours.paint(text, words)[0].map((part) => `${part.kind}:${part.text}`).join("|");
expect(kinds('agent main() -> String:') === "keyword:agent|plain: main() -> |type:String|plain::", `a declaration is coloured as ${kinds('agent main() -> String:')}`);
expect(kinds('    return "a # b" # note') === 'plain:    |keyword:return|plain: |string:"a # b"|plain: |comment:# note', `a string and a comment are coloured as ${kinds('    return "a # b" # note')}`);
expect(kinds("    count = 42 if done else 0").includes("number:42") && kinds("    x = None").includes("constant:None"), "numbers and constants are not coloured");
const block = colours.paint('    """\n    Summarise {notes}\n    """\nagent', words);
expect(block[1][0].kind === "string" && block[2][0].kind === "string" && block[3][0].kind === "keyword", `a block of text is coloured as ${JSON.stringify(block)}`);
expect(colours.paint("").length === 1 && colours.paint("\"unfinished").length === 1, "an empty or unfinished program is not coloured as one line");

// Every word the checker reports is coloured as part of the language, and
// the page has no list of its own: given no words, it colours none.
const reported = bindings.colouredWords();
expect(reported.reserved.includes("agent") && reported.clause.includes("table") && reported.clause.includes("choice"), `the checker reports ${JSON.stringify(reported).slice(0, 200)}`);
for (const word of [...reported.reserved, ...reported.clause]) {
  const kind = colours.paint(word, words)[0][0].kind;
  expect(kind === "keyword" || kind === "constant", `\`${word}\` is coloured as ${kind}`);
}
expect(colours.paint("agent table choice", new Set())[0].every((part) => part.kind === "plain"), "the page colours words the checker did not report");

// The search box narrows the list by title, category or name, in any case.
const found = colours.matching(catalog.examples, "TABLE");
expect(found.length > 0 && found.length < catalog.examples.length && found.some((example) => example.name === "tables"), `searching "TABLE" finds ${found.map((example) => example.name).join(", ")}`);
expect(colours.matching(catalog.examples, "  ").length === catalog.examples.length && colours.matching(catalog.examples, "zzzz").length === 0, "an empty search or one with no match is wrong");

// The examples the page opens on are ones the catalog has, in the order
// written, the first of them the example the page opens with, and each
// with a note a newcomer can read: two sentences or so, not a paragraph.
const firstOnes = core.startHere(catalog);
const absent = core.START_HERE.filter((first) => !firstOnes.some((found) => found.name === first.name)).map((first) => first.name);
expect(absent.length === 0, `the catalog lacks ${absent.join(", ")}`);
expect(firstOnes[0]?.example === core.openingExample(catalog), "the first tab is not the example the page opens on");
for (const first of core.START_HERE) {
  const words = first.note.split(/\s+/).length;
  expect(words <= 40 && first.label.length <= 28, `the note for ${first.name} has ${words} words and its tab reads "${first.label}"`);
  expect(core.noteFor({ name: first.name }).more === null, `the note for ${first.name} hides part of itself`);
}
// Any other example opens on its first sentence, with nothing lost.
for (const example of catalog.examples.filter((known) => !core.START_HERE.some((first) => first.name === known.name))) {
  const note = core.noteFor(example);
  const whole = note.more === null ? note.text : `${note.text} ${note.more}`;
  const one = (text) => text.replace(/\s+/g, " ").trim();
  expect(one(whole) === one(example.pitch), `the note for ${example.name} is not its description`);
}

const index = await readFile(path.resolve(dir, "index.html"), "utf8");
for (const id of ["start", "all", "example", "find", "title", "source", "paint", "gutter", "pitch", "edits", "summary", "problems", "standing", "run", "recorded", "steps"]) {
  expect(index.includes(`id="${id}"`), `the page has no element \`${id}\``);
}
expect(index.includes("It does not run it"), "the page does not say that it checks and does not run");

if (failures.length > 0) {
  console.error(`${failures.length} problems with the playground page:`);
  for (const failure of failures) console.error(`  ${failure}`);
  process.exit(1);
}
console.log(`the playground page groups ${listed.length} examples in ${groups.length} categories and reads each as "No errors"`);
