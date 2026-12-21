#!/usr/bin/env python3
"""Build a clean, zero-discard vendor/wordfreq/en-30k.txt and remapped vendor/wordfreq/en-bigrams.txt.

Eliminates the ship-and-discard cycle where raw 2005 web-crawl tokens (markup, single letters,
spam, foreign fragments, unpunctuated contractions, and known typos) were shipped in en-30k.txt
and filtered back out at runtime on every client startup.

Every row remaining in en-30k.txt is a verified English word, real apostrophe contraction,
curated vocabulary entry, or bundled person name, and every bigram ID in en-bigrams.txt is
remapped cleanly to the exact 0-based line index of en-30k.txt.

Idempotent: running again against an already-clean en-30k.txt + en-bigrams.txt produces zero diff.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import defaultdict
from pathlib import Path
from typing import Dict, List, Optional, Set, Tuple

ROOT = Path(__file__).resolve().parent.parent
UNIGRAM_PATH = ROOT / "vendor" / "wordfreq" / "en-30k.txt"
BIGRAM_PATH = ROOT / "vendor" / "wordfreq" / "en-bigrams.txt"
AFF_PATH = ROOT / "vendor" / "typo" / "en_US_2026.aff"
DIC_PATH = ROOT / "vendor" / "typo" / "en_US_2026.dic"
RULES_PATH = ROOT / "spec" / "rules.json"
VOCAB_PATH = ROOT / "spec" / "vocabulary.json"
NAMES_PATH = ROOT / "vendor" / "names" / "common-names-en.txt"

MAX_BIGRAM_WORDS = 32_768  # 15-bit packing in 03b-viterbi.js: (id1 << 15) | id2
ROMAN_NUMERAL_RE = re.compile(r"^c?(?:xc|xl|l?x{0,3})(?:ix|iv|v?i{0,3})$")


def to_b36(n: int) -> str:
    chars = "0123456789abcdefghijklmnopqrstuvwxyz"
    if n == 0:
        return "0"
    out = []
    while n > 0:
        n, r = divmod(n, 36)
        out.append(chars[r])
    return "".join(reversed(out))


def _compile_cond(cond: str, is_prefix: bool) -> Optional[re.Pattern]:
    if not cond or cond == ".":
        return None
    return re.compile(("^" + cond) if is_prefix else (cond + "$"))


def load_hunspell(aff_path: Path, dic_path: Path) -> Tuple[Set[str], Set[str], Set[str]]:
    """Returns (lowercase_words, capitalized_lower_words, nosuggest_lower_words)."""
    pfx_rules: Dict[str, Tuple[bool, List[Tuple[str, str, Optional[re.Pattern]]]]] = {}
    sfx_rules: Dict[str, Tuple[bool, List[Tuple[str, str, Optional[re.Pattern]]]]] = {}
    no_suggest_flag = ""

    with aff_path.open("r", encoding="utf-8", errors="replace") as f:
        for line in f:
            parts = line.strip().split()
            if not parts:
                continue
            cmd = parts[0]
            if cmd == "NOSUGGEST" and len(parts) >= 2:
                no_suggest_flag = parts[1]
            elif cmd in ("PFX", "SFX") and len(parts) >= 4:
                flag = parts[1]
                target = pfx_rules if cmd == "PFX" else sfx_rules
                if len(parts) == 4 and parts[2] in ("Y", "N") and parts[3].isdigit():
                    target[flag] = (parts[2] == "Y", [])
                elif flag in target and len(parts) >= 5:
                    strip = "" if parts[2] == "0" else parts[2]
                    add = "" if parts[3] == "0" else parts[3].split("/")[0]
                    cond = _compile_cond(parts[4], cmd == "PFX")
                    target[flag][1].append((strip, add, cond))

    lower_words: Set[str] = set()
    cap_lower_words: Set[str] = set()
    nosuggest_lower: Set[str] = set()

    def record(w: str, is_ns: bool) -> None:
        if not w:
            return
        low = w.lower()
        if is_ns:
            nosuggest_lower.add(low)
        if w[0].islower() and w.islower():
            lower_words.add(w)
        elif w[0].isupper():
            cap_lower_words.add(low)

    with dic_path.open("r", encoding="utf-8", errors="replace") as f:
        first = True
        for line in f:
            s = line.strip()
            if not s:
                continue
            if first and s.isdigit():
                first = False
                continue
            first = False
            token = s.split()[0]
            stem, flags = token.split("/", 1) if "/" in token else (token, "")
            is_ns = bool(no_suggest_flag and no_suggest_flag in flags)
            record(stem, is_ns)
            cross_pfx: List[str] = []
            for fl in flags:
                if fl in pfx_rules:
                    is_cross, rules = pfx_rules[fl]
                    for strip, add, cond in rules:
                        if strip and not stem.startswith(strip):
                            continue
                        if cond is not None and not cond.search(stem):
                            continue
                        derived = add + stem[len(strip):]
                        record(derived, is_ns)
                        if is_cross:
                            cross_pfx.append(derived)
            for fl in flags:
                if fl in sfx_rules:
                    is_cross, rules = sfx_rules[fl]
                    for strip, add, cond in rules:
                        if strip and not stem.endswith(strip):
                            continue
                        if cond is not None and not cond.search(stem):
                            continue
                        derived = stem[:len(stem) - len(strip)] + add if strip else stem + add
                        record(derived, is_ns)
                        if is_cross and cross_pfx:
                            for p in cross_pfx:
                                if strip and not p.endswith(strip):
                                    continue
                                if cond is not None and not cond.search(p):
                                    continue
                                record(p[:len(p) - len(strip)] + add if strip else p + add, is_ns)
    return lower_words, cap_lower_words, nosuggest_lower


def build_clean_lexicon(check_only: bool = False) -> int:
    rules = json.loads(RULES_PATH.read_text(encoding="utf-8"))
    vocab = json.loads(VOCAB_PATH.read_text(encoding="utf-8"))
    h_low, h_cap, nosuggest = load_hunspell(AFF_PATH, DIC_PATH)

    names_lower: Set[str] = set()
    if NAMES_PATH.exists():
        for line in NAMES_PATH.read_text(encoding="utf-8").splitlines():
            s = line.strip()
            if s and not s.startswith("#"):
                names_lower.add(s.lower())
                names_lower.add(re.sub(r"[^a-z]", "", s.lower()))

    short_words = set(vocab["shortWords"])
    short_acronyms = {w.lower() for w in vocab["shortAcronyms"]}
    ranked_words = set(vocab["ranked"].keys())
    curated_words = {w.lower() for grp in vocab["words"].values() for w in grp} | ranked_words
    excluded = set(vocab["excluded"]) | set(vocab["extraTypos"])
    editorial = set(vocab["editorial"])
    common_typos = rules["commonTypos"]
    contractions_by_stripped = {c["letters"]: c["display"].lower() for c in rules["contractions"]}
    valid_contractions = {c["display"].lower() for c in rules["contractions"]}
    stripped_typos = {k for k, v in common_typos.items() if "'" in v} | {"cant", "wont"}

    raw_words = [
        line.strip().lower()
        for line in UNIGRAM_PATH.read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.strip().startswith("#")
    ]

    clean_words: List[str] = []
    clean_index: Dict[str, int] = {}
    old_to_new: Dict[int, int] = {}
    dropped = 0

    def keep_word(word: str, old_idx: Optional[int]) -> None:
        if word in clean_index:
            if old_idx is not None:
                old_to_new[old_idx] = clean_index[word]
            return
        new_idx = len(clean_words)
        clean_index[word] = new_idx
        clean_words.append(word)
        if old_idx is not None:
            old_to_new[old_idx] = new_idx

    for old_idx, w in enumerate(raw_words):
        if w in valid_contractions:
            keep_word(w, old_idx)
            continue
        if w in stripped_typos and w in contractions_by_stripped:
            # Rewrite stripped contraction tokens (e.g. "dont" -> "don't", "im" -> "i'm")
            # to their true apostrophe spellings so bigram IDs stay intact without shipping fake words.
            keep_word(contractions_by_stripped[w], old_idx)
            continue
        if w in excluded or (w in common_typos and w not in h_low):
            dropped += 1
            continue
        if w in nosuggest:
            dropped += 1
            continue
        if len(w) == 1:
            if w in ("a", "i"):
                keep_word(w, old_idx)
            else:
                dropped += 1
            continue
        if len(w) == 2:
            if w in short_words or w in short_acronyms:
                keep_word(w, old_idx)
            else:
                dropped += 1
            continue
        if len(w) == 4 and (w in editorial or ROMAN_NUMERAL_RE.match(w)):
            dropped += 1
            continue
        if not re.fullmatch(r"[a-z]+(?:'[a-z]+)?", w):
            dropped += 1
            continue
        if w in h_low or w in h_cap or w in curated_words or w in names_lower:
            keep_word(w, old_idx)
        else:
            dropped += 1

    # Ensure every ranked curated word & curated short acronym is present (deterministic order)
    # without disturbing existing bigram-anchored ranks of earlier words.
    for w in sorted(vocab["ranked"].keys(), key=lambda x: (vocab["ranked"][x], x)):
        if w not in nosuggest:
            keep_word(w, None)
    for w in sorted(short_acronyms):
        keep_word(w, None)
    for grp_name in sorted(vocab["words"].keys()):
        for raw_disp in vocab["words"][grp_name]:
            low = raw_disp.lower()
            if low not in nosuggest and low not in excluded:
                keep_word(low, None)

    if len(clean_words) >= MAX_BIGRAM_WORDS:
        raise RuntimeError(f"Clean word list ({len(clean_words)}) exceeds 15-bit bigram ID limit ({MAX_BIGRAM_WORDS})")

    # Remap en-bigrams.txt cleanly from old IDs to new 0-based line indices.
    header_lines: List[str] = []
    grouped: Dict[int, Dict[int, int]] = defaultdict(dict)
    total_in = 0
    for line in BIGRAM_PATH.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s:
            continue
        if s.startswith("#"):
            header_lines.append(s)
            continue
        parts = s.split()
        old_id1 = int(parts[0], 36)
        new_id1 = old_to_new.get(old_id1)
        for tok in parts[1:]:
            total_in += 1
            w2_b36, q_b36 = tok.split(":")
            if new_id1 is None:
                continue
            new_id2 = old_to_new.get(int(w2_b36, 36))
            if new_id2 is None:
                continue
            q = int(q_b36, 36)
            prev_q = grouped[new_id1].get(new_id2)
            if prev_q is None or q < prev_q:
                grouped[new_id1][new_id2] = q

    if not header_lines:
        header_lines = [
            "# McPhee English bigram conditional costs (half-bits, base-36 en-30k ranks)",
            "# Source: Peter Norvig's Google Web Trillion Word Corpus count_2w.txt (cleaned & remapped)",
        ]

    bg_out_lines = list(header_lines)
    total_out = 0
    for id1 in sorted(grouped.keys()):
        entries = sorted(grouped[id1].items(), key=lambda kv: (kv[1], kv[0]))
        encoded = " ".join(f"{to_b36(id2)}:{to_b36(q)}" for id2, q in entries)
        bg_out_lines.append(f"{to_b36(id1)} {encoded}")
        total_out += len(entries)

    new_unigram_text = "\n".join(clean_words) + "\n"
    new_bigram_text = "\n".join(bg_out_lines) + "\n"

    if check_only:
        cur_u = UNIGRAM_PATH.read_text(encoding="utf-8")
        cur_b = BIGRAM_PATH.read_text(encoding="utf-8")
        if cur_u != new_unigram_text or cur_b != new_bigram_text:
            print(
                f"DRIFT: en-30k.txt ({len(raw_words)} -> {len(clean_words)}, dropped={dropped}) "
                f"or en-bigrams.txt ({total_in} -> {total_out}) needs rebuild via scripts/build-lexicon.py",
                file=sys.stderr,
            )
            return 1
        print(f"ok    clean lexicon verified ({len(clean_words)} words, {total_out} bigrams, 0 discarded rows)")
        return 0

    UNIGRAM_PATH.write_text(new_unigram_text, encoding="utf-8", newline="\n")
    BIGRAM_PATH.write_text(new_bigram_text, encoding="utf-8", newline="\n")
    print(
        f"Built clean lexicon: {len(raw_words)} -> {len(clean_words)} words (dropped {dropped} crawl/junk rows), "
        f"{total_in} -> {total_out} bigrams ({100.0 * total_out / max(1, total_in):.1f}% kept)"
    )
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Clean en-30k.txt and remap en-bigrams.txt to zero-discard parity.")
    parser.add_argument("--check", action="store_true", help="Exit non-zero if en-30k.txt or en-bigrams.txt is out of date")
    args = parser.parse_args()
    return build_clean_lexicon(check_only=args.check)


if __name__ == "__main__":
    sys.exit(main())
