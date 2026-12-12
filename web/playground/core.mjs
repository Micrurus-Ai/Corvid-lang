// What the playground page knows, with no page in it.
//
// The page (`playground.mjs`) reads the catalog and the checker's answers
// through these functions, and a test reads them the same way without a
// browser. Nothing here touches the document.

/** The catalog's examples grouped by category, in the catalog's order. */
export function examplesByCategory(catalog) {
  const groups = [];
  for (const example of catalog?.examples ?? []) {
    let group = groups.find((known) => known.category === example.category);
    if (!group) {
      group = { category: example.category, examples: [] };
      groups.push(group);
    }
    group.examples.push(example);
  }
  return groups;
}

/** The example the page opens on: the catalog's first. */
export function openingExample(catalog) {
  return catalog?.examples?.[0] ?? null;
}

/**
 * The checker's answer as the page shows it: one line that says whether
 * anything is wrong, and each problem with where it is.
 */
export function describe(result) {
  const diagnostics = result?.diagnostics ?? [];
  const problems = diagnostics.map((diagnostic) => ({
    severity: diagnostic.severity,
    line: diagnostic.span?.start_line ?? 1,
    column: diagnostic.span?.start_col ?? 1,
    message: diagnostic.message,
    help: diagnostic.help ?? null,
  }));
  const errors = problems.filter((problem) => problem.severity === "error").length;
  const others = problems.length - errors;
  let summary;
  if (errors > 0) {
    summary = errors === 1 ? "1 error" : `${errors} errors`;
  } else if (others > 0) {
    summary = others === 1 ? "No errors, 1 note" : `No errors, ${others} notes`;
  } else {
    summary = "No errors";
  }
  return { ok: result?.ok === true, summary, problems };
}

/**
 * A description split into plain text and the names written in backticks,
 * so the page can show a name as code without reading the text as markup.
 */
export function withNames(text) {
  return String(text ?? "")
    .split("`")
    .map((part, index) => ({ text: part, name: index % 2 === 1 }))
    .filter((part) => part.text.length > 0);
}

/** How many lines the box needs to show `text` whole, within reason. */
export function linesToShow(text, most = 48) {
  return Math.max(8, Math.min(most, String(text ?? "").split("\n").length + 1));
}

/**
 * The example's program with one suggested edit made to it, starting from
 * the program as written. `null` when the text the edit replaces is not
 * there, so the page never shows a change that did not happen.
 */
export function withEdit(example, edit) {
  const source = example?.source ?? "";
  const at = source.indexOf(edit.find);
  if (at < 0) return null;
  return source.slice(0, at) + edit.replace + source.slice(at + edit.find.length);
}

/**
 * What a link to the page asks for: `?example=NAME` opens that example,
 * and `&edit=N` makes its Nth suggested edit (counting from 1). A name or
 * a number the catalog does not have is ignored, so an old link still
 * opens the page.
 */
export function asked(catalog, search) {
  const wanted = new URLSearchParams(search ?? "");
  const example = (catalog?.examples ?? []).find((known) => known.name === wanted.get("example")) ?? openingExample(catalog);
  const number = Number.parseInt(wanted.get("edit") ?? "", 10);
  const edit = Number.isInteger(number) && number >= 1 ? (example?.edits ?? [])[number - 1] ?? null : null;
  return { example, edit };
}

/** Whether the text in the box is still the example as it was written. */
export function isUnchanged(example, text) {
  return example !== null && example !== undefined && text === example.source;
}

/**
 * The session recorded for an example, to show beside it: what each
 * request was and what the program replied. Only for the example as it
 * was written. Once the text is edited there is nothing to show, because
 * the recording is not a run of the edit.
 */
export function recordedRun(example, text) {
  const session = example?.session;
  if (!session || session.steps.length === 0 || !isUnchanged(example, text)) return null;
  return {
    label: "Recorded when Corvid's tests ran this example as written, with a recorded answer in place of a model. It is not a run of anything you type.",
    steps: session.steps.map((step) => ({
      says: step.says,
      request: step.sends ? `${step.method} ${step.path}  ${step.sends}` : `${step.method} ${step.path}`,
      reply: `${step.status}  ${step.replies}`,
      refused: step.status >= 400,
    })),
  };
}

/**
 * What the page says about the text in the box. The checker reads the
 * program; it does not run it, and the page never says it did.
 */
export function standing(example, text) {
  if (isUnchanged(example, text)) {
    return `This is the example "${example.title}" as written.`;
  }
  return example ? `Your edit of "${example.title}". Corvid checks it; it is not run here.` : "Your program. Corvid checks it; it is not run here.";
}
