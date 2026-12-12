// Colouring a Corvid program for the playground's editor.
//
// This reads a program as text and says which parts are keywords, names
// of types, strings, numbers and comments. It is for the eye only: the
// checker decides what a program means, and nothing here is consulted for
// that. A part it cannot place is plain text, never an error.

// Values, coloured apart from the words that give a program its shape.
const CONSTANTS = new Set(["true", "false", "None", "Some", "Ok", "Err", "Nothing"]);

const WORD = /[A-Za-z_][A-Za-z0-9_]*/y;
const NUMBER = /\d[\d_]*(\.\d+)?/y;

/**
 * The words of the language as a set, from what the checker reports
 * (`colouredWords()`): its reserved words and its clause words. The page
 * keeps no list of its own, so a word added to the language is coloured
 * here without a change to the page.
 */
export function wordsOf(reported) {
  return new Set([...(reported?.reserved ?? []), ...(reported?.clause ?? [])]);
}

/** The kind of a word: a keyword, a constant, a type's name, or plain. */
function kindOf(word, before, words) {
  if (CONSTANTS.has(word)) return "constant";
  if (words.has(word)) return "keyword";
  if (/^(GET|POST|PUT|PATCH|DELETE)$/.test(word) && /route\s*$/.test(before)) return "keyword";
  if (/^[A-Z]/.test(word)) return "type";
  return "plain";
}

/**
 * The program as lines, each a list of `{ text, kind }` parts whose texts
 * joined give the line back exactly. `kind` is one of `keyword`,
 * `constant`, `type`, `string`, `number`, `comment` or `plain`. `words`
 * is the language's words, from [`wordsOf`].
 */
export function paint(source, words = new Set()) {
  const lines = [];
  // A `"""` string runs across lines; this is carried from one to the next.
  let inBlock = false;
  for (const line of String(source ?? "").split("\n")) {
    const parts = [];
    const push = (text, kind) => {
      if (text.length === 0) return;
      const last = parts[parts.length - 1];
      if (last && last.kind === kind) last.text += text;
      else parts.push({ text, kind });
    };
    let at = 0;
    while (at < line.length) {
      if (inBlock) {
        const end = line.indexOf('"""', at);
        if (end < 0) {
          push(line.slice(at), "string");
          at = line.length;
        } else {
          push(line.slice(at, end + 3), "string");
          at = end + 3;
          inBlock = false;
        }
        continue;
      }
      const ch = line[at];
      if (ch === "#") {
        push(line.slice(at), "comment");
        at = line.length;
      } else if (line.startsWith('"""', at)) {
        const end = line.indexOf('"""', at + 3);
        if (end < 0) {
          push(line.slice(at), "string");
          at = line.length;
          inBlock = true;
        } else {
          push(line.slice(at, end + 3), "string");
          at = end + 3;
        }
      } else if (ch === '"') {
        let end = at + 1;
        while (end < line.length && line[end] !== '"') end += line[end] === "\\" ? 2 : 1;
        push(line.slice(at, Math.min(end + 1, line.length)), "string");
        at = Math.min(end + 1, line.length);
      } else if (/[A-Za-z_]/.test(ch)) {
        WORD.lastIndex = at;
        const word = WORD.exec(line)[0];
        push(word, kindOf(word, line.slice(0, at), words));
        at += word.length;
      } else if (/\d/.test(ch)) {
        NUMBER.lastIndex = at;
        const number = NUMBER.exec(line)[0];
        push(number, "number");
        at += number.length;
      } else {
        push(ch, "plain");
        at += 1;
      }
    }
    lines.push(parts);
  }
  return lines;
}

/** The examples whose title, category or name contains `query`, any case. */
export function matching(examples, query) {
  const wanted = String(query ?? "").trim().toLowerCase();
  if (wanted === "") return examples;
  return examples.filter((example) => [example.title, example.category, example.name].some((text) => String(text).toLowerCase().includes(wanted)));
}
