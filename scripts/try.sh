#!/usr/bin/env bash
# Builds the tools and compiles and checks languages at the same time. Usage: scripts/try.sh <lang>...
set -u
cargo build --release -p nlprule --features compile,bin,zh,ja --bins 2>&1 | grep -E "^error" -A14 && exit 1
mkdir -p storage/slim
cp target/release/{check_server,compile,sizes,run} storage/slim/
for lang in "$@"; do
    (
        rm -f "storage/slim/${lang}_rules.bin"
        bash scripts/baseline.sh storage/slim storage/slim "$lang"
        storage/slim/sizes storage/slim/"$lang"_{tokenizer,rules}.bin | grep -v unique | grep -E "^(tagger |rules |multitoken|speller|synthesizer|total|chunker)"
        for part in tokenizer rules; do
            echo "$lang $part: $(brotli -q 9 -w 24 -c "storage/slim/${lang}_$part.bin" | wc -c) bytes compressed"
        done
    ) > "storage/slim/$lang.out" 2>&1 &
done
wait
for lang in "$@"; do cat "storage/slim/$lang.out"; done
