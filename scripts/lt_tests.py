#!/usr/bin/env python3
"""Checks the rules implemented in code with the sentences of LanguageTool's own unit tests.

Usage: lt_tests.py <LanguageTool repository> <directory with check_server and the compiled files>
       [rule] [failures to list=20]

Prints for each rule how many of the wrong sentences are found and how many of the right ones are reported."""
import json
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

RULES = {
    "DE_AGREEMENT": "AgreementRuleTest",
    "DE_AGREEMENT2": "AgreementRule2Test",
    "DE_VERBAGREEMENT": "VerbAgreementRuleTest",
    "DE_SUBJECT_VERB_AGREEMENT": "SubjectVerbAgreementRuleTest",
    "DE_CASE": "CaseRuleTest",
    "UK_PREP_NOUN_INFLECTION_AGREEMENT": "TokenAgreementPrepNounRuleTest",
    "UK_NUMR_NOUN_INFLECTION_AGREEMENT": "TokenAgreementNumrNounRuleTest",
}
STRING = r'"((?:[^"\\]|\\.)*)"'

repository, tools = Path(sys.argv[1]), Path(sys.argv[2])
only_rule = sys.argv[3] if len(sys.argv) > 3 else None
failure_count = int(sys.argv[4]) if len(sys.argv) > 4 else 20


def test_file(lang, name):
    return repository / f"languagetool-language-modules/{lang}/src/test/java/org/languagetool/rules/{lang}/{name}.java"


def sentences(source):
    method = ""
    for line in source.splitlines():
        code = line.strip()
        if code.startswith("//"):
            continue
        method = code if code.startswith("public void") else method
        # one element of a list which a loop checks
        listed = "correct" in method.lower() and re.match(STRING + r"\s*(,|//|$)", code)
        call = re.match(r"(assertGood|assertBad|assertCorrect|assertIncorrect|assertWrong|assertEmptyMatch|assertHasError)\(" + STRING, code)
        simple = re.match(r"assertEquals\((\d), rule\.match\(.*?getAnalyzedSentence\(" + STRING, code)
        if call:
            yield call[2].replace('\\"', '"'), call[1] in ("assertGood", "assertCorrect", "assertEmptyMatch")
        elif listed:
            yield listed[1].replace('\\"', '"'), "WithCorrect" in method
        elif simple:
            yield simple[2].replace('\\"', '"'), simple[1] == "0"


def check(rule, name):
    lang = rule.split("_")[0].lower()
    # texts of several lines would be several sentences for the checker
    cases = {re.sub(r"\\u([0-9a-fA-F]{4})", lambda code: chr(int(code[1], 16)), text): is_good for text, is_good in sentences(test_file(lang, name).read_text(encoding="utf-8"))
             if "\\n" not in text}
    output = subprocess.run(
        [tools / "check_server", tools / f"{lang}_tokenizer.bin", tools / f"{lang}_rules.bin", lang],
        input="".join(sentence + "\n" for sentence in cases),
        capture_output=True, text=True, check=True,
    ).stdout
    hits = {result["text"]: result["hits"] for result in map(json.loads, output.splitlines())}
    found = {sentence for sentence in cases if any(hit[0] == rule for hit in hits.get(sentence, []))}
    # another rule can win if both match the same words
    by_other = {sentence for sentence in cases if hits.get(sentence)} - found
    good = {sentence for sentence, is_good in cases.items() if is_good}
    bad = cases.keys() - good
    lines = [f"{rule}: {len(bad & found)} of {len(bad)} wrong sentences found (and {len(bad & by_other)} by other rules), "
          f"{len(good & found)} of {len(good)} right sentences reported"]
    if only_rule:
        for title, failures in (("NOT FOUND", bad - found - by_other), ("FALSE ALARM", good & found)):
            for sentence in sorted(failures)[:failure_count]:
                lines.append(f"  {title}: {sentence}  {[hit[3] for hit in hits.get(sentence, []) if hit[0] == rule]}")
    return lines


with ThreadPoolExecutor() as executor:
    selected = {rule: name for rule, name in RULES.items() if only_rule in (None, "all", rule)}
    for lines in executor.map(check, selected, selected.values()):
        print("\n".join(lines))
