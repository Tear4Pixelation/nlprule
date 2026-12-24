#!/usr/bin/env python3
"""Compares how LanguageTool and nlprule split texts into sentences and words.

Usage: token_compare.py <directory with tokens and the tokenizers> <directory for LanguageTool's words>
       <language>=<sentences>...
LT has to be the directory of LanguageTool if its words of a language are not in the directory yet."""
import os
import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

tools, references = Path(sys.argv[1]), Path(sys.argv[2])
VARIANTS = {"de": "de-DE", "en": "en-US", "pl": "pl-PL", "pt": "pt-BR", "ru": "ru-RU", "uk": "uk-UA", "ca": "ca-ES"}


def reference(language, sentences):
    path = references / f"{language}.tokens"
    if not path.exists():
        directory = os.environ["LT"]
        classpath = f"{directory}/languagetool.jar:{directory}:{directory}/libs/*"
        command = ["java", "-Xmx900m", "-XX:ActiveProcessorCount=2", "-cp", classpath, "build/TokenExporter.java"]
        output = subprocess.run(command + [VARIANTS.get(language, language)], stdin=open(sentences, "rb"),
                                capture_output=True)
        if output.returncode:
            raise RuntimeError(output.stderr.decode()[-300:])
        path.write_bytes(output.stdout)
    return path.read_text(encoding="utf-8").split("\n")


def compare(argument):
    language, sentences = argument.split("=")
    try:
        expected = reference(language, sentences)
        own = subprocess.run([tools / "tokens", tools / f"{language}_tokenizer.bin"], stdin=open(sentences, "rb"),
                             capture_output=True, check=True).stdout.decode().split("\n")
    except Exception as error:
        return f"{language}: {error}"
    # LanguageTool replaces some characters
    clean = lambda text: text.replace("’", "'").replace("\u2011", "-").replace("\u2010", "-").replace("\u00AD", "")
    pairs = [(clean(first), clean(second)) for first, second in zip(expected, own)]
    words = [(first, second) for first, second in pairs
             if first.replace("\x1e", "\x1f") != second.replace("\x1e", "\x1f")]
    splits = [pair for pair in pairs if pair not in words and pair[0] != pair[1]]
    lines = [f"{language}: {len(pairs)} texts, {len(words)} with different words, {len(splits)} with different sentences"]
    differences = Counter()
    for first, second in words:
        first, second = (text.replace("\x1e", "\x1f").split("\x1f") for text in (first, second))
        start = next((i for i, pair in enumerate(zip(first, second)) if pair[0] != pair[1]), 0)
        differences[f"{'|'.join(first[start:start + 4])}   <>   {'|'.join(second[start:start + 4])}"] += 1
    lines += [f"    {count} {text}" for text, count in differences.most_common(int(os.environ.get("EXAMPLES", 4)))]
    for first, second in splits[: int(os.environ.get("EXAMPLES", 4)) // 2]:
        lines += [f"    SENTENCES {first}".replace("\x1f", " ").replace("\x1e", " || "),
                  f"           <> {second}".replace("\x1f", " ").replace("\x1e", " || ")]
    return "\n".join(lines)


with ThreadPoolExecutor(6) as executor:
    for result in executor.map(compare, sys.argv[3:]):
        print(result)
