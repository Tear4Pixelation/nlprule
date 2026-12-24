//! German compound words, like "Buchführungsmethode". Their number is unlimited, so they are not in the vocabulary, but
//! checked by their parts.

use std::collections::HashSet;

/// How a word is written in the vocabulary.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Spelling {
    /// The word starts with an uppercase letter, mostly nouns.
    pub upper: bool,
    /// The word starts with a lowercase letter.
    pub lower: bool,
}

/// Words with three letters which are often the last part. Others are mostly names and abbreviations, which would
/// hide a lot of mistakes.
const SHORT_TAILS: &[&str] = &[
    "abo", "akt", "amt", "arm", "art", "bad", "bar", "bau", "bus", "eis", "fee", "fuß", "gas", "gut", "hof", "hut",
    "kuh", "los", "maß", "mut", "not", "ort", "rad", "rat", "ruf", "see", "tag", "tee", "ton", "tor", "typ", "tür",
    "uhr", "weg", "zoo", "zug",
];

/// Words which are never the first part.
const NO_HEADS: &[&str] = &[
    "aber", "auch", "dann", "dass", "dein", "denn", "der", "die", "das", "dem", "den", "des", "dich", "dies", "diese",
    "dieser", "doch", "ein", "eine", "einem", "einen", "einer", "eines", "euch", "euer", "hast", "hat", "hatte", "ihm",
    "ihn", "ihr", "ihre", "ist", "mein", "mich", "mir", "nicht", "noch", "nur", "oder", "sein", "seine", "sich", "sie",
    "sind", "und", "uns", "vom", "war", "was", "wenn", "wer", "wie", "wir", "wird", "zum", "zur",
];

/// Endings of nouns which are followed by an "s" as first part, as in "Bildungsurlaub".
const ENDINGS_BEFORE_S: &[&str] = &[
    "ung", "heit", "keit", "ion", "tät", "schaft", "ling", "tum", "sicht", "arbeit", "hilf", "kunft", "nacht", "macht",
    "fahrt", "flucht", "zucht", "schrift", "geschäft", "zeit", "geschicht", "wirtschaft", "en", "al", "um",
];

/// The most parts a word can have.
const MAX_PARTS: usize = 5;

/// Checks whether a word consists of known words.
pub(crate) struct Compounds<F> {
    /// Looks up a lowercased word.
    lookup: F,
}

impl<F: Fn(&str) -> Option<Spelling>> Compounds<F> {
    pub fn new(lookup: F) -> Self {
        Compounds { lookup }
    }

    fn is_noun(&self, word: &str) -> bool {
        (self.lookup)(word).map_or(false, |spelling| spelling.upper)
    }

    /// Whether the lowercased word is known as last part. The last part decides whether the word is a noun.
    fn is_tail(&self, word: &str, spelling: Spelling) -> bool {
        let count = word.chars().count();
        (count > 3 || SHORT_TAILS.contains(&word))
            && (self.lookup)(word).map_or(false, |tail| {
                tail.upper && spelling.upper || tail.lower && spelling.lower
            })
    }

    /// Whether the lowercased word can be in front of other parts.
    fn is_head(&self, word: &str) -> bool {
        let count = word.chars().count();
        if count < 3 || NO_HEADS.contains(&word) {
            return false;
        }
        if let Some(spelling) = (self.lookup)(word) {
            if spelling.upper || count > 3 {
                return true;
            }
        }
        // "Bildungs-"
        let is_before_s = word.strip_suffix('s').map_or(false, |noun| {
            ENDINGS_BEFORE_S.iter().any(|ending| noun.ends_with(ending))
                && (self.is_noun(noun) || self.is_noun(&format!("{}e", noun)))
        });
        // "Schul-" and "Schreib-"
        is_before_s
            || count > 3
                && (self.is_noun(&format!("{}e", word)) || (self.lookup)(&format!("{}en", word)).is_some())
    }

    /// All pairs of first part and rest for which the first part can be in front of other parts.
    pub fn splits<'a>(&'a self, word: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        word.char_indices()
            .skip(3)
            .map(move |(index, _)| word.split_at(index))
            .filter(move |(head, _)| self.is_head(head))
    }

    /// Whether the lowercased word consists of known words.
    pub fn is_compound(&self, word: &str, spelling: Spelling) -> bool {
        self.is_compound_of(word, spelling, MAX_PARTS, &mut HashSet::new())
    }

    fn is_compound_of(
        &self,
        word: &str,
        spelling: Spelling,
        max_parts: usize,
        failed: &mut HashSet<usize>,
    ) -> bool {
        if max_parts < 2 || failed.contains(&word.len()) {
            return false;
        }
        let is_compound = self.splits(word).any(|(_, rest)| {
            self.is_tail(rest, spelling) || self.is_compound_of(rest, spelling, max_parts - 1, failed)
        });
        if !is_compound {
            failed.insert(word.len());
        }
        is_compound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOUN: Spelling = Spelling { upper: true, lower: false };
    const OTHER: Spelling = Spelling { upper: false, lower: true };

    #[test]
    fn compounds() {
        let nouns = ["buch", "führung", "methode", "schule", "tisch", "tag", "ali", "haus", "tür"];
        let others = ["schreiben", "rot", "hoch", "die", "weiß", "hell"];
        let compounds = Compounds::new(|word: &str| {
            if nouns.contains(&word) {
                Some(NOUN)
            } else if others.contains(&word) {
                Some(OTHER)
            } else {
                None
            }
        });
        for word in ["buchführungsmethode", "schultag", "schreibtisch", "hochhaus", "haustür"].iter() {
            assert!(compounds.is_compound(word, NOUN), "{}", word);
        }
        assert!(compounds.is_compound("hellweiß", OTHER));
        assert!(!compounds.is_compound("hellweiß", NOUN));
        for word in ["dietür", "schulali", "haustürx", "haus", "buchs", "tischtischs"].iter() {
            assert!(!compounds.is_compound(word, NOUN), "{}", word);
        }
    }
}
