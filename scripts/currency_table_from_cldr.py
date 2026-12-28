#!/usr/bin/env python3
"""Writes Corvid's table of how each locale writes money, from Unicode CLDR.

    python3 -I scripts/currency_table_from_cldr.py table <cldr-json-full.zip> \
        > crates/corvid-currency/src/cldr_money.txt
    python3 -I scripts/currency_table_from_cldr.py locales <cldr-json-full.zip>
    python3 -I scripts/currency_table_from_cldr.py currencies <cldr-json-full.zip>

The zip is the release asset of https://github.com/unicode-org/cldr-json
named below, and no other: its SHA-256 is checked before a byte is read.

    https://github.com/unicode-org/cldr-json/releases/download/49.0.0/cldr-49.0.0-json-full.zip

`locales` and `currencies` print the tags and codes the reference is written
for (scripts/currency_reference_from_icu4c.sh), so the table and the
reference are about the same set.

The table is read by crates/corvid-currency/src/table.rs, which says what
each line means. It is never edited by hand: a test in that crate fails when
its header is not the one this script writes for the release pinned here,
and tests/icu4c_reference.rs holds every value it produces.

What the script does with CLDR's data is what Unicode's number formatting
specification (UTS #35, part 3) says and ICU4C does:

- a locale writes money by the `standard` currency pattern of its numbering
  system, or by the pattern CLDR gives one currency (`en-150` and the euro);
- the currency is written as its `symbol` in that locale, or as its code
  where the locale has none;
- a symbol that is letters next to the digits is set off by CLDR's
  `currencySpacing` (a no-break space), and one that is a sign is not;
- the decimal and grouping marks are the currency's own in that locale (the
  `$` of the Portuguese escudo), else the locale's marks for money
  (`currencyDecimal`, `currencyGroup`), else its marks for plain numbers;
- a pattern with no negative form is written with the locale's minus sign
  before it.
"""

import hashlib
import json
import sys
import unicodedata
import zipfile

CLDR_VERSION = "49.0.0"
CLDR_ZIP_SHA256 = "3b1f5d684d29c541d3acf91fe834b3fe36ae0f34775e3ee50e93558bf14ca174"

# Tags the reference also holds, beyond the locales CLDR lists: ways a
# program writes a locale that has no file of its own (a region with no
# script, a region CLDR has no data for, a script CLDR has no data for, a
# variant) and numbering systems asked for by name.
EXTRA_TAGS = """
az-AZ az-Arab az-Arab-IR be-TARASK bm-Nkoo ca-ES-VALENCIA de-US de-1996 el-POLYTON en-Dsrt en-Shaw en-US-POSIX
en-JP es-JP fr-US ha-Arab ja-US ku-Arab mn-Mong mni-Mtei ms-Arab nb-SJ no-NO pa-PK sat-Deva sr-BA sr-ME sr-RS uz-AF
zh-AU zh-CN zh-HK zh-Latn zh-MO zh-MY zh-SG zh-TW
ar-EG-u-nu-latn ar-SA-u-nu-arab bn-BD-u-nu-latn de-DE-u-nu-fullwide en-US-u-nu-arab en-u-nu-hanidec en-u-nu-thai
fa-IR-u-nu-latn hi-IN-u-nu-deva th-TH-u-nu-thai
""".split()

# Locales CLDR has data for and ICU4C does not carry, so the reference
# cannot hold them. They are left out of the table, and Corvid refuses them,
# until a reference can. tests/icu4c_reference.rs fails if this list and
# the reference's own list of what it left out disagree.
NOT_HELD_BY_THE_REFERENCE = {"ady", "cop", "kbd", "kek", "lld", "quc"}

# Numbering systems CLDR's root gives marks of their own (`common/main/root.xml`
# of the same release: `<symbols numberSystem="arab">` and `"arabext"` are
# written out, where every other system is an alias of the Latin one).
# cldr-json does not carry the root's marks for a system the root does not
# use, so a locale with no marks of its own for these two cannot be written
# in them, and Corvid refuses the tag that asks.
ROOT_HAS_ITS_OWN_MARKS = {"arab", "arabext"}

# Where a pattern or an affix has the currency's symbol.
SYMBOL = "¤"
# In an affix, while it is being built: where CLDR's spacing between a
# symbol and the digits goes. Written to the table as `\s`.
SPACING = ""
# The one text CLDR 49 puts there, in every locale: a no-break space.
SPACING_TEXT = " "
# The numbering system every locale has patterns and marks for.
LATIN = "latn"
ROOT = "und"


class Cldr:
    """The files of the pinned release, read from its zip."""

    def __init__(self, path):
        digest = hashlib.sha256()
        with open(path, "rb") as file:
            for block in iter(lambda: file.read(1 << 20), b""):
                digest.update(block)
        if digest.hexdigest() != CLDR_ZIP_SHA256:
            sys.exit(
                f"{path} is not cldr-{CLDR_VERSION}-json-full.zip: its SHA-256 is {digest.hexdigest()}, "
                f"and the release this script is pinned to has {CLDR_ZIP_SHA256}"
            )
        self.zip = zipfile.ZipFile(path)
        self.read = {}

    def json(self, name):
        if name not in self.read:
            with self.zip.open(name) as file:
                self.read[name] = json.load(file)
        return self.read[name]

    def locales(self):
        """Every locale CLDR has number data for, the root (`und`) first."""
        available = self.json("cldr-core/availableLocales.json")["availableLocales"]["full"]
        return [ROOT] + sorted(tag for tag in available if tag != ROOT)

    def default_content(self):
        """Tags that are another locale under a longer name: `en-US` is `en`."""
        return sorted(self.json("cldr-core/defaultContent.json")["defaultContent"])

    def currencies(self):
        """Every currency CLDR names in English: the codes `Currency` accepts."""
        english = self.json("cldr-numbers-full/main/en/currencies.json")
        return sorted(english["main"]["en"]["numbers"]["currencies"])

    def numbers(self, tag):
        return self.json(f"cldr-numbers-full/main/{tag}/numbers.json")["main"][tag]["numbers"]

    def currencies_of(self, tag):
        return self.json(f"cldr-numbers-full/main/{tag}/currencies.json")["main"][tag]["numbers"]["currencies"]

    def fraction_digits(self):
        """Digits after the point, by currency; `DEFAULT` for one not named."""
        fractions = self.json("cldr-core/supplemental/currencyData.json")["supplemental"]["currencyData"]["fractions"]
        return {code: int(entry["_digits"]) for code, entry in fractions.items()}

    def systems(self):
        """Every numbering system: its ten digits, or `None` for one that is not ten digits."""
        systems = self.json("cldr-core/supplemental/numberingSystems.json")["supplemental"]["numberingSystems"]
        return {name: system.get("_digits") for name, system in sorted(systems.items())}

    def likely_subtags(self):
        return self.json("cldr-core/supplemental/likelySubtags.json")["supplemental"]["likelySubtags"]

    def parents(self):
        """A locale's parent where it is not the tag with its last part taken off."""
        return self.json("cldr-core/supplemental/parentLocales.json")["supplemental"]["parentLocales"]["parentLocale"]

    def parent(self, tag):
        if tag == ROOT:
            return None
        named = self.parents().get(tag)
        parent = named or (tag.rsplit("-", 1)[0] if "-" in tag else ROOT)
        # A tag CLDR lists only as another locale's longer name (`ca-ES`) has no data of its own.
        return parent if parent in self.locales() else self.parent(parent)


def is_variant(part):
    return len(part) > 4 or (len(part) == 4 and part[0].isdigit())


def subtags(tag):
    """A tag's language, script, region and variants; `None` for a part it does not have."""
    parts = tag.split("-")
    language, script, region, variants = parts[0], None, None, []
    for part in parts[1:]:
        if is_variant(part):
            variants.append(part.lower())
        elif len(part) == 4:
            script = part
        elif len(part) in (2, 3):
            region = part
        else:
            sys.exit(f"{tag}: `{part}` is not a script, a region or a variant")
    return language, script, region, variants


def likely_script(language, region, likely):
    """The script CLDR's likely subtags give a language, in a region or in none."""
    for candidate in (f"{language}-{region}" if region else None, language):
        if candidate in likely:
            return subtags(likely[candidate])[1]
    return None


def pattern_parts(pattern):
    """A pattern's prefix, number and suffix.

    The prefix and suffix are lists of `("text", str)`, `("symbol",)` and
    `("minus",)`; the number is the run of `#`, `0`, `,` and `.`.
    """
    prefix, number, suffix = [], "", []
    affix, quoted, index = prefix, False, 0
    while index < len(pattern):
        char = pattern[index]
        index += 1
        if char == "'":
            if index < len(pattern) and pattern[index] == "'":
                affix.append(("text", "'"))
                index += 1
            else:
                quoted = not quoted
        elif quoted:
            affix.append(("text", char))
        elif char in "#0,." and affix is prefix:
            number += char
            while index < len(pattern) and pattern[index] in "#0,.":
                number += pattern[index]
                index += 1
            affix = suffix
        elif char == SYMBOL:
            affix.append(("symbol",))
        elif char == "-":
            affix.append(("minus",))
        elif char in "%‰+*@;":
            sys.exit(f"pattern {pattern!r} has `{char}`, which this script does not write")
        else:
            affix.append(("text", char))
    if not number:
        sys.exit(f"pattern {pattern!r} has no number")
    return prefix, number, suffix


def grouping(number):
    """The sizes of the last group of digits and of the ones before it; 0 for no grouping."""
    whole = number.split(".")[0].split(",")
    if len(whole) == 1:
        return 0, 0
    primary = len(whole[-1])
    secondary = len(whole[-2]) if len(whole) > 2 else primary
    return primary, secondary


def set_off_by_spacing(char):
    """CLDR's `currencyMatch`, `[[:^S:]&[:^Z:]]`: not a symbol and not a separator."""
    if 0x20A0 <= ord(char) <= 0x20CF:
        # The block of currency signs. A sign newer than this Python's
        # Unicode data would otherwise be read as an unassigned character.
        return False
    return unicodedata.category(char)[0] not in "SZ"


def affix_text(parts, symbol, minus, before_number):
    """An affix with the symbol's place kept as `¤`, and the place of CLDR's spacing marked."""
    out = ""
    for index, part in enumerate(parts):
        if part[0] == "text":
            out += part[1]
        elif part[0] == "minus":
            out += minus
        elif before_number:
            touches_number = index == len(parts) - 1
            out += SYMBOL + (SPACING if touches_number and symbol and set_off_by_spacing(symbol[-1]) else "")
        else:
            touches_number = index == 0
            out += (SPACING if touches_number and symbol and set_off_by_spacing(symbol[0]) else "") + SYMBOL
    return out


EXPECTED_SPACING = {"currencyMatch": "[[:^S:]&[:^Z:]]", "surroundingMatch": "[:digit:]", "insertBetween": SPACING_TEXT}


def money_marks(symbols):
    """A locale's decimal and grouping marks for money."""
    return symbols.get("currencyDecimal", symbols["decimal"]), symbols.get("currencyGroup", symbols["group"])


def giver_of_pattern(cldr, tag, code, pattern):
    """The locale that gives `code` its own pattern: the furthest ancestor that has it."""
    giver = tag
    while True:
        parent = cldr.parent(giver)
        if parent is None or cldr.currencies_of(parent).get(code, {}).get("pattern") != pattern:
            return giver
        giver = parent


def section(cldr, tag, system, codes):
    """How one locale writes every currency in one numbering system.

    Returns `{(marks, affixes): [(code, symbol)]}`: currencies that differ
    only in their symbol share an entry.
    """
    numbers = cldr.numbers(tag)
    currencies = cldr.currencies_of(tag)
    symbols = numbers[f"symbols-numberSystem-{system}"]
    formats = numbers[f"currencyFormats-numberSystem-{system}"]
    for side in ("beforeCurrency", "afterCurrency"):
        for key, value in EXPECTED_SPACING.items():
            if formats["currencySpacing"][side][key] != value:
                sys.exit(f"{tag}: currencySpacing {side} {key} is {formats['currencySpacing'][side][key]!r}, which this script does not read")
    minimum = int(numbers["minimumGroupingDigits"])
    minus = symbols["minusSign"]
    groups = {}
    for code in codes:
        entry = currencies.get(code, {})
        symbol = entry.get("symbol", code)
        decimal, group = money_marks(symbols)
        if "pattern" in entry:
            # A pattern CLDR gives one currency is written with the marks of
            # the locale that gives it, as ICU4C does: English in Germany
            # writes the euro as `en-150` does, `€1,234.50`.
            giver = cldr.numbers(giver_of_pattern(cldr, tag, code, entry["pattern"]))
            giver_symbols = giver.get(f"symbols-numberSystem-{system}", giver[f"symbols-numberSystem-{giver['defaultNumberingSystem']}"])
            decimal, group = money_marks(giver_symbols)
        positive, _, negative = entry.get("pattern", formats["standard"]).partition(";")
        prefix, number, suffix = pattern_parts(positive)
        if negative:
            negative_prefix, _, negative_suffix = pattern_parts(negative)
        else:
            negative_prefix, negative_suffix = [("minus",)] + prefix, suffix
        primary, secondary = grouping(number)
        marks = (entry.get("decimal", decimal), entry.get("group", group), f"{primary},{secondary},{minimum}")
        affixes = (
            affix_text(prefix, symbol, minus, True),
            affix_text(suffix, symbol, minus, False),
            affix_text(negative_prefix, symbol, minus, True),
            affix_text(negative_suffix, symbol, minus, False),
        )
        for text in (symbol,) + marks + affixes:
            if "\t" in text or "\n" in text or "=" in symbol or SPACING in symbol:
                sys.exit(f"{tag} {code}: {text!r} cannot be written in the table")
        groups.setdefault((marks, affixes), []).append((code, symbol))
    return groups


def visible(text):
    """A character that cannot be seen, written as \\u{hex}; the place of spacing, as \\s. An empty text is `\\0`."""
    if text == "":
        return "\\0"
    out = ""
    for char in text:
        if char == SPACING:
            out += "\\s"
        elif char == "\\" or (unicodedata.category(char)[0] in "CZ" and char != " "):
            out += f"\\u{{{ord(char):x}}}"
        else:
            out += char
    return out


def locale_lines(cldr, tag, codes):
    """The table's lines for one locale, without its `locale` line."""
    numbers = cldr.numbers(tag)
    default = numbers["defaultNumberingSystem"]
    systems = sorted(
        key.removeprefix("symbols-numberSystem-")
        for key in numbers
        if key.startswith("symbols-numberSystem-")
        and "currencyFormats-numberSystem-" + key.removeprefix("symbols-numberSystem-") in numbers
    )
    if default not in systems:
        sys.exit(f"{tag}: no money patterns for its own numbering system, {default}")
    lines = []
    for system in [default] + [other for other in systems if other != default]:
        lines.append(f"digits {system}")
        groups = section(cldr, tag, system, codes)
        # The largest group is written first with `*` for "every currency no
        # other line names", which is most of them in every locale.
        plain = {key: sum(1 for code, symbol in members if symbol == code) for key, members in groups.items()}
        rest = max(groups, key=lambda key: plain[key])
        for key in [rest] + [key for key in groups if key != rest]:
            marks, affixes = key
            members = [
                code if symbol == code else f"{code}={visible(symbol) if symbol else ''}"
                for code, symbol in groups[key]
                if not (key == rest and symbol == code)
            ]
            fields = [visible(field) for field in marks + affixes] + (["*"] if key == rest else []) + members
            lines.append("\t".join(fields))
    return lines


def key_of(tag, likely):
    """The name a locale is looked up by: its tag with the likely script written in."""
    language, script, region, variants = subtags(tag)
    script = script or likely_script(language, region, likely)
    if script is None:
        sys.exit(f"{tag}: CLDR's likely subtags do not know its language")
    return "-".join([language, script] + ([region] if region else []) + variants)


def table(cldr, out):
    codes = cldr.currencies()
    likely = cldr.likely_subtags()
    fractions = cldr.fraction_digits()
    out.write(f"# How each locale writes money: Unicode CLDR {CLDR_VERSION}, from cldr-{CLDR_VERSION}-json-full.zip\n")
    out.write(f"# sha256 {CLDR_ZIP_SHA256}\n")
    out.write("# Written by scripts/currency_table_from_cldr.py; do not edit by hand. src/table.rs says how it is read.\n")
    out.write("# Copyright (c) Unicode, Inc. Unicode License v3; the notice is in THIRD-PARTY-NOTICES.md.\n")
    out.write(f"fractions {fractions['DEFAULT']}")
    for code in codes:
        if fractions.get(code, fractions["DEFAULT"]) != fractions["DEFAULT"]:
            out.write(f"\t{code}={fractions[code]}")
    out.write("\ncurrencies\t" + "\t".join(codes) + "\n")
    out.write(f"spacing\t{visible(SPACING_TEXT)}\n")
    for name, digits in cldr.systems().items():
        if digits is None:
            # Roman numerals and the like: not ten digits, and not written.
            continue
        if len(digits) != 10:
            sys.exit(f"numbering system {name} has {len(digits)} digits")
        # CLDR's spacing is put beside `[:digit:]`, a decimal digit. An
        # ideograph used as a digit is not one. A character this Python does
        # not know yet (`Cn`) is a digit newer than its Unicode data.
        decimal_digits = all(unicodedata.category(digit) in ("Nd", "Cn") for digit in digits)
        if not decimal_digits and name in ROOT_HAS_ITS_OWN_MARKS:
            sys.exit(f"numbering system {name} would need two flags")
        flag = "\tno-spacing" if not decimal_digits else "\town-marks" if name in ROOT_HAS_ITS_OWN_MARKS else ""
        out.write(f"system {name}\t{digits}{flag}\n")

    out.write("unheld\t" + "\t".join(sorted(NOT_HELD_BY_THE_REFERENCE)) + "\n")
    held = [tag for tag in cldr.locales() if subtags(tag)[0] not in NOT_HELD_BY_THE_REFERENCE]
    rows = set(held)

    # The row each name is, by its key. A locale CLDR gives a longer name
    # (`en-US` for `en`) or a parent that is not its tag cut short (`es-JP`
    # under `es-419`) is the row of that locale.
    row_of_key = {}

    def claim(name, row):
        key = ROOT if name == ROOT else key_of(name, likely)
        if row_of_key.setdefault(key, row) != row:
            if lines_of[row_of_key[key]] != lines_of[row]:
                sys.exit(f"{row} and {row_of_key[key]} are both {key}, and CLDR writes them differently")

    lines_of = {tag: "\n".join(locale_lines(cldr, tag, codes)) + "\n" for tag in held}
    for tag in held:
        claim(tag, tag)
    for name in cldr.default_content():
        row = name
        while row not in rows and "-" in row:
            row = row.rsplit("-", 1)[0]
        if row in rows:
            claim(name, row)
    for child, parent in sorted(cldr.parents().items()):
        if child not in rows and parent in rows and subtags(child)[0] in {subtags(tag)[0] for tag in rows}:
            claim(child, parent)

    # The script a language is written in where the tag does not say.
    languages = sorted({subtags(tag)[0] for tag in held if tag != ROOT})
    for language in languages:
        out.write(f"script {language}\t{likely_script(language, None, likely)}\n")
    for name, full in sorted(likely.items()):
        language, script, region, _ = subtags(name)
        if language in languages and region and not script and name.count("-") == 1:
            if subtags(full)[1] != likely_script(language, None, likely):
                out.write(f"script {name}\t{subtags(full)[1]}\n")

    keys_of_row = {}
    for key, row in row_of_key.items():
        keys_of_row.setdefault(row, []).append(key)
    first_with_lines = {}
    for tag in held:
        if tag not in keys_of_row:
            continue
        heading = "locale " + "\t".join([tag] + sorted(keys_of_row[tag]))
        lines = lines_of[tag]
        if lines in first_with_lines:
            out.write(f"{heading}\t= {first_with_lines[lines]}\n")
        else:
            first_with_lines[lines] = tag
            out.write(f"{heading}\n{lines}")


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("table", "locales", "currencies"):
        sys.exit(__doc__)
    cldr = Cldr(sys.argv[2])
    out = sys.stdout
    out.reconfigure(encoding="utf-8", newline="\n")
    if sys.argv[1] == "locales":
        tags = sorted((set(cldr.locales()) - {ROOT}) | set(cldr.default_content()) | set(EXTRA_TAGS))
        out.write("\n".join(tags) + "\n")
    elif sys.argv[1] == "currencies":
        out.write("\n".join(cldr.currencies()) + "\n")
    else:
        table(cldr, out)


if __name__ == "__main__":
    main()
