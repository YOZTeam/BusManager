//! Languages. Every piece of UI text is written in English in the code and translated when the
//! text is created: exact strings come from a dictionary, and strings built with `format!` are
//! matched against patterns such as `Payroll {}/day` (each `{...}` matches any text).
//!
//! Dictionaries are plain text files, one `English |=| Translation` per line (`lang/ar.txt`,
//! `lang/fr.txt`). A player can add or override a language by putting `<code>.txt` into
//! `<config>/BusManager/languages/` and choosing it in Options.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, AtomicU8, Ordering},
        Mutex, OnceLock,
    },
};

use bevy::prelude::*;

use crate::ui::UiFonts;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ar,
    Fr,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ar, Lang::Fr];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ar => "ar",
            Lang::Fr => "fr",
        }
    }

    /// Name of the language in that language (never translated).
    pub fn native(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ar => "العربية",
            Lang::Fr => "Français",
        }
    }

    pub fn rtl(self) -> bool {
        self == Lang::Ar
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let c = code.trim().to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| c.starts_with(l.code()))
    }

    pub fn next(self) -> Lang {
        let i = Lang::ALL.iter().position(|l| *l == self).unwrap_or(0);
        Lang::ALL[(i + 1) % Lang::ALL.len()]
    }

    /// The language of the computer, English when unknown.
    pub fn detect() -> Lang {
        ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find_map(|v| Lang::from_code(&v))
            .unwrap_or(Lang::En)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
static VERSION: AtomicU32 = AtomicU32::new(1);

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
}

/// Changes whenever the language changes; texts re-translate themselves when it does.
pub fn version() -> u32 {
    VERSION.load(Ordering::Relaxed)
}

pub fn set(lang: Lang) {
    let i = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    if CURRENT.swap(i as u8, Ordering::Relaxed) != i as u8 {
        VERSION.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Debug)]
enum Piece {
    Lit(String),
    Cap(usize),
}

#[derive(Debug)]
struct Pattern {
    /// Literal parts of the English text; `parts.len()` = placeholders + 1.
    parts: Vec<String>,
    out: Vec<Piece>,
    weight: usize,
}

#[derive(Default)]
struct Dict {
    exact: HashMap<String, String>,
    patterns: Vec<Pattern>,
    cache: Mutex<HashMap<String, String>>,
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('\\') => out.push('\\'),
            Some('u') if it.peek() == Some(&'{') => {
                it.next();
                let hex: String = it.by_ref().take_while(|c| *c != '}').collect();
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(o) => {
                out.push('\\');
                out.push(o);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Splits `text` at `{...}` placeholders: (literal parts, explicit index of each placeholder).
fn split_placeholders(text: &str) -> (Vec<String>, Vec<Option<usize>>) {
    let mut parts = vec![String::new()];
    let mut idx = Vec::new();
    let b: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '{' && b.get(i + 1) == Some(&'{') {
            parts.last_mut().unwrap().push('{');
            i += 2;
        } else if c == '}' && b.get(i + 1) == Some(&'}') {
            parts.last_mut().unwrap().push('}');
            i += 2;
        } else if c == '{' {
            if let Some(end) = b[i..].iter().position(|x| *x == '}') {
                let inner: String = b[i + 1..i + end].iter().collect();
                idx.push(inner.parse::<usize>().ok());
                parts.push(String::new());
                i += end + 1;
            } else {
                parts.last_mut().unwrap().push(c);
                i += 1;
            }
        } else {
            parts.last_mut().unwrap().push(c);
            i += 1;
        }
    }
    (parts, idx)
}

impl Dict {
    fn add_text(&mut self, data: &str) {
        for line in data.lines() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once(" |=| ") else {
                continue;
            };
            let (key, val) = (unescape(k.trim()), unescape(v.trim()));
            if val.is_empty() {
                continue;
            }
            let (parts, _) = split_placeholders(&key);
            if parts.len() == 1 {
                self.exact
                    .insert(key.replace("{{", "{").replace("}}", "}"), val);
                continue;
            }
            let weight: usize = parts.iter().map(|p| p.chars().count()).sum();
            if weight < 2 {
                continue;
            }
            // Translation: `{}` takes the next capture, `{2}` the second one (1-based).
            let (vparts, vidx) = split_placeholders(&val);
            let mut out = Vec::new();
            let mut next = 0usize;
            for (i, lit) in vparts.into_iter().enumerate() {
                if !lit.is_empty() {
                    out.push(Piece::Lit(lit));
                }
                if let Some(n) = vidx.get(i) {
                    let n = match n {
                        Some(n) => n.saturating_sub(1),
                        None => {
                            next += 1;
                            next - 1
                        }
                    };
                    out.push(Piece::Cap(n));
                }
            }
            self.patterns.push(Pattern { parts, out, weight });
        }
        self.patterns.sort_by(|a, b| b.weight.cmp(&a.weight));
    }

    /// A captured piece of a pattern: translated when it is a known text, keeping any leading
    /// separator (" and 5 upkeep" -> " و5 ...").
    fn capture(&self, c: &str, depth: u8) -> String {
        if let Some(v) = self.exact.get(c) {
            return v.clone();
        }
        if depth >= 2 || c.chars().all(|ch| !ch.is_alphabetic()) {
            return c.to_string();
        }
        let t = c.trim_start_matches([' ', '·']);
        let prefix = &c[..c.len() - t.len()];
        match self.lookup_d(t, depth + 1) {
            Some(v) => format!("{prefix}{v}"),
            None => c.to_string(),
        }
    }

    fn lookup(&self, s: &str) -> Option<String> {
        self.lookup_d(s, 0)
    }

    fn lookup_d(&self, s: &str, depth: u8) -> Option<String> {
        if let Some(v) = self.exact.get(s) {
            return Some(v.clone());
        }
        for p in &self.patterns {
            if let Some(caps) = match_pattern(p, s) {
                let mut out = String::new();
                for piece in &p.out {
                    match piece {
                        Piece::Lit(l) => out.push_str(l),
                        Piece::Cap(n) => {
                            let c = caps.get(*n).copied().unwrap_or("");
                            out.push_str(&self.capture(c, depth));
                        }
                    }
                }
                return Some(out);
            }
        }
        None
    }
}

fn match_pattern<'a>(p: &Pattern, s: &'a str) -> Option<Vec<&'a str>> {
    let first = p.parts.first()?;
    let last = p.parts.last()?;
    if !s.starts_with(first.as_str()) || s.len() < first.len() + last.len() {
        return None;
    }
    let end = s.len() - last.len();
    if !s.ends_with(last.as_str()) || end < first.len() {
        return None;
    }
    let mut pos = first.len();
    let mut caps = Vec::new();
    for lit in &p.parts[1..p.parts.len() - 1] {
        let idx = s.get(pos..end)?.find(lit.as_str())?;
        caps.push(&s[pos..pos + idx]);
        pos += idx + lit.len();
    }
    caps.push(&s[pos..end]);
    Some(caps)
}

fn builtin(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "",
        Lang::Ar => include_str!("../lang/ar.txt"),
        Lang::Fr => include_str!("../lang/fr.txt"),
    }
}

fn dicts() -> &'static [Dict; 3] {
    static D: OnceLock<[Dict; 3]> = OnceLock::new();
    D.get_or_init(|| {
        Lang::ALL.map(|l| {
            let mut d = Dict::default();
            d.add_text(builtin(l));
            // Players can fix or add translations without a new build.
            if let Some(dir) = dirs::config_dir() {
                let p = dir
                    .join("BusManager")
                    .join("languages")
                    .join(format!("{}.txt", l.code()));
                if let Ok(extra) = std::fs::read_to_string(p) {
                    d.add_text(&extra);
                }
            }
            d
        })
    })
}

/// Translates `s` into the current language (unchanged when there is no translation).
pub fn tr(s: &str) -> String {
    let lang = current();
    if lang == Lang::En || s.is_empty() {
        return s.to_string();
    }
    let d = &dicts()[Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0)];
    if let Ok(cache) = d.cache.lock() {
        if let Some(v) = cache.get(s) {
            return v.clone();
        }
    }
    let out = d.lookup(s).unwrap_or_else(|| s.to_string());
    if let Ok(mut cache) = d.cache.lock() {
        if cache.len() > 20_000 {
            cache.clear();
        }
        cache.insert(s.to_string(), out.clone());
    }
    out
}

/// Translates every line of a multi-line text separately.
pub fn tr_lines(s: &str) -> String {
    if current() == Lang::En {
        return s.to_string();
    }
    s.lines().map(tr).collect::<Vec<_>>().join("\n")
}

/// The English original of a text, kept so it can be translated again when the language changes.
#[derive(Component, Clone)]
pub struct L10n {
    pub original: String,
    pub bold: bool,
    /// What this module last put into the `Text`; if something else changed it since, it is left alone.
    pub shown: String,
}

/// Re-translates every text on screen when the language changes.
pub fn retranslate(
    fonts: Res<UiFonts>,
    mut q: Query<(&mut Text, &mut TextFont, &mut L10n)>,
    mut last: Local<u32>,
) {
    let v = version();
    if *last == v {
        return;
    }
    *last = v;
    // The dictionary caches are keyed by the original text, which does not change.
    for (mut t, mut f, mut l) in &mut q {
        f.font = fonts.pick(l.bold);
        if t.0 != l.shown {
            continue;
        }
        let s = tr(&l.original);
        if t.0 != s {
            t.0 = s.clone();
        }
        l.shown = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict(text: &str) -> Dict {
        let mut d = Dict::default();
        d.add_text(text);
        d
    }

    #[test]
    fn exact_and_pattern() {
        let d = dict(
            "Hire |=| Engager\nPayroll {}/day · trips served {} · missed {} |=| Salaires {}/jour · {} trajets · {} manqués\n",
        );
        assert_eq!(d.lookup("Hire").as_deref(), Some("Engager"));
        assert_eq!(
            d.lookup("Payroll $120/day · trips served 4 · missed 1")
                .as_deref(),
            Some("Salaires $120/jour · 4 trajets · 1 manqués")
        );
        assert_eq!(d.lookup("Fire"), None);
    }

    #[test]
    fn reordered_and_named_placeholders() {
        let d = dict("{n} owned · {free} free |=| {2} libres · {1} à vous\n");
        assert_eq!(
            d.lookup("3 owned · 5 free").as_deref(),
            Some("5 libres · 3 à vous")
        );
    }

    #[test]
    fn captures_are_translated_too() {
        let d = dict("Hire |=| Engager\nDriving {} |=| Conduit {}\n");
        assert_eq!(d.lookup("Driving Hire").as_deref(), Some("Conduit Engager"));
        assert_eq!(d.lookup("Driving X-12").as_deref(), Some("Conduit X-12"));
    }

    #[test]
    fn longer_patterns_win_and_pure_wildcards_are_ignored() {
        let d = dict("{} |=| nope\n{} owned |=| {} a vous\n{} owned · {} free |=| {} / {}\n");
        assert_eq!(d.lookup("1 owned · 2 free").as_deref(), Some("1 / 2"));
        assert_eq!(d.lookup("1 owned").as_deref(), Some("1 a vous"));
        assert_eq!(d.lookup("anything"), None);
    }

    #[test]
    fn leading_fragments_are_translated() {
        let d = dict("and {} upkeep |=| et {} d'entretien\nDay {} · {} |=| Jour {1}{2}\n");
        assert_eq!(
            d.lookup("Day 3 and $5 upkeep").as_deref(),
            None,
            "no pattern covers it"
        );
        let d2 = dict("Paid {} |=| Payé {}\nand {} upkeep |=| et {} d'entretien\n");
        assert_eq!(
            d2.lookup("Paid  and $5 upkeep").as_deref(),
            Some("Payé  et $5 d'entretien")
        );
    }

    #[test]
    fn builtin_dictionaries_are_well_formed() {
        for lang in [Lang::Ar, Lang::Fr] {
            let mut d = Dict::default();
            d.add_text(builtin(lang));
            assert!(d.exact.len() > 100, "{lang:?} has too few exact entries");
            assert!(d.patterns.len() > 100, "{lang:?} has too few patterns");
            for p in &d.patterns {
                for piece in &p.out {
                    if let Piece::Cap(n) = piece {
                        assert!(
                            *n < p.parts.len() - 1,
                            "{lang:?}: bad {{{}}} in {:?}",
                            n + 1,
                            p.parts
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn escapes() {
        assert_eq!(unescape("a\\nb\\u{2013}c\\\"d"), "a\nb–c\"d");
    }

    #[test]
    fn language_codes() {
        assert_eq!(Lang::from_code("fr_FR.UTF-8"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("ar"), Some(Lang::Ar));
        assert_eq!(Lang::from_code("de"), None);
        assert!(Lang::Ar.rtl() && !Lang::Fr.rtl());
    }
}
