#!/usr/bin/env python3
"""Build vendor/wordfreq/en-bigrams.txt from Norvig's count_2w.txt and en-30k.txt.

Aggregates case-folded bigrams across top-30k English words, computes smoothed
conditional costs -log2 P(w2 | w1) quantized to half-bits (integer 1..31,
representing 0.5..15.5 bits), and encodes each head word's entries using base-36
ranks from en-30k.txt.

Usage:
  python3 scripts/build-bigrams.py <path/to/count_2w.txt> [--limit 100000]
"""
import argparse
import math
import os
import re
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
UNIGRAM_PATH = os.path.join(ROOT, "vendor", "wordfreq", "en-30k.txt")
OUT_PATH = os.path.join(ROOT, "vendor", "wordfreq", "en-bigrams.txt")
ALPHA_RE = re.compile(r"^[a-z]+$")


def to_b36(n):
    chars = "0123456789abcdefghijklmnopqrstuvwxyz"
    if n == 0:
        return "0"
    out = []
    while n > 0:
        n, r = divmod(n, 36)
        out.append(chars[r])
    return "".join(reversed(out))


def load_unigrams(path):
    ranks = {}
    with open(path, "r", encoding="utf-8") as f:
        for idx, line in enumerate(f):
            w = line.strip().lower()
            if w and w not in ranks:
                ranks[w] = idx
    return ranks


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("count_2w", help="Path to Norvig count_2w.txt")
    parser.add_argument("--limit", type=int, default=100000, help="Max unique bigrams to emit")
    args = parser.parse_args()

    ranks = load_unigrams(UNIGRAM_PATH)
    valid_words = {
        w: idx for w, idx in ranks.items()
        if ALPHA_RE.match(w) and (len(w) > 1 or w in ("a", "i"))
    }

    pair_counts = defaultdict(int)
    w1_totals = defaultdict(int)
    with open(args.count_2w, "r", encoding="utf-8", errors="ignore") as f:
        for line in f:
            parts = line.rstrip("\r\n").split("\t")
            if len(parts) != 2:
                continue
            words = parts[0].strip().lower().split(" ")
            if len(words) != 2:
                continue
            w1, w2 = words
            if w1 not in valid_words or w2 not in valid_words:
                continue
            try:
                cnt = int(parts[1])
            except ValueError:
                continue
            pair_counts[(w1, w2)] += cnt
            w1_totals[w1] += cnt

    ranked = sorted(pair_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:args.limit]

    # Smooth each head word's denominator slightly so infrequent head words with
    # only a handful of surviving bigrams do not appear artificially deterministic.
    grouped = defaultdict(list)
    for (w1, w2), cnt in ranked:
        total = w1_totals[w1] + 2_000_000
        bits = -math.log2(max(cnt / total, 1e-9))
        q = max(1, min(31, int(round(bits * 2))))
        grouped[valid_words[w1]].append((valid_words[w2], q, cnt))

    lines = [
        "# McPhee English bigram conditional costs (half-bits, base-36 en-30k ranks)",
        "# Source: Peter Norvig's Google Web Trillion Word Corpus count_2w.txt",
    ]
    total_written = 0
    for id1 in sorted(grouped.keys()):
        entries = grouped[id1]
        entries.sort(key=lambda x: (-x[2], x[0]))
        encoded = " ".join(f"{to_b36(id2)}:{to_b36(q)}" for id2, q, _ in entries)
        lines.append(f"{to_b36(id1)} {encoded}")
        total_written += len(entries)

    os.makedirs(os.path.dirname(OUT_PATH), exist_ok=True)
    with open(OUT_PATH, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")

    size = os.path.getsize(OUT_PATH)
    print(f"Wrote {total_written} unique bigrams across {len(grouped)} head words -> {OUT_PATH} ({size:,} bytes)")

    lookup = {(id1, id2): q / 2.0 for id1, items in grouped.items() for id2, q, _ in items}
    def probe(a, b):
        return lookup.get((valid_words.get(a), valid_words.get(b)))
    for a, b in [
        ("of", "the"), ("in", "the"), ("going", "to"), ("going", "of"),
        ("to", "sleep"), ("of", "sleep"), ("out", "of"), ("out", "to"),
        ("lives", "in"), ("lives", "no"), ("big", "dog"), ("big", "ago"),
        ("if", "i"), ("i", "am"), ("a", "lot"), ("as", "well"),
        ("the", "cat"), ("the", "quick"), ("brown", "fox"), ("dont", "know"),
    ]:
        print(f"  {a:8s} {b:8s} -> {probe(a, b)} bits")


if __name__ == "__main__":
    main()
