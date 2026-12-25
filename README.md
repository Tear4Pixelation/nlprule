# nlprule

Checks spelling, grammar and style without a server: a Rust implementation of [LanguageTool](https://languagetool.org),
small enough to run in a browser or on a phone.

This is a fork of [nlprule](https://github.com/bminixhofer/nlprule) by Benjamin Minixhofer, based on the
[fork for all languages](https://github.com/alexvinasdev/nlprule) by Alex. Compared to them, it has

- the rules and dictionaries of LanguageTool 6.9-SNAPSHOT,
- the spell checkers of LanguageTool, with the same corrections in nearly all cases,
- ported Java rules, such as the agreement of German nouns ("den Auto" → "das Auto"),
- much smaller files: German is 4.4 MB compressed, English 2.6 MB,
- a pure Rust regex engine as an option and a [C interface](ffi/src/lib.rs), both also for WebAssembly.

The names of the packages are the same as those of the original, but this fork is not published on crates.io or PyPI.

## Languages

*Size* is the download of all data of a language, compressed with Brotli (level 9).

*LanguageTool* is the number of mistakes which a LanguageTool 6.9-SNAPSHOT server without n-gram data finds in natural
sentences from [Tatoeba](https://tatoeba.org), *found* how many of them nlprule finds as well, and *same* how many have
the same first correction. *Extra* are those which only nlprule finds. The numbers say how similar both are, not how
good LanguageTool is.

*Licence* is the one of the dictionaries according to LanguageTool's notes. *Not stated* means that they don't mention one,
other than the LGPL of LanguageTool itself.

| Language | Size | Sentences | LanguageTool | Found | Same | Extra | Licence |
|---|---|---|---|---|---|---|---|
| Arabic (`ar`) | 1.30 MB | 3,000 | 1,817 | 1,817 | 1,694 | 0 | GPL-2.0+ / LGPL-2.1 / MPL-1.1 |
| Asturian (`ast`) | 0.54 MB | 454 | 430 | 430 | 430 | 2 | GPL-3.0 |
| Belarusian (`be`) | 0.50 MB | 3,000 | 839 | 839 | 839 | 0 | not stated |
| Breton (`br`) | 0.93 MB | 3,000 | 617 | 617 | 609 | 3 | GPL |
| Catalan (`ca`) | 4.22 MB | 3,000 | 690 | 687 | 621 | 10 | LGPL-2.1 / GPL-2.0 |
| Chinese (`zh`) | 0.08 MB | 3,000 | 63 | 17 | 17 | 14 | not stated |
| Crimean Tatar (`crh`) | 1.44 MB | 361 | 329 | 254 | 175 | 0 | MPL-1.1 |
| Danish (`da`) | 0.63 MB | 3,000 | 156 | 156 | 150 | 0 | GPL-2.0 / LGPL-2.1 / MPL-1.1 |
| Dutch (`nl`) | 6.54 MB | 3,000 | 125 | 122 | 107 | 1 | LGPL-2.1+; CC BY 3.0 |
| English (`en`) | 2.62 MB | 3,000 | 658 | 643 | 643 | 2 | LGPL-2.1 (package), public domain and permissive word lists |
| Esperanto (`eo`) | 0.28 MB | 3,000 | 968 | 968 | 960 | 0 | GPL |
| French (`fr`) | 2.51 MB | 3,000 | 217 | 206 | 205 | 2 | CC BY-SA 4.0 (tags), MPL-2.0 (spelling) |
| Galician (`gl`) | 2.67 MB | 3,000 | 693 | 683 | 485 | 5 | GPL-3.0 |
| German (`de`) | 4.39 MB | 3,000 | 217 | 195 | 141 | 4 | CC BY-SA 4.0 (tags), GPL-2.0 / GPL-3.0 (spelling) |
| Greek (`el`) | 0.47 MB | 3,000 | 543 | 533 | 520 | 0 | LGPL; MPL-1.1 / GPL-2.0 / LGPL-2.1 |
| Irish (`ga`) | 5.58 MB | 1,557 | 779 | 771 | 756 | 2 | GPL-2.0 (not stated whether also later versions) |
| Italian (`it`) | 0.61 MB | 3,000 | 138 | 138 | 138 | 0 | CC BY-SA 2.0 / LGPL (tags), GPL-3.0 (spelling) |
| Japanese (`ja`) | 0.03 MB | 3,000 | 22 | 11 | 11 | 2 | not stated |
| Khmer (`km`) | 0.41 MB | 2,241 | 4,272 | 4,271 | 4,264 | 0 | **CC BY-NC-SA 3.0 (tags)**, GPL-3.0 (spelling) |
| Lithuanian (`lt`) | < 0.01 MB | 3,000 | 22 | 22 | 22 | 0 | not stated |
| Malayalam (`ml`) | < 0.01 MB | – | – | – | – | – | GPL |
| Persian (`fa`) | 0.03 MB | 3,000 | 109 | 106 | 106 | 2 | not stated |
| Polish (`pl`) | 3.79 MB | 3,000 | 249 | 249 | 249 | 0 | BSD (tags), GPL / LGPL / MPL (spelling) |
| Portuguese (`pt`) | 3.59 MB | 3,000 | 983 | 961 | 960 | 4 | LGPL-2.1 |
| Romanian (`ro`) | 0.90 MB | 3,000 | 183 | 179 | 179 | 1 | LGPL; GPL-2.0 / LGPL-2.1 / MPL-1.1 |
| Russian (`ru`) | 2.88 MB | 3,000 | 133 | 133 | 133 | 0 | LGPL |
| Serbian (`sr`) | 1.67 MB | 3,000 | 11,313 | 11,313 | 11,278 | 0 | LGPL-2.1+ / MPL-1.1+ / GPL-2.0+ |
| Slovak (`sk`) | 1.04 MB | 3,000 | 567 | 565 | 565 | 0 | LGPL; GPL-2.0 / LGPL-2.1 / MPL-1.1 |
| Slovenian (`sl`) | 0.30 MB | 1,447 | 238 | 238 | 238 | 0 | LGPL / GPL |
| Spanish (`es`) | 2.85 MB | 3,000 | 228 | 228 | 228 | 0 | LGPL-2.1 |
| Swedish (`sv`) | 0.83 MB | 3,000 | 87 | 87 | 85 | 0 | LGPL |
| Tagalog (`tl`) | 0.19 MB | 3,000 | 3,870 | 3,870 | 2,807 | 2 | LGPL (tags), GPL-2.0+ (spelling) |
| Tamil (`ta`) | 0.03 MB | 340 | 84 | 82 | 81 | 4 | GPL-3.0 |
| Ukrainian (`uk`) | 3.84 MB | 3,000 | 385 | 377 | 361 | 0 | LGPL-2.1+ |

German has fewer equal corrections because they are sorted in another way than in LanguageTool, where usual typing mistakes
often get strange corrections. With one made-up typing mistake in a common word (swapped, missing, doubled or wrong
letters, joined words), the first correction is right in 298 and 315 of two sets of 400 sentences, and in 231 and 240 of
them with LanguageTool.

Portuguese is European Portuguese here; Brazilian Portuguese and other variants of languages are in the same files.
These are `pt-PT` and `pt-BR`, `en-US`, `en-GB`, `en-CA` and `en-AU`, and `de-DE`, `de-AT` and `de-CH`; the first is the default.

Limits:

- **Chinese and Japanese** need the features `zh` and `ja` and find only a part, since they split words in another way
  than LanguageTool.
- **Crimean Tatar** has no spell checker for Cyrillic text.
- **Lithuanian** has a few rules, but no spell checker, as in LanguageTool. **Malayalam** compiles, but could not be
  compared.
- Rules which need n-gram data, mostly about words which are easily confused, are not supported.

## Usage

```rust
use nlprule::{Rules, Tokenizer};

let tokenizer = Tokenizer::new("de_tokenizer.bin")?;
let rules = Rules::new("de_rules.bin")?;

for suggestion in rules.suggest("Ich sehe den Frau.", &tokenizer) {
    println!("{:?} {} {:?}", suggestion.span().char(), suggestion.message(), suggestion.replacements());
}
```

The files are packed. Loading them takes one or two seconds for the largest languages, so programs which start often
should store the result of `to_writer_unpacked`, which loads in less than 0.1 seconds.

Features of the crate:

| Feature | |
|---|---|
| `regex-onig` | Oniguruma as regex engine (default) |
| `regex-fancy` | fancy-regex, which is pure Rust and works in WebAssembly. Same results, see `ffi/check.sh` |
| `zh`, `ja` | word segmentation for Chinese and Japanese |
| `compile`, `bin` | needed to build the files |

### WebAssembly and other languages

[`ffi`](ffi) has a C interface which returns matches as JSON, with offsets in UTF-16 as in JavaScript and Kotlin.
[`check.mjs`](ffi/check.mjs) shows how to use it from JavaScript.

```bash
cargo build -p nlprule-ffi --profile release-small --target wasm32-unknown-unknown \
    --no-default-features --features regex-fancy
```

`nlprule_detect` finds out which of a few languages a text is written in, with [whatlang](https://github.com/greyblake/whatlang-rs)
(MIT). It does not know Asturian, Breton, Crimean Tatar, Galician and Irish, and never returns them. If one of them is a
candidate, languages it could be mistaken for are not returned either, such as Spanish for Galician.

Apps use `nlprule_store` and `nlprule_load_stored`, which work with files and notice damaged ones. Build them with the
profile `release-native`, where a bug in a rule makes a check fail instead of ending the app.

The library is 1.2 MB compressed. German needs about 90 MB of memory in it, and 2 to 3 ms per sentence.

## Building the files of a language

This needs Java, Python with the packages in `build/requirements.txt`, and an unzipped
[snapshot of LanguageTool](https://internal1.languagetool.org/snapshots/).

```bash
python build/make_build_dirs.py --lt_dir LanguageTool --out_root data/lang --langs de
cargo run --release -p nlprule --features compile,bin,zh,ja --bin compile -- --build-dir data/lang/de \
    --tokenizer-out de_tokenizer.bin --rules-out de_rules.bin
```

`scripts/try.sh` compiles languages and checks sentences with them, `scripts/lt_check.py` gets the results of a
LanguageTool server and `scripts/compare_all.sh` compares both.

## Licence

- The code of nlprule is licensed under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as the original.
- Large parts of `nlprule/src/rule` and `nlprule/src/tokenizer` are ported from LanguageTool, and `ffi` uses them:
  [LGPL 2.1](LICENSE-LGPL) or later. This therefore applies to the library as a whole.
- The compiled files of a language contain the rules of LanguageTool (LGPL 2.1 or later) and dictionaries with the
  licences above. Several are under the GPL, so whoever distributes the files has to follow it. **The tags of Khmer
  must not be used commercially**, which is not compatible with the GPL.

Thanks to the authors of LanguageTool, its dictionaries and nlprule. This project is not affiliated with LanguageTool.
