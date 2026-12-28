// Writes how ICU4C formats money in every locale and every currency, as the
// reference `corvid-currency` is held to. Compiled and run by
// scripts/currency_reference_from_icu4c.sh, which says how; do not run it
// by hand against another ICU.
//
//   currency_reference <locales.txt> <currencies.txt>
//
// Each file has one tag or code per line. For every pair the program formats
// two amounts, a large positive one and a small negative one, each written
// with exactly the digits after the point the currency shows, because
// Corvid's formatter never rounds.
//
// The output is grouped so that it stays small. ICU says where in the text
// the currency's symbol is; the text with `¤` in that place is the *shape*.
// Currencies that share both shapes in a locale share one line:
//
//   locale <tag>
//   <positive amount> TAB <negative amount> TAB <positive shape> TAB <negative shape> TAB <currency> TAB <currency>=<symbol> ...
//
// A currency written bare has its own code as its symbol. `<code>=` is a
// currency ICU writes with no symbol at all. A locale whose lines are the
// same as an earlier locale's is one line, `locale <tag> = <earlier tag>`.
// A character that cannot be seen is written as \u{hex}, by the rule of
// `visible` in crates/corvid-currency/tests/reference.rs.

#include <cstdio>
#include <fstream>
#include <iostream>
#include <map>
#include <string>
#include <vector>

#include <unicode/locid.h>
#include <unicode/numberformatter.h>
#include <unicode/formattedvalue.h>
#include <unicode/uchar.h>
#include <unicode/ucurr.h>
#include <unicode/ulocdata.h>
#include <unicode/unum.h>
#include <unicode/ures.h>
#include <unicode/unistr.h>
#include <unicode/uversion.h>

using icu::UnicodeString;

static std::vector<std::string> lines_of(const char* path) {
    std::ifstream in(path);
    if (!in) {
        std::cerr << "cannot read " << path << "\n";
        std::exit(2);
    }
    std::vector<std::string> out;
    std::string line;
    while (std::getline(in, line)) {
        if (!line.empty() && line[0] != '#') out.push_back(line);
    }
    return out;
}

static bool hidden(UChar32 c) {
    return c == '\\' || u_charType(c) == U_CONTROL_CHAR || (u_isUWhiteSpace(c) && c != ' ') || c == 0xad || c == 0x61c ||
           (c >= 0x200b && c <= 0x200f) || (c >= 0x202a && c <= 0x202e) || (c >= 0x2060 && c <= 0x2069) || c == 0xfeff;
}

static std::string visible(const UnicodeString& text) {
    std::string out;
    for (int32_t i = 0; i < text.length();) {
        UChar32 c = text.char32At(i);
        i += U16_LENGTH(c);
        if (hidden(c)) {
            char buffer[16];
            std::snprintf(buffer, sizeof buffer, "\\u{%x}", static_cast<unsigned>(c));
            out += buffer;
        } else {
            UnicodeString(c).toUTF8String(out);
        }
    }
    return out;
}

static void must(UErrorCode status, const std::string& what) {
    if (U_FAILURE(status)) {
        std::cerr << what << ": " << u_errorName(status) << "\n";
        std::exit(1);
    }
}

// The amount as text: `whole`, then a point, a 5 and zeros to the
// currency's digits. No digits, no point.
static std::string amount(const char* whole, int32_t digits) {
    std::string out = whole;
    if (digits > 0) {
        out += ".5";
        out.append(static_cast<size_t>(digits - 1), '0');
    }
    return out;
}

struct Written {
    std::string shape;
    std::string symbol;
    bool has_symbol;
};

static Written written(const icu::number::LocalizedNumberFormatter& formatter, const std::string& text, const std::string& what) {
    UErrorCode status = U_ZERO_ERROR;
    icu::number::FormattedNumber formatted = formatter.formatDecimal(text, status);
    must(status, what);
    UnicodeString all = formatted.toString(status);
    must(status, what);
    icu::ConstrainedFieldPosition position;
    position.constrainField(UFIELD_CATEGORY_NUMBER, UNUM_CURRENCY_FIELD);
    Written out{"", "", false};
    if (formatted.nextPosition(position, status)) {
        UnicodeString before = all.tempSubStringBetween(0, position.getStart());
        UnicodeString symbol = all.tempSubStringBetween(position.getStart(), position.getLimit());
        UnicodeString after = all.tempSubStringBetween(position.getLimit(), all.length());
        out.shape = visible(before) + "\xC2\xA4" + visible(after);
        out.symbol = visible(symbol);
        out.has_symbol = true;
        if (formatted.nextPosition(position, status)) {
            std::cerr << what << ": the currency is written twice\n";
            std::exit(1);
        }
    } else {
        out.shape = visible(all);
    }
    must(status, what);
    return out;
}

int main(int argc, char** argv) {
    if (argc != 3) {
        std::cerr << "usage: currency_reference <locales.txt> <currencies.txt>\n";
        return 2;
    }
    std::vector<std::string> tags = lines_of(argv[1]);
    std::vector<std::string> codes = lines_of(argv[2]);

    UErrorCode status = U_ZERO_ERROR;
    UVersionInfo cldr;
    ulocdata_getCLDRVersion(cldr, &status);
    must(status, "CLDR version");
    char cldr_text[U_MAX_VERSION_STRING_LENGTH];
    u_versionToString(cldr, cldr_text);

    // A locale ICU has no data for would be formatted as the root locale and
    // prove nothing, so it is left out and named.
    std::vector<std::string> known, unknown;
    for (const std::string& tag : tags) {
        UErrorCode opened = U_ZERO_ERROR;
        icu::Locale locale = icu::Locale::forLanguageTag(tag, opened);
        must(opened, tag);
        UResourceBundle* bundle = ures_open(nullptr, locale.getBaseName(), &opened);
        must(opened, tag);
        (opened == U_USING_DEFAULT_WARNING ? unknown : known).push_back(tag);
        ures_close(bundle);
    }

    std::cout << "# Money as ICU4C writes it: ICU " << U_ICU_VERSION << ", CLDR " << cldr_text << ".\n";
    std::cout << "# Written by scripts/currency_reference_from_icu4c.sh; do not edit by hand.\n";
    std::cout << "# " << known.size() << " locales, " << codes.size() << " currencies, two amounts each: " << known.size() * codes.size() * 2 << " values.\n";
    std::cout << "# A line is: positive amount, negative amount, the two texts with the currency's symbol written as \xC2\xA4, then each currency written so.\n";
    std::cout << "# A currency written bare has its code as its symbol; `CODE=` has none. `locale A = B` has the lines of B.\n";
    std::cout << "# Locales ICU has no data for, left out:";
    for (const std::string& tag : unknown) std::cout << " " << tag;
    std::cout << (unknown.empty() ? " none.\n" : ".\n");

    std::map<std::string, std::string> first_with_body;
    for (const std::string& tag : known) {
        UErrorCode made = U_ZERO_ERROR;
        icu::Locale locale = icu::Locale::forLanguageTag(tag, made);
        must(made, tag);
        // Key: the amounts and the two shapes. Value: the currencies, in the order given.
        std::vector<std::string> order;
        std::map<std::string, std::string> groups;
        for (const std::string& code : codes) {
            UnicodeString ucode = UnicodeString::fromUTF8(code);
            UErrorCode unit_status = U_ZERO_ERROR;
            icu::CurrencyUnit unit(ucode.getTerminatedBuffer(), unit_status);
            must(unit_status, code);
            int32_t digits = ucurr_getDefaultFractionDigits(ucode.getTerminatedBuffer(), &unit_status);
            must(unit_status, code);
            icu::number::LocalizedNumberFormatter formatter = icu::number::NumberFormatter::withLocale(locale).unit(unit);
            std::string positive = amount("1234567", digits);
            std::string negative = amount("-1234", digits);
            std::string what = tag + " " + code;
            Written plus = written(formatter, positive, what);
            Written minus = written(formatter, negative, what);
            if (plus.symbol != minus.symbol || plus.has_symbol != minus.has_symbol) {
                std::cerr << what << ": the two amounts are written with different symbols\n";
                return 1;
            }
            std::string key = positive + "\t" + negative + "\t" + plus.shape + "\t" + minus.shape;
            if (!groups.count(key)) order.push_back(key);
            std::string entry = code;
            if (!plus.has_symbol) {
                entry += "=";
            } else if (plus.symbol != code) {
                entry += "=" + plus.symbol;
            }
            groups[key] += "\t" + entry;
        }
        std::string body;
        for (const std::string& key : order) body += key + groups[key] + "\n";
        auto earlier = first_with_body.find(body);
        if (earlier != first_with_body.end()) {
            std::cout << "locale " << tag << " = " << earlier->second << "\n";
        } else {
            first_with_body[body] = tag;
            std::cout << "locale " << tag << "\n" << body;
        }
    }
    return 0;
}
