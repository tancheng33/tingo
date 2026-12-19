"""Compare Tingo JSON with the bundled script. Usage: python3 score.py reference.json result.json"""
import itertools
import json
import sys
import unicodedata
from pathlib import Path


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))["sentences"]


def normalize(sentences):
    text = "".join(s["text"] for s in sentences)
    return "".join(c for c in unicodedata.normalize("NFKC", text).casefold() if c.isalnum())


def edits(ref, hyp):
    row = list(range(len(hyp) + 1))
    for i, a in enumerate(ref, 1):
        prev, row = row, [i]
        for j, b in enumerate(hyp, 1):
            row.append(min(prev[j] + 1, row[-1] + 1, prev[j - 1] + (a != b)))
    return row[-1]


def speakers(sentences):
    return sorted({s["speaker"] for s in sentences})


def overlap(ref, hyp):
    # This sample has no overlapping voices. Count gaps as unmatched reference time.
    weights = {}
    for a in ref:
        for b in hyp:
            ms = min(a["end_ms"], b["end_ms"]) - max(a["start_ms"], b["start_ms"])
            pair = a["speaker"], b["speaker"]
            weights[pair] = weights.get(pair, 0) + max(ms, 0)
    a_ids, b_ids = speakers(ref), speakers(hyp)
    if max(len(a_ids), len(b_ids)) > 8:
        raise ValueError("Use this scorer on the short sample only")
    a_ids.extend([None] * (len(b_ids) - len(a_ids)))
    b_ids.extend([None] * (len(a_ids) - len(b_ids)))
    correct = max(
        sum(weights.get(pair, 0) for pair in zip(a_ids, order))
        for order in itertools.permutations(b_ids)
    )
    return correct, sum(s["end_ms"] - s["start_ms"] for s in ref)


if __name__ == "__main__":
    reference, result = map(read, sys.argv[1:3])
    text = normalize(reference)
    distance = edits(text, normalize(result))
    hit, duration = overlap(reference, result)
    print(f"CER {distance}/{len(text)} = {distance / len(text):.2%}")
    print(f"{len(speakers(result))} speakers, matched {hit}/{duration} ms = {hit / duration:.2%}")
