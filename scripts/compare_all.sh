#!/usr/bin/env bash
# Prints the first line of the comparison with LanguageTool for each language, and writes all of it to storage/slim/<lang>.cmp.
# Usage: scripts/compare_all.sh <lang or variant>...
for code in "$@"; do
    python3 scripts/lt_compare.py "storage/lt/$code.tatoeba.jsonl" "storage/slim/$code.tatoeba.jsonl" 60 3 > "storage/slim/$code.cmp"
    echo "$code $(head -1 "storage/slim/$code.cmp")"
done
