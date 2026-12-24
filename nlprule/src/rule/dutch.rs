//! Dutch compounds, which are accepted by the speller. Port of LanguageTool's `CompoundAcceptor` and
//! `MorfologikDutchSpellerRule` (LGPL 2.1 or later).
//!
//! The first parts are not only those of LanguageTool's lists, but all which its dictionary has in many compounds,
//! because the vocabulary does not contain compounds which consist of known parts.

use super::filter_data::SpellerDict;
use crate::tokenizer::{dutch::without_emphasis, tag::Tagger};
use crate::utils::apply_to_first;

/// The part can be the start of a compound.
pub(crate) const START: u8 = 1;
/// The part ends with a hyphen, and any word can follow.
pub(crate) const HYPHEN_START: u8 = 2;
/// An abbreviation with its usual casing, which can be followed by a hyphen and any word.
pub(crate) const ABBREVIATION: u8 = 4;
/// An abbreviation in uppercase, which is usually written with other casing.
pub(crate) const WRONG_ABBREVIATION: u8 = 16;
/// The part can be in front of the name of a place.
pub(crate) const DIRECTION: u8 = 8;

const MIN_START_LENGTH: usize = 3;
const MIN_END_LENGTH: usize = 4;
const MAX_WORD_LENGTH: usize = 35;

/// Vowels which can not be next to each other without a hyphen, as in "politie-eenheid"
const COLLIDING_VOWELS: &[&str] = &[
    "aa", "ae", "ai", "au", "ee", "ée", "ei", "éi", "eu", "éu", "ie", "ii", "ij", "oe", "oi", "oo", "ou", "ui", "uu",
];

fn collides(start: &str, end: &str) -> bool {
    let vowels: String = start.chars().last().into_iter().chain(end.chars().next()).collect();
    COLLIDING_VOWELS.contains(&vowels.as_str())
}

/// All pairs of start and end of a word which are long enough.
fn splits(word: &str) -> impl Iterator<Item = (&str, &str)> {
    let count = word.chars().count();
    word.char_indices()
        .enumerate()
        .filter(move |(i, _)| *i >= MIN_START_LENGTH && i + MIN_END_LENGTH <= count)
        .map(move |(_, (index, _))| word.split_at(index))
}

/// Whether the lowercased word consists of one or more starts and a last part.
pub(crate) fn is_compound(word: &str, is_start: &impl Fn(&str) -> bool, is_last: &impl Fn(&str) -> bool) -> bool {
    word.chars().count() <= MAX_WORD_LENGTH
        && splits(word).any(|(start, end)| {
            is_start(start) && !collides(start, end) && (is_last(end) || is_compound(end, is_start, is_last))
        })
}

/// Whether the word is correct although it is not in the vocabulary.
pub(crate) fn is_accepted(word: &str, speller: &SpellerDict, tagger: &Tagger) -> bool {
    is_emphasized(word, tagger) || is_hyphenated_compound(word, speller, tagger)
}

/// Whether the word only has unusual accents. Names have to start with an uppercase letter.
fn is_emphasized(word: &str, tagger: &Tagger) -> bool {
    let has_tags = |word: &str| tagger.get_tags(word).next().is_some();
    let is_lower = word.to_lowercase() == word;
    without_emphasis(word).map_or(false, |plain| has_tags(&plain))
        && !(is_lower && tagger.is_known(&apply_to_first(word, |first| first.to_uppercase().collect())))
}

/// Whether the word is a compound which needs a hyphen, like "IRA-akkoord" or "Noord-Frankrijk".
fn is_hyphenated_compound(word: &str, speller: &SpellerDict, tagger: &Tagger) -> bool {
    if word.chars().count() > MAX_WORD_LENGTH {
        return false;
    }
    let has_tag = |word: &str, start: &str| tagger.get_tags(word).any(|data| data.pos().as_str().starts_with(start));
    let is_word = |part: &str| {
        let mut chars = part.chars();
        chars.next().map_or(false, |first| first.is_ascii_alphabetic())
            && chars.all(|char| char.is_ascii_lowercase() || char == 'é')
            && speller.is_known(&part.to_lowercase())
    };
    word.match_indices('-').any(|(index, _)| {
        let (start, end) = (&word[..index], &word[index + 1..]);
        let start_with_hyphen = &word[..=index];
        if end.chars().count() < MIN_START_LENGTH {
            return false;
        }
        let is_acronym = (2..=4).contains(&start.len()) && start.chars().all(|char| char.is_ascii_uppercase());
        if speller.compound_flags(start_with_hyphen) & DIRECTION != 0 {
            return has_tag(end, "ENM:LOC");
        }
        let lower = start.to_lowercase();
        let is_start = if is_acronym {
            // of abbreviations like "Awb", only the usual casing is correct
            speller.compound_flags(start) & WRONG_ABBREVIATION == 0
        } else {
            speller.compound_flags(start) & ABBREVIATION != 0
                || speller.compound_flags(&start_with_hyphen.to_lowercase()) & HYPHEN_START != 0
        };
        is_start && is_word(end)
            || speller.compound_flags(&lower) & START != 0
                && collides(&lower, end)
                && is_word(start)
                && is_word(end)
                && has_tag(end, "ZNW")
    })
}

/// Corrections of a compound with a mistake in one of its parts.
pub(crate) fn correct_compound(word: &str, speller: &SpellerDict) -> Vec<String> {
    let lower = word.to_lowercase();
    if lower.chars().count() > MAX_WORD_LENGTH {
        return Vec::new();
    }
    let mut corrections = Vec::new();
    for (start, end) in splits(&lower) {
        if speller.compound_flags(start) & START != 0 {
            let similar = speller.similar(end, 1).into_iter();
            let ends = similar.filter(|similar| speller.is_compound_end(&similar.word));
            corrections.extend(ends.map(|similar| (similar.frequency, format!("{}{}", start, similar.word))));
        }
        if speller.is_compound_end(end) {
            let starts = speller.similar_starts(start).into_iter();
            corrections.extend(starts.map(|start| (speller.frequency(end), format!("{}{}", start, end))));
        }
    }
    corrections.retain(|(_, correction)| speller.is_known(correction));
    corrections.sort_by_key(|(frequency, _)| std::cmp::Reverse(*frequency));
    let mut words: Vec<String> = Vec::new();
    for (_, correction) in corrections {
        if !words.contains(&correction) {
            words.push(correction);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compounds() {
        let is_start = |part: &str| ["politie", "huis", "stads"].contains(&part);
        let is_last = |part: &str| ["deur", "eenheid"].contains(&part);
        for word in ["huisdeur", "stadshuisdeur"] {
            assert!(is_compound(word, &is_start, &is_last), "{}", word);
        }
        for word in ["politieeenheid", "deurhuis", "huis"] {
            assert!(!is_compound(word, &is_start, &is_last), "{}", word);
        }
    }
}
