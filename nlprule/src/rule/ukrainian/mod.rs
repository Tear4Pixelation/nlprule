//! Rules of Ukrainian which LanguageTool implements in Java, a port of `org.languagetool.rules.uk` (LGPL 2.1 or later).

pub(crate) mod replace;

use crate::tokenizer::ukrainian::Reading;
use crate::types::*;

/// The readings without those which only say that there is none
fn readings_of(token: &Token) -> Vec<Reading> {
    let readings = token.word().tags().iter();
    readings
        .filter(|reading| !matches!(reading.pos().as_str(), "" | "UNKNOWN" | "SENT_END"))
        .map(|reading| Reading::new(reading.lemma().as_str(), reading.pos().as_str()))
        .collect()
}
