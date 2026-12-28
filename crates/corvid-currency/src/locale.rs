//! `Locale`: a BCP 47 locale CLDR says how to write money in.

use crate::error::CurrencyError;
use crate::table::{Section, System, ROOT, TABLE};
use std::fmt;

/// A locale such as `de-DE` or `fr-CH`. Its language must have CLDR data,
/// so an unknown language is never written as CLDR's root locale writes.
///
/// A tag is looked up as CLDR says: with the script its language is
/// usually written in (`zh-TW` is `zh-Hant-TW`), then by region, then by
/// language and script alone (`de-US` is written as German). A language in
/// a script CLDR has no data for is written as the root locale is, which is
/// what CLDR gives it (`az-Arab`). `-u-nu-` chooses the digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale {
    locale: icu_locale_core::Locale,
    /// The locale of the table this one is written as.
    written_as: usize,
    /// Which of its sections: the marks and patterns of one numbering system.
    section: usize,
    /// The numbering system whose digits are written.
    digits: &'static str,
}

impl Locale {
    pub fn parse(tag: &str) -> Result<Locale, CurrencyError> {
        let unknown = |reason: String| CurrencyError::UnknownLocale { tag: tag.to_string(), reason };
        let locale: icu_locale_core::Locale = tag
            .parse()
            .map_err(|_| unknown("it is not a well-formed BCP 47 tag such as en-US".into()))?;
        let table = &*TABLE;
        let language = locale.id.language.as_str();
        let region = locale.id.region.map(|region| region.as_str().to_string());
        let Some(usual_script) = table.script(language, region.as_deref()) else {
            return Err(unknown("CLDR has no data for its language".into()));
        };
        let script = locale.id.script.map_or(usual_script.to_string(), |script| script.as_str().to_string());
        let variants: Vec<String> = locale.id.variants.iter().map(|variant| format!("-{}", variant.as_str())).collect();
        let variants = variants.concat();

        // The most exact name first. A variant CLDR has no data for names nothing, and is passed over.
        let mut keys = Vec::new();
        if let Some(region) = &region {
            keys.push(format!("{language}-{script}-{region}{variants}"));
        }
        keys.push(format!("{language}-{script}{variants}"));
        if let Some(region) = &region {
            keys.push(format!("{language}-{script}-{region}"));
        }
        keys.push(format!("{language}-{script}"));
        // CLDR has the language and not in this script: its parent is the root.
        keys.push(ROOT.to_string());
        let written_as = keys.iter().find_map(|key| table.locale(key)).expect("the table has the root locale");

        let sections = table.sections(written_as);
        let (section, digits) = match locale.extensions.unicode.keywords.iter().find(|(key, _)| key.as_str() == "nu").map(|(_, asked)| asked) {
            None => (0, sections[0].system),
            Some(asked) => {
                let asked = asked.to_string();
                let Some((name, system)) = table.system(&asked) else {
                    return Err(unknown(format!("`{asked}` is not a numbering system Corvid writes money in")));
                };
                let section = match sections.iter().position(|section| section.system == name) {
                    Some(own) => own,
                    None if system.own_marks => {
                        return Err(unknown(format!("Corvid does not have the marks CLDR writes the numbering system `{asked}` with in this locale yet")));
                    }
                    // Every other system is written with the locale's Latin marks and its own digits.
                    None => sections.iter().position(|section| section.system == "latn").unwrap_or(0),
                };
                (section, name)
            }
        };
        Ok(Locale { locale, written_as, section, digits })
    }

    /// Corvid's `text.parse_locale()`: trims whitespace and on failure
    /// says why the tag is refused. Both tiers call this, so they
    /// return the same `Err`.
    pub fn parse_user_text(text: &str) -> Result<Locale, String> {
        Locale::parse(text.trim()).map_err(|error| error.to_string())
    }

    /// The marks and patterns this locale writes money with.
    pub(crate) fn section(&self) -> &'static Section {
        &TABLE.sections(self.written_as)[self.section]
    }

    /// The digits this locale writes.
    pub(crate) fn digits(&self) -> &'static System {
        TABLE.system(self.digits).expect("a parsed locale names a numbering system of the table").1
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.locale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_with_cldr_languages_parse() {
        for tag in ["en-US", "de-DE", "de-LU", "fr-CH", "sw-KE", "yo-NG", "zh-Hant-TW", "ar-EG", "ja", "nb", "nb-NO", "kl", "az-Arab", "en-US-u-nu-thai"] {
            assert!(Locale::parse(tag).is_ok(), "{tag}");
        }
        assert_eq!(Locale::parse("en-us").unwrap().to_string(), "en-US", "tags are canonicalized");
    }

    #[test]
    fn a_tag_names_the_locale_cldr_gives_it() {
        let same = |tag: &str, other: &str| {
            let (tag, other) = (Locale::parse(tag).unwrap(), Locale::parse(other).unwrap());
            (tag.written_as, tag.section, tag.digits) == (other.written_as, other.section, other.digits)
        };
        assert!(same("en", "en-US") && same("en-Latn-US", "en-US"), "a language is its usual script and region");
        assert!(same("zh-TW", "zh-Hant-TW") && same("zh-CN", "zh-Hans-CN") && same("zh", "zh-CN"), "a region chooses the script");
        assert!(!same("zh-TW", "zh-CN"));
        assert!(same("de-US", "de"), "a region CLDR has no German for is written as German");
        assert!(same("es-JP", "es-419"), "CLDR names the parent of Spanish in Japan");
        assert!(same("de-1996", "de"), "a variant CLDR has no data for changes nothing");
        assert!(!same("ar", "ar-EG"), "Arabic alone is not Egypt's");
        assert_eq!(Locale::parse("az-Arab").unwrap().written_as, TABLE.locale(ROOT).unwrap(), "a script CLDR has no data for is the root's");
    }

    #[test]
    fn unknown_languages_and_malformed_tags_are_refused() {
        let reason = |tag: &str| match Locale::parse(tag) {
            Err(CurrencyError::UnknownLocale { reason, .. }) => reason,
            other => panic!("{tag}: {other:?}"),
        };
        assert_eq!(reason("tlh"), "CLDR has no data for its language");
        assert_eq!(reason("und"), "CLDR has no data for its language");
        assert_eq!(reason("en_US!"), "it is not a well-formed BCP 47 tag such as en-US");
        assert_eq!(reason("en-u-nu-roman"), "`roman` is not a numbering system Corvid writes money in");
        assert_eq!(reason("en-u-nu-arab"), "Corvid does not have the marks CLDR writes the numbering system `arab` with in this locale yet");
    }
}
