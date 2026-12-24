//! Rules which only look up words or phrases in a list, like compounds which are written with a hyphen.
//! Ports of the abstract Java rules of [LanguageTool](https://languagetool.org) (LGPL 2.1 or later) which these rules of
//! several languages extend.

use super::filter_data::SpellerDict;
use crate::types::*;
use crate::utils::{apply_to_first, is_uppercase};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a list contains
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    /// `AbstractSimpleReplaceRule`: wrong words, also as lemma
    Words,
    /// `AbstractSimpleReplaceRule2`: wrong phrases in any case. Has the message.
    Phrases(&'static str),
    /// `AbstractCompoundRule`: words which should not be separate, with a mark for the correct spelling
    Compounds,
    /// `AbstractSpecificCaseRule`: phrases with their correct case
    Cases,
    /// The lists of Ukrainian have more exceptions, see [super::ukrainian::replace]
    Ukrainian,
}

/// The ID, file and kind of the lists of a language
pub(crate) fn lists_of(language: &str) -> &'static [(&'static str, &'static str, Kind)] {
    match language {
        "be" => &[
            (
                "BE_SIMPLE_REPLACE",
                "replace.txt",
                Kind::Phrases("«$match» — памылка, нелітаратурны выраз або прастамоўе, правільна: $suggestions"),
            ),
            ("BE_SPECIFIC_CASE", "specific_case.txt", Kind::Cases),
        ],
        "el" => &[
            ("GREEK_HOMONYMS_REPLACE", "replace.txt", Kind::Phrases("Μήπως εννοούσατε $suggestions?")),
            (
                "EL_REDUNDANCY_REPLACE",
                "redundancies.txt",
                Kind::Phrases("'$match' είναι πλεονασμός. Γενικά, είναι προτιμότερο το: $suggestions"),
            ),
            ("EL_SPECIFIC_CASE", "specific_case.txt", Kind::Cases),
        ],
        "ru" => &[
            ("RU_COMPOUNDS", "compounds.txt", Kind::Compounds),
            ("RU_SIMPLE_REPLACE", "replace.txt", Kind::Phrases("«$match» — просторечие, исправление: $suggestions")),
            ("RU_SPECIFIC_CASE", "specific_case.txt", Kind::Cases),
        ],
        "sk" => &[("SK_COMPOUNDS", "compounds.txt", Kind::Compounds)],
        "sr" => &[
            ("SR_EKAVIAN_SIMPLE_GRAMMAR_REPLACE_RULE", "replace-grammar.txt", Kind::Words),
            ("SR_EKAVIAN_SIMPLE_STYLE_REPLACE_RULE", "replace-style.txt", Kind::Words),
        ],
        "uk" => &[
            ("UK_SIMPLE_REPLACE", "replace.txt", Kind::Ukrainian),
            ("UK_SIMPLE_REPLACE_SOFT", "replace_soft.txt", Kind::Ukrainian),
            ("UK_SIMPLE_REPLACE_RENAMED", "replace_renamed.txt", Kind::Ukrainian),
        ],
        _ => &[],
    }
}

/// A dictionary as one text with a line of key, tab and value for each entry, sorted by key.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Table {
    lines: String,
    /// Where the lines start
    #[serde(skip)]
    starts: OnceCell<Vec<u32>>,
}

impl Table {
    pub fn new(entries: &BTreeMap<String, String>) -> Self {
        Table {
            lines: entries.iter().map(|(key, value)| format!("{}\t{}\n", key, value)).collect(),
            starts: OnceCell::new(),
        }
    }

    /// The first entry with a key which is not smaller
    fn first_from(&self, key: &str) -> Option<(&str, &str)> {
        let starts = self.starts.get_or_init(|| {
            let mut start = 0;
            self.lines
                .split_inclusive('\n')
                .map(|line| {
                    start += line.len() as u32;
                    start - line.len() as u32
                })
                .collect()
        });
        let entry = |start: u32| self.lines[start as usize..].split('\n').next().and_then(|line| line.split_once('\t'));
        let index = starts.partition_point(|start| entry(*start).map_or(false, |(other, _)| other < key));
        entry(*starts.get(index)?)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.first_from(key).filter(|(other, _)| *other == key).map(|(_, value)| value)
    }

    fn has_prefix(&self, prefix: &str) -> bool {
        self.first_from(prefix).map_or(false, |(key, _)| key.starts_with(prefix))
    }
}

/// The lists of a language by the ID of the rule
pub(crate) type Lists = BTreeMap<String, Table>;

pub(crate) fn uppercase_first(text: &str) -> String {
    apply_to_first(text, |first| first.to_uppercase().collect())
}

pub(crate) fn starts_uppercase(text: &str) -> bool {
    text.starts_with(char::is_uppercase)
}

pub(crate) fn has_chunk(token: &Token, name: &str) -> bool {
    token.chunks().iter().any(|chunk| chunk == name)
}

pub(crate) fn is_immunized(token: &Token) -> bool {
    has_chunk(token, "_immunized")
}

pub(crate) fn match_of(id: &str, message: String, tokens: &[Token], replacements: Vec<String>) -> Suggestion {
    let span = Span::from_positions(tokens[0].span().start(), tokens[tokens.len() - 1].span().end());
    Suggestion::new(id.to_string(), message, span, replacements)
}

/// The matches of all lists of the language
pub(crate) fn apply(
    sentence: &Sentence,
    language: Option<&str>,
    lists: &Lists,
    speller: Option<&SpellerDict>,
) -> Vec<Suggestion> {
    let mut matches = Vec::new();
    for (id, _, kind) in language.map_or(&[][..], lists_of) {
        let table = match lists.get(*id) {
            Some(table) => table,
            None => continue,
        };
        let tokens = sentence.tokens();
        match kind {
            Kind::Words => words(id, table, tokens, &mut matches),
            Kind::Phrases(message) => matches.extend(phrases(id, message, table, tokens)),
            Kind::Compounds => compounds(id, table, sentence, &mut matches),
            Kind::Cases => cases(id, table, tokens, &mut matches),
            Kind::Ukrainian => super::ukrainian::replace::apply(id, table, speller, sentence, &mut matches),
        }
    }
    matches
}

/// The corrections of a word, or of its lemmas
pub(crate) fn corrections<'a>(table: &'a Table, token: &Token, ignores_case: bool) -> Vec<&'a str> {
    let text = token.word().as_str();
    let found = table.get(text).or_else(|| if ignores_case { table.get(&text.to_lowercase()) } else { None });
    let mut corrections: Vec<&str> = match found {
        Some(corrections) => corrections.split('|').collect(),
        None => {
            let readings = token.word().tags().iter().filter(|reading| !matches!(reading.pos().as_str(), "" | "UNKNOWN"));
            readings
                .filter_map(|reading| table.get(reading.lemma().as_str()))
                .flat_map(|corrections| corrections.split('|'))
                .collect()
        }
    };
    let mut known = std::collections::HashSet::new();
    corrections.retain(|correction| known.insert(*correction));
    corrections
}

/// The corrections in the case of the word, without the word itself
pub(crate) fn adjust_case(corrections: &[&str], text: &str, ignores_case: bool) -> Vec<String> {
    let mut replacements: Vec<String> = if is_uppercase(text) {
        corrections.iter().map(|correction| correction.to_uppercase()).collect()
    } else {
        corrections.iter().map(|correction| correction.to_string()).collect()
    };
    replacements.retain(|replacement| replacement != text);
    if ignores_case && starts_uppercase(text) {
        replacements = replacements.iter().map(|replacement| uppercase_first(replacement)).collect();
    }
    replacements
}

/// `AbstractSimpleReplaceRule`
fn words(id: &str, table: &Table, tokens: &[Token], matches: &mut Vec<Suggestion>) {
    for token in tokens {
        if is_immunized(token) || has_chunk(token, "_ignore_spelling") {
            continue;
        }
        let text = token.word().as_str();
        let replacements = adjust_case(&corrections(table, token, false), text, false);
        if !replacements.is_empty() {
            let message = format!("„{}“ → „{}“.", text, replacements.join(", "));
            matches.push(match_of(id, message, std::slice::from_ref(token), replacements));
        }
    }
}

/// `AbstractSimpleReplaceRule2`, only the longest phrase is found
fn phrases(id: &str, message: &str, table: &Table, tokens: &[Token]) -> Vec<Suggestion> {
    let is_word = |token: &&Token| {
        let text = token.word().as_str();
        let mut chars = text.chars();
        let is_symbol = chars.next().map_or(true, |char| !char.is_alphabetic()) && chars.next().is_none();
        !is_symbol && !text.chars().any(char::is_numeric)
    };
    let sentence_start = tokens.iter().take_while(|token| !is_word(token)).count();
    let mut matches: Vec<Suggestion> = Vec::new();

    for first in sentence_start..tokens.len() {
        let mut original = String::new();
        for last in first..tokens.len() {
            if last > first && tokens[last].has_space_before() {
                original.push(' ');
            }
            original.push_str(tokens[last].word().as_str());
            let key = original.to_lowercase();
            if !table.has_prefix(&key) {
                break;
            }
            let entry = match table.get(&key) {
                Some(entry) => entry,
                None => continue,
            };
            let (corrections, own_message) = match entry.split_once('\t') {
                Some((corrections, message)) => (corrections, Some(message)),
                None => (entry, None),
            };
            let corrections: Vec<&str> = corrections.split('|').collect();
            let replacements = phrase_replacements(&corrections, &original, first == sentence_start);
            if replacements.is_empty() {
                continue;
            }
            let message = match own_message {
                Some(message) => message.to_string(),
                None => message.replace("$match", &original).replace("$suggestions", &corrections.join(", ")),
            };
            let found = match_of(id, message, &tokens[first..=last], replacements);
            if let Some(previous) = matches.last() {
                let (previous, span) = (previous.span().char(), found.span().char());
                if previous.start <= span.start && previous.end >= span.end {
                    continue;
                }
                if previous.start >= span.start && previous.end <= span.end {
                    matches.pop();
                }
            }
            matches.push(found);
        }
    }
    matches
}

fn phrase_replacements(corrections: &[&str], original: &str, starts_sentence: bool) -> Vec<String> {
    let first_word = |text: &str| text.split(' ').next().unwrap_or("").to_string();
    let is_camel_case = |word: &str| {
        let is_mixed = word.chars().any(char::is_lowercase) && word.chars().skip(1).any(char::is_uppercase);
        is_mixed && !word.contains('-')
    };
    let keeps_case = corrections.iter().any(|correction| is_camel_case(&first_word(correction)));
    let original_word = first_word(original);
    let is_capitalized = starts_uppercase(&original_word) && !original_word.chars().skip(1).any(char::is_uppercase);

    let mut replacements: Vec<String> = Vec::new();
    for correction in corrections {
        let replacement = if is_uppercase(original) {
            correction.to_uppercase()
        } else if !keeps_case && (starts_sentence || is_capitalized) {
            uppercase_first(correction)
        } else {
            correction.to_string()
        };
        if replacement == original {
            return Vec::new();
        }
        if *correction != original && !replacements.contains(&replacement) {
            replacements.push(replacement);
        }
    }
    replacements
}

/// How many words a compound can have
const MAX_COMPOUND_WORDS: usize = 5;

/// `AbstractCompoundRule`
fn compounds(id: &str, table: &Table, sentence: &Sentence, matches: &mut Vec<Suggestion>) {
    let tokens: Vec<&Token> = sentence.iter().filter(|token| !is_immunized(token)).collect();
    let mut last_start = None;

    for first in 0..tokens.len() {
        // the phrase at the start of the sentence can be found with its first letter in lowercase
        let mut found = None;
        if first == 0 {
            let counts = 1..=(MAX_COMPOUND_WORDS - 1).min(tokens.len());
            found = counts.filter_map(|count| compound(table, &tokens[..count], true)).next();
        }
        if found.is_none() {
            let counts = 1..=MAX_COMPOUND_WORDS.min(tokens.len() - first);
            found = counts.rev().filter_map(|count| compound(table, &tokens[first..first + count], false)).next();
        }
        if let Some((last, replacements)) = found {
            let start = tokens[first].span().start();
            if last_start != Some(start) {
                let span = Span::from_positions(start, last.span().end());
                let message = if replacements.iter().any(|replacement| replacement.contains('-')) {
                    "This is usually written with a hyphen."
                } else {
                    "This is usually written as one word."
                };
                matches.push(Suggestion::new(id.to_string(), message.to_string(), span, replacements));
            }
            last_start = Some(start);
        }
    }
}

/// The correct spellings if the words are in the list
fn compound<'a>(
    table: &Table,
    tokens: &[&'a Token<'a>],
    starts_sentence: bool,
) -> Option<(&'a Token<'a>, Vec<String>)> {
    let mut original = String::new();
    for token in tokens {
        if token.has_space_before() && !original.is_empty() {
            original.push(' ');
        }
        original.push_str(token.word().as_str());
    }
    // a hyphen at the start becomes a space, so it is not part of a compound
    let mut key = original.replace(" - ", " ").replace('-', " ");
    while key.contains("  ") {
        key = key.replace("  ", " ");
    }
    if starts_sentence {
        key = apply_to_first(&key, |first| first.to_lowercase().collect());
    }

    let mark = table.get(&key)?;
    let has_hyphen = matches!(mark, "" | "*" | "$");
    let is_joined = matches!(mark, "" | "+" | "?" | "$");
    if has_hyphen && !original.contains(' ') {
        return None;
    }
    let mut replacements = Vec::new();
    let with_hyphen = original.replace(' ', "-");
    if has_hyphen {
        replacements.push(with_hyphen.clone());
    }
    let has_uppercase_part = original.split(' ').any(|part| part != "-" && is_uppercase(part));
    if is_joined && !has_uppercase_part {
        let lowercases_parts = matches!(mark, "?" | "$");
        let parts = original.split(|char| char == '-' || char == ' ').enumerate();
        replacements.push(
            parts
                .map(|(i, part)| {
                    if i > 0 && lowercases_parts {
                        apply_to_first(part, |first| first.to_lowercase().collect())
                    } else {
                        part.to_string()
                    }
                })
                .collect(),
        );
    }
    if key.split(' ').next().map_or(false, |part| part.chars().count() == 1) {
        replacements = vec![with_hyphen];
    }
    for replacement in &mut replacements {
        while replacement.contains("--") {
            *replacement = replacement.replace("--", "-");
        }
    }
    replacements.retain(|replacement| *replacement != original);
    if replacements.is_empty() {
        return None;
    }
    Some((tokens[tokens.len() - 1], replacements))
}

/// `AbstractSpecificCaseRule`
fn cases(id: &str, table: &Table, tokens: &[Token], matches: &mut Vec<Suggestion>) {
    for first in 0..tokens.len() {
        let mut phrase = String::new();
        for last in first..tokens.len() {
            if last > first {
                phrase.push(' ');
            }
            phrase.push_str(tokens[last].word().as_str());
            let key = phrase.to_lowercase();
            if !table.has_prefix(&key) {
                break;
            }
            let correction = match table.get(&key) {
                Some(correction) if correction != phrase && !is_uppercase(&phrase) => correction,
                _ => continue,
            };
            if first > 0 || starts_uppercase(correction) {
                let message = "The particular expression should follow the suggested capitalization.".to_string();
                matches.push(match_of(id, message, &tokens[first..=last], vec![correction.to_string()]));
            }
        }
    }
}

#[cfg(feature = "compile")]
mod compile {
    use super::*;
    use std::{io, path::Path};

    /// Reads the lists of a language from `java` in its build directory.
    pub(crate) fn read_lists(language: &str, directory: &Path) -> io::Result<Lists> {
        let mut lists = Lists::new();
        for (id, file, kind) in lists_of(language) {
            let path = directory.join(file);
            if path.exists() {
                let mut entries = entries(*kind, &fs_err::read_to_string(path)?);
                if *id == "UK_SIMPLE_REPLACE" {
                    let participles = fs_err::read_to_string(directory.join("derivats.txt"))?;
                    add_participles(&participles, &mut entries);
                }
                lists.insert(id.to_string(), Table::new(&entries));
            }
        }
        Ok(lists)
    }

    /// Adds the adverbial participles of wrong verbs, from lines of a participle and its verbs.
    fn add_participles(participles: &str, entries: &mut BTreeMap<String, String>) {
        let ending = |word: &str| word.chars().rev().take(3).collect::<String>();
        let mut by_verb: BTreeMap<(&str, String), &str> = BTreeMap::new();
        let mut wrong: Vec<(&str, Vec<String>)> = Vec::new();
        let lines = || participles.lines().map(|line| line.split(' '));
        for mut words in lines() {
            let participle = words.next().unwrap_or("");
            for verb in words {
                by_verb.entry((verb, ending(participle))).or_insert(participle);
            }
        }
        for mut words in lines() {
            let participle = words.next().unwrap_or("");
            let corrections: Vec<String> = words
                .filter_map(|verb| entries.get(verb))
                .flat_map(|corrections| corrections.split('|'))
                .map(|verb| by_verb.get(&(verb, ending(participle))).map_or(verb, |word| *word).to_string())
                .collect();
            if !corrections.is_empty() {
                wrong.push((participle, corrections));
            }
        }
        for (participle, corrections) in wrong {
            entries.entry(participle.to_string()).or_insert_with(|| corrections.join("|"));
        }
    }

    fn entries(kind: Kind, text: &str) -> BTreeMap<String, String> {
        let mut entries = BTreeMap::new();
        for line in text.lines().map(|line| line.trim_start_matches('\u{feff}')) {
            let without_comment = line.split('#').next().unwrap_or("").trim();
            if without_comment.is_empty() {
                continue;
            }
            match kind {
                Kind::Compounds => {
                    let is_mark = |char: char| matches!(char, '+' | '*' | '?' | '$');
                    let words = without_comment.trim_end_matches(is_mark);
                    entries.insert(words.replace('-', " "), without_comment[words.len()..].to_string());
                }
                Kind::Cases => {
                    entries.insert(without_comment.to_lowercase(), without_comment.to_string());
                }
                Kind::Words | Kind::Phrases(_) | Kind::Ukrainian => {
                    let line = if kind == Kind::Words { line } else { without_comment };
                    if let Some((wrong, correct)) = line.split_once('=').filter(|_| !line.starts_with('#')) {
                        for wrong in wrong.trim().split('|') {
                            let is_any_case = matches!(kind, Kind::Phrases(_));
                            let wrong = if is_any_case { wrong.to_lowercase() } else { wrong.to_string() };
                            entries.insert(wrong, correct.trim().to_string());
                        }
                    }
                }
            }
        }
        entries
    }
}
#[cfg(feature = "compile")]
pub(crate) use compile::read_lists;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table() {
        let words = [("конференц зал", "*"), ("кое где", "*"), ("a", "")];
        let entries = words.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        let table = Table::new(&entries);
        assert_eq!(table.get("кое где"), Some("*"));
        assert_eq!(table.get("a"), Some(""));
        assert_eq!(table.get("кое"), None);
        assert_eq!(table.get("я"), None);
        assert!(table.has_prefix("кое"));
        assert!(!table.has_prefix("кор"));
        assert!(!Table::default().has_prefix("a"));
    }

    #[test]
    fn case_of_phrases() {
        assert_eq!(phrase_replacements(&["эспрессо"], "Экспрессо", false), ["Эспрессо"]);
        assert_eq!(phrase_replacements(&["эспрессо"], "ЭКСПРЕССО", false), ["ЭСПРЕССО"]);
        assert!(phrase_replacements(&["нибудь"], "нибудь", false).is_empty());
    }
}
