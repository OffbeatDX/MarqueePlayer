//! `cargo xtask i18n`: the messages to translate, from the UI markup (`@tr(...)` in
//! crates/app/ui) and the Rust code (`tr!`, `tr_noop!`), into the template
//! (translations/marquee-ui.pot) and every language's catalog (docs/translating.md). With
//! `--check` (part of `cargo xtask check`) nothing is written: it fails when the template or a
//! catalog is behind the source, a message is untranslated or fuzzy, or a translation's
//! placeholders do not match its source's.

#[path = "../../i18n/src/po.rs"]
mod po;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::args::{COMMON_HELP, Common, Parser};
use crate::report::{self, Fail};
use crate::workspace::Workspace;

fn help() -> String {
    format!(
        "\
cargo xtask i18n [--check] [options]

Extracts the messages to translate, `@tr(...)` in the UI markup (crates/app/ui) and `tr!(...)`
and `tr_noop!(...)` in the Rust code, into translations/marquee-ui.pot, and brings every
catalog (translations/<language>/LC_MESSAGES/marquee-ui.po) up to it: new messages added
untranslated, translations kept, messages the source no longer has kept at the end as
obsolete (#~). docs/translating.md.

Options:
  --check    write nothing: fail when the template or a catalog is behind the source (a
             message missing, or one the source no longer has), a message is used both with
             and without a plural, a catalog has a message untranslated or fuzzy, or a
             translation's placeholders differ from its source's. `cargo xtask check` runs it.
{COMMON_HELP}"
    )
}

pub fn run(args: Vec<String>) -> Result<(), Fail> {
    let mut p = Parser::new("i18n", args);
    let mut common = Common::default();
    let mut check = false;
    while let Some(a) = p.next()? {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{}", help());
                return Ok(());
            }
            "--check" => check = true,
            _ if common.take(&a, &mut p)? => {}
            _ => return Err(p.unknown(&a)),
        }
    }
    let ws = Workspace::find(&common)?;
    if check {
        report::heading("translations (cargo xtask i18n --check)");
        let problems = verify(&ws.root)?;
        if problems > 0 {
            println!("FAILED: translations: {problems} problems (`cargo xtask i18n` updates the template and the catalogs)");
            return Err(Fail::code(1));
        }
        println!("ok: translations");
        return Ok(());
    }
    update(&ws.root)
}

/// The check `cargo xtask check` runs: its problems, said as it goes.
pub fn verify(root: &Path) -> Result<usize, Fail> {
    let extracted = extract(root)?;
    let mut problems = extracted.problems.len();
    for p in &extracted.problems {
        println!("error: {p}");
    }
    let dir = root.join("translations");
    let pot = read(&dir.join("marquee-ui.pot"))?;
    let want: Vec<_> = extracted.entries.iter().map(|e| (e.key(), e.refs.clone())).collect();
    let have: Vec<_> = pot.entries.iter().filter(|e| !e.obsolete).map(|e| (e.key(), e.refs.clone())).collect();
    if want != have {
        let wk: std::collections::HashSet<_> = want.iter().map(|w| &w.0).collect();
        let hk: std::collections::HashSet<_> = have.iter().map(|h| &h.0).collect();
        let new = wk.difference(&hk).count();
        let gone = hk.difference(&wk).count();
        println!("error: translations/marquee-ui.pot is behind the source: {new} messages new, {gone} gone{}", if new + gone == 0 { ", references or order changed" } else { "" });
        for k in wk.difference(&hk).take(10) {
            println!("  new: {}", show(k));
        }
        for k in hk.difference(&wk).take(10) {
            println!("  gone: {}", show(k));
        }
        problems += 1;
    }
    let keys: HashMap<_, _> = extracted.entries.iter().map(|e| (e.key(), e)).collect();
    for (code, path) in catalogs(&dir)? {
        let cat = read(&path)?;
        let (forms, _) = cat.plural_rule();
        if cat.header_value("Plural-Forms").is_none() {
            println!("error: {code}: no Plural-Forms header");
            problems += 1;
        }
        let mut seen = std::collections::HashSet::new();
        let mut untranslated = 0;
        for e in cat.entries.iter().filter(|e| !e.obsolete) {
            seen.insert(e.key());
            let Some(src) = keys.get(&e.key()) else {
                println!("error: {code}: a message the source no longer has: {}", show(&e.key()));
                problems += 1;
                continue;
            };
            if !e.translated() {
                if untranslated < 5 {
                    println!("error: {code}: {} {}", if e.fuzzy { "fuzzy" } else { "untranslated" }, show(&e.key()));
                }
                untranslated += 1;
                continue;
            }
            if !src.plural.is_empty() && e.text.len() != forms {
                println!("error: {code}: {} has {} plural forms, the language {forms}", show(&e.key()), e.text.len());
                problems += 1;
            }
            if let Err(why) = same_placeholders(src, e) {
                println!("error: {code}: {why}");
                problems += 1;
            }
        }
        let missing: Vec<_> = extracted.entries.iter().filter(|e| !seen.contains(&e.key())).collect();
        if !missing.is_empty() {
            println!("error: {code}: {} messages missing, the first {}", missing.len(), show(&missing[0].key()));
            problems += 1;
        }
        let total = extracted.entries.len();
        if untranslated > 0 {
            // Every catalog complete: an empty or fuzzy entry would show English (or a guess).
            println!("error: {code}: {untranslated} of {total} messages untranslated or fuzzy");
            problems += 1;
        } else {
            println!("{code}: all {total} messages translated");
        }
    }
    println!("{} messages ({} in the UI markup, {} in Rust code)", extracted.entries.len(), extracted.entries.iter().filter(|e| e.refs.iter().any(|r| r.ends_with(".slint"))).count(), extracted.entries.iter().filter(|e| e.in_rust()).count());
    Ok(problems)
}

fn update(root: &Path) -> Result<(), Fail> {
    let extracted = extract(root)?;
    if !extracted.problems.is_empty() {
        for p in &extracted.problems {
            println!("error: {p}");
        }
        return Err(Fail::msg(format!("{} problems in the source's messages; nothing written", extracted.problems.len())));
    }
    let dir = root.join("translations");
    let pot = po::Catalog {
        header: vec![
            ("Project-Id-Version".into(), "Marquee Player".into()),
            ("MIME-Version".into(), "1.0".into()),
            ("Content-Type".into(), "text/plain; charset=UTF-8".into()),
            ("Content-Transfer-Encoding".into(), "8bit".into()),
            ("Plural-Forms".into(), "nplurals=2; plural=(n != 1);".into()),
        ],
        entries: extracted.entries.clone(),
    };
    write(&dir.join("marquee-ui.pot"), &po::write(&pot))?;
    println!("translations/marquee-ui.pot: {} messages", pot.entries.len());
    for (code, path) in catalogs(&dir)? {
        let old = read(&path)?;
        let (forms, _) = old.plural_rule();
        let mut by_key: HashMap<_, _> = old.entries.iter().map(|e| (e.key(), e.clone())).collect();
        let mut entries = Vec::with_capacity(pot.entries.len());
        let (mut kept, mut added) = (0, 0);
        for src in &pot.entries {
            let mut e = src.clone();
            match by_key.remove(&src.key()) {
                Some(prev) => {
                    e.text = prev.text;
                    e.fuzzy = prev.fuzzy;
                    kept += 1;
                }
                None => {
                    added += 1;
                }
            }
            let n = if e.plural.is_empty() { 1 } else { forms };
            e.text.resize(n, String::new());
            e.obsolete = false;
            entries.push(e);
        }
        // What the source no longer has, kept (translated ones only) for a message reworded.
        let mut gone: Vec<_> = old.entries.iter().filter(|e| by_key.contains_key(&e.key()) && e.text.iter().any(|t| !t.is_empty())).cloned().collect();
        for g in &mut gone {
            g.obsolete = true;
            g.refs.clear();
        }
        let obsolete = gone.len();
        entries.extend(gone);
        write(&path, &po::write(&po::Catalog { header: old.header, entries }))?;
        println!("{code}: {kept} kept, {added} new, {obsolete} obsolete");
    }
    Ok(())
}

fn show(k: &(String, String, String)) -> String {
    let mut s = String::new();
    if !k.0.is_empty() {
        s.push_str(&format!("{:?} => ", k.0));
    }
    s.push_str(&format!("{:?}", k.1));
    if !k.2.is_empty() {
        s.push_str(&format!(" | {:?}", k.2));
    }
    s
}

/// A translation uses its source's arguments, all of them and no others; the count (`{n}`)
/// only if a source form does (a form may leave it out: "une écoute").
fn same_placeholders(src: &po::Entry, tr: &po::Entry) -> Result<(), String> {
    let (args, count) = po::placeholders(&src.id).map_err(|e| format!("the source {e}"))?;
    let plural_count = if src.plural.is_empty() { false } else { po::placeholders(&src.plural).map_err(|e| format!("the source {e}"))?.1 };
    for t in &tr.text {
        let (targs, tcount) = po::placeholders(t)?;
        if targs != args {
            return Err(format!("{} is translated with the arguments {targs:?}, the source has {args:?}: {t:?}", show(&tr.key())));
        }
        if tcount && !(count || plural_count) {
            return Err(format!("{} is translated with {{n}}, which the source does not count: {t:?}", show(&tr.key())));
        }
    }
    Ok(())
}

fn catalogs(dir: &Path) -> Result<Vec<(String, PathBuf)>, Fail> {
    let mut out = Vec::new();
    let rd = std::fs::read_dir(dir).map_err(|e| Fail::msg(format!("{}: {e}", dir.display())))?;
    for d in rd.filter_map(Result::ok) {
        let p = d.path().join("LC_MESSAGES").join("marquee-ui.po");
        if p.is_file() {
            out.push((d.file_name().to_string_lossy().into_owned(), p));
        }
    }
    out.sort();
    Ok(out)
}

fn read(path: &Path) -> Result<po::Catalog, Fail> {
    let text = std::fs::read_to_string(path).map_err(|e| Fail::msg(format!("{}: {e}", path.display())))?;
    po::parse(&text).map_err(|e| Fail::msg(format!("{}: {e}", path.display())))
}

fn write(path: &Path, text: &str) -> Result<(), Fail> {
    if std::fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(());
    }
    std::fs::write(path, text).map_err(|e| Fail::msg(format!("{}: {e}", path.display())))
}

// ---- Extraction ----------------------------------------------------------------------------

struct Extracted {
    entries: Vec<po::Entry>,
    problems: Vec<String>,
}

/// Every message in the source, in file order (files sorted), each once with the files it
/// is in.
fn extract(root: &Path) -> Result<Extracted, Fail> {
    let mut files = Vec::new();
    walk(&root.join("crates").join("app").join("ui"), "slint", &mut files);
    let crates = root.join("crates");
    if let Ok(rd) = std::fs::read_dir(&crates) {
        for c in rd.filter_map(Result::ok).map(|e| e.path()) {
            let name = c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // The i18n crate's own tests and docs, the dev tools, the patched dependencies.
            if ["i18n", "xtask", "patches", "bench-runner"].contains(&name.as_str()) {
                continue;
            }
            walk(&c.join("src"), "rs", &mut files);
        }
    }
    files.sort();
    let mut entries: Vec<po::Entry> = Vec::new();
    let mut index: HashMap<(String, String, String), usize> = HashMap::new();
    let mut by_id: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
    let mut problems = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        let Ok(src) = std::fs::read_to_string(f) else { continue };
        // A Windows checkout (core.autocrlf) has CRLF line ends; the scanner reads LF ones.
        let src = src.replace("\r\n", "\n");
        let found = if rel.ends_with(".slint") { scan(&src, Lang::Slint) } else { scan(&src, Lang::Rust) };
        for m in found {
            let m = match m {
                Ok(m) => m,
                Err((line, why)) => {
                    problems.push(format!("{rel}:{line}: {why}"));
                    continue;
                }
            };
            for s in [&m.id, &m.plural] {
                if let Err(e) = po::placeholders(s) {
                    problems.push(format!("{rel}:{}: {e}", m.line));
                }
            }
            if m.id.is_empty() {
                problems.push(format!("{rel}:{}: an empty message", m.line));
                continue;
            }
            // gettext finds a message by its context and source: the same text cannot be both
            // counted and not, or counted two ways.
            match by_id.get(&(m.context.clone(), m.id.clone())) {
                Some((plural, at)) if *plural != m.plural => {
                    problems.push(format!("{rel}:{}: {:?} is also used with the plural {plural:?} ({at}); give one a context", m.line, m.id));
                    continue;
                }
                Some(_) => {}
                None => {
                    by_id.insert((m.context.clone(), m.id.clone()), (m.plural.clone(), format!("{rel}:{}", m.line)));
                }
            }
            let key = (m.context.clone(), m.id.clone(), m.plural.clone());
            match index.get(&key) {
                Some(&i) => {
                    if !entries[i].refs.contains(&rel) {
                        entries[i].refs.push(rel.clone());
                    }
                    if !m.note.is_empty() && !entries[i].note.contains(&m.note) {
                        entries[i].note = if entries[i].note.is_empty() { m.note.clone() } else { format!("{}\n{}", entries[i].note, m.note) };
                    }
                }
                None => {
                    index.insert(key, entries.len());
                    entries.push(po::Entry {
                        context: m.context,
                        id: m.id,
                        plural: m.plural.clone(),
                        text: if m.plural.is_empty() { vec![String::new()] } else { vec![String::new(), String::new()] },
                        refs: vec![rel.clone()],
                        note: m.note,
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(Extracted { entries, problems })
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Slint,
    Rust,
}

#[derive(Debug, PartialEq)]
struct Found {
    context: String,
    id: String,
    plural: String,
    note: String,
    line: usize,
}

/// The messages of one file: each `@tr(` (Slint) or `tr!(` / `tr_noop!(` (Rust) outside
/// comments and strings, read up to its strings. A comment that begins "Translators:" just
/// before a message becomes its note.
fn scan(src: &str, lang: Lang) -> Vec<Result<Found, (usize, String)>> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut note = String::new();
    let mut note_line = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        // Comments.
        if ch == '/' && c.get(i + 1) == Some(&'/') {
            let start = i + 2;
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            let text: String = c[start..i].iter().collect::<String>();
            let text = text.trim_start_matches(['/', '!']).trim();
            if let Some(rest) = text.strip_prefix("Translators:").or_else(|| text.strip_prefix("TRANSLATORS:")) {
                note = rest.trim().to_owned();
                note_line = line;
            } else if note_line == line - 1 && !note.is_empty() && !text.is_empty() {
                note.push(' ');
                note.push_str(text);
                note_line = line;
            }
            continue;
        }
        if ch == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                if c[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        if ch == '"' || (lang == Lang::Rust && (ch == 'r' || ch == 'b') && starts_raw_or_byte(&c, i)) {
            let at_line = line;
            match read_string(&c, i, lang, &mut line) {
                Ok(s) => {
                    // Slint: messages inside a string's `\{...}` interpolations.
                    for (a, b) in s.spans {
                        let before = c[i..a].iter().filter(|&&x| x == '\n').count();
                        let inner: String = c[a..b].iter().collect();
                        for mut r in scan(&inner, lang) {
                            match &mut r {
                                Ok(f) => f.line += at_line + before - 1,
                                Err((l, _)) => *l += at_line + before - 1,
                            }
                            out.push(r);
                        }
                    }
                    i = s.end;
                }
                Err(_) => i += 1,
            }
            continue;
        }
        if lang == Lang::Rust && ch == '\'' {
            i = skip_char_literal(&c, i);
            continue;
        }
        let ident_start = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        let at = |s: &str| s.chars().enumerate().all(|(k, sc)| c.get(i + k) == Some(&sc));
        let macro_len = match lang {
            Lang::Slint if at("@tr") && !c.get(i + 3).is_some_and(|x| x.is_alphanumeric() || *x == '-' || *x == '_') => Some(3),
            Lang::Rust if ident_start && at("tr!") => Some(3),
            Lang::Rust if ident_start && at("tr_noop!") => Some(8),
            _ => None,
        };
        let Some(len) = macro_len else {
            i += 1;
            continue;
        };
        let start_line = line;
        let mut j = skip_ws(&c, i + len, &mut line);
        if c.get(j) != Some(&'(') {
            i += len;
            continue;
        }
        j += 1;
        let mut strings = Vec::new();
        let mut ops = Vec::new();
        let mut problem = None;
        loop {
            j = skip_ws(&c, j, &mut line);
            match read_string(&c, j, lang, &mut line) {
                Ok(s) if s.spans.is_empty() => {
                    strings.push(s.text);
                    j = skip_ws(&c, s.end, &mut line);
                }
                Ok(_) => {
                    problem = Some("`\\{...}` in a message (use `{}` and an argument)".to_owned());
                    break;
                }
                Err(e) => {
                    problem = Some(e);
                    break;
                }
            }
            if c.get(j) == Some(&'=') && c.get(j + 1) == Some(&'>') && ops.is_empty() {
                ops.push("=>");
                j += 2;
            } else if c.get(j) == Some(&'|') && !ops.contains(&"|") {
                ops.push("|");
                j += 1;
            } else {
                break;
            }
        }
        i = j.max(i + len);
        let note_here = if note_line + 1 >= start_line && note_line > 0 { std::mem::take(&mut note) } else { String::new() };
        if let Some(e) = problem {
            out.push(Err((start_line, format!("the message must be a plain string: {e}"))));
            continue;
        }
        let (context, id, plural) = match (ops.as_slice(), strings.as_slice()) {
            ([], [id]) => (String::new(), id.clone(), String::new()),
            (["=>"], [ctx, id]) => (ctx.clone(), id.clone(), String::new()),
            (["|"], [id, pl]) => (String::new(), id.clone(), pl.clone()),
            (["=>", "|"], [ctx, id, pl]) => (ctx.clone(), id.clone(), pl.clone()),
            _ => {
                out.push(Err((start_line, "a message is a string, a context `=>` and a plural `|` at most".into())));
                continue;
            }
        };
        if plural.is_empty() || len != 8 {
            out.push(Ok(Found { context, id, plural, note: note_here, line: start_line }));
        } else {
            out.push(Err((start_line, "tr_noop! takes no plural".into())));
        }
    }
    out
}

fn skip_ws(c: &[char], mut i: usize, line: &mut usize) -> usize {
    loop {
        while i < c.len() && c[i].is_whitespace() {
            if c[i] == '\n' {
                *line += 1;
            }
            i += 1;
        }
        if c.get(i) == Some(&'/') && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c.get(i) == Some(&'/') && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                if c[i] == '\n' {
                    *line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        return i;
    }
}

fn starts_raw_or_byte(c: &[char], i: usize) -> bool {
    if i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_') {
        return false;
    }
    let mut j = i;
    if c.get(j) == Some(&'b') {
        j += 1;
    }
    if c.get(j) == Some(&'r') {
        j += 1;
        while c.get(j) == Some(&'#') {
            j += 1;
        }
    }
    j > i && c.get(j) == Some(&'"')
}

fn skip_char_literal(c: &[char], i: usize) -> usize {
    // '\n', '\'', '\u{..}'
    if c.get(i + 1) == Some(&'\\') {
        let mut j = i + 2;
        while j < c.len() && c[j] != '\'' && c[j] != '\n' {
            j += 1;
        }
        return j + 1;
    }
    // 'x' (a char) or 'a (a lifetime or label).
    if c.get(i + 2) == Some(&'\'') { i + 3 } else { i + 1 }
}

/// A string literal read: its text, where it ends, and (Slint) where the code of its
/// `\{...}` interpolations is.
struct Lit {
    text: String,
    end: usize,
    spans: Vec<(usize, usize)>,
}

/// A string literal at `i`. Rust: normal, raw and byte strings; Slint: a string, its
/// `\{...}` interpolations skipped over (their places in `spans`).
fn read_string(c: &[char], i: usize, lang: Lang, line: &mut usize) -> Result<Lit, String> {
    let mut j = i;
    let mut raw_hashes = None;
    if lang == Lang::Rust {
        if c.get(j) == Some(&'b') {
            j += 1;
        }
        if c.get(j) == Some(&'r') {
            j += 1;
            let mut h = 0;
            while c.get(j) == Some(&'#') {
                h += 1;
                j += 1;
            }
            raw_hashes = Some(h);
        }
    }
    if c.get(j) != Some(&'"') {
        return Err("not a string literal".into());
    }
    j += 1;
    let mut s = String::new();
    if let Some(h) = raw_hashes {
        loop {
            let Some(&ch) = c.get(j) else { return Err("an unclosed string".into()) };
            if ch == '"' && (0..h).all(|k| c.get(j + 1 + k) == Some(&'#')) {
                return Ok(Lit { text: s, end: j + 1 + h, spans: Vec::new() });
            }
            if ch == '\n' {
                *line += 1;
            }
            s.push(ch);
            j += 1;
        }
    }
    let mut spans = Vec::new();
    loop {
        let Some(&ch) = c.get(j) else { return Err("an unclosed string".into()) };
        match ch {
            '"' => return Ok(Lit { text: s, end: j + 1, spans }),
            '\n' => {
                *line += 1;
                s.push('\n');
                j += 1;
            }
            '\\' => {
                let e = c.get(j + 1).copied().unwrap_or(' ');
                j += 2;
                match e {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    '0' => s.push('\0'),
                    '\\' => s.push('\\'),
                    '"' => s.push('"'),
                    '\'' => s.push('\''),
                    'u' if c.get(j) == Some(&'{') => {
                        let mut hex = String::new();
                        j += 1;
                        while let Some(&h) = c.get(j) {
                            j += 1;
                            if h == '}' {
                                break;
                            }
                            hex.push(h);
                        }
                        s.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).ok_or_else(|| format!("a bad \\u{{{hex}}}"))?);
                    }
                    'x' if lang == Lang::Rust => {
                        let hex: String = c[j..(j + 2).min(c.len())].iter().collect();
                        j += 2;
                        s.push(u8::from_str_radix(&hex, 16).map_err(|_| "a bad \\x escape")? as char);
                    }
                    '\n' if lang == Lang::Rust => {
                        *line += 1;
                        while c.get(j).is_some_and(|w| w.is_whitespace()) {
                            if c[j] == '\n' {
                                *line += 1;
                            }
                            j += 1;
                        }
                    }
                    '{' if lang == Lang::Slint => {
                        // An interpolation: skip to its closing brace (strings inside it too).
                        let start = j;
                        let mut depth = 1;
                        while j < c.len() {
                            match c[j] {
                                '{' => depth += 1,
                                '}' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                                '"' => {
                                    j = read_string(c, j, lang, line).map_or(j + 1, |l| l.end);
                                    continue;
                                }
                                '\n' => *line += 1,
                                _ => {}
                            }
                            j += 1;
                        }
                        spans.push((start, j));
                        j += 1;
                    }
                    other => return Err(format!("an unknown escape \\{other}")),
                }
            }
            ch => {
                s.push(ch);
                j += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str, lang: Lang) -> Vec<(String, String, String)> {
        scan(src, lang).into_iter().map(|r| r.unwrap()).map(|f| (f.context, f.id, f.plural)).collect()
    }

    fn t(a: &str, b: &str, c: &str) -> (String, String, String) {
        (a.into(), b.into(), c.into())
    }

    #[test]
    fn slint_messages_are_found() {
        let src = r#"
            // @tr("in a comment")
            Text { text: @tr("Favourites"); }
            Text { text: "not \{@tr("Inside")} this"; }
            Text { text: @tr("verb" => "Play"); }
            Text { text: @tr("{n} play" | "{n} plays" % count); }
            Text { text: @tr("menu" => "{n} track" | "{n} tracks" % n, x); }
            Text { text: @tr("Say \"hi\"\n{}", name); }
            /* @tr("block") */
        "#;
        assert_eq!(
            ok(src, Lang::Slint),
            vec![
                t("", "Favourites", ""),
                t("", "Inside", ""),
                t("verb", "Play", ""),
                t("", "{n} play", "{n} plays"),
                t("menu", "{n} track", "{n} tracks"),
                t("", "Say \"hi\"\n{}", ""),
            ]
        );
        assert!(scan(r#"@tr("a \{x} b")"#, Lang::Slint)[0].is_err());
    }

    #[test]
    fn rust_messages_are_found() {
        let src = r##"
            /// tr!("in a doc comment")
            let a = tr!("Favourites");
            let s = "tr!(\"in a string\")";
            let r = r#"tr!("in a raw string")"#;
            let q = '"'; let l: &'static str = tr!("After a quote");
            let b = i18n::tr!("{} of {}", x, y);
            let p = tr!("{n} play" | "{n} plays" % n);
            let c = tr!("verb" => "Play");
            let m = tr_noop!("Marked");
            let long = tr!("One line \
                            and the next");
            // Translators: the weekday, short.
            let w = tr!("Mon");
            let not = attr!("x"); let not2 = my_tr!("y");
        "##;
        assert_eq!(
            ok(src, Lang::Rust),
            vec![
                t("", "Favourites", ""),
                t("", "After a quote", ""),
                t("", "{} of {}", ""),
                t("", "{n} play", "{n} plays"),
                t("verb", "Play", ""),
                t("", "Marked", ""),
                t("", "One line and the next", ""),
                t("", "Mon", ""),
            ]
        );
        let found = scan(src, Lang::Rust);
        let w = found.iter().map(|f| f.as_ref().unwrap()).find(|f| f.id == "Mon").unwrap();
        assert_eq!(w.note, "the weekday, short.");
        assert!(scan("tr!(format!(\"x\"))", Lang::Rust)[0].is_err());
    }

    #[test]
    fn placeholders_must_match() {
        let src = po::Entry { id: "{} of {}".into(), ..Default::default() };
        let tr = |s: &str| po::Entry { id: src.id.clone(), text: vec![s.into()], ..Default::default() };
        assert!(same_placeholders(&src, &tr("{1} sur {0}")).is_ok());
        assert!(same_placeholders(&src, &tr("{} sur {}")).is_ok());
        assert!(same_placeholders(&src, &tr("{} sur")).is_err());
        assert!(same_placeholders(&src, &tr("{} sur {} {}")).is_err());
        assert!(same_placeholders(&src, &tr("{} sur {x}")).is_err());
        assert!(same_placeholders(&src, &tr("{n} sur {} {}")).is_err());
        let pl = po::Entry { id: "{n} play".into(), plural: "{n} plays".into(), ..Default::default() };
        let tp = |a: &str, b: &str| po::Entry { id: pl.id.clone(), plural: pl.plural.clone(), text: vec![a.into(), b.into()], ..Default::default() };
        assert!(same_placeholders(&pl, &tp("une écoute", "{n} écoutes")).is_ok());
    }
}
