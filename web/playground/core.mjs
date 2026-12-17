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

/**
 * The examples a visitor meets first, in order, each with the few words on
 * its tab and two plain sentences about it. The catalog's own description
 * of an example is written for someone who knows Corvid and runs to a long
 * paragraph; these are for someone who does not. Each names an example by
 * the catalog's name, and one the catalog does not have is left out.
 */
export const START_HERE = [
  {
    name: "a-small-application",
    label: "A whole application",
    note: "A task board in one file: a table, a model call that returns a typed list, and three routes. Break it, and Corvid points at every place that no longer fits.",
  },
  {
    name: "tables",
    label: "A table",
    note: "A table is a type whose rows are kept. Rows come back typed, so a renamed column is an error at every place that reads it, and no SQL is written.",
  },
  {
    name: "shared-actions",
    label: "One action, every caller",
    note: "An action is declared once, with its input and who may call it. The page's form, the JSON API and an assistant you allow all use that one definition.",
  },
  {
    name: "calc",
    label: "A calculation",
    note: "A `calc` only computes, so the compiler can run it. A call that can never succeed is an error before the program runs.",
  },
  {
    name: "approve-gates",
    label: "An approval",
    note: "Something that cannot be undone needs a person's yes first. Leave the approval out, and the program does not compile.",
  },
  {
    name: "route-authorization",
    label: "Who may call",
    note: "A route says who may call it. Corvid checks that before any of your code runs.",
  },
];

/** The opening examples the catalog has, each with its tab's words. */
export function startHere(catalog) {
  const known = catalog?.examples ?? [];
  return START_HERE.map((first) => ({ ...first, example: known.find((example) => example.name === first.name) })).filter((first) => first.example);
}

/**
 * What the page says under an example's title: the short note for an
 * opening example, and for any other the first sentence of the catalog's
 * description, with the rest behind "More".
 */
export function noteFor(example) {
  const first = START_HERE.find((known) => known.name === example?.name);
  if (first) return { text: first.note, more: null };
  const whole = String(example?.pitch ?? "");
  const end = whole.search(/[.!?](\s|$)/);
  if (end < 0 || end + 1 >= whole.trim().length) return { text: whole, more: null };
  return { text: whole.slice(0, end + 1), more: whole.slice(end + 1).trim() };
}
