//! Creates a small chunker from the models of OpenNLP, which `compile` then uses instead of them.
//!
//! The text for the training is a file with one sentence per line; a few hundred thousand sentences of different kinds
//! work well. An optional second file is used to measure how often both chunkers agree.

use clap::Parser;
use nlprule::compile::distill::{agreement, distill, Options};
use nlprule::compile::{read_chunker, write_chunker, Error};
use std::path::{Path, PathBuf};

#[derive(Parser)]
struct Arguments {
    /// chunker.json, as written by build/chunker.py
    #[clap(long, parse(from_os_str))]
    models: PathBuf,
    #[clap(long, parse(from_os_str))]
    sentences: PathBuf,
    #[clap(long, parse(from_os_str))]
    test_sentences: Option<PathBuf>,
    /// chunker.bin in the build directory
    #[clap(long, parse(from_os_str))]
    output: PathBuf,
    #[clap(long, default_value = "3")]
    token_penalty: f32,
    #[clap(long, default_value = "40")]
    tag_penalty: f32,
    #[clap(long, default_value = "40")]
    chunk_penalty: f32,
    #[clap(long, default_value = "30")]
    minimum_count: u32,
    #[clap(long, default_value = "100")]
    minimum_word_count: u32,
    #[clap(long, default_value = "2")]
    rounds: usize,
    /// Only use so many sentences.
    #[clap(long, default_value = "1000000")]
    limit: usize,
}

fn read_lines(path: &Path, limit: usize) -> Vec<String> {
    // the models only know the straight apostrophe
    let text = std::fs::read_to_string(path).unwrap().replace('’', "'");
    text.lines().filter(|line| !line.trim().is_empty()).take(limit).map(str::to_string).collect()
}

fn main() -> Result<(), Error> {
    let arguments = Arguments::parse();
    let large = read_chunker(&arguments.models)?;
    let options = Options {
        penalties: [arguments.token_penalty, arguments.tag_penalty, arguments.chunk_penalty],
        minimum_count: arguments.minimum_count,
        minimum_word_count: arguments.minimum_word_count,
        rounds: arguments.rounds,
    };
    let small = distill(&large, &read_lines(&arguments.sentences, arguments.limit), &options);
    write_chunker(&small, &arguments.output)?;
    if let Some(path) = &arguments.test_sentences {
        let [tags, chunks, sentences] = agreement(&large, &small, &read_lines(path, usize::MAX));
        println!("same tags: {:.3}, same chunks: {:.3}, sentences with the same chunks: {:.3}", tags, chunks, sentences);
    }
    Ok(())
}
