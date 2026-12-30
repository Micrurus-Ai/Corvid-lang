# `not_blank` means a person can see it

**Status:** proposed 2026-12-30, waiting for the owner's written word. Nothing here is built. It changes which values a correct program accepts, so [the stability promise](../stability.md) asks for that approval. Market readiness item 693, found by three of the five AI testers.

It widens [Text that is not blank](text-that-is-not-blank.md), which built the rule.

## The problem

```corvid-fragment
table Person:
    key id: Int numbered
    name: String where len_between(1, 80) and not_blank
```

A name of three spaces is refused. A name of three zero-width spaces (U+200B) is stored, and the page shows an empty cell. Unicode does not count U+200B as white space, and the rule says "at least one character that is not white space", so the rule does what its reference says. It does not do what its author wanted: a name somebody can read.

The testers also found that a NUL character in a name is stored, and written into the page as it is.

## What each part decides by today

The server asks `Refinement::admits_text`, which uses Rust's list of white space. The browser, the application contract and an assistant's schema use the pattern `\S`, which means JavaScript's list to a browser. The two lists differ on two characters:

| Character | Server | Browser |
| --- | --- | --- |
| U+0085, next line | blank | not blank |
| U+FEFF, byte order mark | not blank | blank |

So the browser can refuse text the server takes, and the reverse. The lists were compared over every character, with Unicode's `White_Space`, which Rust uses, standing for the server. No form was sent to a server to see it.

## The design

**`not_blank` is text with at least one character that draws something.** The words in the source do not change, and neither does the sentence a person reads.

These draw nothing:

1. White space: what Rust calls white space, and U+FEFF.
2. Control characters: U+0000 to U+001F and U+007F to U+009F.
3. What Unicode lists as `Default_Ignorable_Code_Point`: zero-width spaces and joiners, the soft hyphen, direction marks, variation selectors, the Hangul fillers and the tag characters.
4. The blank braille cell, U+2800, which is a character of braille with no dots.

Only text made of nothing else is refused. An emoji family, joined with U+200D, is accepted, and so is Persian text with a zero-width non-joiner inside a word. Nothing is removed from any text: what is accepted is stored as it was sent.

**One list.** It lives beside `Refinement::admits_text` in `corvid-ast`. The server's answer and `NOT_BLANK_PATTERN` are both made from it, and a test asks both about every Unicode character. The interpreter, native code, forms, the contract and an assistant's schema already ask one or the other, so no other copy is needed.

**One stated difference.** The pattern lists characters up to U+FFFF only, because writing a higher one differs between the languages that read a schema. A name made only of tag characters (above U+FFFF) passes the browser's check and is refused by the server with the same sentence. The browser is never the stricter of the two.

**A NUL is drawn, not dropped.** A page writes U+FFFD, the replacement character, where text holds a NUL, because HTML has no way to write one. The stored value is unchanged. This part changes no program's meaning and can be built without the approval.

## What changes for a program that exists

| | Today | With this |
| --- | --- | --- |
| A form, a JSON body, a model's answer or an assistant's call with only invisible text in a `not_blank` field | accepted | refused, as three spaces are |
| A row already stored with such a value | read | refused when it is read, as every stored row that breaks its rule is |
| Text with anything visible in it | accepted | accepted |

The second row is the cost. The release note says how to find those rows before moving. The compiler cannot warn, because it cannot see stored data.

[The stability promise](../stability.md) also asks that the change be run against every example, recipe and reference application here before it is approved. **That has not been done.** It is the first slice, and what it finds is added to this page.

## Alternatives considered

- **Leave the rule, and say so in the reference.** Honest, and it costs nothing. It leaves an author to write a calc for what the rule's name already promises.
- **A second rule, `visible`.** Nothing stored would be refused. But every author who wrote `not_blank` meant this, and there would be two ways to say one thing.
- **Remove invisible characters from text that arrives.** It breaks Persian, many Indian scripts and joined emoji, and changes what the program receives without the source saying so.
- **Refuse control characters in all text from outside.** It would refuse a tab or a new line in a note, and values accepted today in fields that carry no rule. A program that needs it can say so with a rule of its own.

## Using all three tiers

One declaration goes on reaching the browser's check, the server's, the assistant's schema and the table. The list is written once, so the tiers cannot come to disagree about a character, as they do now.

## Slices

1. Run the new list over every example, recipe and reference application, and record here what it alters.
2. The list, the pattern made from it, and the test over every character. One program run on the interpreter and as a built server, sent a name of zero-width spaces, a joined emoji and a Persian word.
3. The reference, and the release note with its own heading and how to find affected rows.
4. A NUL on a page, on both servers.

## Non-scope

- Letters that look alike, or text that changes direction to mislead a reader. That is a different question from whether anything is there.
- What `len_between` counts. A zero-width space is still a character to it.
