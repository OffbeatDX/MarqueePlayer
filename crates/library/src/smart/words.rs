//! A rule set in plain words, for the Playlists page and the playlist's own page:
//! "Genre is Jazz · 50 tracks, most played". In the language in use (`tr!`).

use marquee_i18n::tr;

use super::{Cond, Field, Group, Kind, Limiting, Node, Op, Smart, Sort, SortKey, Unit, Value};

fn num(v: f64) -> String {
    if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") }
}

/// A length in seconds as the app shows lengths ("3:30", "1:02:03").
pub fn length(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// A field's number as the editor shows it: lengths "3:30", sample rates in kHz.
pub fn shown_number(field: Field, v: f64) -> String {
    match field {
        Field::Duration => length(v),
        Field::SampleRate => crate::audio::khz(v as u32),
        _ => num(v),
    }
}

fn unit_suffix(field: Field) -> &'static str {
    match field {
        Field::Bitrate => " kbps",
        Field::SampleRate => " kHz",
        Field::BitDepth => "-bit",
        _ => "",
    }
}

/// A field's name inside a sentence: lower case, except in German, which writes its nouns
/// with a capital wherever they are.
fn lower(s: &str) -> String {
    if marquee_i18n::current().code == "de" { s.to_owned() } else { s.to_lowercase() }
}

/// "in the last day", "in the last 30 days": the whole phrase, so that each language can
/// decline it as it needs to.
fn in_last(n: u32, unit: Unit) -> String {
    match (unit, n) {
        (Unit::Days, 1) => tr!("in the last day"),
        (Unit::Weeks, 1) => tr!("in the last week"),
        (Unit::Months, 1) => tr!("in the last month"),
        (Unit::Years, 1) => tr!("in the last year"),
        (Unit::Days, _) => tr!("in the last {n} day" | "in the last {n} days" % n),
        (Unit::Weeks, _) => tr!("in the last {n} week" | "in the last {n} weeks" % n),
        (Unit::Months, _) => tr!("in the last {n} month" | "in the last {n} months" % n),
        (Unit::Years, _) => tr!("in the last {n} year" | "in the last {n} years" % n),
    }
}

/// One condition in a few words. `playlist` names a playlist by id.
pub fn cond_words(c: &Cond, playlist: &dyn Fn(i64) -> Option<String>) -> String {
    let field = c.field.label();
    let v = |x: f64| format!("{}{}", shown_number(c.field, x), unit_suffix(c.field));
    match (c.field, c.op, &c.value) {
        (Field::Favourite, Op::Yes, _) => tr!("favourite"),
        (Field::Favourite, Op::No, _) => tr!("not a favourite"),
        (Field::AlbumFavourite, Op::Yes, _) => tr!("on a favourite album"),
        (Field::AlbumFavourite, Op::No, _) => tr!("not on a favourite album"),
        (Field::Played, Op::Yes, _) => tr!("played"),
        (Field::Played, Op::No, _) => tr!("never played"),
        (Field::Lossless, Op::Yes, _) => tr!("lossless"),
        (Field::Lossless, Op::No, _) => tr!("lossy"),
        (Field::Remote, Op::Yes, _) => tr!("from the server"),
        (Field::Remote, Op::No, _) => tr!("with a file here"),
        (Field::Plays, Op::Is, Value::Num(n)) if *n == 0.0 => tr!("never played"),
        (Field::Plays, Op::AtLeast, Value::Num(n)) => tr!("{}+ plays", num(*n)),
        (Field::Plays, Op::AtMost, Value::Num(n)) => tr!("{} plays or fewer", num(*n)),
        (Field::Plays, Op::Is, Value::Num(n)) => tr!("{n} play" | "{n} plays" % (*n as i64)),
        (Field::PlaysIn, op, value) => {
            let (n, unit) = c.within.unwrap_or((30, Unit::Days));
            let count = match (op, value) {
                (Op::AtLeast, Value::Num(x)) => tr!("{}+ plays", num(*x)),
                (Op::AtMost, Value::Num(x)) => tr!("{} plays or fewer", num(*x)),
                (Op::Is, Value::Num(x)) => tr!("{n} play" | "{n} plays" % (*x as i64)),
                (Op::IsNot, Value::Num(x)) => tr!("not {} plays", num(*x)),
                (Op::Between, Value::Range(a, b)) => tr!("{}\u{2013}{} plays", num(*a), num(*b)),
                _ => tr!("plays"),
            };
            tr!("what, then in the last …" => "{} {}", count, in_last(n, unit))
        }
        (Field::Year, Op::Is, Value::Num(n)) => tr!("year" => "from {}", num(*n)),
        (Field::Year, Op::AtLeast, Value::Num(n)) => tr!("from {} on", num(*n)),
        (Field::Year, Op::AtMost, Value::Num(n)) => tr!("from {} or before", num(*n)),
        (Field::Year, Op::Between, Value::Range(a, b)) => tr!("from {}\u{2013}{}", num(*a), num(*b)),
        (Field::Year, Op::IsNot, Value::Num(n)) => tr!("not from {}", num(*n)),
        (Field::Playlist, op, Value::Id(id)) => {
            let name = playlist(*id).unwrap_or_else(|| tr!("a missing playlist"));
            if op == Op::In { tr!("in \u{201c}{}\u{201d}", name) } else { tr!("not in \u{201c}{}\u{201d}", name) }
        }
        (_, Op::InLast, Value::Ago(n, unit)) => tr!("what, then in the last …" => "{} {}", lower(field), in_last(*n, *unit)),
        (Field::LastPlayed, Op::NotInLast, Value::Ago(n, unit)) => tr!("not played {}", in_last(*n, *unit)),
        (_, Op::NotInLast, Value::Ago(n, unit)) => tr!("what, then in the last …" => "{} not {}", lower(field), in_last(*n, *unit)),
        (_, Op::Before, Value::Date(d)) => tr!("{} before {}", lower(field), d.iso()),
        (_, Op::After, Value::Date(d)) => tr!("{} after {}", lower(field), d.iso()),
        (_, Op::Between, Value::Dates(a, b)) => format!("{} {}\u{2013}{}", lower(field), a.iso(), b.iso()),
        (_, op, Value::Text(t)) => {
            // A value picked from the library reads as a name; typed text is quoted.
            let quoted = !(c.field.kind() == Kind::Choice && matches!(op, Op::Is | Op::IsNot));
            compared(field, op, t.trim(), quoted)
        }
        (_, op, Value::Num(n)) => compared(&lower(field), op, &v(*n), false),
        (_, Op::Between, Value::Range(a, b)) => format!("{} {}\u{2013}{}", lower(field), v(*a), v(*b)),
        _ => lower(field),
    }
}

/// A field compared with a value ("Genre is Jazz", "Title contains “love”", "bitrate is at
/// least 320 kbps"): one message for each condition, so that each language puts the field,
/// the condition and the value in its own order.
fn compared(field: &str, op: Op, value: &str, quoted: bool) -> String {
    match (op, quoted) {
        (Op::Is, false) => tr!("rule" => "{0} is {1}", field, value),
        (Op::Is, true) => tr!("rule" => "{0} is \u{201c}{1}\u{201d}", field, value),
        (Op::IsNot, false) => tr!("rule" => "{0} is not {1}", field, value),
        (Op::IsNot, true) => tr!("rule" => "{0} is not \u{201c}{1}\u{201d}", field, value),
        (Op::Contains, _) => tr!("rule" => "{0} contains \u{201c}{1}\u{201d}", field, value),
        (Op::NotContains, _) => tr!("rule" => "{0} does not contain \u{201c}{1}\u{201d}", field, value),
        (Op::StartsWith, _) => tr!("rule" => "{0} starts with \u{201c}{1}\u{201d}", field, value),
        (Op::AtLeast, _) => tr!("rule" => "{0} is at least {1}", field, value),
        (Op::AtMost, _) => tr!("rule" => "{0} is at most {1}", field, value),
        _ if quoted => format!("{field} {} \u{201c}{value}\u{201d}", op.label()),
        _ => format!("{field} {} {value}", op.label()),
    }
}

/// How an order reads after a limit or alone: "most played", "random", "by title".
pub fn sort_words(s: &Sort) -> String {
    match (s.key, s.desc) {
        (SortKey::Random, _) => tr!("random"),
        (SortKey::Plays, true) => tr!("most played"),
        (SortKey::Plays, false) => tr!("least played"),
        (SortKey::PlaysIn(n, unit), true) => tr!("most played {}", in_last(n, unit)),
        (SortKey::PlaysIn(n, unit), false) => tr!("least played {}", in_last(n, unit)),
        (SortKey::Added, true) => tr!("most recently added"),
        (SortKey::Added, false) => tr!("first added"),
        (SortKey::LastPlayed, true) => tr!("most recently played"),
        (SortKey::LastPlayed, false) => tr!("least recently played"),
        (SortKey::Year, true) => tr!("newest"),
        (SortKey::Year, false) => tr!("oldest"),
        (SortKey::Duration, true) => tr!("longest"),
        (SortKey::Duration, false) => tr!("shortest"),
        (k, true) => tr!("by {}, Z to A", lower(k.label())),
        (k, false) => tr!("by {}", lower(k.label())),
    }
}

fn group_words(g: &Group, playlist: &dyn Fn(i64) -> Option<String>, top: bool) -> String {
    let parts: Vec<String> = g
        .nodes
        .iter()
        .map(|n| match n {
            Node::Cond(c) => cond_words(c, playlist),
            // A group of one rule reads as that rule; of several, in brackets.
            Node::Group(inner) if inner.nodes.len() == 1 => group_words(inner, playlist, false),
            Node::Group(inner) => format!("({})", group_words(inner, playlist, false)),
            Node::Unknown { .. } => tr!("a rule from a newer version"),
        })
        .collect();
    match (g.all, top, parts.len()) {
        (_, _, 0) => String::new(),
        (true, true, _) => parts.join(" \u{b7} "),
        (true, false, _) => parts.join(&format!(" {} ", tr!("and"))),
        (false, _, 1) => parts[0].clone(),
        (false, true, _) => tr!("any of: {}", parts.join(", ")),
        (false, false, _) => parts.join(&format!(" {} ", tr!("or"))),
    }
}

/// The whole rule set in a line: its conditions joined by " · " ("any of: …" for any), then
/// its limit with what selects it, or its order when that says something ("random").
pub fn summary(smart: &Smart, playlist: &dyn Fn(i64) -> Option<String>) -> String {
    let mut parts = Vec::new();
    let rules = group_words(&smart.root, playlist, true);
    parts.push(if rules.is_empty() { tr!("Every track") } else { capitalise(&rules) });
    match &smart.limit {
        Some(Limiting::Known(l)) => {
            parts.push(format!("{} {}, {}", marquee_i18n::int(l.n), l.unit.words(l.n), sort_words(&l.by)));
        }
        Some(Limiting::Unknown(_)) => parts.push(tr!("a limit from a newer version")),
        None => {
            let s = smart.order();
            if s.key == SortKey::Random {
                parts.push(tr!("random order"));
            }
        }
    }
    parts.join(" \u{b7} ")
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
