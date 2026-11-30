//! The app's languages: which there are (`LANGUAGES`), which is in use, and the Rust side of
//! translating (`tr!`, numbers by language). docs/translating.md says how to add one.
//!
//! One catalog per language, `translations/<code>/LC_MESSAGES/marquee-ui.po`, holds every
//! message, the UI markup's and the Rust code's: Slint bundles it for the markup's `@tr(...)`
//! (crates/ui/build.rs), and this crate's build script makes a table of the Rust code's
//! messages from it (`tr!`). The source text is British English: English (UK) has no catalog.
//! Switching is live: `set` changes what `tr!` returns from then on, and the app tells Slint
//! (`slint::select_bundled_translation`) and redraws what Rust wrote (crates/app/src/language.rs).

use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod po;
pub mod pseudo;

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
}

/// One language the app can show.
#[derive(Debug, PartialEq, Eq)]
pub struct Language {
    /// Its catalog's folder (`translations/<code>`) and the name Slint selects it by; a
    /// BCP 47 tag. English (UK), the source, has none of its own ("en-GB" here).
    pub code: &'static str,
    /// Its name in itself, as Settings > Interface > Language lists it.
    pub name: &'static str,
    /// The system languages it stands for (BCP 47 tags or their beginnings: "fr" is fr-FR,
    /// fr-CA, ...). Language matching takes the longest that fits (`system_choice`).
    pub matches: &'static [&'static str],
    /// The decimal separator and the thousands separator of its numbers.
    pub decimal: char,
    pub group: char,
    /// Grouping starts at this many digits (Spain's Spanish writes 1000 but 10 000).
    pub group_from: usize,
}

const NARROW_NBSP: char = '\u{202f}';
const NBSP: char = '\u{a0}';

/// The languages, in the order Settings lists them (English first, then by their names:
/// Latin, Cyrillic, then Chinese, Japanese and Korean). Adding one is its catalog and a line
/// here.
pub const LANGUAGES: &[Language] = &[
    Language { code: "en-GB", name: "English (UK)", matches: &["en"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "en-US", name: "English (US)", matches: &["en-US"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "de", name: "Deutsch", matches: &["de"], decimal: ',', group: '.', group_from: 4 },
    Language { code: "es-ES", name: "Español (España)", matches: &["es-ES"], decimal: ',', group: '.', group_from: 5 },
    Language { code: "es", name: "Español (Latinoamérica)", matches: &["es"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "fr", name: "Français", matches: &["fr"], decimal: ',', group: NARROW_NBSP, group_from: 4 },
    Language { code: "it", name: "Italiano", matches: &["it"], decimal: ',', group: '.', group_from: 4 },
    Language { code: "nl", name: "Nederlands", matches: &["nl"], decimal: ',', group: '.', group_from: 4 },
    Language { code: "pl", name: "Polski", matches: &["pl"], decimal: ',', group: NBSP, group_from: 5 },
    Language { code: "pt-BR", name: "Português (Brasil)", matches: &["pt"], decimal: ',', group: '.', group_from: 4 },
    Language { code: "ru", name: "Русский", matches: &["ru"], decimal: ',', group: NBSP, group_from: 4 },
    Language { code: "zh-Hans", name: "简体中文", matches: &["zh-Hans", "zh-CN", "zh-SG", "zh-MY", "zh"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "zh-Hant", name: "繁體中文", matches: &["zh-Hant", "zh-TW", "zh-HK", "zh-MO"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "ja", name: "日本語", matches: &["ja"], decimal: '.', group: ',', group_from: 4 },
    Language { code: "ko", name: "한국어", matches: &["ko"], decimal: '.', group: ',', group_from: 4 },
];

/// The pseudo-locale (bench and debug builds): `pseudo::transform` of every message.
#[cfg(feature = "pseudo")]
pub const PSEUDO: Language = Language { code: "pseudo", name: "[Pseudo]", matches: &[], decimal: ',', group: NARROW_NBSP, group_from: 4 };

/// English (UK), the source text, and the language used when no other fits.
pub const SOURCE: &Language = &LANGUAGES[0];

/// The languages to offer: `LANGUAGES`, and the pseudo-locale where it is built in.
pub fn offered() -> impl Iterator<Item = &'static Language> {
    #[cfg(feature = "pseudo")]
    let pseudo = Some(&PSEUDO);
    #[cfg(not(feature = "pseudo"))]
    let pseudo: Option<&'static Language> = None;
    LANGUAGES.iter().chain(pseudo)
}

/// The language with this code, if there is one.
pub fn by_code(code: &str) -> Option<&'static Language> {
    offered().find(|l| l.code.eq_ignore_ascii_case(code))
}

/// Which `offered()` language is in use (`usize::MAX` for the pseudo-locale), and its
/// catalog (`catalog::CODES` index, `NONE` for the source).
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static CATALOG: AtomicUsize = AtomicUsize::new(NONE);
const NONE: usize = usize::MAX;
const PSEUDO_INDEX: usize = usize::MAX;

/// Shows `language` from now on (in `tr!` and the number formats). The caller tells Slint.
pub fn set(language: &'static Language) {
    let i = LANGUAGES.iter().position(|l| l.code == language.code).unwrap_or(PSEUDO_INDEX);
    CURRENT.store(i, Ordering::Relaxed);
    let cat = catalog::CODES.iter().position(|c| *c == language.code).unwrap_or(NONE);
    CATALOG.store(cat, Ordering::Relaxed);
}

/// The language in use.
pub fn current() -> &'static Language {
    match CURRENT.load(Ordering::Relaxed) {
        #[cfg(feature = "pseudo")]
        PSEUDO_INDEX => &PSEUDO,
        i => LANGUAGES.get(i).unwrap_or(SOURCE),
    }
}

fn pseudo_on() -> bool {
    cfg!(feature = "pseudo") && CURRENT.load(Ordering::Relaxed) == PSEUDO_INDEX
}

/// How much of a language's catalog is translated, 0 to 1 (the source: 1).
pub fn completeness(language: &Language) -> f32 {
    if language.code == SOURCE.code || language.code == "pseudo" {
        return 1.0;
    }
    catalog::CODES.iter().position(|c| *c == language.code).map_or(0.0, |i| f32::from(catalog::DONE[i]) / 1000.0)
}

/// What System picks from the system's preferred languages (most preferred first, BCP 47
/// or POSIX form: "fr-CA", "zh-Hans-CN", "pt_BR.UTF-8"): the first one a language stands for,
/// by its longest match ("en-US" is English (US), any other "en-..." English (UK); "es-ES" is
/// Spanish (Spain), any other "es-..." Latin American Spanish; any "pt-..." Portuguese (Brazil); "zh-CN", "zh-SG" and "zh-Hans" Simplified Chinese, "zh-TW",
/// "zh-HK", "zh-MO" and "zh-Hant" Traditional), else English (UK).
/// Only languages with most of their catalog translated (`READY`) are picked, so a system in
/// a language whose translation has only begun stays in English.
pub fn system_choice<S: AsRef<str>>(preferred: &[S]) -> &'static Language {
    for tag in preferred {
        let tag = normalize(tag.as_ref());
        if tag.is_empty() {
            continue;
        }
        let best = LANGUAGES
            .iter()
            .flat_map(|l| l.matches.iter().map(move |m| (l, *m)))
            .filter(|(_, m)| fits(&tag, m))
            .max_by_key(|(_, m)| m.len());
        if let Some((l, _)) = best
            && completeness(l) >= READY
        {
            return l;
        }
    }
    SOURCE
}

/// The share of its catalog a language needs translated for System to choose it.
pub const READY: f32 = 0.9;

/// "pt_BR.UTF-8@euro" to "pt-BR"; "C" and "POSIX" to nothing.
fn normalize(tag: &str) -> String {
    let tag = tag.split(['.', '@']).next().unwrap_or("").replace('_', "-");
    if tag.eq_ignore_ascii_case("c") || tag.eq_ignore_ascii_case("posix") { String::new() } else { tag }
}

/// `tag` is `pattern`, or begins with it and a hyphen, ignoring case; "zh-Hant-..." never
/// fits a bare "zh", and neither do the places that write Traditional Chinese.
fn fits(tag: &str, pattern: &str) -> bool {
    let (t, p) = (tag.to_ascii_lowercase(), pattern.to_ascii_lowercase());
    let fit = t == p || (t.starts_with(&p) && t.as_bytes().get(p.len()) == Some(&b'-'));
    if !fit {
        return false;
    }
    if p == "zh" {
        let rest: Vec<&str> = t.split('-').skip(1).collect();
        return !rest.iter().any(|s| matches!(*s, "hant" | "tw" | "hk" | "mo"));
    }
    true
}

// ---- Translating ---------------------------------------------------------------------------

/// A message's place in the table, found once per `tr!` (the table never changes).
#[doc(hidden)]
pub struct Key {
    context: &'static str,
    id: &'static str,
    plural: &'static str,
    index: OnceLock<usize>,
}

impl Key {
    pub const fn new(context: &'static str, id: &'static str, plural: &'static str) -> Self {
        Key { context, id, plural, index: OnceLock::new() }
    }

    fn index(&self) -> usize {
        *self.index.get_or_init(|| catalog::KEYS.binary_search(&(self.context, self.id, self.plural)).unwrap_or(NONE))
    }

    /// The translation in use, or the source; for a plural message, the form for `n`.
    fn text(&self, n: Option<i64>) -> &'static str {
        let cat = CATALOG.load(Ordering::Relaxed);
        let i = self.index();
        if cat != NONE
            && i != NONE
            && let Some(forms) = catalog::TEXTS[cat].get(i)
            && !forms.is_empty()
        {
            let form = n.map_or(0, |n| catalog::plural_form(cat, n));
            return forms.get(form).or(forms.first()).copied().unwrap_or(self.id);
        }
        match n {
            Some(1) | None => self.id,
            Some(_) if self.plural.is_empty() => self.id,
            Some(_) => self.plural,
        }
    }
}

#[doc(hidden)]
pub fn __tr(key: &'static Key, n: Option<i64>, args: &[&dyn Display]) -> String {
    let text = key.text(n);
    if pseudo_on() {
        return format(&pseudo::transform(text), args, n);
    }
    format(text, args, n)
}

/// The message with this source text (and no context) in the language in use: for text
/// marked with `tr_noop!` where it is written and translated where it is shown.
pub fn tr_str(id: &str) -> String {
    tr_ctx("", id)
}

/// `tr_str` with a context.
pub fn tr_ctx(context: &str, id: &str) -> String {
    let cat = CATALOG.load(Ordering::Relaxed);
    let mut text = id;
    if cat != NONE
        && let Ok(i) = catalog::KEYS.binary_search_by(|k| (k.0, k.1, k.2).cmp(&(context, id, "")))
        && let Some(t) = catalog::TEXTS[cat][i].first()
        && !t.is_empty()
    {
        text = t;
    }
    if pseudo_on() { pseudo::transform(text).replace("{{", "{").replace("}}", "}") } else { text.to_owned() }
}

/// `tr_str` for a table of `&'static str` (marked with `tr_noop!`): the catalog's text itself,
/// no placeholders filled. The pseudo-locale's text is made once per message and kept.
pub fn tr_static(id: &'static str) -> &'static str {
    if pseudo_on() {
        use std::collections::HashMap;
        use std::sync::Mutex;
        static MADE: OnceLock<Mutex<HashMap<&'static str, &'static str>>> = OnceLock::new();
        let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        return made.entry(id).or_insert_with(|| Box::leak(pseudo::transform(id).into_boxed_str()));
    }
    let cat = CATALOG.load(Ordering::Relaxed);
    if cat != NONE
        && let Ok(i) = catalog::KEYS.binary_search_by(|k| (k.0, k.1, k.2).cmp(&("", id, "")))
        && let Some(t) = catalog::TEXTS[cat][i].first()
        && !t.is_empty()
    {
        return t;
    }
    id
}

/// Translates a message: `tr!("Favourites")`, with arguments `tr!("{} of {}", a, b)`, a
/// context where one English word means two things `tr!("verb" => "Play")`, a counted one
/// `tr!("{n} play" | "{n} plays" % count)` (the count shown by language, `{n}`, picks the
/// plural form), and these together. The same syntax as Slint's `@tr`, and the same catalogs
/// (`cargo xtask i18n` extracts both). Returns a String.
#[macro_export]
macro_rules! tr {
    ($ctx:literal => $msg:literal | $pl:literal % $n:expr $(, $arg:expr)* $(,)?) => {{
        static KEY: $crate::Key = $crate::Key::new($ctx, $msg, $pl);
        $crate::__tr(&KEY, Some(($n) as i64), &[$(&$arg as &dyn ::core::fmt::Display),*])
    }};
    ($msg:literal | $pl:literal % $n:expr $(, $arg:expr)* $(,)?) => {{
        static KEY: $crate::Key = $crate::Key::new("", $msg, $pl);
        $crate::__tr(&KEY, Some(($n) as i64), &[$(&$arg as &dyn ::core::fmt::Display),*])
    }};
    ($ctx:literal => $msg:literal $(, $arg:expr)* $(,)?) => {{
        static KEY: $crate::Key = $crate::Key::new($ctx, $msg, "");
        $crate::__tr(&KEY, None, &[$(&$arg as &dyn ::core::fmt::Display),*])
    }};
    ($msg:literal $(, $arg:expr)* $(,)?) => {{
        static KEY: $crate::Key = $crate::Key::new("", $msg, "");
        $crate::__tr(&KEY, None, &[$(&$arg as &dyn ::core::fmt::Display),*])
    }};
}

/// Marks a message for the catalogs where it is written (a table of names, a constant), to
/// be translated where it is shown, with `tr_str`. Gives the text as it is.
#[macro_export]
macro_rules! tr_noop {
    ($msg:literal) => {
        $msg
    };
}

/// Fills a message's placeholders as Slint's `@tr` does: `{}` takes the next argument, `{1}`
/// the second, `{n}` the count (written by language, `int`); `{{` and `}}` are braces. A
/// placeholder with no argument is left as it is.
pub fn format(text: &str, args: &[&dyn Display], n: Option<i64>) -> String {
    use std::fmt::Write as _;
    if !text.contains(['{', '}']) {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut next = 0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    name.push(c);
                }
                let arg = if name.is_empty() {
                    next += 1;
                    args.get(next - 1)
                } else if name == "n" {
                    if let Some(n) = n {
                        out.push_str(&int(n));
                        continue;
                    }
                    None
                } else {
                    name.parse::<usize>().ok().and_then(|i| args.get(i))
                };
                match arg {
                    Some(a) => {
                        let _ = write!(out, "{a}");
                    }
                    None => {
                        out.push('{');
                        out.push_str(&name);
                        out.push('}');
                    }
                }
            }
            c => out.push(c),
        }
    }
    out
}

// ---- Numbers -------------------------------------------------------------------------------

/// A whole number in the language in use: "29,047", "29 047" (French), "29.047" (Spain's Spanish).
pub fn int(n: impl Into<i64>) -> String {
    let n: i64 = n.into();
    let l = current();
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    group_into(&mut out, &digits, l);
    out
}

/// `int` for counts held as usize or u64.
pub fn count(n: impl TryInto<i64>) -> String {
    int(n.try_into().unwrap_or(i64::MAX))
}

fn group_into(out: &mut String, digits: &str, l: &Language) {
    if digits.len() < l.group_from {
        out.push_str(digits);
        return;
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(l.group);
        }
        out.push(c);
    }
}

/// A number with `places` decimals in the language in use: "1.5", "1,5" (French).
pub fn dec(x: f64, places: usize) -> String {
    let s = format!("{:.*}", places, x.abs());
    let l = current();
    let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::with_capacity(s.len() + 4);
    // "-0.0" reads as "0.0".
    if x < 0.0 && s.bytes().any(|b| b.is_ascii_digit() && b != b'0') {
        out.push('-');
    }
    group_into(&mut out, whole, l);
    if !frac.is_empty() {
        out.push(l.decimal);
        out.push_str(frac);
    }
    out
}

/// `dec`, without a trailing ".0": "1.5", "2" (one decimal at most).
pub fn dec1(x: f64) -> String {
    let rounded = (x * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 { dec(rounded, 0) } else { dec(rounded, 1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests that change the language in use, one at a time.
    static LANGUAGE_IN_USE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn hold() -> std::sync::MutexGuard<'static, ()> {
        LANGUAGE_IN_USE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lang(code: &str) -> &'static Language {
        by_code(code).unwrap()
    }

    #[test]
    fn every_catalog_is_a_language_and_every_language_but_the_source_has_one() {
        for code in catalog::CODES {
            assert!(LANGUAGES.iter().any(|l| l.code == code), "translations/{code} has no line in LANGUAGES");
        }
        for l in &LANGUAGES[1..] {
            assert!(catalog::CODES.contains(&l.code), "{} has no catalog (translations/{}/LC_MESSAGES/marquee-ui.po)", l.name, l.code);
        }
        assert!(!catalog::CODES.contains(&SOURCE.code), "the source language has no catalog");
    }

    #[test]
    fn system_languages_find_their_match() {
        // Read as if every catalog were complete: which language fits which tag.
        let pick = |tags: &[&str]| -> &'static str {
            for tag in tags {
                let tag = normalize(tag);
                if let Some((l, _)) = LANGUAGES.iter().flat_map(|l| l.matches.iter().map(move |m| (l, *m))).filter(|(_, m)| fits(&tag, m)).max_by_key(|(_, m)| m.len()) {
                    return l.code;
                }
            }
            SOURCE.code
        };
        assert_eq!(pick(&["en-US"]), "en-US");
        assert_eq!(pick(&["en-GB"]), "en-GB");
        assert_eq!(pick(&["en-AU"]), "en-GB");
        assert_eq!(pick(&["en"]), "en-GB");
        assert_eq!(pick(&["en_US.UTF-8"]), "en-US");
        assert_eq!(pick(&["fr-CA"]), "fr");
        assert_eq!(pick(&["zh-CN"]), "zh-Hans");
        assert_eq!(pick(&["zh-SG"]), "zh-Hans");
        assert_eq!(pick(&["zh-Hans-HK"]), "zh-Hans");
        assert_eq!(pick(&["zh"]), "zh-Hans");
        assert_eq!(pick(&["zh-TW", "ja-JP"]), "zh-Hant");
        assert_eq!(pick(&["zh-Hant"]), "zh-Hant");
        assert_eq!(pick(&["zh-HK"]), "zh-Hant");
        assert_eq!(pick(&["zh-Hant-HK"]), "zh-Hant");
        assert_eq!(pick(&["zh_TW.UTF-8"]), "zh-Hant");
        assert_eq!(pick(&["es-ES"]), "es-ES");
        assert_eq!(pick(&["es_ES.UTF-8"]), "es-ES");
        assert_eq!(pick(&["es-MX"]), "es");
        assert_eq!(pick(&["es-419"]), "es");
        assert_eq!(pick(&["es-US"]), "es");
        assert_eq!(pick(&["es-AR"]), "es");
        assert_eq!(pick(&["es"]), "es");
        assert_eq!(pick(&["pt-PT"]), "pt-BR");
        assert_eq!(pick(&["pt-BR"]), "pt-BR");
        assert_eq!(pick(&["ru-RU"]), "ru");
        assert_eq!(pick(&["nl-BE"]), "nl");
        assert_eq!(pick(&["sv-SE", "ko-KR"]), "ko");
        assert_eq!(pick(&["sv-SE"]), "en-GB");
        assert_eq!(pick(&["C"]), "en-GB");
        // English is always ready: a system in English (US) gets it.
        assert_eq!(system_choice(&["en-US"]).code, if completeness(lang("en-US")) >= READY { "en-US" } else { "en-GB" });
        assert_eq!(system_choice::<&str>(&[]).code, "en-GB");
        // Both Spanish catalogs are whole: Spain's for Spain, Latin America's for the rest.
        for (tag, code) in [("es-ES", "es-ES"), ("es-MX", "es"), ("es-419", "es"), ("es-US", "es"), ("es", "es")] {
            assert_eq!(system_choice(&[tag]).code, code, "{tag}");
        }
    }

    #[test]
    fn numbers_follow_the_language() {
        let _held = hold();
        set(SOURCE);
        set(lang("en-GB"));
        assert_eq!(int(29047), "29,047");
        assert_eq!(int(-1234567), "-1,234,567");
        assert_eq!(int(999), "999");
        assert_eq!(dec(1234.5, 1), "1,234.5");
        assert_eq!(dec1(2.0), "2");
        assert_eq!(dec1(2.25), "2.3");
        set(lang("fr"));
        assert_eq!(int(29047), "29\u{202f}047");
        assert_eq!(dec(1.5, 1), "1,5");
        set(lang("es-ES"));
        assert_eq!(int(1000), "1000");
        assert_eq!(int(10000), "10.000");
        assert_eq!(dec(-0.04, 1), "0,0");
        // Latin America: es-419's numbers (Mexico's, the United States').
        set(lang("es"));
        assert_eq!(int(1000), "1,000");
        assert_eq!(dec(1234.5, 1), "1,234.5");
        set(SOURCE);
    }

    #[test]
    fn placeholders_are_filled() {
        let _held = hold();
        set(SOURCE);
        let a: &dyn Display = &"x";
        let b: &dyn Display = &2;
        assert_eq!(format("{} of {}", &[a, b], None), "x of 2");
        assert_eq!(format("{1} then {0}", &[a, b], None), "2 then x");
        assert_eq!(format("{n} plays by {}", &[a], Some(12345)), "12,345 plays by x");
        assert_eq!(format("{{literal}} {}", &[a], None), "{literal} x");
        assert_eq!(format("{} {}", &[a], None), "x {}");
    }

    #[test]
    fn the_source_is_shown_without_a_catalog() {
        let _held = hold();
        set(SOURCE);
        set(SOURCE);
        assert_eq!(tr!("A message no catalog has"), "A message no catalog has");
        assert_eq!(tr!("{n} thing" | "{n} things" % 1), "1 thing");
        assert_eq!(tr!("{n} thing" | "{n} things" % 3), "3 things");
        assert_eq!(tr!("ctx" => "{} and {}", 1, "b"), "1 and b");
    }

    #[test]
    fn the_pseudo_locale_keeps_placeholders() {
        let p = pseudo::transform("Play {} now, {n} times {{x}}");
        assert!(p.starts_with('[') && p.ends_with(']'));
        assert!(p.contains("{}") && p.contains("{n}") && p.contains("{{x}}"), "{p}");
        assert!(p.chars().count() as f32 >= "Play {} now, {n} times {{x}}".len() as f32 * 1.2);
        assert_eq!(po::placeholders(&p).unwrap(), po::placeholders("Play {} now, {n} times {{x}}").unwrap());
    }

    #[test]
    fn catalogs_read_back_as_written() {
        let c = po::Catalog {
            header: vec![("Language".into(), "fr".into()), ("Plural-Forms".into(), "nplurals=2; plural=(n > 1);".into())],
            entries: vec![
                po::Entry { id: "Play".into(), context: "verb".into(), text: vec!["Lire".into()], refs: vec!["a.slint".into(), "b.rs".into()], ..Default::default() },
                po::Entry { id: "{n} play".into(), plural: "{n} plays".into(), text: vec!["{n} écoute".into(), "{n} écoutes".into()], note: "A count".into(), ..Default::default() },
                po::Entry { id: "Line\n\"two\"\\".into(), text: vec![String::new()], fuzzy: true, ..Default::default() },
                po::Entry { id: "Gone".into(), text: vec!["Parti".into()], obsolete: true, ..Default::default() },
            ],
        };
        let back = po::parse(&po::write(&c)).unwrap();
        assert_eq!(back.header, c.header);
        assert_eq!(back.entries, c.entries);
        assert_eq!(back.plural_rule(), (2, "(n > 1)".to_owned()));
    }
}
