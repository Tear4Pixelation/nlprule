//! Prints the readings of the words of the standard input like `build/ReadingExporter.java`, to compare both.
//!
//! Usage: readings <tokenizer>

use nlprule::Tokenizer;
use std::collections::BTreeSet;
use std::io::{self, BufRead, BufWriter, Write};

fn main() {
    let path = std::env::args().nth(1).expect("path of the tokenizer");
    let tokenizer = Tokenizer::new(path).unwrap();
    let mut output = BufWriter::new(io::stdout());
    for line in io::stdin().lock().lines().map(Result::unwrap) {
        for sentence in tokenizer.pipe(&line) {
            for token in sentence.iter() {
                let readings: BTreeSet<String> = token
                    .word()
                    .tags()
                    .iter()
                    .filter(|reading| !["", "UNKNOWN", "SENT_END"].contains(&reading.pos().as_str()))
                    .map(|reading| format!("{}/{}", reading.lemma().as_str(), reading.pos().as_str()))
                    .collect();
                let has_mark = |mark: &str| token.chunks().iter().any(|chunk| chunk == mark);
                writeln!(
                    output,
                    "{}\t{}\t{}{}",
                    token.word().as_str(),
                    readings.into_iter().collect::<Vec<_>>().join(" "),
                    if has_mark("_immunized") { "!" } else { "" },
                    if has_mark("_ignore_spelling") { "~" } else { "" },
                )
                .unwrap();
            }
        }
        writeln!(output).unwrap();
    }
}
