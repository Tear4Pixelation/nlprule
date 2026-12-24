#!/usr/bin/env python3
"""Compares the chunks of LanguageTool (build/ChunkExporter.java) with those of nlprule (`tokens <tokenizer> chunks`).

Usage: chunk_compare.py <languagetool.chunks> <nlprule.chunks> [examples=5]"""
import sys
from collections import Counter

reference, own = (open(path, encoding="utf-8").read().split("\n") for path in sys.argv[1:3])
example_count = int(sys.argv[3]) if len(sys.argv) > 3 else 5
words = same = lines = same_lines = 0
differences, examples = Counter(), []
for expected, actual in zip(reference, own):
    expected, actual = ([word.rsplit("/", 1) for word in line.replace("\x1e", "\x1f").split("\x1f")]
                        for line in (expected, actual))
    if len(expected) != len(actual):
        continue  # different words
    lines += 1
    different = [(first, second) for first, second in zip(expected, actual) if first[-1] != second[-1]]
    words += len(expected)
    same += len(expected) - len(different)
    same_lines += not different
    differences.update((first[-1], second[-1]) for first, second in different)
    if different:
        examples.append(" ".join(word if (word, tag) == tuple(other) else f"{word}[{tag} <> {other[-1]}]"
                                 for (word, tag), other in zip(expected, actual)))
print(f"{same / words:.3%} of {words} words and {same_lines / lines:.2%} of {lines} lines have the same chunks")
for (expected, actual), count in differences.most_common(example_count):
    print(f"  {count:4} {expected} <> {actual}")
for example in examples[:example_count]:
    print(f"  {example}")
