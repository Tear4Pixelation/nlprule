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

# the test classes of each language; a rule which is written like "ID*" adds the wrong text to its ID
RULES = {
    "DE_AGREEMENT": "AgreementRuleTest",
    "DE_AGREEMENT2": "AgreementRule2Test",
    "DE_VERBAGREEMENT": "VerbAgreementRuleTest",
    "DE_SUBJECT_VERB_AGREEMENT": "SubjectVerbAgreementRuleTest",
    "DE_CASE": "CaseRuleTest",
    "UK_PREP_NOUN_INFLECTION_AGREEMENT": "TokenAgreementPrepNounRuleTest",
    "UK_NUMR_NOUN_INFLECTION_AGREEMENT": "TokenAgreementNumrNounRuleTest",
    "DE_COMPOUNDS*": "GermanCompoundRuleTest",
    "OLD_SPELLING_RULE*": "OldSpellingRuleTest",
    "DE_WORD_COHERENCY*": "WordCoherencyRuleTest",
    "GERMAN_WRONG_WORD_IN_CONTEXT*": "GermanWrongWordInContextRuleTest",
    "DE_DASH*": "DashRuleTest",
    "EN_COMPOUNDS*": "CompoundRuleTest",
    "EN_CONTRACTION_SPELLING": "ContractionSpellingRuleTest",
    "EN_WORD_COHERENCY*": "WordCoherencyRuleTest",
    "EN_SPECIFIC_CASE": "EnglishSpecificCaseRuleTest",
    "ENGLISH_WRONG_WORD_IN_CONTEXT*": "EnglishWrongWordInContextRuleTest",
    "EN_A_VS_AN": "AvsAnRuleTest",
    "EN_UNPAIRED_QUOTES": "EnglishUnpairedQuotesRuleTest",
    "EN_UNPAIRED_BRACKETS": "EnglishUnpairedBracketsRuleTest",
    "ENGLISH_WORD_REPEAT_RULE": "EnglishWordRepeatRuleTest",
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
        call = re.match(r"(assertGood|assertBad|assertCorrect|assertIncorrect|assertWrong|assertError|assertEmptyMatch|assertHasError)\(" + STRING, code)
        simple = re.match(r"assertEquals\((\d), rule\.match\(.*?getAnalyzedSentence\(" + STRING, code)
        counted = re.match(r"(?:check|assertMatches)\((\d), " + STRING, code)
        counted_last = re.match(r"assertMatches\(" + STRING + r", (\d)", code)
        replaced = re.match(r"(?:checkSimpleReplaceRule|assertMatch)\(" + STRING + ", ", code)
        if counted:
            yield counted[2].replace('\\"', '"'), counted[1] == "0"
        elif counted_last:
            yield counted_last[1].replace('\\"', '"'), counted_last[2] == "0"
        elif replaced:
            yield replaced[1].replace('\\"', '"'), False
        elif call:
            yield call[2].replace('\\"', '"'), call[1] in ("assertGood", "assertCorrect", "assertEmptyMatch")
        elif listed:
            yield listed[1].replace('\\"', '"'), "WithCorrect" in method
        elif simple:
            yield simple[2].replace('\\"', '"'), simple[1] == "0"


def check(rule, name):
    language = rule.split("_")[0].lower()
    language = {"english": "en", "german": "de", "old": "de"}.get(language, language)
    is_rule = lambda other: other.startswith(rule[:-1]) if rule.endswith("*") else other == rule
    # texts of several lines would be several sentences for the checker
    cases = {re.sub(r"\\u([0-9a-fA-F]{4})", lambda code: chr(int(code[1], 16)), text): is_good for text, is_good in sentences(test_file(language, name).read_text(encoding="utf-8"))
             if "\\n" not in text}
    output = subprocess.run(
        [tools / "check_server", tools / f"{language}_tokenizer.bin", tools / f"{language}_rules.bin", language],
        input="".join(sentence + "\n" for sentence in cases),
        capture_output=True, text=True, check=True,
    ).stdout
    hits = {result["text"]: result["hits"] for result in map(json.loads, output.splitlines())}
    found = {sentence for sentence in cases if any(is_rule(hit[0]) for hit in hits.get(sentence, []))}
    # another rule can win if both match the same words
    by_other = {sentence for sentence in cases if hits.get(sentence)} - found
    good = {sentence for sentence, is_good in cases.items() if is_good}
    bad = cases.keys() - good
    lines = [f"{rule}: {len(bad & found)} of {len(bad)} wrong sentences found (and {len(bad & by_other)} by other rules), "
          f"{len(good & found)} of {len(good)} right sentences reported"]
    if only_rule:
        for title, failures in (("NOT FOUND", bad - found - by_other), ("FALSE ALARM", good & found)):
            for sentence in sorted(failures)[:failure_count]:
                lines.append(f"  {title}: {sentence}  {[hit[3] for hit in hits.get(sentence, []) if is_rule(hit[0])]}")
    return lines


with ThreadPoolExecutor() as executor:
    selected = {rule: name for rule, name in RULES.items() if only_rule in (None, "all", rule)}
    for lines in executor.map(check, selected, selected.values()):
        print("\n".join(lines))
