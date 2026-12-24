//! Serialized size of each component of the binaries. A development aid for
//! keeping the binaries small (see the `sizes` binary).

use crate::filter::Filter;
use crate::rule::engine::composition::{Atom, Composition, Matcher, PosMatcher, TextMatcher};
use crate::rule::engine::Engine;
use crate::rule::Unification;
use crate::{Rules, Tokenizer};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// Component name -> (bytes, number of items).
pub type Report = BTreeMap<String, (u64, usize)>;

fn size<T: Serialize + ?Sized>(value: &T) -> u64 {
    bincode::serialized_size(value).unwrap_or(0)
}

#[derive(Default)]
struct Walker {
    report: Report,
    seen: HashSet<Vec<u8>>,
}

impl Walker {
    fn add<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) {
        let bytes = bincode::serialize(value).unwrap_or_default();
        let entry = self.report.entry(name.to_string()).or_default();
        entry.0 += bytes.len() as u64;
        entry.1 += 1;
        let mut key = name.as_bytes().to_vec();
        key.push(0);
        key.extend(&bytes);
        if self.seen.insert(key) {
            let entry = self.report.entry(format!("{} (unique)", name)).or_default();
            entry.0 += bytes.len() as u64;
            entry.1 += 1;
        }
    }

    fn pos_matcher(&mut self, matcher: &PosMatcher) {
        self.add("  pos masks", matcher);
    }

    fn matcher(&mut self, matcher: &Matcher) {
        if let either::Right(regex) = &matcher.matcher {
            self.add("  regex strings", regex);
        }
    }

    fn text_matcher(&mut self, matcher: &TextMatcher) {
        self.matcher(&matcher.matcher);
        if let Some(set) = &matcher.set {
            let mut ids: Vec<_> = set.iter().copied().collect();
            ids.sort();
            self.add("  word id sets", &ids);
        }
    }

    fn atom(&mut self, atom: &Atom) {
        match atom {
            Atom::ChunkAtom(chunk) => self.matcher(&chunk.matcher),
            Atom::TextAtom(text) => self.text_matcher(&text.matcher),
            Atom::WordDataAtom(data) => {
                if let Some(matcher) = &data.matcher.pos_matcher {
                    self.pos_matcher(matcher);
                }
                if let Some(matcher) = &data.matcher.inflect_matcher {
                    self.text_matcher(matcher);
                }
            }
            Atom::AndAtom(and) => and.atoms.iter().for_each(|atom| self.atom(atom)),
            Atom::OrAtom(or) => or.atoms.iter().for_each(|atom| self.atom(atom)),
            Atom::NotAtom(not) => self.atom(&not.atom),
            Atom::OffsetAtom(offset) => self.atom(&offset.atom),
            _ => {}
        }
    }

    fn composition(&mut self, composition: &Composition) {
        composition.parts.iter().for_each(|part| self.atom(&part.atom));
    }

    fn unification(&mut self, unification: &Option<Unification>) {
        if let Some(unification) = unification {
            for filter in unification.filters.iter().flatten() {
                self.pos_matcher(&filter.matcher);
            }
            for filter in unification.element_filters.iter().flatten() {
                self.pos_matcher(&filter.matcher);
            }
        }
    }

    fn engine(&mut self, engine: &Engine) {
        if let Engine::Token(engine) = engine {
            self.add(" patterns", &engine.composition);
            self.composition(&engine.composition);
            for antipattern in &engine.antipatterns {
                self.add(" antipatterns", antipattern);
                self.composition(&antipattern.composition);
                self.unification(&antipattern.unification);
            }
        }
    }

    fn filter(&mut self, filter: &Option<Filter>) {
        self.add(" filters", filter);
    }
}

impl Rules {
    /// Serialized size of the components of this rule set.
    pub fn size_report(&self) -> Report {
        let mut walker = Walker::default();
        walker.add("speller", &self.filter_data.speller);
        walker.add("multitoken", &self.filter_data.multitoken);
        walker.add("simple replace", &self.filter_data.simple_replace);
        walker.add("synthesizer", &self.synth);
        walker.add("regex rules", &self.regex_rules);
        for rule in &self.rules {
            walker.add("rules", rule);
            walker.add(" examples", &rule.examples);
            walker.add(" suggesters", &rule.suggesters);
            walker.add(" messages", &rule.message);
            walker.engine(&rule.engine);
            walker.unification(&rule.unification);
        }
        walker.report.insert("total".into(), (size(self), 1));
        walker.report
    }
}

impl Tokenizer {
    /// Serialized size of the components of this tokenizer.
    pub fn size_report(&self) -> Report {
        let mut walker = Walker::default();
        walker.add("tagger", &self.tagger);
        walker.add("chunker", &self.chunker);
        walker.add("multiword tagger", &self.multiword_tagger);
        for rule in &self.rules {
            walker.add("rules", rule);
            walker.add(" examples", &rule.examples);
            walker.engine(&rule.engine);
            walker.filter(&rule.filter);
            walker.unification(&rule.unification);
        }
        walker.report.insert("total".into(), (size(self), 1));
        walker.report
    }
}
