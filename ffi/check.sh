#!/usr/bin/env bash
# Builds the WebAssembly library and compares its results with those of `check_server` in storage/slim (see scripts/try.sh).
# Usage: ffi/check.sh <lang>...
set -u
export CARGO_TARGET_DIR=storage/target
cargo build -p nlprule-ffi --profile release-small --target wasm32-unknown-unknown --no-default-features \
    --features regex-fancy 2>&1 | grep -E '^error' -A12 && exit 1
wasm=$CARGO_TARGET_DIR/wasm32-unknown-unknown/release-small/nlprule_ffi.wasm
echo "wasm: $(stat -c %s $wasm) bytes, $(brotli -q 11 -c $wasm | wc -c) compressed"
temp=$(mktemp -d storage/slim/wasm.XXXX)
for lang in "$@"; do
    echo "== $lang"
    head -500 "data/tatoeba/$lang.txt" > "$temp/sentences"
    node ffi/check.mjs $wasm "storage/slim/${lang}_tokenizer.bin" "storage/slim/${lang}_rules.bin" "$lang" \
        "$temp/sentences" > "$temp/found"
    python3 - "storage/slim/$lang.tatoeba.jsonl" "$temp/found" <<'PYTHON'
import json
import sys

compared = different = 0
for line, own in zip(open(sys.argv[1]), open(sys.argv[2])):
    result = json.loads(line)
    text = result["text"].encode()
    wanted = sorted(f"{hit[0]} {text[hit[1]:hit[2]].decode()}" for hit in result["hits"])
    found = sorted(hit.split(" -> ")[0] for hit in json.loads(own))
    compared += 1
    if wanted != found:
        different += 1
        print("DIFFERENT", result["text"], wanted, found)
print(f"{different} of {compared} sentences differ")
PYTHON
done
rm -r "$temp"
