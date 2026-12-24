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
use std::collections::HashMap;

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
    /// PolishSynthesizer: the dictionary has negated forms only without their prefix "nie".
    Polish,
    /// FrenchSynthesizer: some forms of the dictionary are never used.
    French,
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
    /// (lemma, pos tag) -> manually added forms (`added.txt`)
    manual: HashMap<(String, String), Vec<String>>,
    /// (lemma, pos tag) -> forms to remove (`removed.txt`, `do-not-synthesize.txt`)
    removed: HashMap<(String, String), Vec<String>>,
    kind: SynthesizerKind,
}

impl Synthesizer {
    pub(crate) fn new(kind: SynthesizerKind) -> Self {
        Synthesizer {
            forms: Inflections::default(),
            tags: Vec::new(),
            manual: HashMap::new(),
            removed: HashMap::new(),
            kind,
        }
    }

    pub(crate) fn kind(&self) -> SynthesizerKind {
        self.kind
    }

    pub(crate) fn insert_manual(&mut self, lemma: String, pos: String, form: String) {
        self.manual.entry((lemma, pos)).or_default().push(form);
    }

    pub(crate) fn insert_removed(&mut self, lemma: String, pos: String, form: String) {
        self.removed.entry((lemma, pos)).or_default().push(form);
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
                    .filter(|(_, form_tag)| *form_tag as usize == tag)
                    .map(|(form, _)| form),
            );
        }

        if let Some(manual_forms) = self.manual.get(&(lemma.to_string(), pos.to_string())) {
            results.extend(manual_forms.iter().cloned());
        }

        if let Some(remove_forms) = self.removed.get(&(lemma.to_string(), pos.to_string())) {
            results.retain(|x| !remove_forms.contains(x));
        }

        results.retain(|form| !self.is_exception(form));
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

    /// Like [Synthesizer::synthesize_regex], for a reading of a word with this tag. The target can have syntax which
    /// is not valid (e.g. leftover references to groups), there are no forms then.
    pub fn synthesize_reading(&self, lemma: &str, tag: &str, target: &str) -> Vec<String> {
        let synthesize = |target: &str| {
            let regex = Regex::new(format!("^(?:{})$", target));
            if regex.try_compile().is_ok() {
                self.synthesize_regex(lemma, &regex)
            } else {
                Vec::new()
            }
        };
        if self.kind != SynthesizerKind::Polish {
            return synthesize(target);
        }

        const NEGATION: &str = ":neg";
        let target = target.replace('+', "|");
        let has = |tag: &str, part: &str| tag.find(part).map_or(false, |index| index > 0);
        let is_compared = has(&target, "com") || has(&target, "sup");
        if !has(&target, NEGATION) && (!has(tag, NEGATION) || is_compared) {
            return synthesize(&target);
        }
        let forms = synthesize(&target.replace(NEGATION, ":aff?"));
        forms.into_iter().map(|form| format!("nie{}", form)).collect()
    }

    /// Whether a form of the dictionary must not be used, `isException` of the French synthesizer
    fn is_exception(&self, form: &str) -> bool {
        let is_correct = ["burkinabè", "koinè", "épistémè"].contains(&form.to_lowercase().as_str());
        self.kind == SynthesizerKind::French && (form.starts_with("qq") || form.ends_with('è') && !is_correct)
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

        for ((m_lemma, m_pos), forms) in self.manual.iter() {
            if m_lemma == lemma && pos_regex.is_match(m_pos) {
                results.extend(forms.iter().cloned());
            }
        }

        for ((r_lemma, r_pos), forms) in self.removed.iter() {
            if r_lemma == lemma && pos_regex.is_match(r_pos) {
                results.retain(|x| !forms.contains(x));
            }
        }

        results.retain(|form| !self.is_exception(form));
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

    /// Mirrors `BaseSynthesizer.getPosTagCorrection` and its override for Polish, where a part of the tag can have
    /// several values ("nom.acc"), of which one is enough.
    pub fn pos_tag_correction(&self, pos_tag: String) -> String {
        if self.kind != SynthesizerKind::Polish {
            return pos_tag;
        }
        let is_lowercase = |char: Option<char>| char.map_or(false, |char| char.is_ascii_lowercase());
        let has_values = |part: &str| {
            part.match_indices('.').any(|(dot, _)| {
                is_lowercase(part[..dot].chars().next_back()) && is_lowercase(part[dot + 1..].chars().next())
            })
        };
        let parts = pos_tag.split(':').map(|part| {
            if has_values(part) {
                format!("(.*{}.*)", part.replace('.', ".*|.*"))
            } else {
                part.to_string()
            }
        });
        parts.collect::<Vec<_>>().join(":")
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
    /// Missing files are simply skipped.
    pub(crate) fn from_dumps(
        synth_dump: &std::path::Path,
        manual: &[std::path::PathBuf],
        kind: SynthesizerKind,
    ) -> Synthesizer {
        use rayon::prelude::*;
        use std::convert::TryFrom;

        let mut synthesizer = Synthesizer::new(kind);

        if let Ok(text) = std::fs::read_to_string(synth_dump) {
            let mut lines: Vec<(&str, &str, &str)> = text
                .par_lines()
                .filter_map(|line| {
                    let (key, form) = line.trim_end_matches('\r').split_once('\t')?;
                    // the lemma can contain `|`, the tag can not
                    let (lemma, tag) = key.rsplit_once('|')?;
                    Some((lemma, form, tag))
                })
                .collect();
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
            synthesizer.forms = Inflections::new(&entries);
        }

        for path in manual {
            if let Ok(content) = std::fs::read_to_string(path) {
                for line in content.lines() {
                    let line = line.trim_start();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }

                    let mut parts = line.split('\t');
                    let form = parts.next().unwrap_or("").to_string();
                    let lemma = parts.next().unwrap_or("").to_string();
                    let pos = parts.next().unwrap_or("").to_string();

                    if form.is_empty() || lemma.is_empty() || pos.is_empty() {
                        continue;
                    }

                    if path.file_name().map_or(false, |x| x == "removed.txt")
                        || path
                            .file_name()
                            .map_or(false, |x| x == "do-not-synthesize.txt")
                    {
                        synthesizer.insert_removed(lemma, pos, form);
                    } else {
                        synthesizer.insert_manual(lemma, pos, form);
                    }
                }
            }
        }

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
    fn manual_and_removed() {
        let mut synth = Synthesizer::new(SynthesizerKind::Default);
        synth.insert_manual("run".into(), "VBZ".into(), "runs".into());
        synth.insert_removed("walk".into(), "VBP".into(), "walk".into());

        assert_eq!(synth.lookup("run", "VBZ"), vec!["runs".to_string()]);
        assert!(synth.lookup("walk", "VBP").is_empty());
        assert_eq!(
            synth.get_target_pos_tag(&["NN", "VBZ"], "XX"),
            "VBZ".to_string()
        );
    }
}
