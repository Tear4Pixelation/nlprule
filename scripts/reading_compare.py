#!/usr/bin/env python3
"""Compares the readings of the words after the disambiguation in LanguageTool and nlprule.

Usage: reading_compare.py <LanguageTool's readings> <nlprule's readings> [differences to list=20] [examples=1]

The arguments are the outputs of build/ReadingExporter.java and the tool `readings` for the same sentences."""
import sys
from collections import defaultdict


def load(path):
    with open(path, encoding="utf-8") as file:
        texts = file.read().split("\n\n")
    return [[line.split("\t") for line in text.split("\n") if "\t" in line] for text in texts]


expected, own = load(sys.argv[1]), load(sys.argv[2])
listed = int(sys.argv[3]) if len(sys.argv) > 3 else 20
example_count = int(sys.argv[4]) if len(sys.argv) > 4 else 1
totals, differences = defaultdict(int), defaultdict(list)
for first_text, second_text in zip(expected, own):
    if len(first_text) != len(second_text):
        totals["texts with different words"] += 1
        continue
    for first, second in zip(first_text, second_text):
        totals["words"] += 1
        if first[1] != second[1]:
            totals["words with different readings"] += 1
            first_readings, second_readings = set(first[1].split()), set(second[1].split())
            key = lambda readings: " ".join(sorted({reading.rpartition("/")[2] for reading in readings}))
            only = f"LT only [{key(first_readings - second_readings)}]  own only [{key(second_readings - first_readings)}]"
            differences[only].append(f"{first[0]}: {' '.join(word[0] for word in first_text)}")
        elif first[2] != second[2]:
            totals["words with different marks"] += 1
            differences[f"mark {first[2]} <> {second[2]}"].append(
                f"{first[0]}: {' '.join(word[0] for word in first_text)}")
print(", ".join(f"{count} {name}" for name, count in totals.items()))
for difference, examples in sorted(differences.items(), key=lambda item: -len(item[1]))[:listed]:
    print(f"{len(examples):5} {difference[:300]}")
    for example in examples[:example_count]:
        print(f"          {example}")
