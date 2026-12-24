#!/usr/bin/env python3
"""Compares the results of check_server with those of LanguageTool.

Usage: lt_compare.py <languagetool.jsonl> <nlprule.jsonl> [rules to list=30] [examples per rule=2]

A match is found if any match of the other one overlaps with it. Prints the rules with the most matches which only
one of them has."""
import json
import sys
from collections import defaultdict


def load(path):
    with open(path, encoding="utf-8") as file:
        return {result["text"]: result["hits"] for result in map(json.loads, file)}


def overlaps(first, second):
    return first[1] < second[2] and second[1] < first[2]


reference, own = load(sys.argv[1]), load(sys.argv[2])
rule_count = int(sys.argv[3]) if len(sys.argv) > 3 else 30
example_count = int(sys.argv[4]) if len(sys.argv) > 4 else 2
missing, extra = defaultdict(list), defaultdict(list)
totals = defaultdict(int)
for text in reference.keys() & own.keys():
    encoded = text.encode()
    for hits, others, only, kind in (
        (reference[text], own[text], missing, "LanguageTool"),
        (own[text], reference[text], extra, "nlprule"),
    ):
        for hit in hits:
            totals[kind] += 1
            matching = [other for other in others if overlaps(hit, other)]
            if matching:
                totals[f"{kind} found"] += 1
                totals[f"{kind} same correction"] += any(other[3] == hit[3] for other in matching)
            else:
                marked = encoded[hit[1] : hit[2]].decode(errors="replace")
                only[hit[0]].append(f"{text}  [{marked}] -> [{hit[3]}]"
                                    + (f" #{hit[4]}" if len(hit) > 4 and hit[4] else ""))
print(
    f"{len(reference.keys() & own.keys())} sentences; "
    f"LanguageTool: {totals['LanguageTool']} matches, {totals['LanguageTool found']} also in nlprule, "
    f"{totals['LanguageTool same correction']} with the same correction; "
    f"nlprule: {totals['nlprule']} matches, {totals['nlprule'] - totals['nlprule found']} not in LanguageTool"
)
for title, only in (("MISSING", missing), ("EXTRA", extra)):
    for rule, examples in sorted(only.items(), key=lambda item: -len(item[1]))[:rule_count]:
        print(f"{title} {len(examples):4} {rule}")
        for example in examples[:example_count]:
            print(f"          {example}")
