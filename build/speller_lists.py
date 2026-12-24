#!/usr/bin/env python3
"""Creates the vocabulary of the spell checker from the data of LanguageTool.

Writes `filters/speller.txt` (word, tab, frequency from 0 to 25) and `filters/prohibit.txt` (words which are wrong even
if they look like a compound) to the build directory of each language.

Usage: speller_lists.py <LanguageTool directory> <directory of the build directories> <language>..."""
import re
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path
from zipfile import ZipFile

# Morfologik dictionaries. Languages without one check words with the dictionary of the tagger, as LanguageTool does.
DICTIONARIES = {
    "ast": ["ast/hunspell/ast_ES"],
    "be": ["be/hunspell/be_BY"],
    "br": ["br/hunspell/br_FR"],
    "ca": ["ca/ca-ES_spelling"],
    "crh": ["crh/hunspell/crh_UA"],
    "de": ["de/hunspell/de_DE"],
    "el": ["el/hunspell/el_GR"],
    "en": ["en/hunspell/en_US", "en/hunspell/en_GB"],
    "ga": ["ga/hunspell/ga_IE"],
    "it": ["it/hunspell/it_IT"],
    "nl": ["nl/spelling/nl_NL"],
    "pl": ["pl/hunspell/pl_PL"],
    "pt": ["pt/spelling/pt-PT-90", "pt/spelling/pt-BR"],
    "ro": ["ro/hunspell/ro_RO"],
    "ru": ["ru/hunspell/ru_RU"],
    "sk": ["sk/hunspell/sk_SK"],
    "sl": ["sl/hunspell/sl_SI"],
    "tl": ["tl/hunspell/tl_PH"],
    "uk": ["uk/hunspell/uk_UA"],
}

# lists of additional words, in the directory of the language
LISTS = ["added.txt", "spelling.txt", "ignore.txt"]
LISTS += [f"hunspell/{name}.txt" for name in ("spelling", "ignore", "spelling_custom", "spelling_merged")]
PROHIBITED_LISTS = ["prohibit.txt", "hunspell/prohibit.txt", "hunspell/prohibit_custom.txt"]

# German hunspell flags of stems which are not a word on their own
GERMAN_PART_FLAGS = set("ohd")


def expand_german(line, verb_forms):
    """All words of a line in the lists for German, see the comments in spelling.txt."""
    word, _, flags = line.partition("/")
    if "\\_" in word:
        yield word.replace("\\_", "_")
        return
    if word.endswith("_in"):
        stem = word[: -len("_in")]
        yield from (stem + "in", stem + "innen")
        return
    if "_" in word:
        prefix, verb = word.split("_", 1)
        yield from (prefix + form for form in verb_forms.get(verb, [verb]))
        return
    yield word
    for flag in flags:
        if flag in "AP":
            endings = ["r", "s", "n", "m"] if word.endswith("e") else ["e", "er", "es", "en", "em"]
        elif flag == "T":
            if word.endswith("straße"):
                yield word[: -len("aße")] + "."
            continue
        else:
            endings = {"E": ["e"], "S": ["s"], "N": ["n"], "F": ["in"]}.get(flag)
            if endings is None:
                raise ValueError(f"unknown flag in {line}")
        yield from (word + ending for ending in endings)


def read_lines(path):
    if path.exists():
        for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.split("#")[0].split("\t")[0].strip()
            if line:
                yield line


def read_german_stems(path):
    """The words of the hunspell dictionary which need no affix."""
    for line in path.read_text(encoding="utf-8").splitlines()[1:]:
        word, _, flags = line.strip().partition("/")
        if word and not word.startswith("#") and not GERMAN_PART_FLAGS & set(flags):
            yield word


def export_dictionary(lt_dir, name, work_dir):
    paths = {}
    for suffix in (".dict", ".info"):
        entry = f"org/languagetool/resource/{name}{suffix}"
        content = None
        if (lt_dir / entry).exists():
            content = (lt_dir / entry).read_bytes()
        else:
            for jar in sorted((lt_dir / "libs").glob("*.jar")):
                with ZipFile(jar) as archive:
                    if entry in archive.namelist():
                        content = archive.read(entry)
                        break
        if content is None:
            raise FileNotFoundError(entry)
        paths[suffix] = work_dir / (name.replace("/", "_") + suffix)
        paths[suffix].write_bytes(content)
    output = work_dir / (name.replace("/", "_") + ".txt")
    subprocess.run(
        ["java", "-cp", f"{lt_dir}/languagetool.jar:{lt_dir}/libs/*", Path(__file__).parent / "SpellerExporter.java"]
        + [paths[".dict"], paths[".info"], output],
        check=True,
    )
    with output.open(encoding="utf-8") as file:
        for line in file:
            word, _, frequency = line.rstrip("\n").rpartition("\t")
            yield word, int(frequency)


def make_speller_lists(lt_dir, build_dir, language):
    resources = lt_dir / "org" / "languagetool" / "resource" / language
    frequencies = {}
    with tempfile.TemporaryDirectory(dir=build_dir) as work_dir:
        for name in DICTIONARIES.get(language, []):
            for word, frequency in export_dictionary(lt_dir, name, Path(work_dir)):
                frequencies[word] = max(frequency, frequencies.get(word, 0))

    readings = build_dir / "tags" / "output.dump"
    verb_forms = defaultdict(set)
    if not frequencies or language == "de":
        with readings.open(encoding="utf-8") as file:
            for line in file:
                word, lemma, tag = (line.rstrip("\n").split("\t") + ["", ""])[:3]
                if language == "de":
                    if tag.startswith(("VER", "PA1", "PA2")):
                        verb_forms[lemma].add(word)
                else:
                    frequencies[word] = 0

    def expand(line):
        return expand_german(line, verb_forms) if language == "de" else [line]

    additional = [line for name in LISTS for line in read_lines(resources / name)]
    # "X-*" is only accepted in front of a hyphen
    additional = [word for line in additional if not line.endswith("-*") for word in expand(line)]
    if language == "de":
        additional += read_german_stems(resources / "hunspell" / "de_DE.dic")
        # the parts of words with hyphens are checked on their own
        frequencies = {
            word: frequency for word, frequency in frequencies.items() if not re.match("-|.*-$", word)
        }
    for word in additional:
        frequencies.setdefault(word, 0)

    prohibited_lines = [line for name in PROHIBITED_LISTS for line in read_lines(resources / name)]
    patterns = [line for line in prohibited_lines if ".*" in line]
    prohibited = {word for line in prohibited_lines if ".*" not in line for word in expand(line)}
    starts = tuple(line[: -len(".*")] for line in patterns if line.endswith(".*"))
    ends = tuple(line.partition("/")[0][len(".*") :] for line in patterns if line.startswith(".*"))
    words = sorted(
        word
        for word in frequencies
        if word and word not in prohibited and not word.startswith(starts) and not word.endswith(ends)
    )

    filters = build_dir / "filters"
    filters.mkdir(exist_ok=True)
    (filters / "speller.txt").write_text(
        "".join(f"{word}\t{frequencies[word]}\n" for word in words), encoding="utf-8"
    )
    (filters / "prohibit.txt").write_text("".join(f"{line}\n" for line in sorted(prohibited) + patterns), encoding="utf-8")
    return f"{language}: {len(words)} words, {len(prohibited_lines)} prohibited"


def main():
    lt_dir, build_dirs = Path(sys.argv[1]), Path(sys.argv[2])
    for language in sys.argv[3:]:
        print(make_speller_lists(lt_dir, build_dirs / language, language), flush=True)


if __name__ == "__main__":
    main()
