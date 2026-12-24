//! Serializable data used by the Java-class runtime filters
//! ([crate::rule::filter_java]): speller dictionaries, multitoken
//! suggestion tables, confusion pairs and compound part lists.
//!
//! All of this is built at compile time from LanguageTool's resources and
//! stored once per language (on [crate::rules::Rules]), mirroring how LT
//! keeps these as static instances in the filter classes.

use super::compound::{Compounds, Spelling};
use crate::utils::{automaton::Node, dictionary::Dictionary};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Flags for the casings of a word in the vocabulary, before the frequency.
const LOWER: u8 = 0x80;
const FIRST_UPPER: u8 = 0x40;
/// Any other casings follow after the first byte of the value, separated by a tab, e.g. "iPhone".
const OTHER: u8 = 0x20;
const FREQUENCY: u8 = 0x1f;

/// A speller vocabulary. Approximates LT's `MorfologikSpeller`.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct SpellerDict {
    /// Lowercased word -> casings and frequency,
    /// where frequency is morfologik's 0..=25 rank (higher = more frequent).
    words: Dictionary,
    /// Whether words can be joined, see [Compounds]. Most such words are not in the vocabulary.
    has_compounds: bool,
    /// Words which are wrong even if their parts are known.
    prohibited: Dictionary,
    prohibited_starts: Vec<String>,
    prohibited_ends: Vec<String>,
}

/// Uppercases the first character.
fn capitalize(word: &str) -> String {
    crate::utils::apply_to_first(word, |first| first.to_uppercase().collect())
}

/// All casings and the frequency of a word.
fn unpack(lower: &str, value: &[u8]) -> (Vec<String>, u8) {
    let mut forms = Vec::new();
    if value[0] & LOWER != 0 {
        forms.push(lower.to_string());
    }
    if value[0] & FIRST_UPPER != 0 {
        forms.push(capitalize(lower));
    }
    if value[0] & OTHER != 0 {
        let others = std::str::from_utf8(&value[1..]).expect("words are valid UTF-8");
        forms.extend(others.split('\t').map(|form| form.to_string()));
    }
    (forms, value[0] & FREQUENCY)
}

/// Which casings there are, by the value of a word.
fn spelling(value: &[u8]) -> Spelling {
    Spelling {
        lower: value[0] & LOWER != 0,
        upper: value[0] & FIRST_UPPER != 0,
    }
}

impl SpellerDict {
    /// Builds a dictionary from words and their frequencies.
    ///
    /// With `has_compounds`, words are left out if they consist of other words.
    #[cfg(any(feature = "compile", test))]
    pub(crate) fn new<'a>(
        words: impl Iterator<Item = (&'a str, u8)>,
        has_compounds: bool,
    ) -> Self {
        let mut values: HashMap<String, Vec<u8>> = HashMap::new();
        for (word, frequency) in words {
            let lower = word.to_lowercase();
            let is_lower = lower == word;
            let is_first_upper = !is_lower && capitalize(&lower) == word;
            let value = values.entry(lower).or_insert_with(|| vec![0]);
            value[0] = value[0] & !FREQUENCY | frequency.max(value[0] & FREQUENCY);
            if is_lower {
                value[0] |= LOWER;
            } else if is_first_upper {
                value[0] |= FIRST_UPPER;
            } else {
                if value[0] & OTHER != 0 {
                    value.push(b'\t');
                }
                value[0] |= OTHER;
                value.extend(word.as_bytes());
            }
        }

        if has_compounds {
            // The parts are shorter, so they are already checked. A part which is left out consists of parts itself.
            let mut by_length: Vec<String> = values.keys().cloned().collect();
            by_length.sort_unstable_by_key(|word| (word.len(), word.clone()));
            for word in by_length {
                let compounds = Compounds::new(|part: &str| values.get(part).map(|value| spelling(value)));
                let value = &values[&word];
                let Spelling { lower, upper } = spelling(value);
                let is_compound = value[0] & (FREQUENCY | OTHER) == 0
                    && (!upper || compounds.is_compound(&word, Spelling { upper, lower: false }))
                    && (!lower || compounds.is_compound(&word, Spelling { lower, upper: false }));
                if is_compound {
                    values.remove(&word);
                }
            }
        }

        SpellerDict {
            words: Dictionary::new(values),
            has_compounds,
            ..Default::default()
        }
    }

    /// Sets words which are always wrong. `start.*` and `.*end` stand for all words with this start or end.
    #[cfg(any(feature = "compile", test))]
    pub(crate) fn prohibit<'a>(&mut self, lines: impl Iterator<Item = &'a str>) {
        let mut words = Vec::new();
        for line in lines {
            if let Some(start) = line.strip_suffix(".*") {
                self.prohibited_starts.push(start.to_string());
            } else if let Some(end) = line.strip_prefix(".*") {
                self.prohibited_ends.push(end.to_string());
            } else {
                words.push((line.to_string(), vec![1]));
            }
        }
        self.prohibited = Dictionary::new(words);
    }

    /// Whether the word is always wrong.
    pub fn is_prohibited(&self, word: &str) -> bool {
        self.prohibited.contains_key(word)
            || self.prohibited_starts.iter().any(|start| word.starts_with(start.as_str()))
            || self.prohibited_ends.iter().any(|end| word.ends_with(end.as_str()))
    }

    /// Whether there are no words.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether the word is spelled correctly. Lowercase words can also be written with uppercase letters.
    pub fn is_known(&self, word: &str) -> bool {
        let lower = word.to_lowercase();
        let is_lower = lower == word;
        let is_first_upper = !is_lower && capitalize(&lower) == word;
        let is_upper = !is_lower && word.to_uppercase() == word;
        if let Some(value) = self.words.get(&lower) {
            let known = spelling(&value);
            if known.lower && (is_lower || is_first_upper || is_upper)
                || known.upper && (is_first_upper || is_upper)
                || value[0] & OTHER != 0 && unpack(&lower, &value).0.iter().any(|form| form == word)
            {
                return true;
            }
        }
        self.has_compounds
            && (is_lower || is_first_upper || is_upper)
            && self.compounds().is_compound(
                &lower,
                Spelling {
                    lower: is_lower || is_upper,
                    upper: is_first_upper || is_upper,
                },
            )
    }

    fn compounds(&self) -> Compounds<impl Fn(&str) -> Option<Spelling> + '_> {
        Compounds::new(move |word: &str| self.words.get(word).map(|value| spelling(&value)))
    }

    /// Finds corrections of a wrong word, the best first.
    pub fn suggest(&self, word: &str, max_distance: usize) -> Vec<String> {
        let mut found = self.search(word, max_distance, false);
        if self.has_compounds {
            found.extend(self.suggest_compounds(word));
        }
        Self::ranked(found)
    }

    /// Finds corrections of a wrong word with several parts, in which one part has one mistake.
    fn suggest_compounds(&self, word: &str) -> Vec<(usize, u8, String)> {
        let lower = word.to_lowercase();
        let is_upper = lower != word;
        let spelling = Spelling {
            upper: is_upper,
            lower: !is_upper,
        };
        let compounds = self.compounds();
        let mut candidates = std::collections::HashSet::new();
        for (index, _) in lower.char_indices().skip(3) {
            let (head, tail) = lower.split_at(index);
            if tail.chars().count() < 3 {
                break;
            }
            let is_tail = self.words.contains_key(tail) || compounds.is_compound(tail, spelling);
            if is_tail {
                for (_, _, form) in self.search(head, 1, false) {
                    candidates.insert(format!("{}{}", form.to_lowercase(), tail));
                }
            }
            if self.words.contains_key(head) || compounds.is_compound(head, spelling) {
                for (_, _, form) in self.search(tail, 1, false) {
                    candidates.insert(format!("{}{}", head, form.to_lowercase()));
                }
            }
        }
        let mut candidates: Vec<_> = candidates
            .into_iter()
            .filter(|candidate| compounds.is_compound(candidate, spelling))
            .map(|candidate| (1, 0, if is_upper { capitalize(&candidate) } else { candidate }))
            .collect();
        candidates.sort();
        candidates
    }

    /// Finds words within `max_distance` Damerau-Levenshtein (OSA) edits of
    /// `word`. Ordered like morfologik's `Speller`: by edit distance, then by
    /// descending dictionary frequency; ties are in alphabetical order.
    pub fn find_similar(&self, word: &str, max_distance: usize) -> Vec<String> {
        self.find_similar_opt(word, max_distance, false)
    }

    /// Like [SpellerDict::find_similar] with morfologik's `ignore-diacritics`
    /// option: comparisons run on diacritics-stripped forms.
    pub fn find_similar_ignoring_diacritics(
        &self,
        word: &str,
        max_distance: usize,
    ) -> Vec<String> {
        self.find_similar_opt(word, max_distance, true)
    }

    fn find_similar_opt(
        &self,
        word: &str,
        max_distance: usize,
        ignore_diacritics: bool,
    ) -> Vec<String> {
        Self::ranked(self.search(word, max_distance, ignore_diacritics))
    }

    /// Sorts by ascending distance, then by descending frequency.
    fn ranked(mut found: Vec<(usize, u8, String)>) -> Vec<String> {
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        let mut forms: Vec<String> = Vec::new();
        for (_, _, form) in found {
            if !forms.contains(&form) {
                forms.push(form);
            }
        }
        forms
    }

    fn search(
        &self,
        word: &str,
        max_distance: usize,
        ignore_diacritics: bool,
    ) -> Vec<(usize, u8, String)> {
        let lower = word.to_lowercase();
        let word = if ignore_diacritics {
            remove_diacritics(&lower)
        } else {
            lower
        };
        let mut search = SimilarSearch {
            word: word.chars().collect(),
            max_distance,
            ignore_diacritics,
            key: Vec::new(),
            char_start: 0,
            chars: Vec::new(),
            rows: vec![(0..=word.chars().count()).collect()],
            found: Vec::new(),
        };
        if let Some(root) = self.words.root() {
            search.visit(root);
        }
        search.found
    }
}

/// A search for all keys with a restricted Damerau-Levenshtein distance of at most `max_distance`.
///
/// The table of distances is filled along each path through the dictionary, so work for equal starts of words is only
/// done once, and a path is left as soon as all distances are too large.
struct SimilarSearch {
    word: Vec<char>,
    max_distance: usize,
    ignore_diacritics: bool,
    /// The current path.
    key: Vec<u8>,
    /// Where the last, possibly incomplete character of the path starts.
    char_start: usize,
    chars: Vec<char>,
    /// For the start of the path up to each character, the distances to each start of the word.
    rows: Vec<Vec<usize>>,
    /// Distance, frequency and form.
    found: Vec<(usize, u8, String)>,
}

impl SimilarSearch {
    fn visit(&mut self, node: Node) {
        if let Some(values) = Dictionary::values(node) {
            let distance = self.rows[self.chars.len()][self.word.len()];
            if distance > 0 && distance <= self.max_distance {
                let key = std::str::from_utf8(&self.key).expect("keys are valid UTF-8");
                let (forms, frequency) = unpack(key, &Dictionary::first(values));
                for form in forms {
                    self.found.push((distance, frequency, form));
                }
            }
        }

        for (byte, target) in node {
            // the separator has the lowest value, its target are the values
            let target = match target {
                Some(target) if byte != 0 => target,
                _ => continue,
            };
            self.key.push(byte);
            match std::str::from_utf8(&self.key[self.char_start..]) {
                Ok(char) => {
                    let char = char.chars().next().expect("there is at least one byte");
                    let char = if self.ignore_diacritics {
                        remove_diacritic(char)
                    } else {
                        char
                    };
                    let char_start = self.char_start;
                    if self.push(char) {
                        self.char_start = self.key.len();
                        self.visit(target);
                        self.char_start = char_start;
                    }
                    self.chars.pop();
                }
                // the character is not complete yet
                Err(_) => self.visit(target),
            }
            self.key.pop();
        }
    }

    /// Adds a row for one more character. Returns whether longer paths can still be similar enough.
    fn push(&mut self, char: char) -> bool {
        self.chars.push(char);
        let count = self.chars.len();
        if self.rows.len() == count {
            self.rows.push(vec![0; self.word.len() + 1]);
        }
        let max_distance = self.max_distance;
        let (before, row) = self.rows.split_at_mut(count);
        let previous = &before[count - 1];
        let row = &mut row[0];

        row[0] = count;
        for i in 1..=self.word.len() {
            let cost = (self.word[i - 1] != char) as usize;
            let mut distance = (row[i - 1] + 1)
                .min(previous[i] + 1)
                .min(previous[i - 1] + cost);
            // swapped characters
            if i > 1
                && count > 1
                && self.word[i - 2] == char
                && self.word[i - 1] == self.chars[count - 2]
            {
                distance = distance.min(before[count - 2][i - 2] + 1);
            }
            row[i] = distance;
        }
        // the next row can also continue from the previous one, with swapped characters
        row.iter().any(|distance| *distance <= max_distance)
            || previous.iter().any(|distance| *distance < max_distance)
    }
}

/// Restricted Damerau-Levenshtein (optimal string alignment) distance.
pub fn osa_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());

    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }

    let mut prev_prev = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];

    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let mut d = (curr[j - 1] + 1).min(prev[j] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(prev_prev[j - 2] + 1);
            }
            curr[j] = d;
        }
        prev_prev.copy_from_slice(&prev);
        prev.copy_from_slice(&curr);
    }

    prev[m]
}

/// Plain Levenshtein distance (as used by `MultitokenSpeller`).
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());

    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }

    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];

    for i in 1..=n {
        curr[0] = i;
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (curr[j - 1] + 1).min(prev[j] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[m]
}

/// Mirrors LT's `MultitokenSpeller`: a naive multiword speller that provides
/// suggestions for multitoken expressions from word lists.
///
/// The entries are normalized keys with the original lines as values.
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(transparent)]
pub struct MultitokenSuggester(Dictionary);

/// Marks a line which is its key with the first character of each word in uppercase.
const TITLE_CASE: u8 = 1;

/// Uppercases the first character of each word.
fn title_case(key: &str) -> String {
    let words: Vec<_> = key.split(' ').map(capitalize).collect();
    words.join(" ")
}

impl MultitokenSuggester {
    /// Builds a suggester from pairs of normalized key and original line.
    #[cfg(any(feature = "compile", test))]
    pub(crate) fn new(lines: &[(String, String)]) -> Self {
        let entries = lines.iter().map(|(key, line)| {
            if title_case(key) == *line {
                (key.clone(), vec![TITLE_CASE])
            } else {
                (key.clone(), line.clone().into_bytes())
            }
        });
        MultitokenSuggester(Dictionary::new(entries))
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Calls the function with each normalized key that starts with the same character and its original lines, in
    /// ascending order, until it returns `false`.
    pub(crate) fn for_each_similar(
        &self,
        normalized: &str,
        mut visit: impl FnMut(&str, &[String]) -> bool,
    ) {
        let first = match normalized.chars().next() {
            Some(first) => first,
            None => return,
        };
        let mut current: Option<(String, Vec<String>)> = None;
        let mut stopped = false;
        self.0.for_each_entry(&first.to_string(), |rest, value| {
            let key = format!("{}{}", first, rest);
            let line = match value {
                [TITLE_CASE] => title_case(&key),
                line => String::from_utf8_lossy(line).into_owned(),
            };
            match &mut current {
                Some((current_key, lines)) if *current_key == key => lines.push(line),
                _ => {
                    let previous = current.replace((key, vec![line]));
                    stopped = previous.map_or(false, |(key, lines)| !visit(&key, &lines));
                }
            }
            !stopped
        });
        if let (Some((key, lines)), false) = (current, stopped) {
            visit(&key, &lines);
        }
    }

    /// Normalization used for keys: lowercase, remove diacritics, `-` -> space.
    pub fn normalize_key(word: &str) -> String {
        remove_diacritics(&word.to_lowercase()).replace('-', " ")
    }
}

/// Removes common Latin diacritics (mirrors `StringTools.removeDiacritics`
/// closely enough for key normalization).
pub fn remove_diacritics(s: &str) -> String {
    s.chars().map(remove_diacritic).collect()
}

/// Removes the diacritic of a character. Characters with a diacritic also become lowercase.
fn remove_diacritic(char: char) -> char {
    match char {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'ā' | 'Á' | 'À' | 'Â' | 'Ä' | 'Ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' | 'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ý' | 'ÿ' | 'Ý' => 'y',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        'š' | 'Š' => 's',
        'ž' | 'Ž' => 'z',
        _ => char,
    }
}

/// Whether the string contains any character with a diacritic.
pub fn has_diacritics(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower != remove_diacritics(&lower)
}

/// All auxiliary data the Java filters need, built per language at compile time.
#[derive(Serialize, Deserialize, Default)]
pub struct FilterData {
    pub speller: Option<SpellerDict>,
    /// The spell checker of the languages which use Morfologik, instead of `speller`
    pub(crate) spelling: Option<super::spelling::Spelling>,
    pub multitoken: Option<MultitokenSuggester>,
    /// `wrong-form` (lowercased) -> `[(correct form, postag)]`
    pub confusion_pairs: Option<HashMap<String, Vec<(String, String)>>>,
    /// German `addedCompound.txt`: part1 (lowercase) -> [part2 (lowercase)]
    pub added_compound: Option<HashMap<String, Vec<String>>>,
    /// Whether the MultitokenSpellerFilter should additionally check the
    /// plain speller (LT does this for en/de/pt/nl).
    #[serde(default)]
    pub multitoken_speller_check: bool,
    /// LT `AbstractSimpleReplaceRule2` table (`filters/replace.txt`):
    /// phrase-level `wrong=correct` pairs, matched case-sensitively with
    /// sub-rule ids derived from the wrong phrase (e.g.
    /// `NL_SIMPLE_REPLACE_DUR`).
    #[serde(default)]
    pub simple_replace: Option<SimpleReplaceTable>,
}

/// Wrong phrases indexed by their first word, with the id prefix the
/// language's SimpleReplaceRule uses (`NL_SIMPLE_REPLACE` for nl).
fn default_true() -> bool { true }

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct SimpleReplaceTable {
    pub prefix: String,
    /// Whether sub-rule ids get the wrong-phrase suffix (nl's
    /// AbstractSimpleReplaceRule2 does, en's older one does not)
    #[serde(default = "default_true")]
    pub sub_ids: bool,
    /// first word of the wrong phrase -> [(wrong phrase, correct phrases)]
    pub by_first_word: HashMap<String, Vec<(String, Vec<String>)>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_words() {
        let words = [("Haus", 1), ("iPhone", 2), ("NATO", 3), ("gehen", 4), ("Weg", 1), ("weg", 9)];
        let speller = SpellerDict::new(words.iter().copied(), false);
        for word in ["Haus", "HAUS", "iPhone", "NATO", "gehen", "Gehen", "weg", "Weg"].iter() {
            assert!(speller.is_known(word), "{}", word);
        }
        for word in ["haus", "Iphone", "nato", "gEhen", "hau", "Hausweg", ""].iter() {
            assert!(!speller.is_known(word), "{}", word);
        }
        assert_eq!(speller.find_similar("weeg", 1), ["weg", "Weg"]);
    }

    #[test]
    fn compounds() {
        let words = ["Haus", "Tür", "Schlüssel", "Haustür", "Haustürschlüssel", "Hausschuh"];
        let speller = SpellerDict::new(words.iter().map(|word| (*word, 0)), true);
        assert!(speller.words.contains_key("hausschuh"));
        assert!(!speller.words.contains_key("haustür") && !speller.words.contains_key("haustürschlüssel"));
        for word in words.iter() {
            assert!(speller.is_known(word), "{}", word);
        }
        assert!(speller.is_known("Hausschlüssel") && !speller.is_known("hausschlüssel"));
        assert_eq!(speller.suggest("Hausschlüsel", 2), ["Hausschlüssel"]);
        assert_eq!(speller.suggest("Huasschlüssel", 2), ["Hausschlüssel"]);
    }

    #[test]
    fn similar_words() {
        let words = [
            ("Haus", 1),
            ("Häuser", 2),
            ("Maus", 9),
            ("iPhone", 2),
            ("NATO", 3),
            ("über", 3),
            ("the", 20),
            ("toe", 1),
        ];
        let speller = SpellerDict::new(words.iter().copied(), false);
        assert_eq!(speller.find_similar("Hauss", 1), ["Haus"]);
        assert_eq!(speller.find_similar("aus", 1), ["Maus", "Haus"]);
        assert_eq!(speller.find_similar("teh", 1), ["the"]);
        assert_eq!(speller.find_similar("natoo", 1), ["NATO"]);
        assert_eq!(speller.find_similar("ihpone", 1), ["iPhone"]);
        assert_eq!(speller.find_similar("uber", 1), ["über"]);
        assert!(speller.find_similar_ignoring_diacritics("uber", 1).is_empty());
        assert_eq!(speller.find_similar_ignoring_diacritics("hauserr", 1), ["Häuser"]);

        // the same as comparing with every word
        for word in ["hsua", "huaser", "thoe", "nat", "ünter", "pihon"].iter() {
            for max_distance in 1..=3 {
                let mut expected: Vec<_> = words
                    .iter()
                    .map(|(other, _)| other.to_string())
                    .filter(|other| osa_distance(word, &other.to_lowercase()) <= max_distance)
                    .collect();
                let mut found = speller.find_similar(word, max_distance);
                expected.sort();
                found.sort();
                assert_eq!(found, expected);
            }
        }
    }

    #[test]
    fn multitoken_lines() {
        let line = |line: &str| (MultitokenSuggester::normalize_key(line), line.to_string());
        let lines = [line("New York"), line("new york"), line("São Paulo"), line("Ad-hoc x")];
        let suggester = MultitokenSuggester::new(&lines);
        let mut found = Vec::new();
        suggester.for_each_similar("nxx", |key, lines| {
            found.push((key.to_string(), lines.to_vec()));
            true
        });
        assert_eq!(
            found,
            [("new york".to_string(), vec!["New York".to_string(), "new york".to_string()])]
        );
    }
}
