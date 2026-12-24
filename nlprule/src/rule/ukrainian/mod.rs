//! Rules of Ukrainian which LanguageTool implements in Java, a port of `org.languagetool.rules.uk` (LGPL 2.1 or later).

mod replace;

use super::{filter_data::SpellerDict, replace::ReplaceRule};
use crate::tokenizer::ukrainian::Reading;
use crate::types::*;

/// The matches of the rules which are only for Ukrainian
pub(crate) fn apply(
    sentence: &Sentence,
    replace_rules: &[ReplaceRule],
    speller: Option<&SpellerDict>,
) -> Vec<Suggestion> {
    replace_rules.iter().flat_map(|rule| replace::apply(sentence, rule, speller)).collect()
}

/// The readings without those which only say that there is none
fn readings_of(token: &Token) -> Vec<Reading> {
    let readings = token.word().tags().iter();
    readings
        .filter(|reading| !matches!(reading.pos().as_str(), "" | "UNKNOWN" | "SENT_END"))
        .map(|reading| Reading::new(reading.lemma().as_str(), reading.pos().as_str()))
        .collect()
}
