//! Prints the size of each component of a tokenizer and a rules binary.
//! Usage: `sizes <tokenizer.bin> <rules.bin>`

use nlprule::{Rules, Tokenizer};

fn print(title: &str, report: nlprule::size_report::Report) {
    println!("== {}", title);
    for (name, (bytes, count)) in report {
        println!("{:<32} {:>10.1} KB {:>8}", name, bytes as f64 / 1024.0, count);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    print("tokenizer", Tokenizer::new(&args[1]).unwrap().size_report());
    print("rules", Rules::new(&args[2]).unwrap().size_report());
}
