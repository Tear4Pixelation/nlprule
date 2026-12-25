//! Measures on one thread where the time goes when checking sentences.
//!
//! Usage: speed <tokenizer.bin> <rules.bin> <lang> <sentences.txt> [rules to list=15]

use nlprule::{Rules, Tokenizer};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rule_count: usize = args.get(5).map_or(15, |count| count.parse().unwrap());
    rayon::ThreadPoolBuilder::new().num_threads(1).build_global().unwrap();

    let start = Instant::now();
    let mut tokenizer = Tokenizer::new(&args[1]).unwrap();
    tokenizer.set_language(&args[3]);
    let rules = Rules::with_lang(&args[2], &args[3]).unwrap();
    println!("load: {:?}", start.elapsed());

    let (mut tokenizer_bytes, mut rules_bytes) = (Vec::new(), Vec::new());
    tokenizer.to_writer_unpacked(&mut tokenizer_bytes).unwrap();
    rules.to_writer_unpacked(&mut rules_bytes).unwrap();
    let start = Instant::now();
    Tokenizer::from_reader(&*tokenizer_bytes).unwrap();
    Rules::from_reader(&*rules_bytes).unwrap();
    let size = tokenizer_bytes.len() + rules_bytes.len();
    println!("load unpacked: {:?}, {} bytes", start.elapsed(), size);

    let text = std::fs::read_to_string(&args[4]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    // the first run compiles the regexes
    let mut warm_up = Duration::default();
    for round in 0..2 {
        let start = Instant::now();
        for line in &lines {
            rules.suggest(line, &tokenizer);
        }
        if round == 0 {
            warm_up = start.elapsed();
        } else {
            println!("{} texts: {:?}, first time {:?}", lines.len(), start.elapsed(), warm_up);
        }
    }

    let start = Instant::now();
    let sentences: Vec<_> = lines.iter().flat_map(|line| tokenizer.pipe(line)).collect();
    println!("tokenizer: {:?}", start.elapsed());

    let mut times = rules.time_per_rule(&sentences);
    times.sort();
    println!("{} rules: {:?}", times.len(), times.iter().map(|(time, _)| *time).sum::<Duration>());
    for (time, id) in times.iter().rev().take(rule_count) {
        println!("  {:>10} us {}", time.as_micros(), id);
    }
}
