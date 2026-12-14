//! Search operators: the parser (quotes, ranges, comparisons, lengths, relative dates,
//! negation, OR, garbage, thousands of random strings), and the rules it makes, evaluated on
//! the smart playlists' fixture library against the in-memory reference and against answers
//! worked out by hand from the tracks.

use std::collections::HashSet;

use super::super::reference::Lib;
use super::super::tests::{ctx, fixture};
use super::*;
use crate::smart::{Limiting, evaluate_ids};

fn p(q: &str) -> Parsed {
    parse(q, &|name| (name.eq_ignore_ascii_case("road trip")).then_some(7))
}

fn cond(f: Field, op: Op, v: Value) -> Atom {
    Atom::Rule(Node::Cond(Cond::new(f, op, v)))
}

fn num(v: f64) -> Value {
    Value::Num(v)
}

fn date(s: &str) -> DateSpec {
    DateSpec::parse(s).unwrap()
}

/// The single term of a one-term query.
fn one(q: &str) -> Atom {
    let parsed = p(q);
    assert_eq!(parsed.clauses.len(), 1, "{q}: {parsed:?}");
    assert_eq!(parsed.clauses[0].len(), 1, "{q}: {parsed:?}");
    parsed.clauses[0][0].clone()
}

fn text(neg: bool, t: &str) -> Atom {
    Atom::Text { neg, text: t.into() }
}

#[test]
fn text_fields_with_quotes_and_bare_words() {
    let parsed = p(r#"artist:"nina simone" live"#);
    assert_eq!(parsed.clauses, vec![vec![cond(Field::Artist, Op::Contains, Value::Text("nina simone".into()))], vec![text(false, "live")]]);
    assert!(parsed.has_operators() && parsed.notes.is_empty());
    // Case-insensitive names, aliases, typographic quotes, an unclosed quote, a space after the colon.
    assert_eq!(one("ARTIST:Björk"), cond(Field::Artist, Op::Contains, Value::Text("Björk".into())));
    assert_eq!(one("AlbumArtist:\u{201c}The Band\u{201d}"), cond(Field::AlbumArtist, Op::Contains, Value::Text("The Band".into())));
    assert_eq!(one("album_artist:x"), cond(Field::AlbumArtist, Op::Contains, Value::Text("x".into())));
    assert_eq!(one(r#"title:"love song"#), cond(Field::Title, Op::Contains, Value::Text("love song".into())));
    assert_eq!(one("genre: jazz"), cond(Field::Genre, Op::Contains, Value::Text("jazz".into())));
    assert_eq!(one("label:=ECM"), cond(Field::Label, Op::Is, Value::Text("ECM".into())));
    assert_eq!(one(r#"album:="Kind of Blue""#), cond(Field::Album, Op::Is, Value::Text("Kind of Blue".into())));
    assert_eq!(one("format:flac"), cond(Field::Format, Op::Contains, Value::Text("flac".into())));
    // A quoted phrase is one text term; words are each their own.
    let parsed = p(r#""night drive" café is:lossless"#);
    assert_eq!(parsed.clauses[0], vec![text(false, "night drive")]);
    assert_eq!(parsed.clauses[1], vec![text(false, "café")]);
    // A value with colons keeps them.
    assert_eq!(one("title:re:zero"), cond(Field::Title, Op::Contains, Value::Text("re:zero".into())));
}

#[test]
fn negation_flips_to_the_rules_own_opposites() {
    assert_eq!(one("-genre:live"), cond(Field::Genre, Op::NotContains, Value::Text("live".into())));
    assert_eq!(one("-is:remote"), cond(Field::Remote, Op::No, Value::None));
    assert_eq!(one("-label:=ECM"), cond(Field::Label, Op::IsNot, Value::Text("ECM".into())));
    assert_eq!(one("-plays:>=4"), cond(Field::Plays, Op::AtMost, num(3.0)));
    // Not 0 plays: at least one (nothing is below 0).
    assert_eq!(one("-plays:0"), cond(Field::Plays, Op::AtLeast, num(1.0)));
    assert_eq!(one("-added:<30d"), cond(Field::Added, Op::NotInLast, Value::Ago(30, Unit::Days)));
    let any = |nodes: Vec<Node>| Atom::Rule(Node::Group(Group { all: false, nodes }));
    let c = |f: Field, op: Op, v: Value| Node::Cond(Cond::new(f, op, v));
    assert_eq!(one("-year:1990..1999"), any(vec![c(Field::Year, Op::AtMost, num(1989.0)), c(Field::Year, Op::AtLeast, num(2000.0))]));
    // One year the same way: before it or after it (no year is neither), not "is not".
    assert_eq!(one("-year:1994"), any(vec![c(Field::Year, Op::AtMost, num(1993.0)), c(Field::Year, Op::AtLeast, num(1995.0))]));
    // Nothing is below 0 plays: only the upper side is left.
    assert_eq!(one("-plays:0..3"), cond(Field::Plays, Op::AtLeast, num(4.0)));
    // Never played is not last played before 2024.
    assert_eq!(one("-played:<2024"), any(vec![c(Field::LastPlayed, Op::After, Value::Date(date("2023"))), c(Field::Played, Op::No, Value::None)]));
    assert_eq!(
        one("-added:2024-02-29"),
        any(vec![c(Field::Added, Op::Before, Value::Date(date("2024-02-29"))), c(Field::Added, Op::After, Value::Date(date("2024-02-29")))])
    );
    // A negated word, with an operator in the query: none of the text fields has it.
    let parsed = p("-live is:lossless");
    assert_eq!(parsed.clauses[0], vec![text(true, "live")]);
    let s = parsed.rules(Level::Tracks).unwrap();
    assert_eq!(s.root.nodes.len(), 5, "the word's four 'does not contain' and the flag, flat: {}", s.to_json());
    // What nothing could match the opposite of is text, and said.
    let parsed = p("-plays:>=0");
    assert!(!parsed.has_operators() && parsed.notes.len() == 1, "{parsed:?}");
    // A dash inside a word, or alone, is not a negation; a negated field not understood is text.
    assert_eq!(p("a-ha is:local").clauses[0], vec![text(false, "a-ha")]);
    for q in ["a-ha", "rock - live", "--live", "-composer:bach", "-re:stacks"] {
        assert!(!p(q).has_operators(), "{q}");
    }
    // A negated word is an operator by itself: "jazz -live" is jazz without live, not a search
    // for the text "jazz -live".
    for q in ["jazz -live", "-live", "-\"live at\""] {
        assert!(p(q).has_operators(), "{q}");
    }
}

// ---- the rules on the fixture library ---------------------------------------------------

fn ids(conn: &rusqlite::Connection, q: &str) -> Vec<i64> {
    let s = p(q).rules(Level::Tracks).unwrap_or_else(|| panic!("{q}"));
    evaluate_ids(conn, &s, None, ctx()).unwrap().0
}

fn set(v: Vec<i64>) -> HashSet<i64> {
    v.into_iter().collect()
}

fn has(hay: &str, needle: &str) -> bool {
    crate::fold::fold(hay).contains(&crate::fold::fold(needle))
}

/// Some tracks play from the server (their paths are the server's).
fn library() -> rusqlite::Connection {
    let conn = fixture();
    conn.execute("UPDATE tracks SET path = 'navidrome:song/' || id WHERE id % 7 = 0", []).unwrap();
    conn
}

#[test]
fn queries_select_what_they_say_on_the_fixture() {
    let conn = library();
    let lib = Lib::load(&conn);
    let all: HashSet<i64> = lib.tracks.iter().map(|t| t.id).collect();
    let year = |t: &super::super::reference::RTrack| t.date.as_deref().filter(|d| d.len() >= 4 && d[..4].bytes().all(|b| b.is_ascii_digit())).map(|d| d[..4].parse::<i64>().unwrap());
    let want = |f: &dyn Fn(&super::super::reference::RTrack) -> bool| -> HashSet<i64> { lib.tracks.iter().filter(|t| f(t)).map(|t| t.id).collect() };
    let words = |t: &super::super::reference::RTrack, w: &str| has(&t.title, w) || t.credited.iter().any(|a| has(a, w)) || has(&t.album, w) || t.album_artists.iter().any(|a| has(a, w));

    assert_eq!(set(ids(&conn, "plays:0")), want(&|t| t.plays.is_empty()));
    assert_eq!(set(ids(&conn, "plays:>2")), want(&|t| t.plays.len() > 2));
    assert_eq!(set(ids(&conn, "length:<3:00")), want(&|t| (t.duration as i64) < 180));
    assert_eq!(set(ids(&conn, "year:2000..2015")), want(&|t| year(t).is_some_and(|y| (2000..=2015).contains(&y))));
    assert_eq!(set(ids(&conn, "-year:2000..2015")), want(&|t| year(t).is_some_and(|y| !(2000..=2015).contains(&y))), "no year matches neither");
    let y0 = lib.tracks.iter().find_map(year).unwrap();
    assert!(lib.tracks.iter().any(|t| year(t).is_none()));
    assert_eq!(set(ids(&conn, &format!("-year:{y0}"))), want(&|t| year(t).is_some_and(|y| y != y0)), "no year matches neither, one year as a range");
    assert_eq!(set(ids(&conn, "is:remote")), want(&|t| t.path.starts_with("navidrome:")));
    assert_eq!(set(ids(&conn, "is:local")), want(&|t| !t.path.starts_with("navidrome:")));
    assert_eq!(set(ids(&conn, "-is:remote")), set(ids(&conn, "is:local")));
    assert_eq!(set(ids(&conn, "is:favourite -is:remote")), want(&|t| t.favourite && !t.path.starts_with("navidrome:")));
    assert_eq!(set(ids(&conn, "genre:jazz")), want(&|t| t.genres.iter().any(|g| has(g, "jazz"))));
    assert_eq!(set(ids(&conn, "-genre:jazz")), want(&|t| !t.genres.iter().any(|g| has(g, "jazz"))));
    assert_eq!(set(ids(&conn, "genre:rock OR genre:ambient")), want(&|t| t.genres.iter().any(|g| has(g, "rock") || has(g, "ambient"))));
    assert_eq!(set(ids(&conn, "artist:beyonce")), want(&|t| t.credited.iter().any(|a| has(a, "beyonce"))));
    assert_eq!(set(ids(&conn, "love is:lossless")), want(&|t| words(t, "love") && matches!(t.codec.as_deref(), Some("FLAC" | "ALAC" | "WAV" | "AIFF"))));
    assert_eq!(set(ids(&conn, "-love plays:0")), want(&|t| !words(t, "love") && t.plays.is_empty()));
    assert_eq!(set(ids(&conn, "band -love")), want(&|t| words(t, "band") && !words(t, "love")));
    assert_eq!(set(ids(&conn, "-love")), want(&|t| !words(t, "love")));
    assert_eq!(set(ids(&conn, "band OR café plays:0")), want(&|t| (words(t, "band") || words(t, "café")) && t.plays.is_empty()));
    let ago = |n: i64| ctx().now - n * 86_400;
    assert_eq!(set(ids(&conn, "played:<30d")), want(&|t| t.plays.iter().any(|p| *p >= ago(30))));
    assert_eq!(set(ids(&conn, "played:>1y")), want(&|t| t.plays.iter().all(|p| *p < super::super::ago(ctx(), 1, Unit::Years))));
    assert_eq!(set(ids(&conn, "added:<90d")), want(&|t| t.added_ms >= ago(90) * 1000));
    // A term and its negation never overlap; for a value every track has, they cover the library.
    for q in ["plays:>=3", "plays:1..3", "length:>5", "is:favourite", "is:remote", "title:love", "played:<6m", "added:2024", "played:2024", "is:played", "label:=ECM"] {
        let a = set(ids(&conn, q));
        let b = set(ids(&conn, &format!("-{q}")));
        assert!(a.is_disjoint(&b), "{q}");
        assert_eq!(&a | &b, all, "{q} and its opposite cover the library");
    }
    // Every query's SQL agrees with the reference evaluation.
    for q in ["year:1990s OR is:favalbum plays:2..4", "-played:2024-06 artist:=Guest", "added:>=2024 -is:lossy", "bitrate:>=320 samplerate:>48 bitdepth:24", "disc:2 track:<=3"] {
        let s = p(q).rules(Level::Tracks).unwrap();
        assert_eq!(evaluate_ids(&conn, &s, None, ctx()).unwrap().0, lib.eval(&s, None, ctx()), "{q}");
    }
}

#[test]
fn a_saved_query_is_an_ordinary_rule_set() {
    let s = p("artist:\"nina simone\" -genre:live year:1960..1969 plays:>3").rules(Level::Tracks).unwrap();
    assert!(s.limit.is_none() && s.first_invalid().is_none());
    assert_eq!(s.order(), Sort::new(SortKey::Year));
    let json = s.to_json();
    assert_eq!(Smart::from_json(&json), s);
    assert!(!matches!(s.limit, Some(Limiting::Unknown(_))));
    assert_eq!(
        super::super::summary(&s, &|_| None),
        super::super::summary(&Smart::from_json(&json), &|_| None),
    );
}
