//! Prints the words of each line of the standard input like `build/TokenExporter.java`, to compare both.
//!
//! With `chunks`, prints each word as "word/chunk,chunk" like `build/ChunkExporter.java`.
//!
//! Usage: tokens <tokenizer> [chunks]

use nlprule::Tokenizer;
use std::io::{self, BufRead, BufWriter, Write};

fn main() {
    let path = std::env::args().nth(1).expect("path of the tokenizer");
    let tokenizer = Tokenizer::new(path).unwrap();
    let with_chunks = std::env::args().nth(2).map_or(false, |mode| mode == "chunks");
    let mut output = BufWriter::new(io::stdout());
    for line in io::stdin().lock().lines().map(Result::unwrap) {
        let sentences: Vec<String> = tokenizer
            .sentencize(&line)
            .map(|sentence| {
                let sentence = sentence.into_sentence();
                let words: Vec<_> = sentence
                    .iter()
                    .map(|token| match with_chunks {
                        true => format!("{}/{}", token.word().as_str(), token.chunks().join(",")),
                        false => token.word().as_str().to_string(),
                    })
                    .collect();
                words.join("\u{1F}")
            })
            .collect();
        writeln!(output, "{}", sentences.join("\u{1E}")).unwrap();
    }
}
