//! Dictionaries stored as [Automaton].

use super::automaton::{Automaton, Node};
use serde::{Deserialize, Serialize};

/// Separates the key from the value. Does not occur in keys.
const SEPARATOR: u8 = 0;

/// A map from strings to one or more byte strings. No value of a key can be the start of another one.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Dictionary(Automaton);

impl Dictionary {
    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The node at the start of all keys.
    pub fn root(&self) -> Option<Node<'_>> {
        self.0.root()
    }

    /// The node of the values, for the node at the end of a key.
    pub fn values(node: Node<'_>) -> Option<Node<'_>> {
        node.follow(&[SEPARATOR])
    }

    fn values_of(&self, key: &str) -> Option<Node<'_>> {
        Self::values(self.root()?.follow(key.as_bytes())?)
    }

    /// Whether the key has any value.
    pub fn contains_key(&self, key: &str) -> bool {
        self.values_of(key).is_some()
    }

    /// The first value of the key.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.values_of(key).map(Self::first)
    }

    /// The first value, for the node of the values.
    pub fn first(node: Node<'_>) -> Vec<u8> {
        let mut first = Vec::new();
        node.for_each(&mut Vec::new(), &mut |value| {
            first = value.to_vec();
            false
        });
        first
    }

    /// Calls the function with each entry whose key starts with the prefix, in ascending order, as rest of the key and
    /// value, until the function returns `false`.
    pub fn for_each_entry(&self, prefix: &str, mut visit: impl FnMut(&str, &[u8]) -> bool) {
        let node = self.root().and_then(|root| root.follow(prefix.as_bytes()));
        if let Some(node) = node {
            node.for_each(&mut Vec::new(), &mut |entry| {
                let separator = entry.iter().position(|byte| *byte == SEPARATOR);
                let (rest, value) = entry.split_at(separator.expect("entries have a separator"));
                visit(
                    std::str::from_utf8(rest).expect("keys are valid UTF-8"),
                    &value[1..],
                )
            });
        }
    }
}

/// Inflected forms of words, each with a tag. Can be used in both directions, from the form to the lemma and from the
/// lemma to the forms.
///
/// Most words are inflected like many other words, so the forms are stored as edits, and words with the same edits and
/// tags have a common class.
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub(crate) struct Inflections {
    /// Word -> number of its class, see [encode_number].
    words: Dictionary,
    classes: Vec<Vec<(u32, u16)>>,
    edits: Vec<Edit>,
}

/// How to get from one string to another.
#[derive(Clone, Default, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Edit {
    /// Number of bytes to remove from the start, and what to put there instead (Polish "niebiała" -> "biały").
    start: (u8, String),
    /// Number of bytes to remove from the end (all if there are fewer), and what to append instead.
    end: (u16, String),
}

impl Edit {
    fn apply(&self, word: &str) -> String {
        let kept_end = word.len().saturating_sub(self.end.0 as usize);
        let kept = word.get(self.start.0 as usize..kept_end).unwrap_or("");
        [&self.start.1, kept, &self.end.1].concat()
    }
}

impl Inflections {
    /// Whether there are no words.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether there is any form of the word.
    pub fn contains(&self, word: &str) -> bool {
        self.words.contains_key(word)
    }

    /// The forms of the word and their tags, in their original order.
    pub fn get<'a>(&'a self, word: &'a str) -> impl ExactSizeIterator<Item = (String, u16)> + 'a {
        let class = self.words.get(word).map_or(&[][..], |class| {
            self.classes[decode_number(&class) as usize].as_slice()
        });
        class.iter().map(move |(edit, tag)| {
            (self.edits[*edit as usize].apply(word), *tag)
        })
    }
}

/// Decodes a number written by [encode_number].
fn decode_number(bytes: &[u8]) -> u32 {
    let number = bytes[1..]
        .iter()
        .fold(0, |number, byte| number << 8 | *byte as u32);
    match bytes[0] {
        first if first < TWO_BYTES => first as u32,
        THREE_BYTES => number,
        first => ((first - TWO_BYTES) as u32) << 8 | number,
    }
}

/// First byte of numbers with one more byte.
const TWO_BYTES: u8 = 192;
/// First byte of numbers with three more bytes.
const THREE_BYTES: u8 = 255;

#[cfg(any(feature = "compile", test))]
mod build {
    use super::*;
    use crate::utils::automaton::build::{Builder, FastHashMap};
    use rayon::prelude::*;
    use std::convert::TryFrom;

    /// Encodes a number, small ones as only one byte. No encoded number is the start of another one.
    fn encode_number(number: u32) -> Vec<u8> {
        let [_, high, middle, low] = number.to_be_bytes();
        if number < TWO_BYTES as u32 {
            vec![low]
        } else if number >> 8 < (THREE_BYTES - TWO_BYTES) as u32 {
            vec![TWO_BYTES + middle, low]
        } else {
            assert!(number < 1 << 24);
            vec![THREE_BYTES, high, middle, low]
        }
    }

    /// Longest prefix, in characters, which an edit adds or removes.
    const MAX_PREFIX: usize = 4;
    /// Number of characters which have to be common after a prefix.
    const MIN_COMMON: usize = 3;

    /// The number of bytes and characters which are the same at the start.
    fn common_start(from: &str, to: &str) -> (usize, usize) {
        from.chars()
            .zip(to.chars())
            .take_while(|(from_char, to_char)| from_char == to_char)
            .fold((0, 0), |(bytes, chars), (char, _)| (bytes + char.len_utf8(), chars + 1))
    }

    /// The string without its first characters, for each possible prefix.
    fn without_prefixes(text: &str) -> impl Iterator<Item = &str> {
        text.char_indices().skip(1).take(MAX_PREFIX).map(move |(index, _)| &text[index..])
    }

    impl Edit {
        pub(super) fn new(from: &str, to: &str) -> Self {
            let (common, common_chars) = common_start(from, to);
            // rests of both strings, and the number of common bytes and characters
            let mut best = (from, to, common, common_chars);
            if common_chars < MIN_COMMON {
                let removed = without_prefixes(from).map(|rest| (rest, to));
                let added = without_prefixes(to).map(|rest| (from, rest));
                for (from_rest, to_rest) in removed.chain(added) {
                    let (common, common_chars) = common_start(from_rest, to_rest);
                    if common_chars >= MIN_COMMON && common_chars > best.3 {
                        best = (from_rest, to_rest, common, common_chars);
                    }
                }
            }
            let (from_rest, to_rest, common, _) = best;
            if common == 0 {
                return Edit {
                    start: Default::default(),
                    end: (u16::MAX, to.to_string()),
                };
            }
            let cut = |length: usize| u16::try_from(length).expect("words are short");
            Edit {
                start: (
                    cut(from.len() - from_rest.len()) as u8,
                    to[..to.len() - to_rest.len()].to_string(),
                ),
                end: (cut(from_rest.len() - common), to_rest[common..].to_string()),
            }
        }
    }

    impl Dictionary {
        /// Builds a dictionary from pairs of key and value, in any order.
        pub fn new(entries: impl IntoIterator<Item = (String, Vec<u8>)>) -> Self {
            let mut entries: Vec<Vec<u8>> = entries
                .into_iter()
                .map(|(key, value)| {
                    let mut entry = key.into_bytes();
                    entry.push(SEPARATOR);
                    entry.extend(value);
                    entry
                })
                .collect();
            entries.sort_unstable();
            entries.dedup();

            let mut builder = Builder::default();
            for entry in entries {
                builder.insert(&entry);
            }
            Dictionary(builder.finish())
        }

        /// Builds a dictionary from pairs in ascending order of the bytes of the keys.
        pub fn from_sorted<'a>(entries: impl Iterator<Item = (&'a str, Vec<u8>)>) -> Self {
            let mut builder = Builder::default();
            let mut entry = Vec::new();
            for (key, value) in entries {
                entry.clear();
                entry.extend_from_slice(key.as_bytes());
                entry.push(SEPARATOR);
                entry.extend(value);
                builder.insert(&entry);
            }
            Dictionary(builder.finish())
        }
    }

    impl Inflections {
        /// Builds the inflections from words with one of their forms and its tag. All forms of a word have to follow
        /// each other.
        pub fn new(entries: &[(&str, &str, u16)]) -> Self {
            let mut edit_ids: FastHashMap<Edit, u32> = Default::default();
            let mut class_ids: FastHashMap<Vec<(u32, u16)>, u32> = Default::default();
            let mut counts: Vec<u32> = Vec::new();
            let mut words: Vec<(&str, u32)> = Vec::new();
            let mut rest = entries;
            while let Some((word, _, _)) = rest.first() {
                let end = rest.iter().position(|(other, _, _)| other != word).unwrap_or(rest.len());
                let class: Vec<_> = rest[..end]
                    .iter()
                    .map(|(_, form, tag)| {
                        let next_id = edit_ids.len() as u32;
                        (*edit_ids.entry(Edit::new(word, form)).or_insert(next_id), *tag)
                    })
                    .collect();
                rest = &rest[end..];
                let id = *class_ids.entry(class).or_insert(counts.len() as u32);
                if id as usize == counts.len() {
                    counts.push(0);
                }
                counts[id as usize] += 1;
                words.push((word, id));
            }

            // frequent classes get small numbers, which take less space
            let mut order: Vec<u32> = (0..counts.len() as u32).collect();
            order.sort_by_key(|id| (std::cmp::Reverse(counts[*id as usize]), *id));
            let mut numbers = vec![0; order.len()];
            for (number, id) in order.iter().enumerate() {
                numbers[*id as usize] = number as u32;
            }

            let mut classes = vec![Vec::new(); numbers.len()];
            for (class, id) in class_ids {
                classes[numbers[id as usize] as usize] = class;
            }
            let mut edits = vec![Edit::default(); edit_ids.len()];
            for (edit, id) in edit_ids {
                edits[id as usize] = edit;
            }

            words.par_sort_unstable();
            let mut builder = Builder::default();
            let mut entry = Vec::new();
            for (word, id) in words {
                entry.clear();
                entry.extend_from_slice(word.as_bytes());
                entry.push(SEPARATOR);
                entry.extend(encode_number(numbers[id as usize]));
                builder.insert(&entry);
            }
            Inflections {
                words: Dictionary(builder.finish()),
                classes,
                edits,
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn numbers() {
            for number in &[0, 191, 192, 447, 448, 16_319, 16_320, 1_000_000] {
                assert_eq!(decode_number(&encode_number(*number)), *number);
            }
        }

        #[test]
        fn inflections() {
            let words = vec![
                ("gehst", vec![("gehen", 1)]),
                ("stehst", vec![("stehen", 1)]),
                ("ist", vec![("sein", 2), ("ist", 3)]),
                ("Häuser", vec![("Haus", 4)]),
                ("niebiała", vec![("biały", 5)]),
                ("nieżółta", vec![("żółty", 5)]),
                ("wielki", vec![("największy", 6), ("niewielki", 7)]),
                ("", vec![("x", 1)]),
                ("x", vec![("", 1)]),
            ];
            let entries: Vec<_> = words
                .iter()
                .flat_map(|(word, forms)| forms.iter().map(move |(form, tag)| (*word, *form, *tag)))
                .collect();
            let to_owned = |forms: &Vec<(&str, u16)>| -> Vec<(String, u16)> {
                forms.iter().map(|(form, tag)| (form.to_string(), *tag)).collect()
            };
            let inflections = Inflections::new(&entries);
            for (word, forms) in &words {
                assert_eq!(inflections.get(word).collect::<Vec<_>>(), to_owned(forms));
            }
            assert_eq!(inflections.get("geh").len(), 0);
            assert_eq!(inflections.classes.len(), 7);
        }

        #[test]
        fn entries() {
            let entries = ["ab", "abc", "b"].iter().map(|key| (key.to_string(), b"1".to_vec()));
            let dictionary = Dictionary::new(entries);
            assert!(dictionary.contains_key("abc") && !dictionary.contains_key("a"));
            assert_eq!(dictionary.get("b"), Some(b"1".to_vec()));
            let mut rests = Vec::new();
            dictionary.for_each_entry("a", |rest, _| {
                rests.push(rest.to_string());
                true
            });
            assert_eq!(rests, ["b", "bc"]);
        }
    }
}
