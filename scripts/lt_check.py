#!/usr/bin/env python3
"""Checks each line of a file with a LanguageTool server, with the same output format as check_server.

Usage: lt_check.py <language> <sentences.txt> <output.jsonl> [server=http://localhost:8081]"""
import json
import sys
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

LANGUAGE_CODES = {"de": "de-DE", "en": "en-US", "pt": "pt-PT", "ca": "ca-ES", "nl": "nl-NL"}


# each request has a large overhead, so the sentences are sent as paragraphs of longer texts
BATCH_SIZE = 50
SEPARATOR = "\n\n"


def utf16_length(text):
    return len(text.encode("utf-16-le")) // 2


def check(batch):
    payload = urllib.parse.urlencode({"language": language_code, "text": SEPARATOR.join(batch)}).encode()
    with urllib.request.urlopen(f"{server}/v2/check", payload) as response:
        matches = json.load(response)["matches"]

    results = []
    sentence_start = 0
    for sentence in batch:
        utf16 = sentence.encode("utf-16-le")

        def byte_offset(offset):
            return len(utf16[: 2 * offset].decode("utf-16-le", errors="ignore").encode())

        hits = []
        for match in matches:
            start = match["offset"] - sentence_start
            if 0 <= start < utf16_length(sentence):
                replacements = match["replacements"]
                hits.append(
                    [
                        match["rule"]["id"],
                        byte_offset(start),
                        byte_offset(start + match["length"]),
                        replacements[0]["value"] if replacements else "",
                    ]
                )
        results.append({"text": sentence, "hits": hits})
        sentence_start += utf16_length(sentence) + len(SEPARATOR)
    return results


language, sentence_path, output_path = sys.argv[1:4]
server = sys.argv[4] if len(sys.argv) > 4 else "http://localhost:8081"
language_code = LANGUAGE_CODES.get(language, language)
with open(sentence_path, encoding="utf-8") as file:
    sentences = file.read().splitlines()
batches = [sentences[start : start + BATCH_SIZE] for start in range(0, len(sentences), BATCH_SIZE)]
with ThreadPoolExecutor(4) as executor, open(output_path, "w", encoding="utf-8") as output:
    for results in executor.map(check, batches):
        for result in results:
            output.write(json.dumps(result, ensure_ascii=False) + "\n")
