//! The gettext catalogs (`translations/`): read and written in one plain form, the subset
//! of the `.po` format the extraction writes (docs/translating.md). Shared by this crate's
//! build script (the Rust strings' table), crates/ui's (the pseudo-locale's catalog) and
//! `cargo xtask i18n`, which checks and updates the files, so all three read them the same
//! way. Slint reads the same files with its own parser (rspolib) for the UI's strings.
//!
//! Standard library only: xtask includes this file as it is.

use std::fmt::Write as _;

/// One message: its context, source text (British English), plural source, and the
/// translation (one form, or one per plural form; empty when untranslated).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub context: String,
    pub id: String,
    /// The plural source ("{n} plays"), empty for a message without one.
    pub plural: String,
    /// The translation: one string, or one per plural form (`msgstr[i]`).
    pub text: Vec<String>,
    /// Where the source uses it (`#:`), files only (no line numbers, so moving code does
    /// not change the catalogs).
    pub refs: Vec<String>,
    /// A note for translators from the source (`#.`).
    pub note: String,
    /// `#, fuzzy`: a guess left by a tool, not used until checked.
    pub fuzzy: bool,
    /// `#~`: a message the source no longer has, kept for its translation.
    pub obsolete: bool,
}

impl Entry {
    /// The key a message is found by: its context, source and plural source.
    pub fn key(&self) -> (String, String, String) {
        (self.context.clone(), self.id.clone(), self.plural.clone())
    }

    /// Translated (every form given) and not fuzzy.
    pub fn translated(&self) -> bool {
        !self.fuzzy && !self.text.is_empty() && self.text.iter().all(|t| !t.is_empty())
    }

    /// Used by Rust code (a `.rs` reference), not only by the Slint markup.
    pub fn in_rust(&self) -> bool {
        self.refs.iter().any(|r| r.ends_with(".rs"))
    }
}

/// A catalog: its header lines ("Language: fr", "Plural-Forms: ...") and its messages.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub header: Vec<(String, String)>,
    pub entries: Vec<Entry>,
}

impl Catalog {
    pub fn header_value(&self, key: &str) -> Option<&str> {
        self.header.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    /// The `plural=` expression of the Plural-Forms header, and the number of forms.
    pub fn plural_rule(&self) -> (usize, String) {
        let Some(forms) = self.header_value("Plural-Forms") else { return (2, "n != 1".into()) };
        let mut count = 2;
        let mut rule = "n != 1".to_owned();
        for part in forms.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                match k.trim() {
                    "nplurals" => count = v.trim().parse().unwrap_or(2),
                    "plural" => rule = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
        (count, rule)
    }
}

/// Reads a catalog. An error names the line.
pub fn parse(text: &str) -> Result<Catalog, String> {
    #[derive(PartialEq, Clone, Copy)]
    enum Field {
        None,
        Ctx,
        Id,
        Plural,
        Str(usize),
    }
    let mut catalog = Catalog::default();
    let mut cur = Entry::default();
    let mut started = false;
    let mut field = Field::None;
    let mut is_header = false;
    let mut header_text = String::new();

    let finish = |cur: &mut Entry, started: &mut bool, is_header: &mut bool, header_text: &mut String, catalog: &mut Catalog| {
        if *started {
            if cur.id.is_empty() && cur.context.is_empty() && !cur.obsolete {
                *is_header = true;
                *header_text = cur.text.first().cloned().unwrap_or_default();
            } else {
                catalog.entries.push(std::mem::take(cur));
            }
        }
        *cur = Entry::default();
        *started = false;
    };

    for (n, raw) in text.lines().enumerate() {
        let line_no = n + 1;
        let mut line = raw.trim();
        if line.is_empty() {
            finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
            field = Field::None;
            continue;
        }
        let mut obsolete = false;
        if let Some(rest) = line.strip_prefix("#~") {
            obsolete = true;
            line = rest.trim_start();
        } else if let Some(rest) = line.strip_prefix("#:") {
            if started && field != Field::None {
                finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
                field = Field::None;
            }
            cur.refs.extend(rest.split_whitespace().map(str::to_owned));
            continue;
        } else if let Some(rest) = line.strip_prefix("#.") {
            if started && field != Field::None {
                finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
                field = Field::None;
            }
            if !cur.note.is_empty() {
                cur.note.push('\n');
            }
            cur.note.push_str(rest.trim());
            continue;
        } else if let Some(rest) = line.strip_prefix("#,") {
            if started && field != Field::None {
                finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
                field = Field::None;
            }
            if rest.split(',').any(|f| f.trim() == "fuzzy") {
                cur.fuzzy = true;
            }
            continue;
        } else if line.starts_with('#') {
            continue;
        }
        if obsolete {
            cur.obsolete = true;
        }
        if line.starts_with('"') {
            let s = unquote(line).map_err(|e| format!("line {line_no}: {e}"))?;
            match field {
                Field::None => return Err(format!("line {line_no}: a string outside a message")),
                Field::Ctx => cur.context.push_str(&s),
                Field::Id => cur.id.push_str(&s),
                Field::Plural => cur.plural.push_str(&s),
                Field::Str(i) => cur.text[i].push_str(&s),
            }
            continue;
        }
        let (keyword, rest) = line.split_once(char::is_whitespace).ok_or_else(|| format!("line {line_no}: no string after the keyword"))?;
        let s = unquote(rest.trim()).map_err(|e| format!("line {line_no}: {e}"))?;
        match keyword {
            "msgctxt" => {
                if started && field != Field::None {
                    finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
                    if obsolete {
                        cur.obsolete = true;
                    }
                }
                started = true;
                cur.context = s;
                field = Field::Ctx;
            }
            "msgid" => {
                if started && matches!(field, Field::Str(_)) {
                    finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
                    if obsolete {
                        cur.obsolete = true;
                    }
                }
                started = true;
                cur.id = s;
                field = Field::Id;
            }
            "msgid_plural" => {
                cur.plural = s;
                field = Field::Plural;
            }
            "msgstr" => {
                cur.text = vec![s];
                field = Field::Str(0);
            }
            k if k.starts_with("msgstr[") && k.ends_with(']') => {
                let i: usize = k[7..k.len() - 1].parse().map_err(|_| format!("line {line_no}: bad plural index in {k}"))?;
                if cur.text.len() <= i {
                    cur.text.resize(i + 1, String::new());
                }
                cur.text[i] = s;
                field = Field::Str(i);
            }
            other => return Err(format!("line {line_no}: unknown keyword {other}")),
        }
    }
    finish(&mut cur, &mut started, &mut is_header, &mut header_text, &mut catalog);
    if is_header {
        for l in header_text.split('\n') {
            if let Some((k, v)) = l.split_once(':') {
                catalog.header.push((k.trim().to_owned(), v.trim().to_owned()));
            }
        }
    }
    Ok(catalog)
}

/// Writes a catalog in the form `parse` reads (and gettext tools and Slint read too).
pub fn write(catalog: &Catalog) -> String {
    let mut out = String::new();
    out.push_str("msgid \"\"\nmsgstr \"\"\n");
    for (k, v) in &catalog.header {
        let _ = writeln!(out, "{}", quote(&format!("{k}: {v}\n")));
    }
    for e in &catalog.entries {
        out.push('\n');
        let p = if e.obsolete { "#~ " } else { "" };
        for l in e.note.lines() {
            let _ = writeln!(out, "#. {l}");
        }
        if !e.refs.is_empty() && !e.obsolete {
            let _ = writeln!(out, "#: {}", e.refs.join(" "));
        }
        if e.fuzzy {
            out.push_str("#, fuzzy\n");
        }
        if !e.context.is_empty() {
            let _ = writeln!(out, "{p}msgctxt {}", quote(&e.context));
        }
        let _ = writeln!(out, "{p}msgid {}", quote(&e.id));
        if e.plural.is_empty() {
            let _ = writeln!(out, "{p}msgstr {}", quote(e.text.first().map_or("", String::as_str)));
        } else {
            let _ = writeln!(out, "{p}msgid_plural {}", quote(&e.plural));
            let forms = e.text.len().max(1);
            for i in 0..forms {
                let _ = writeln!(out, "{p}msgstr[{i}] {}", quote(e.text.get(i).map_or("", String::as_str)));
            }
        }
    }
    out
}

/// A PO string literal, escaped.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn unquote(s: &str) -> Result<String, String> {
    let inner = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).ok_or("a string must be in double quotes")?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(o) => return Err(format!("unknown escape \\{o}")),
            None => return Err("a string ends in a backslash".into()),
        }
    }
    Ok(out)
}

/// The placeholders of a message: the arguments it uses (by position: `{}` counts up from
/// the first, `{1}` names one) and whether it shows the count (`{n}`). An error for a brace
/// that is neither (`{x}`, a lone `{` or `}`); `{{` and `}}` are a brace.
pub fn placeholders(s: &str) -> Result<(Vec<usize>, bool), String> {
    let mut args = Vec::new();
    let mut count = false;
    let mut next = 0;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => return Err(format!("an unclosed {{ in {s:?}")),
                    }
                }
                if name.is_empty() {
                    args.push(next);
                    next += 1;
                } else if name == "n" {
                    count = true;
                } else if let Ok(i) = name.parse::<usize>() {
                    args.push(i);
                } else {
                    return Err(format!("{{{name}}} in {s:?} is not a placeholder ({{}}, {{0}} or {{n}})"));
                }
            }
            '}' => return Err(format!("a lone }} in {s:?} (write }}}} for a brace)")),
            _ => {}
        }
    }
    args.sort_unstable();
    args.dedup();
    Ok((args, count))
}
