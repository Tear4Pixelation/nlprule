#!/usr/bin/env bash
# Compiles languages with a given build of the tools and records the results on the regression corpus.
# Usage: scripts/baseline.sh <tools_dir> <out_dir> <lang>...
set -u
tools_dir=$1; out_dir=$2; shift 2
mkdir -p "$out_dir" storage/corpus
for lang in "$@"; do
    corpus=storage/corpus/$lang.txt
    [ -f "$corpus" ] || data/venv/bin/python build/extract_corpus.py "data/lang/$lang" "$corpus"
    if [ ! -s "$out_dir/${lang}_rules.bin" ]; then
        NLPRULE_DATE_ANCHOR=2014-01-01 RUST_LOG=ERROR "$tools_dir/compile" --build-dir "data/lang/$lang" \
            --tokenizer-out "$out_dir/${lang}_tokenizer.bin" --rules-out "$out_dir/${lang}_rules.bin" \
            > "$out_dir/$lang.log" 2>&1 || { echo "$lang: compile FAILED"; tail -2 "$out_dir/$lang.log"; rm -f "$out_dir/${lang}_rules.bin"; continue; }
    fi
    start=$(date +%s%N)
    NLPRULE_DATE_ANCHOR=2014-01-01 "$tools_dir/check_server" "$out_dir/${lang}_tokenizer.bin" "$out_dir/${lang}_rules.bin" "$lang" \
        < "$corpus" > "$out_dir/$lang.jsonl" 2> "$out_dir/$lang.err"
    echo "$lang: exit=$? sentences=$(wc -l < "$out_dir/$lang.jsonl") time=$(( ($(date +%s%N) - start) / 1000000 ))ms panics=$(grep -c '"PANIC"' "$out_dir/$lang.jsonl") size=$(du -ch "$out_dir/${lang}_tokenizer.bin" "$out_dir/${lang}_rules.bin" | tail -1 | cut -f1)"
done
