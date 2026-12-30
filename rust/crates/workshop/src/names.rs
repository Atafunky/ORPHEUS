//! Workshop scripts in the client's language.
//!
//! The client exports a script with its own names: a Chinese client writes `规则` where an English
//! one writes `rule`. [`ScriptNames`] turns such a script into the English one the parser reads.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use serde::Deserialize;

/// How a script uses a word; it tells two meanings of one localized word apart.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ScriptNameUse {
    /// Opens a block or a list: `rule`, `actions`.
    Block,
    /// Takes arguments: `Health(...)`.
    Call,
    /// Stands alone: `Event Player`, `Team 1`.
    Plain,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct ScriptName {
    /// The word in the client's language.
    pub name: String,
    pub english: String,
    pub r#use: ScriptNameUse,
}

/// The words of the client's language that differ from the English ones.
#[derive(Clone, Debug, Default)]
pub struct ScriptNames {
    /// By first character, the longest name first.
    by_first: HashMap<char, Vec<ScriptName>>,
}

impl ScriptNames {
    pub fn new(names: impl IntoIterator<Item = ScriptName>) -> Self {
        let mut by_first: HashMap<char, Vec<ScriptName>> = HashMap::new();
        for mut name in names {
            name.name = one_quote(&name.name);
            if let Some(first) = name.name.chars().next() {
                if name.name != name.english {
                    by_first.entry(first).or_default().push(name);
                }
            }
        }
        for names in by_first.values_mut() {
            names.sort_by_key(|name| std::cmp::Reverse(name.name.len()));
        }
        Self { by_first }
    }

    /// `source` with the names of the client's language in English. Strings, comments, line breaks
    /// and the script's own variables stay as they are, and so does a script already in English.
    pub fn to_english<'a>(&self, source: &'a str) -> Cow<'a, str> {
        if self.by_first.is_empty() || is_english(source) {
            return Cow::Borrowed(source);
        }
        let own = own_names(source);
        let quoted = one_quote(source);
        let mut out = String::with_capacity(source.len());
        let mut pos = 0;
        while let Some(ch) = source[pos..].chars().next() {
            let len = verbatim_len(&source[pos..]);
            if len > 0 {
                out.push_str(&source[pos..pos + len]);
                pos += len;
                continue;
            }
            if !is_word(ch) && (ch.is_ascii() || !self.by_first.contains_key(&one_quote_char(ch))) {
                out.push(ch);
                pos += ch.len_utf8();
                continue;
            }
            let word = word_len(&source[pos..]).max(ch.len_utf8());
            let after_dot = out.ends_with('.');
            let called = source[pos + word..].trim_start().starts_with('(');
            let is_own = after_dot || (!called && own.contains(&source[pos..pos + word]));
            let len = match self.name_at(&quoted[pos..]) {
                Some(name) if !is_own => {
                    out.push_str(&name.english);
                    name.name.len()
                }
                _ => {
                    out.push_str(&source[pos..pos + word]);
                    word
                }
            };
            pos += len;
        }
        Cow::Owned(out)
    }

    /// The longest name `rest` starts with, in the meaning that fits what follows it.
    fn name_at(&self, rest: &str) -> Option<&ScriptName> {
        let names = self.by_first.get(&rest.chars().next()?)?;
        let longest = names.iter().find(|name| {
            rest.strip_prefix(name.name.as_str()).is_some_and(|after| {
                let ends_in_word = name.name.chars().next_back().is_some_and(is_word);
                !(ends_in_word && after.chars().next().is_some_and(is_word))
            })
        })?;
        let wanted = match rest[longest.name.len()..].trim_start().chars().next() {
            Some('{' | ':') => ScriptNameUse::Block,
            Some('(') => ScriptNameUse::Call,
            _ => ScriptNameUse::Plain,
        };
        names
            .iter()
            .filter(|name| name.name == longest.name)
            .find(|name| name.r#use == wanted)
            .or(Some(longest))
    }
}

/// Versions of the client disagree on which way the curly quotes around a word face. Both quotes
/// take the same number of bytes, so positions in the text stay.
fn one_quote(text: &str) -> String {
    text.chars().map(one_quote_char).collect()
}

fn one_quote_char(ch: char) -> char {
    if ch == '”' { '“' } else { ch }
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn word_len(text: &str) -> usize {
    text.find(|ch| !is_word(ch)).unwrap_or(text.len())
}

/// The length of the string or comment `text` starts with, or 0.
fn verbatim_len(text: &str) -> usize {
    if text.starts_with("//") {
        return text.find('\n').unwrap_or(text.len());
    }
    if let Some(body) = text.strip_prefix("/*") {
        return body.find("*/").map_or(text.len(), |end| end + 4);
    }
    if !text.starts_with('"') {
        return 0;
    }
    let mut escaped = false;
    for (index, ch) in text.char_indices().skip(1) {
        match ch {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return index + 1,
            _ => {}
        }
    }
    text.len()
}

/// Whether a rule of the script opens with the English `rule(`.
fn is_english(source: &str) -> bool {
    let mut pos = 0;
    while let Some(ch) = source[pos..].chars().next() {
        let rest = &source[pos..];
        let len = verbatim_len(rest);
        if len > 0 {
            pos += len;
        } else if is_word(ch) {
            let word = word_len(rest);
            if rest[..word].eq_ignore_ascii_case("rule")
                && rest[word..].trim_start().starts_with('(')
            {
                return true;
            }
            pos += word;
        } else {
            pos += ch.len_utf8();
        }
    }
    false
}

/// The variables and subroutines a script declares, one `0: Name` a line.
fn own_names(source: &str) -> HashSet<&str> {
    source
        .lines()
        .filter_map(|line| {
            let (index, name) = line.split_once(':')?;
            index.trim().parse::<u16>().ok()?;
            let name = name.trim();
            Some(&name[..word_len(name)])
        })
        .filter(|name| !name.is_empty())
        .collect()
}
