// Load the playground bindings as a page would and use them.
//
//   node scripts/check_playground_bindings.mjs OUT_DIR
//
// OUT_DIR is what `scripts/build_playground_bindings.sh` wrote. This is the
// proof that the bindings work outside Rust: the module loads, the catalog
// lists its examples, every example checks clean through `checkExample`,
// and a wrong program comes back with an error at the right line.
import { readFile } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

const dir = process.argv[2];
if (!dir) {
  console.error("usage: node scripts/check_playground_bindings.mjs OUT_DIR");
  process.exit(2);
}

const bindings = await import(pathToFileURL(path.resolve(dir, "corvid_browser.js")).href);
bindings.initSync({ module: await readFile(path.resolve(dir, "corvid_browser_bg.wasm")) });

const failures = [];
const expect = (holds, what) => {
  if (!holds) failures.push(what);
};

const catalog = bindings.listExamples();
const examples = catalog.examples ?? [];
expect(examples.length > 0, "the catalog lists no examples");
expect(
  examples.slice(0, 5).map((example) => example.name).join(",") === "a-small-application,application-surface,tables,shared-actions,calc",
  `the catalog opens on ${examples.slice(0, 5).map((example) => example.name).join(", ")}`,
);

for (const example of examples) {
  const result = bindings.checkExample(example.name);
  const errors = (result.diagnostics ?? []).filter((diagnostic) => diagnostic.severity === "error");
  expect(result.ok === true && errors.length === 0, `example \`${example.name}\` does not check clean: ${errors.map((d) => d.message).join(" | ")}`);
  // What a page does: check the text it shows.
  expect(bindings.check(example.source).ok === true, `example \`${example.name}\` does not check clean as text`);
}

const wrong = bindings.check('agent main() -> String:\n    return 42\n');
const refusal = (wrong.diagnostics ?? [])[0];
expect(wrong.ok === false, "a program returning a number where text is declared was accepted");
expect(refusal && refusal.span && refusal.span.start_line === 2, `the refusal is not on line 2: ${JSON.stringify(refusal)}`);

const standard = bindings.check('import "std:time" use time_now_utc\n\nagent main() -> String:\n    return time_now_utc().iso\n');
expect(standard.ok === true, `a standard import is refused: ${JSON.stringify(standard.diagnostics)}`);

if (failures.length > 0) {
  console.error(`${failures.length} problems with the playground bindings:`);
  for (const failure of failures) console.error(`  ${failure}`);
  process.exit(1);
}
console.log(`the playground bindings load and check ${examples.length} examples clean`);
