# Translating

The source text is British English (en-GB), written in the code. Every other language is one
gettext catalog, `translations/<code>/LC_MESSAGES/marquee-ui.po`, holding both the UI markup's
messages (`@tr(...)` in `crates/app/ui`) and the Rust code's (`tr!`, `tr_noop!`). Slint bundles the
catalogs into the exe; `crates/i18n` reads the same files for `tr!`. The template is
`translations/marquee-ui.pot`.

Languages: en-GB (source), en-US, de, es-ES, es, fr, it, nl, pl, pt-BR, ru, zh-Hans, zh-Hant, ja, ko.
Spanish is two catalogs: `es-ES` for Spain, and `es`, Latin American Spanish, for every other
Spanish locale (es-MX, es-AR, es-US, es-419...). A change to one is made to the other, in its own
words ("Añadir"/"Agregar", "en directo"/"en vivo", "No se ha podido"/"No se pudo").
No right-to-left language. Settings > Interface > Language picks one; the default follows the
system.

## Commands

    cargo xtask i18n            # extract the messages, bring every catalog up to the template
    cargo xtask i18n --check    # write nothing; fail on anything missing (part of `cargo xtask check`)

`--check` fails when the template or a catalog is behind the code, a message is untranslated or
fuzzy, or a translation's placeholders differ from its source's. Every catalog is complete.

A test launch in another language: `MP_LANG=fr` (any code above, or `pseudo` in builds with the
`bench` feature: every message lengthened and marked, to find text that does not fit or is not
translated).

## In the code

| What | How |
|---|---|
| UI markup | `@tr("Play")`, `@tr("Play {}", name)`, `@tr("{n} track" \| "{n} tracks" % count)` |
| Rust | `tr!("Play")`, `tr!("Play {}", name)`, `tr!("{n} track" \| "{n} tracks" % n)` |
| Same words, different meaning | a context: `tr!("key" => "Delete")` (in markup `@tr("key" => "Delete")`) |
| A literal kept as data, shown later | `tr_noop!("Bass boost")` where it is written, `marquee_i18n::tr_static(s)` (or `tr_str`) where it is shown |

- One whole sentence per message. Never build a sentence from translated pieces or pass English
  words into one ("could not be {}" with "saved"): write each sentence out.
- Counts use the plural form, never "1 file"/"{} files" as two messages: Polish and Russian
  have three forms, Chinese, Japanese and Korean one.
- `{}` are the arguments in order; a translation may reorder them as `{0}`, `{1}`. `{n}` is the
  count of a plural.
- Dates, months and week ranges are messages too (`crates/app/src/dates.rs`, context `date`,
  `week`, `month and year`): each language orders day, month and year its own way.
- Identifiers, commands, file names, HTTP headers and log lines are not messages.

## Words

Short labels, no explanatory sentences: a translation is no longer than it has to be. Brand and
service names (Marquee Player, Last.fm, ListenBrainz, Plex, Navidrome, Subsonic, ReplayGain,
MusicBrainz) stay as they are. Each catalog uses its platform's usual terms for a music player
(the queue, a playlist, the equalizer, Settings) and the same word for the same thing throughout.

## A new language

1. A line in `LANGUAGES` (`crates/i18n/src/lib.rs`): code, its name in itself, the system
   languages it stands for, its number separators.
2. `translations/<code>/LC_MESSAGES/marquee-ui.po` with the header's `Language` and
   `Plural-Forms`; `cargo xtask i18n` fills in the messages.
3. Translate them all; `cargo xtask i18n --check` passes.
4. Check the text fits: the sidebar, buttons, the player bar and Settings, at the smallest
   window size.
