//! A morphological synthesizer: looks up inflected forms of a lemma for a
//! part-of-speech tag. Mirrors the behavior of LanguageTool's
//! `BaseSynthesizer` / `ManualSynthesizer` (Morfologik-based lookup with
//! manual additions and removals).
//!
//! The forms are stored as [Inflections], so multi-million-entry dictionaries
//! (Portuguese has ~17M) stay small.

use crate::utils::{
    dictionary::Inflections,
    regex::Regex,
};
use serde::{Deserialize, Serialize};

/// Language-specific behavior of the synthesizer,
/// mirroring overrides of `BaseSynthesizer` subclasses in LanguageTool.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SynthesizerKind {
    Default,
    /// GermanSynthesizer: POS tag correction appends case information.
    German,
    /// CatalanSynthesizer: verb synthesis over a valencia-variant dictionary,
    /// falling back to central-variant verb tags when the base lookup is empty.
    Catalan,
    /// EnglishSynthesizer: contractions are no forms.
    English,
}

impl Default for SynthesizerKind {
    fn default() -> Self {
        SynthesizerKind::Default
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Synthesizer {
    /// Lemma -> forms with the index of their POS tag
    forms: Inflections,
    tags: Vec<String>,
    kind: SynthesizerKind,
}

impl Synthesizer {
    pub(crate) fn new(kind: SynthesizerKind) -> Self {
        Synthesizer {
            forms: Inflections::default(),
            tags: Vec::new(),
            kind,
        }
    }

    pub(crate) fn kind(&self) -> SynthesizerKind {
        self.kind
    }

    /// Whether the dictionary has forms of `lemma`.
    pub fn contains(&self, lemma: &str) -> bool {
        self.forms.contains(lemma)
    }

    /// Lookup all inflected forms of `lemma` with POS tag `pos`.
    /// Mirrors `BaseSynthesizer.lookup`.
    pub fn lookup(&self, lemma: &str, pos: &str) -> Vec<String> {
        let mut results = Vec::new();

        if let Some(tag) = self.tags.iter().position(|tag| tag == pos) {
            let forms = self.forms.get(lemma);
            results.extend(
                forms
                    .into_iter()
                    .filter(|(_, form_tag)| *form_tag as usize == tag)
                    .map(|(form, _)| form),
            );
        }

        if self.kind == SynthesizerKind::English {
            const EXCEPTIONS: [&str; 7] = ["ne'er", "e'er", "o'er", "ol'", "ma'am", "n't", "informations"];
            results.retain(|form| !form.starts_with('\'') && !EXCEPTIONS.contains(&form.as_str()));
        }

        results
    }

    /// Get all inflected forms of `lemma` where the POS tag matches `pos_regex`
    /// (compiled for a full match, mirroring Java's `Pattern.matches()`).
    /// Mirrors `BaseSynthesizer.synthesize(token, posTag, true)`.
    /// The returned forms are deduplicated and sorted, like LanguageTool's TreeSet behavior.
    pub fn synthesize_regex(&self, lemma: &str, pos_regex: &Regex) -> Vec<String> {
        if self.kind == SynthesizerKind::Catalan {
            return self.synthesize_regex_catalan(lemma, pos_regex);
        }
        self.synthesize_regex_base(lemma, pos_regex)
    }

    /// Mirrors `CatalanSynthesizer.synthesize(token, posTag, true)`: regional
    /// verb variants are encoded in the last tag character (the base dictionary
    /// is the valencia one), so an empty first pass retries with the
    /// central-variant (`ca-ES`) tag set. Lemmas with a space synthesize the
    /// verb part and re-append the rest.
    fn synthesize_regex_catalan(&self, lemma: &str, pos_regex: &Regex) -> Vec<String> {
        const LEMMAS_TO_IGNORE: [&str; 4] = ["enterar", "sentar", "conseguir", "alcançar"];
        if LEMMAS_TO_IGNORE.contains(&lemma) {
            return Vec::new();
        }
        let pattern = pos_regex.as_str();
        let (verb_lemma, add_after) = if pattern.starts_with('V') {
            match lemma.find(' ') {
                Some(i) => (&lemma[..i], Some(&lemma[i + 1..])),
                None => (lemma, None),
            }
        } else {
            (lemma, None)
        };
        let append = |mut results: Vec<String>| -> Vec<String> {
            if let Some(rest) = add_after {
                results = results
                    .into_iter()
                    .map(|form| format!("{} {}", form, rest))
                    .collect();
            }
            results
        };
        let results = self.synthesize_regex_base(verb_lemma, pos_regex);
        if !results.is_empty() {
            return append(results);
        }
        // verbs whose last tag char encodes the regional variant
        if pattern.starts_with('V')
            && pattern
                .chars()
                .last()
                .map(|c| "CVBXYZ0123456".contains(c))
                .unwrap_or(false)
        {
            let variant = format!("{}[0CXY12]", &pattern[..pattern.len() - 1]);
            let results = self.synthesize_regex_base(verb_lemma, &Regex::new(variant));
            return append(results);
        }
        append(results)
    }

    fn synthesize_regex_base(&self, lemma: &str, pos_regex: &Regex) -> Vec<String> {
        let mut results = Vec::new();

        // the forms of a tag are next to each other
        let mut last_match = None;
        for (form, tag) in self.forms.get(lemma) {
            let is_match = match last_match {
                Some((last_tag, is_match)) if last_tag == tag => is_match,
                _ => pos_regex.is_match(&self.tags[tag as usize]),
            };
            last_match = Some((tag, is_match));
            if is_match {
                results.push(form);
            }
        }

        results.sort();
        results.dedup();
        results
    }

    /// Mirrors `BaseSynthesizer.getTargetPosTag`: by default, the last of the
    /// matched POS tags is returned. The Catalan synthesizer sorts the tags
    /// with `PostagComparator` first (3rd person > 1st, indicative > other
    /// moods).
    pub fn get_target_pos_tag(&self, pos_tags: &[&str], target_pos_tag: &str) -> String {
        if pos_tags.is_empty() {
            return target_pos_tag.to_string();
        }
        if self.kind == SynthesizerKind::Catalan {
            let mut sorted: Vec<&str> = pos_tags.to_vec();
            sorted.sort_by(|a, b| postag_comparator(a, b));
            return sorted[sorted.len() - 1].to_string();
        }
        // return the last one to keep the previous results
        pos_tags[pos_tags.len() - 1].to_string()
    }

    /// Mirrors `BaseSynthesizer.getPosTagCorrection` (and overrides e.g. in German).
    pub fn pos_tag_correction(&self, pos_tag: String) -> String {
        match self.kind {
            _ => pos_tag,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }
}

#[cfg(feature = "compile")]
mod build {
    use super::*;

    /// Builds a synthesizer from the build directory dumps:
    /// * `synth.dump`: lines of `lemma|POS<TAB>form`, **sorted by key**
    /// * manual lists: lines of `form<TAB>lemma<TAB>POS`
    ///
    /// If there are `used_tags`, only forms whose tag starts with one of them are kept.
    ///
    /// Missing files are simply skipped.
    pub(crate) fn from_dumps(
        synth_dump: &std::path::Path,
        manual: &[std::path::PathBuf],
        kind: SynthesizerKind,
        compound_starts: &std::collections::HashSet<String>,
        used_tags: &[&str],
    ) -> Synthesizer {
        use rayon::prelude::*;
        use std::{
            collections::{HashMap, HashSet},
            convert::TryFrom,
        };

        let mut synthesizer = Synthesizer::new(kind);

        let mut added: Vec<[String; 3]> = Vec::new();
        let mut removed: HashSet<[String; 3]> = HashSet::new();
        for path in manual {
            let is_removed = path
                .file_name()
                .map_or(false, |name| name == "removed.txt" || name == "do-not-synthesize.txt");
            for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
                let line = line.trim_start();
                if line.starts_with('#') {
                    continue;
                }
                let mut parts = line.split('\t');
                if let (Some(form), Some(lemma), Some(tag)) = (parts.next(), parts.next(), parts.next()) {
                    let entry = [lemma.to_string(), form.to_string(), tag.to_string()];
                    if entry.iter().any(|part| part.is_empty()) {
                        continue;
                    } else if is_removed {
                        removed.insert(entry);
                    } else {
                        added.push(entry);
                    }
                }
            }
        }

        let text = std::fs::read_to_string(synth_dump).unwrap_or_default();
        let mut lines: Vec<(&str, &str, &str)> = text
            .par_lines()
            .filter_map(|line| {
                let (key, form) = line.trim_end_matches('\r').split_once('\t')?;
                // the lemma can contain `|`, the tag can not
                let (lemma, tag) = key.rsplit_once('|')?;
                Some((lemma, form, tag))
            })
            .collect();
        lines.extend(added.iter().map(|[lemma, form, tag]| (lemma.as_str(), form.as_str(), tag.as_str())));
        lines.retain(|(_, _, tag)| used_tags.is_empty() || used_tags.iter().any(|start| tag.starts_with(start)));
        if !removed.is_empty() {
            let is_removed = |(lemma, form, tag): &(&str, &str, &str)| {
                removed.contains(&[lemma.to_string(), form.to_string(), tag.to_string()])
            };
            lines = lines.into_par_iter().filter(|line| !is_removed(line)).collect();
        }
        // the forms of a lemma have to keep their order
        lines.par_sort_by(|(lemma, _, _), (other_lemma, _, _)| lemma.cmp(other_lemma));

        let mut tag_ids: HashMap<&str, u16> = HashMap::new();
        let mut entries = Vec::with_capacity(lines.len());
        for (lemma, form, tag) in lines {
            let next_id = u16::try_from(tag_ids.len()).expect("there are less than 65536 tags");
            let tag_id = *tag_ids.entry(tag).or_insert(next_id);
            if next_id == tag_id {
                synthesizer.tags.push(tag.to_string());
            }
            entries.push((lemma, form, tag_id));
        }
        let compound_tags = crate::compile::compound_tags(&tag_ids);
        synthesizer.forms = Inflections::with_compounds(&entries, compound_starts, compound_tags, true);

        synthesizer
    }
}

#[cfg(feature = "compile")]
pub(crate) use build::from_dumps;

/// `CatalanSynthesizer.PostagComparator`: gives priority to 3rd person over
/// 1st and to the indicative over other moods.
fn postag_comparator(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    if ca.len() > 4 && cb.len() > 4 {
        if a.contains("3S") && b == "1S" {
            return Ordering::Greater;
        }
        if a.contains("1S") && b.contains("3S") {
            return Ordering::Less;
        }
        if a == "VMIP2P00" && b == "VMIS3S00" {
            return Ordering::Greater;
        }
        if b == "VMIP2P00" && a == "VMIS3S00" {
            return Ordering::Less;
        }
        if ca[2] == 'I' && cb[2] != 'I' {
            return Ordering::Greater;
        }
        if cb[2] == 'I' && ca[2] != 'I' {
            return Ordering::Less;
        }
        if ca[4] == '3' && cb[4] == '1' {
            return Ordering::Greater;
        }
        if cb[4] == '1' && ca[4] == '3' {
            return Ordering::Less;
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_tag() {
        let synth = Synthesizer::new(SynthesizerKind::Default);
        assert_eq!(synth.get_target_pos_tag(&["NN", "VBZ"], "XX"), "VBZ");
    }
}
