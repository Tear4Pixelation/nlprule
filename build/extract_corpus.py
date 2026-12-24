"""Extracts the example sentences of a language's grammar rules, as a regression corpus.

Usage: python extract_corpus.py <build_dir> <out.txt> [max_sentences]
"""
import random
import sys
from pathlib import Path

import lxml.etree as ET

build_dir, out_path = Path(sys.argv[1]), Path(sys.argv[2])
max_sentences = int(sys.argv[3]) if len(sys.argv) > 3 else 4000

parser = ET.XMLParser(resolve_entities=True, load_dtd=True, huge_tree=True)
root = ET.parse(str(build_dir / "grammar.xml"), parser).getroot()
sentences = set()
for example in root.iter("example"):
    text = " ".join("".join(example.itertext()).split())
    if text:
        sentences.add(text)
sentences = sorted(sentences)
random.Random(0).shuffle(sentences)
out_path.write_text("\n".join(sentences[:max_sentences]) + "\n", encoding="utf-8")
print(f"{out_path}: {min(len(sentences), max_sentences)} of {len(sentences)} sentences")
