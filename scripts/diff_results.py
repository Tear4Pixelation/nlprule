#!/usr/bin/env python3
"""Compares two result files of check_server: which rules gained or lost matches.

Usage: diff_results.py <before.jsonl> <after.jsonl> [examples per rule=2]"""
import json
import sys
from collections import defaultdict


def load(path):
    with open(path, encoding="utf-8") as file:
        return [json.loads(line) for line in file]


before, after = load(sys.argv[1]), load(sys.argv[2])
example_count = int(sys.argv[3]) if len(sys.argv) > 3 else 2
changes = {"lost": defaultdict(list), "gained": defaultdict(list)}
changed_sentences = 0
for old, new in zip(before, after):
    assert old["text"] == new["text"]
    old_hits, new_hits = ({tuple(hit) for hit in result["hits"]} for result in (old, new))
    changed_sentences += old_hits != new_hits
    for kind, hits in (("lost", old_hits - new_hits), ("gained", new_hits - old_hits)):
        for rule, start, end, replacement, *_ in sorted(hits):
            marked = old["text"].encode()[start:end].decode(errors="replace")
            changes[kind][rule].append(f"{old['text']}  [{marked}] -> [{replacement}]")
print(f"{len(before)}/{len(after)} sentences, {changed_sentences} changed")
for kind, rules in changes.items():
    for rule, examples in sorted(rules.items(), key=lambda item: -len(item[1]))[:40]:
        print(f"{kind} {len(examples):4} {rule}")
        for example in examples[:example_count]:
            print(f"          {example}")
