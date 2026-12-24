#!/usr/bin/env python3
"""Writes the priorities of the rules of a language, which LanguageTool has in Java (`Language.getPriorityForId`), to
priorities.txt in the build directory: they decide which of two overlapping matches is kept.

Usage: priorities.py <languagetool repository> <build directories> <lang>...

Each line has an id of a rule or a category, a tab, and the priority. The id ends with * if it is a prefix."""
import re
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path

CLASSES = {"es": "Spanish", "pt": "Portuguese", "ca": "Catalan", "gl": "Galician", "fr": "French", "pl": "Polish"}
PRIORITY_PATTERNS = [
    (r'id2prio\.put\("([^"]+)",\s*(-?\d+)\)', ""),
    (r'id\.equals\("([^"]+)"\)\)\s*\{\s*return (-?\d+);', ""),
    (r'case "([^"]+)":\s*return (-?\d+);', ""),
    (r'id\.startsWith\("([^"]+)"\)\)\s*\{\s*return (-?\d+);', "*"),
]


def read_priorities(source):
    # commented out entries
    source = re.sub(r"^\s*//.*$", "", source, flags=re.M)
    source = re.sub(r"(;|:|\{)\s*//.*$", r"\1", source, flags=re.M)
    priorities = {}
    for pattern, suffix in PRIORITY_PATTERNS:
        for rule_id, priority in re.findall(pattern, source):
            priorities.setdefault(rule_id + suffix, int(priority))
    style = re.search(r"getDefaultRulePriorityForStyle\(\)\s*\{\s*return (-?\d+);", source)
    return priorities, int(style.group(1)) if style else 0


def style_rules(directory):
    """The ids of the rules of the type "style"."""
    for path in sorted(directory.glob("**/*.xml")):
        if path.name not in ("grammar.xml", "style.xml"):
            continue
        for category in ElementTree.parse(path).getroot().iter("category"):
            for element in category:
                kind = element.get("type", category.get("type"))
                for rule in [element, *element.findall("rule")]:
                    if rule.get("id") and rule.get("type", kind) == "style":
                        yield rule.get("id"), category.get("id")


def main():
    repository, build_directories, *languages = sys.argv[1:]
    for lang in languages:
        path = f"languagetool-language-modules/{lang}/src/main/java/org/languagetool/language/{CLASSES[lang]}.java"
        source = subprocess.run(
            ["git", "-C", repository, "show", f"HEAD:{path}"], check=True, capture_output=True, text=True
        ).stdout
        priorities, style_priority = read_priorities(source)
        for rule_id, category in style_rules(Path(build_directories, lang)) if style_priority else ():
            has_prefix = any(key.endswith("*") and rule_id.startswith(key[:-1]) for key in priorities)
            if not has_prefix and not priorities.get(category) and "STYLE" not in category:
                priorities.setdefault(rule_id, style_priority)
        output = Path(build_directories, lang, "priorities.txt")
        output.write_text("".join(f"{rule_id}\t{priority}\n" for rule_id, priority in priorities.items()), "utf-8")
        print(f"{lang}: {len(priorities)} priorities")


main()
