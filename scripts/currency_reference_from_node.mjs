// Writes how Node's Intl.NumberFormat formats money in every locale CLDR
// lists, as the reference `corvid-currency` is held to.
//
//   node scripts/currency_reference_from_node.mjs <cldr>/common/main \
//     > crates/corvid-currency/tests/fixtures/node-currency-reference.tsv
//
// `<cldr>` is a checkout of https://github.com/unicode-org/cldr at the
// release Corvid's formatter carries, so the list of locales is that
// release's. The values come from the ICU inside the Node that runs this,
// and the first lines of the output name its ICU and CLDR versions. Run it
// with the newest Node there is: the nearer its CLDR to Corvid's, the fewer
// lines `corvid-differs-from-node.tsv` has to explain.
//
// One line per locale, one column per case. A character that cannot be seen
// (a no-break space, a direction mark) is written as \u{hex}.

import { readdirSync } from "node:fs";

const main = process.argv[2];
if (!main) {
  console.error("usage: node scripts/currency_reference_from_node.mjs <cldr>/common/main");
  process.exit(2);
}

// Currencies with two, zero and three digits after the point, and one (PTE)
// that a locale gives a decimal mark of its own. Each amount already has the
// digits its currency shows, because Corvid's formatter never rounds.
const cases = [
  ["USD", "1234567.50"],
  ["USD", "-1234.50"],
  ["EUR", "1234567.50"],
  ["EUR", "-1234.50"],
  ["CHF", "1234567.50"],
  ["CHF", "-1234.50"],
  ["JPY", "1234567"],
  ["JPY", "-1234"],
  ["KWD", "1234567.500"],
  ["KWD", "-1234.500"],
  ["PTE", "1234567"],
  ["PTE", "-1234"],
];

const visible = (text) =>
  text.replace(/[\\\p{Z}\p{Cf}\p{Cc}]/gu, (c) => (c === " " ? c : `\\u{${c.codePointAt(0).toString(16)}}`));

const tags = readdirSync(main)
  .filter((name) => name.endsWith(".xml") && name !== "root.xml")
  .map((name) => name.slice(0, -4).replaceAll("_", "-"))
  .sort();

// A language this ICU has no data for would be formatted as the root locale
// and prove nothing, so it is left out and named.
const known = (tag) => Intl.NumberFormat.supportedLocalesOf([tag.split("-")[0]]).length === 1;
const skipped = tags.filter((tag) => !known(tag));

const lines = [
  `# Money as Node's Intl.NumberFormat writes it: ICU ${process.versions.icu}, CLDR ${process.versions.cldr}, Node ${process.versions.node}.`,
  "# Written by scripts/currency_reference_from_node.mjs; do not edit by hand.",
  `# Locales of the CLDR checkout this ICU has no language data for, left out: ${skipped.join(" ") || "none"}.`,
  ["locale", ...cases.map(([currency, amount]) => `${currency} ${amount}`)].join("\t"),
];
for (const tag of tags.filter(known)) {
  const row = cases.map(([currency, amount]) =>
    visible(new Intl.NumberFormat(tag, { style: "currency", currency }).format(amount)),
  );
  lines.push([tag, ...row].join("\t"));
}
process.stdout.write(lines.join("\n") + "\n");
