"""Rescore the four published runs using only the Python standard library."""

import re
import runpy
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = HERE.parent / "v0.7.0"
scorer = runpy.run_path(str(BASE / "score.py"))
DIGITS = "零一二三四五六七八九"


def spoken_number(match):
    """Read the sample's 0–99 numerals, decimal parts and percentages aloud."""
    integer, fraction, percent = match.groups()
    n = int(integer)
    if n >= 100:
        raise ValueError("Only the number formats in this sample are supported")
    if n < 10:
        words = DIGITS[n]
    else:
        words = (DIGITS[n // 10] if n >= 20 else "") + "十" + (DIGITS[n % 10] if n % 10 else "")
    if fraction:
        words += "点" + "".join(DIGITS[int(d)] for d in fraction)
    return ("百分之" if percent else "") + words


def normalize_numbers(sentences):
    text = unicodedata.normalize("NFKC", "".join(s["text"] for s in sentences))
    text = re.sub(r"([0-9]+)(?:\.([0-9]+))?(%?)", spoken_number, text)
    return scorer["normalize"]([{"text": text}])


def measure(path):
    ref, hyp = scorer["read"](BASE / "reference.json"), scorer["read"](path)
    raw = scorer["normalize"]
    ref_text = normalize_numbers(ref)
    edits = scorer["edits"](ref_text, normalize_numbers(hyp))
    original = scorer["edits"](raw(ref), raw(hyp))
    labeled = [s for s in hyp if s["speaker"] not in (None, "UNKNOWN")]
    hit, duration = scorer["overlap"](ref, labeled)
    return edits, len(ref_text), original, len(raw(ref)), len(scorer["speakers"](labeled)), hit, duration


if __name__ == "__main__":
    for file in sorted(HERE.glob("*.json")):
        errors, chars, raw_errors, raw_chars, groups, matched, total = measure(file)
        print(
            f"{file.stem}: CER {errors}/{chars} ({errors / chars:.2%}), raw {raw_errors}/{raw_chars} "
            f"({raw_errors / raw_chars:.2%}), {groups} groups, matched {matched}/{total} ms ({matched / total:.2%})"
        )
