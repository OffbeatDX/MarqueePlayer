//! Han characters (Chinese, Japanese kanji, Korean hanja) in the window's text and in the
//! library's: always drawn, and in the regional forms of the interface's language.
//!
//! Slint lays text out with parley and fontique and never tells them the text's language.
//! Every text's font list is the theme's family, then the generic `system-ui` and `sans-serif`;
//! a character none of them has comes from the fallback fontique keeps for its script, with no
//! locale. Both are the system's:
//!
//! - On Windows the generic lists are Segoe UI and Arial, and Han's fallback is one family,
//!   DirectWrite's answer for no locale (Yu Gothic UI), which lacks simplified forms (页 专 辑)
//!   and Chinese-only characters (查). Nothing came after it: a box.
//! - On Linux the generic lists are fontconfig's sorted list (DejaVu Sans, ..., Noto Sans CJK JP),
//!   ordered by the process's locale, so Han came from the generic lists before any fallback:
//!   under English or C, Japanese forms for a Chinese interface.
//! - On macOS the generic lists (Helvetica, the system font) have no Han, and Han's fallback is
//!   Core Text's answer for no locale: with Japanese among the Mac's languages Hiragino Kaku
//!   Gothic, Japanese forms, and a box for the simplified characters it lacks (设 这 页).
//!
//! So for every language, Han's fallback becomes a chain: each region's fonts (this system's
//! names, `platform::system::han_fonts`, then, except on macOS, the system's own answer for
//! that region's locale), the interface language's region first, the others after (the system's
//! preferred languages' first), then the rarer fonts (`HAN_RARE`) and the system's own answer.
//! In a language without Han, the system's own answer leads as before, and the chain only adds
//! what it lacks. For a Chinese, Japanese or Korean interface, the language's family also goes
//! into each generic list that has a Han font, just before it (Linux), and leads kana's fallback
//! for Japanese and Hangul's for Korean, so a line keeps one font's metrics. Another language
//! puts the system's lists back. Text the theme's font has (Latin and the rest) is untouched: it
//! comes first, and a generic list without Han (Windows, macOS) is never changed.

use std::cell::{OnceCell, RefCell};

use slint::ComponentHandle;
use slint::fontique_012::fontique::{
    Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Language, QueryFamily, QueryStatus, Script, SourceCache,
};

use crate::{AppWindow, Theme};

const HANI: Script = Script::from_bytes(*b"Hani");
const HIRA: Script = Script::from_bytes(*b"Hira");
const KANA: Script = Script::from_bytes(*b"Kana");
const HANG: Script = Script::from_bytes(*b"Hang");

/// The generic families Slint ends every font list with (`sharedfontique::FALLBACK_FAMILIES`).
const GENERICS: [GenericFamily; 2] = [GenericFamily::SystemUi, GenericFamily::SansSerif];

/// A character every Han font has, to tell one.
const HAN_SAMPLE: char = '今';

/// The regional forms of Han characters a language asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Han {
    Simplified,
    Traditional,
    Japanese,
    Korean,
}

impl Han {
    /// After the leading forms, the others in this order: the widest fonts first.
    const ALL: [Han; 4] = [Han::Simplified, Han::Traditional, Han::Japanese, Han::Korean];

    /// The forms a language tag asks for ("zh-Hans", "zh-TW", "ja-JP", "ko"), `None` for a
    /// language without Han.
    pub fn of(tag: &str) -> Option<Han> {
        let tag = tag.to_ascii_lowercase().replace('_', "-");
        let mut parts = tag.split('-');
        match parts.next()? {
            "ja" => Some(Han::Japanese),
            "ko" => Some(Han::Korean),
            "zh" | "yue" => Some(if parts.any(|p| matches!(p, "hant" | "tw" | "hk" | "mo")) { Han::Traditional } else { Han::Simplified }),
            _ => None,
        }
    }

    /// The locale the system is asked for these forms in: for Traditional, Hong Kong's and
    /// Macao's where the system's first language says so, Taiwan's otherwise.
    fn locale<S: AsRef<str>>(self, system: &[S]) -> &'static str {
        match self {
            Han::Simplified => "zh-CN",
            Han::Japanese => "ja",
            Han::Korean => "ko",
            Han::Traditional => {
                let first = system.first().map(|s| s.as_ref().to_ascii_lowercase().replace('_', "-")).unwrap_or_default();
                if first.starts_with("zh") && first.split('-').any(|p| p == "hk" || p == "mo") { "zh-HK" } else { "zh-TW" }
            }
        }
    }
}

/// The order Han's fallback takes the regions in, for an interface in `language` on a system
/// whose preferred languages are `system` (most preferred first): the language's, else the
/// first of the system's with Han, then the others.
pub fn order<S: AsRef<str>>(language: &str, system: &[S]) -> [Han; 4] {
    let first = Han::of(language).or_else(|| system.iter().find_map(|s| Han::of(s.as_ref()))).unwrap_or(Han::Simplified);
    let mut out = [first; 4];
    for (slot, h) in out[1..].iter_mut().zip(Han::ALL.into_iter().filter(|h| *h != first)) {
        *slot = h;
    }
    out
}

/// The system's own generic lists and script fallbacks, kept before the first change.
#[derive(Clone)]
pub struct Original {
    generics: Vec<(GenericFamily, Vec<FamilyId>)>,
    fallbacks: Vec<(Script, Vec<FamilyId>)>,
}

impl Original {
    pub fn read(collection: &mut Collection) -> Self {
        Original {
            generics: GENERICS.iter().map(|&g| (g, collection.generic_families(g).collect())).collect(),
            fallbacks: [HANI, HIRA, KANA, HANG].iter().map(|&s| (s, collection.fallback_families(FallbackKey::new(s, None)).collect())).collect(),
        }
    }

    /// The system's list for a generic family.
    #[cfg(test)]
    pub fn generics_of(&self, generic: GenericFamily) -> &[FamilyId] {
        self.generics.iter().find(|(g, _)| *g == generic).map_or(&[], |(_, ids)| ids)
    }

    fn fallback(&self, script: Script) -> &[FamilyId] {
        self.fallbacks.iter().find(|(s, _)| *s == script).map_or(&[], |(_, ids)| ids)
    }
}

/// The family the system gives Han in each region's locale, by name. Asked of a collection of
/// its own: fontique keeps one answer for no locale and zh-CN alike (zh-CN is Han's default
/// locale), so the shared collection's could be either; Simplified is asked first.
///
/// Not on macOS: there fontique's answer for zh-CN can still be the one for no locale (Japanese
/// forms), PingFang is never one (fontique cannot load it), and in its place fontique gives
/// Heiti SC for Traditional too. The fonts `platform::system::han_fonts` names are the list.
pub fn system_answers<S: AsRef<str>>(system: &[S]) -> Vec<(Han, String)> {
    if cfg!(target_os = "macos") {
        return Vec::new();
    }
    let mut probe = Collection::new(CollectionOptions { shared: false, system_fonts: true });
    Han::ALL
        .iter()
        .filter_map(|&h| {
            let language = Language::parse(h.locale(system)).ok()?;
            let id = probe.fallback_families(FallbackKey::new(HANI, Some(&language))).next()?;
            Some((h, probe.family_name(id)?.to_owned()))
        })
        .collect()
}

/// What `apply` sets.
pub struct Plan {
    /// Han's fallback (no locale).
    pub hani: Vec<FamilyId>,
    /// Kana's and Hangul's.
    pub fallbacks: Vec<(Script, Vec<FamilyId>)>,
    pub generics: Vec<(GenericFamily, Vec<FamilyId>)>,
    /// The interface language's own family, if it has Han.
    pub lead: Option<FamilyId>,
}

/// The fonts for Han text in an interface in `language`.
pub fn plan<S: AsRef<str>>(collection: &mut Collection, original: &Original, answers: &[(Han, String)], language: &str, system: &[S]) -> Plan {
    let mut sources = SourceCache::default();
    // A region's fonts, those that have Han: without any CJK font, fontconfig's answer for the
    // region's locale is a Latin family (DejaVu Sans), which would lead the language for nothing.
    let region = |collection: &mut Collection, sources: &mut SourceCache, h: Han| -> Vec<FamilyId> {
        let names = crate::platform::system::han_fonts(h).iter().copied().chain(answers.iter().filter(|(a, _)| *a == h).map(|(_, n)| n.as_str()));
        let mut ids = Vec::new();
        for id in names.filter_map(|n| collection.family_id(n)).collect::<Vec<_>>() {
            if has(collection, sources, id, HAN_SAMPLE) {
                push_new(&mut ids, id);
            }
        }
        ids
    };
    let lead_forms = Han::of(language);
    let system_han = original.fallback(HANI);
    let mut hani = Vec::new();
    if lead_forms.is_none() {
        system_han.iter().for_each(|&id| push_new(&mut hani, id));
    }
    for h in order(language, system) {
        region(collection, &mut sources, h).into_iter().for_each(|id| push_new(&mut hani, id));
    }
    let rare: Vec<FamilyId> = crate::platform::system::HAN_RARE.iter().filter_map(|n| collection.family_id(n)).collect();
    rare.into_iter().chain(system_han.iter().copied()).for_each(|id| push_new(&mut hani, id));

    let lead = lead_forms.and_then(|h| region(collection, &mut sources, h).first().copied());
    let fallbacks = [HIRA, KANA, HANG]
        .iter()
        .map(|&script| {
            let follows = match lead_forms {
                Some(Han::Japanese) => script == HIRA || script == KANA,
                Some(Han::Korean) => script == HANG,
                _ => false,
            };
            let mut ids = Vec::new();
            lead.filter(|_| follows).into_iter().chain(original.fallback(script).iter().copied()).for_each(|id| push_new(&mut ids, id));
            (script, ids)
        })
        .collect();
    let generics = original
        .generics
        .iter()
        .map(|(g, list)| {
            let han_at = lead.and_then(|_| list.iter().copied().find(|&id| has(collection, &mut sources, id, HAN_SAMPLE)));
            (*g, match (lead, han_at) {
                (Some(target), Some(before)) => reorder(list, target, Some(before)),
                _ => list.clone(),
            })
        })
        .collect();
    Plan { hani, fallbacks, generics, lead }
}

fn push_new(ids: &mut Vec<FamilyId>, id: FamilyId) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

/// Does `family`'s regular face have `ch`?
pub fn has(collection: &mut Collection, sources: &mut SourceCache, family: FamilyId, ch: char) -> bool {
    let mut query = collection.query(sources);
    query.set_families([QueryFamily::Id(family)]);
    let mut found = false;
    query.matches_with(|font| {
        found = font.charmap().and_then(|m| m.map(ch)).is_some_and(|g| g != 0);
        QueryStatus::Stop
    });
    found
}

/// `list` with `target` just before `before` (where Han comes from otherwise), else where it
/// already is, else second (after the primary family, which keeps the other scripts).
fn reorder<T: Copy + PartialEq>(list: &[T], target: T, before: Option<T>) -> Vec<T> {
    let anchor = before.filter(|b| list.contains(b)).or_else(|| list.iter().copied().find(|&f| f == target));
    let mut out = Vec::with_capacity(list.len() + 1);
    for &f in list {
        if Some(f) == anchor {
            out.push(target);
        }
        if f != target {
            out.push(f);
        }
    }
    if !out.contains(&target) {
        out.insert(out.len().min(1), target);
    }
    out
}

thread_local! {
    static ORIGINAL: OnceCell<Original> = const { OnceCell::new() };
    /// The language the fonts were last set for, so a change of setting to the same language
    /// leaves the text alone.
    static APPLIED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Han text in the fonts for the interface's language (`language`, a `marquee_i18n` code; the
/// system's preferred languages in `system`): at start, and when Settings changes the language,
/// where it applies at once. On the UI thread, once Slint's platform exists.
pub fn apply<S: AsRef<str>>(app: &AppWindow, language: &str, system: &[S]) {
    if APPLIED.with(|a| a.borrow().as_deref() == Some(language)) {
        return;
    }
    // A clone of the collection Slint draws with: its lists are shared.
    let mut shared = slint::fontique_012::shared_collection();
    let original = ORIGINAL.with(|o| o.get_or_init(|| Original::read(&mut shared)).clone());
    let plan = plan(&mut shared, &original, &system_answers(system), language, system);
    if !plan.hani.is_empty() {
        shared.set_fallbacks(FallbackKey::new(HANI, None), plan.hani.iter().copied());
    }
    // (An empty list is left alone: setting it would stop the system being asked.)
    for (script, ids) in &plan.fallbacks {
        if !ids.is_empty() {
            shared.set_fallbacks(FallbackKey::new(*script, None), ids.iter().copied());
        }
    }
    for (generic, ids) in &plan.generics {
        shared.set_generic_families(*generic, ids.iter().copied());
    }
    let names: Vec<String> = plan.hani.iter().filter_map(|id| shared.family_name(*id).map(str::to_owned)).collect();
    let lead = plan.lead.and_then(|id| shared.family_name(id).map(str::to_owned)).unwrap_or_else(|| "the system's".to_owned());
    log::info!("Han characters for {language}: {lead} first; fallback {}", names.join(", "));
    APPLIED.with(|a| *a.borrow_mut() = Some(language.to_owned()));
    // Text already shaped keeps the fonts it was shaped with until a property it depends on
    // changes: the window's font family, here set to another value and back, so every text is
    // shaped again (none is drawn in between). Flip to a non-empty name when the theme uses the
    // empty default (non-KDE/GNOME Linux), so the property actually changes.
    let theme = app.global::<Theme>();
    let family = theme.get_font_family();
    let nudge: slint::SharedString = if family.is_empty() { "sans-serif".into() } else { slint::SharedString::new() };
    theme.set_font_family(nudge);
    theme.set_font_family(family);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_ask_for_their_forms() {
        assert_eq!(Han::of("zh-Hans"), Some(Han::Simplified));
        assert_eq!(Han::of("zh-CN"), Some(Han::Simplified));
        assert_eq!(Han::of("zh"), Some(Han::Simplified));
        assert_eq!(Han::of("zh-Hant"), Some(Han::Traditional));
        assert_eq!(Han::of("zh_TW"), Some(Han::Traditional));
        assert_eq!(Han::of("zh-Hant-HK"), Some(Han::Traditional));
        assert_eq!(Han::of("zh-HK"), Some(Han::Traditional));
        assert_eq!(Han::of("ja"), Some(Han::Japanese));
        assert_eq!(Han::of("ja-JP"), Some(Han::Japanese));
        assert_eq!(Han::of("ko-KR"), Some(Han::Korean));
        for other in ["en-GB", "en-US", "fr", "de", "es", "es-ES", "it", "pt-BR", "nl", "pl", "ru", "pseudo", ""] {
            assert_eq!(Han::of(other), None, "{other}");
        }
    }

    #[test]
    fn locales() {
        let none: [&str; 0] = [];
        assert_eq!(Han::Japanese.locale(&["en-GB"]), "ja");
        assert_eq!(Han::Korean.locale(&none), "ko");
        assert_eq!(Han::Simplified.locale(&["zh-HK"]), "zh-CN");
        assert_eq!(Han::Traditional.locale(&["en-US"]), "zh-TW");
        assert_eq!(Han::Traditional.locale(&["zh-HK"]), "zh-HK");
        assert_eq!(Han::Traditional.locale(&["zh-Hant-MO"]), "zh-HK");
        assert_eq!(Han::Traditional.locale(&none), "zh-TW");
    }

    #[test]
    fn the_interface_s_language_leads_then_the_system_s() {
        use Han::*;
        let none: [&str; 0] = [];
        assert_eq!(order("zh-Hans", &none), [Simplified, Traditional, Japanese, Korean]);
        assert_eq!(order("zh-Hant", &none), [Traditional, Simplified, Japanese, Korean]);
        assert_eq!(order("ja", &none), [Japanese, Simplified, Traditional, Korean]);
        assert_eq!(order("ko", &["zh-CN"]), [Korean, Simplified, Traditional, Japanese]);
        assert_eq!(order("en-GB", &["en-GB", "zh-TW", "ja"]), [Traditional, Simplified, Japanese, Korean]);
        assert_eq!(order("fr", &["fr-FR", "en-US"]), [Simplified, Traditional, Japanese, Korean]);
    }

    /// On this system's own fonts: a language without Han changes no generic list (the theme's
    /// font and the system's lists keep Latin text as it was) and leads no fallback.
    #[test]
    fn a_language_without_han_keeps_the_system_s_lists() {
        let mut c = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        let original = Original::read(&mut c);
        let system = ["en-GB"];
        let answers = system_answers(&system);
        for language in ["en-GB", "fr", "ru", "pl"] {
            let p = plan(&mut c, &original, &answers, language, &system);
            assert!(p.lead.is_none(), "{language}");
            for (g, ids) in &p.generics {
                assert_eq!(original.generics_of(*g), ids.as_slice(), "{language}: {g:?}");
            }
            for (script, ids) in &p.fallbacks {
                assert_eq!(original.fallback(*script), ids.as_slice(), "{language}");
            }
            // The system's own Han font, if it has one, still comes first.
            assert_eq!(original.fallback(HANI).first(), p.hani.first(), "{language}");
        }
    }

    #[test]
    fn reordered() {
        // DejaVu Sans 1, Mono 2, Serif 3, CJK JP 4; SC 5.
        let list = [1, 2, 3, 4];
        assert_eq!(reorder(&list, 5, Some(4)), [1, 2, 3, 5, 4]);
        // Already the one Han comes from: unchanged.
        assert_eq!(reorder(&list, 4, Some(4)), [1, 2, 3, 4]);
        // In the list, but after the one Han comes from: moved before it.
        assert_eq!(reorder(&[1, 4, 2, 5], 5, Some(4)), [1, 5, 4, 2]);
        // Han from elsewhere (not in the list): second.
        assert_eq!(reorder(&list, 5, Some(9)), [1, 5, 2, 3, 4]);
        assert_eq!(reorder(&list, 5, None), [1, 5, 2, 3, 4]);
        assert_eq!(reorder(&[], 5, None), [5]);
    }
}
