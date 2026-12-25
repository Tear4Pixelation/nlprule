#!/usr/bin/env bash
# Builds the tools, compiles languages and checks sentences with them, all in parallel.
# Usage: [SIZES=1] [OUT=<directory>] [DATA=<directory of the build directories>] scripts/try.sh <lang>...
# Results are in OUT, by default storage/slim: <lang>.<corpus>.jsonl for the examples of the rules (corpus), natural sentences
# (tatoeba).
set -u
# each part is checked with one thread
PARTS=6
export RAYON_NUM_THREADS=1
export NLPRULE_DATE_ANCHOR=2014-01-01
out=${OUT:-storage/slim}
cargo build --release -p nlprule --features compile,bin,zh,ja --bins 2>&1 | grep -E "^error" -A14 && exit 1
mkdir -p "$out"
cp target/release/{check_server,compile,sizes,run,tokens,readings,speed} "$out/"

check() { # <lang or variant> <corpus> <sentences>
    local code=$1 lang=${1%%-*} corpus=$2 sentences=$3 temp
    [ -f "$sentences" ] || return
    temp=$(mktemp -d "$out/check.XXXX")
    split -n "l/$PARTS" -d "$sentences" "$temp/part"
    local started=$(date +%s%N)
    for part in "$temp"/part??; do
        "$out/check_server" "$out/${lang}_tokenizer.bin" "$out/${lang}_rules.bin" "$code" < "$part" > "$part.jsonl" 2>> "$temp/log" &
    done
    wait
    cat "$temp"/part??.jsonl > "$out/$code.$corpus.jsonl"
    echo "$code $corpus: $(wc -l < "$out/$code.$corpus.jsonl") sentences in $((($(date +%s%N) - started) / 1000000)) ms," \
        "$(grep -c '"PANIC"' "$out/$code.$corpus.jsonl") panics"
    rm -r "$temp"
}

for lang in "$@"; do
    (
        rm -f "$out/${lang}_rules.bin"
        started=$(date +%s)
        env -u RAYON_NUM_THREADS "$out/compile" --build-dir "${DATA:-data/lang}/$lang" --tokenizer-out "$out/${lang}_tokenizer.bin" \
            --rules-out "$out/${lang}_rules.bin" > "$out/$lang.compile.log" 2>&1 || tail -3 "$out/$lang.compile.log"
        echo "$lang compiled in $(($(date +%s) - started)) s"
        check "$lang" corpus "storage/corpus/$lang.txt" &
        check "$lang" tatoeba "data/tatoeba/$lang.txt" &
        # the default variant is checked with the plain code
        for variant in "${DATA:-data/lang}/$lang"/variants/*; do
            [ -d "$variant" ] && [[ "$(basename "$variant")" != @(pt-PT|de-DE|en-US|nl-NL) ]] &&
                check "$(basename "$variant")" tatoeba "data/tatoeba/$lang.txt" &
        done
        if [ -n "${SIZES:-}" ]; then
            for part in tokenizer rules; do
                echo "$lang $part: $(brotli -q 9 -w 24 -c "$out/${lang}_$part.bin" | wc -c) bytes compressed" &
            done
        fi
        wait
    ) > "$out/$lang.out" 2>&1 &
done
wait
for lang in "$@"; do cat "$out/$lang.out"; done
