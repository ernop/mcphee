#!/usr/bin/env python3
"""Build vendor/etymology/en-origins.txt from Kaikki English Wiktionary JSONL,
Open English WordNet 2025 (CC BY 4.0), and McPhee's vendored dictionaries.

Produces a compact, fast-loading plain-text lookup asset with two sections:
  [origins]  grouped word lists per origin code:
               oe  Old English (Anglo-Saxon)
               on  Old Norse
               gm  Other Germanic (Dutch / German / Scots)
               fr  French / Norman
               la  Latin
               gr  Greek
               it  Italian
               es  Spanish / Portuguese
               ar  Arabic
               ja  Japanese
               ce  Celtic
               sa  Sanskrit / Indian
               ot  Other
  [anglo]    living Germanic equivalents for non-Germanic words (word=alt1,alt2)

Usage:
  python3 scripts/build-etymology.py <kaikki-English.jsonl> <english-wordnet-2025.xml.gz>
"""
import argparse
import gzip
import json
import os
import re
import xml.etree.ElementTree as ET
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
UNIGRAM_PATH = os.path.join(ROOT, "vendor", "wordfreq", "en-30k.txt")
DIC_2026_PATH = os.path.join(ROOT, "vendor", "typo", "en_US_2026.dic")
DIC_ORIG_PATH = os.path.join(ROOT, "vendor", "typo", "en_US.dic")
OUT_PATH = os.path.join(ROOT, "vendor", "etymology", "en-origins.txt")

ALPHA_RE = re.compile(r"^[a-z]+$")

PASS_THROUGH = {"en", "enm", "en-ear", "ine-pro", "mul", "und", "qfa-sub", "qfa-not"}

OE_CODES = {"ang", "gmw-pro", "gem-pro"}
ON_CODES = {"non", "gmq-pro", "gmq-oda", "gmq-osw", "gmq"}
GM_CODES = {
    "nl", "dum", "odt", "gml", "nds", "nds-de", "nds-nl",
    "de", "gmh", "goh", "sco", "ofs", "osx", "fy", "stq", "frr",
    "da", "sv", "no", "nb", "nn", "is", "fo", "af", "yi", "got",
}
FR_CODES = {"fro", "xno", "frm", "fr", "pro", "oc", "wa", "nrf", "pcd"}
LA_CODES = {
    "la", "la-med", "la-lat", "la-vul", "la-ecc", "la-new", "la-ren", "la-cla",
    "ML.", "LL.", "NL.", "VL.", "EL.", "RL.", "itc-pro", "itc-ola",
}
GR_CODES = {"grc", "el", "gkm", "grc-koi", "grk-pro", "grc-att", "grc-ion", "grc-dor"}
IT_CODES = {"it", "roa-oit", "vec", "nap", "scn", "lmo", "lij"}
ES_CODES = {"es", "osp", "pt", "roa-opt", "ca", "gl"}
AR_CODES = {"ar", "afb", "arz", "apc", "ary", "xaa"}
JA_CODES = {"ja", "ojp", "jpx-pro"}
CE_CODES = {"ga", "sga", "mga", "gd", "cy", "wlm", "owl", "kw", "br", "gv", "cel-bry-pro"}
SA_CODES = {"sa", "hi", "ur", "pa", "bn", "ta", "te", "ml", "kn", "mr", "gu", "inc-pro", "pra", "pi", "inc-hnd", "dra-pro"}
WORLD_OTHER_CODES = {
    "he", "hbo", "arc", "fa", "peo", "pal", "ira-pro", "sem-pro", "cel-pro", "cel-gau",
    "ru", "pl", "cs", "uk", "sr", "hr", "bg", "sl", "sk", "orv", "sla-pro",
    "zh", "cmn", "yue", "nan", "ltc", "och",
    "tr", "ota", "trk-pro", "hu", "fi", "et", "eu",
    "nah", "myn", "qu", "alg-pro", "nci", "tnq", "awd", "sai",
    "ms", "id", "tl", "mi", "haw", "sm", "to", "ty", "poz-pro", "map-pro",
    "sw", "zu", "xh", "wo", "yo", "ig", "ha", "am", "egy", "cop", "ber",
    "ko", "vi", "th", "bo", "mn", "ka", "hy", "sq", "lt", "lv", "ro",
}

# Language names as printed inside Wiktionary's expanded {{etymon}} "Etymology tree".
TREE_LANG_PREFIXES = [
    ("Old English ", "oe"),
    ("Proto-West Germanic ", "oe"),
    ("Old Norse ", "on"),
    ("Old Danish ", "on"),
    ("Old Swedish ", "on"),
    ("Old French ", "fr"),
    ("Anglo-Norman ", "fr"),
    ("Middle French ", "fr"),
    ("French ", "fr"),
    ("Old Occitan ", "fr"),
    ("Medieval Latin ", "la"),
    ("Late Latin ", "la"),
    ("Vulgar Latin ", "la"),
    ("New Latin ", "la"),
    ("Ecclesiastical Latin ", "la"),
    ("Latin ", "la"),
    ("Ancient Greek ", "gr"),
    ("Koine Greek ", "gr"),
    ("Byzantine Greek ", "gr"),
    ("Greek ", "gr"),
    ("Middle Dutch ", "gm"),
    ("Dutch ", "gm"),
    ("Middle Low German ", "gm"),
    ("Low German ", "gm"),
    ("Middle High German ", "gm"),
    ("Old High German ", "gm"),
    ("German ", "gm"),
    ("Scots ", "gm"),
    ("Danish ", "gm"),
    ("Swedish ", "gm"),
    ("Norwegian ", "gm"),
    ("Italian ", "it"),
    ("Spanish ", "es"),
    ("Portuguese ", "es"),
    ("Arabic ", "ar"),
    ("Andalusian Arabic ", "ar"),
    ("Japanese ", "ja"),
    ("Irish ", "ce"),
    ("Scottish Gaelic ", "ce"),
    ("Old Irish ", "ce"),
    ("Welsh ", "ce"),
    ("Sanskrit ", "sa"),
    ("Hindi ", "sa"),
    ("Hindustani ", "sa"),
    ("Urdu ", "sa"),
    ("Persian ", "ot"),
    ("Hebrew ", "ot"),
    ("Russian ", "ot"),
    ("Chinese ", "ot"),
    ("Turkish ", "ot"),
    ("Ottoman Turkish ", "ot"),
    ("Classical Nahuatl ", "ot"),
]

LEXICAL_POS = {"noun", "verb", "adj", "adv", "prep", "conj", "pron", "det", "num", "intj", "article", "particle"}
SKIP_POS = {"symbol", "character", "punct", "abbrev", "affix", "prefix", "suffix", "infix", "circumfix", "interfix", "phrase", "proverb", "contraction"}

COMMON_PREFIXES = {
    "un", "re", "dis", "non", "pre", "post", "mis", "over", "under", "out",
    "in", "im", "il", "ir", "en", "em", "de", "anti", "auto", "bi", "co",
    "counter", "ex", "extra", "fore", "hyper", "inter", "intra", "macro",
    "micro", "mid", "mini", "mono", "multi", "neo", "omni", "para", "poly",
    "pro", "pseudo", "semi", "sub", "super", "trans", "tri", "ultra", "up",
    "down", "off", "back", "by", "self", "be", "for", "a",
}
COMMON_SUFFIXES = {
    "s", "es", "ed", "ing", "er", "est", "ly", "ness", "ful", "less",
    "ment", "tion", "ation", "ition", "sion", "ity", "ty", "able", "ible",
    "al", "ial", "ic", "ical", "ize", "ise", "ous", "ious", "eous", "ive",
    "ative", "itive", "y", "ey", "ish", "dom", "hood", "ship", "ward", "wards",
    "wise", "like", "en", "ify", "fy", "age", "ance", "ence", "ancy", "ency",
    "ant", "ent", "ary", "ery", "ory", "ist", "ism", "or", "ar", "ee",
    "ling", "let", "ette", "kin", "th", "fold", "some", "most", "proof",
    "ry", "cy", "ure", "ate", "ite", "ine", "ese", "ian", "an", "d",
}

# Classic Plain-English / Orwell / Anglo-Saxon bridges where WordNet puts the
# Germanic counterpart in a neighboring synset. Every target is verified living
# Germanic (Old English or Old Norse) against Wiktextract.
CURATED_ANGLO = {
    "acquire": ["get", "win"],
    "additional": ["more"],
    "adjacent": ["next", "near"],
    "amicable": ["friendly", "warm"],
    "ancient": ["old"],
    "annual": ["yearly"],
    "apparent": ["open", "bright"],
    "arduous": ["hard", "tough"],
    "ascend": ["climb", "rise"],
    "assist": ["help"],
    "assistance": ["help"],
    "beverage": ["drink"],
    "cease": ["stop", "end"],
    "celestial": ["heavenly"],
    "commence": ["begin", "start"],
    "comprehend": ["understand", "grasp"],
    "conceal": ["hide"],
    "conclude": ["end"],
    "construct": ["build", "make"],
    "consume": ["eat", "drink"],
    "cordial": ["warm", "friendly"],
    "corporeal": ["bodily"],
    "courageous": ["bold", "fearless"],
    "deceive": ["mislead"],
    "demonstrate": ["show"],
    "depart": ["leave", "go"],
    "descend": ["drop", "sink"],
    "desire": ["want", "wish"],
    "difficult": ["hard"],
    "diminish": ["shrink", "lessen"],
    "discover": ["find"],
    "distant": ["far"],
    "elevate": ["lift", "raise"],
    "encounter": ["meet"],
    "entire": ["whole", "full"],
    "erroneous": ["wrong"],
    "eternal": ["endless", "everlasting"],
    "expedite": ["hasten", "speed up"],
    "exterior": ["outer", "outside"],
    "fabricate": ["make", "build"],
    "facilitate": ["help"],
    "fatigue": ["weariness", "tiredness"],
    "final": ["last"],
    "fortunate": ["lucky"],
    "fraternal": ["brotherly"],
    "frequent": ["often"],
    "frequently": ["often"],
    "futile": ["hopeless", "worthless"],
    "genuine": ["true"],
    "gratitude": ["thanks"],
    "hostile": ["unfriendly"],
    "identical": ["same"],
    "illuminate": ["light", "brighten"],
    "impair": ["harm", "weaken"],
    "inaccurate": ["wrong"],
    "inadequate": ["short", "too little"],
    "incessant": ["endless"],
    "indicate": ["show"],
    "indispensable": ["needed"],
    "infant": ["child"],
    "inform": ["tell"],
    "initial": ["first"],
    "initiate": ["start", "begin"],
    "inquire": ["ask"],
    "interior": ["inner", "inside"],
    "interrogate": ["ask"],
    "juvenile": ["young"],
    "labor": ["work"],
    "labour": ["work"],
    "liberty": ["freedom"],
    "locate": ["find"],
    "maternal": ["motherly"],
    "mature": ["ripe", "grown"],
    "maximum": ["most", "top"],
    "merchandise": ["goods", "wares"],
    "minimum": ["least"],
    "modify": ["shift", "reshape"],
    "mortal": ["deadly"],
    "necessitate": ["need"],
    "nocturnal": ["nightly"],
    "numerous": ["many"],
    "obfuscate": ["muddy", "cloud"],
    "obtain": ["get"],
    "occur": ["happen"],
    "omit": ["leave out", "skip"],
    "paternal": ["fatherly"],
    "perceive": ["see", "feel"],
    "permit": ["let"],
    "perpetual": ["endless"],
    "perspire": ["sweat"],
    "possess": ["own", "have"],
    "potent": ["strong"],
    "previous": ["earlier", "last"],
    "principal": ["main"],
    "prior": ["earlier"],
    "proceed": ["go on"],
    "prohibit": ["forbid", "ban"],
    "provide": ["give"],
    "purchase": ["buy"],
    "rapid": ["fast", "quick"],
    "receive": ["get"],
    "recent": ["new", "fresh"],
    "regal": ["kingly"],
    "remedy": ["heal"],
    "remove": ["shed", "take off"],
    "request": ["ask"],
    "require": ["need"],
    "reside": ["live", "dwell"],
    "residence": ["home", "house"],
    "retain": ["keep", "hold"],
    "royal": ["kingly"],
    "sacred": ["holy"],
    "salient": ["main"],
    "select": ["pick", "choose"],
    "serene": ["still"],
    "similar": ["alike"],
    "solitary": ["lone", "alone"],
    "subsequent": ["later", "next"],
    "sufficient": ["enough"],
    "superior": ["better", "higher"],
    "terminate": ["end", "stop"],
    "terrestrial": ["earthly"],
    "timid": ["shy"],
    "tranquil": ["still"],
    "transmit": ["send"],
    "ultimate": ["last"],
    "vacant": ["empty"],
    "valid": ["sound"],
    "vast": ["wide"],
    "velocity": ["speed"],
    "verbal": ["spoken"],
    "vivid": ["bright"],
    "voluntary": ["willing"],
}

STOP_SYNONYMS = {
    "be", "do", "have", "make", "get", "go", "take", "give", "put", "set",
    "run", "dig", "hit", "cut", "come", "see", "know", "say", "tell",
    "thing", "stuff", "one", "man", "way", "bit", "lot", "kin", "folk",
    "good", "bad", "big", "old", "new", "high", "low", "long", "short",
    "head", "hand", "eye", "foot", "back", "side", "end", "top", "out",
    "up", "down", "off", "in", "on", "by", "at", "to", "for", "from",
    "well", "just", "now", "then", "here", "there", "so", "too", "yet",
    "soft", "hard", "fast", "slow", "mean", "fine", "fair", "right", "left",
}


def edit_dist_le1(a, b):
    if a == b:
        return True
    la, lb = len(a), len(b)
    if abs(la - lb) > 1:
        return False
    i = j = diffs = 0
    while i < la and j < lb:
        if a[i] == b[j]:
            i += 1
            j += 1
        else:
            diffs += 1
            if diffs > 1:
                return False
            if la > lb:
                i += 1
            elif lb > la:
                j += 1
            else:
                i += 1
                j += 1
    return True


def map_lang_code(code):
    if not code or code in PASS_THROUGH:
        return None
    if code in OE_CODES:
        return "oe"
    if code in ON_CODES:
        return "on"
    if code in GM_CODES:
        return "gm"
    if code in FR_CODES:
        return "fr"
    if code in LA_CODES:
        return "la"
    if code in GR_CODES:
        return "gr"
    if code in IT_CODES:
        return "it"
    if code in ES_CODES:
        return "es"
    if code in AR_CODES:
        return "ar"
    if code in JA_CODES:
        return "ja"
    if code in CE_CODES:
        return "ce"
    if code in SA_CODES:
        return "sa"
    if code in WORLD_OTHER_CODES:
        return "ot"
    prefix = code.split("-")[0]
    if prefix in ("ang", "gmw", "gem"):
        return "oe"
    if prefix in ("non", "gmq"):
        return "on"
    if prefix in ("fr", "fro", "frm", "xno", "roa"):
        return "fr"
    if prefix in ("la", "itc"):
        return "la"
    if prefix in ("grc", "grk", "gkm", "el"):
        return "gr"
    if prefix in ("de", "nl", "nds", "gmh", "goh", "gml", "dum"):
        return "gm"
    if prefix in ("ga", "gd", "cy"):
        return "ce"
    if prefix in ("inc", "dra", "sa", "hi"):
        return "sa"
    if prefix == "ar":
        return "ar"
    if prefix in ("ja", "jpx"):
        return "ja"
    return "ot"


def resolve_chain(chain, saw_inh_oe):
    """Turn an ordered ancestry list [(rel, raw_lang, mapped), ...] into one origin code."""
    # Late Old English loans from Old Norse (take, law): inh ang + der non -> Old Norse.
    if saw_inh_oe:
        if any(m == "on" for _, _, m in chain):
            return "on"
        return "oe"
    if not chain:
        return None

    first_rel, first_src, first_mapped = chain[0]
    # Famous Arabic loanwords that passed through Dutch/Italian/French/Latin (coffee, zero, algebra, sugar).
    if first_mapped in ("fr", "la", "it", "es", "gm") and any(m == "ar" for _, _, m in chain):
        return "ar"
    # Direct entry stratum controls for Old Norse, Dutch/German, Italian, Spanish, Japanese, Celtic, Sanskrit, Arabic.
    if first_mapped in ("on", "gm", "it", "es", "ja", "ce", "sa", "ar"):
        return first_mapped

    # When entering via French or Latin, Greek roots (democracy, philosophy, music, system, therapy) -> gr.
    if first_mapped in ("fr", "la"):
        for _, _, m in chain:
            if m == "gr":
                return "gr"
        return first_mapped

    return first_mapped


def classify_etymology_tree_text(text):
    """Extract ancestry chain from Wiktionary's expanded {{etymon}} 'Etymology tree' block."""
    if not text or not text.startswith("Etymology tree\n"):
        return None
    lines = text.split("\n")[1:]
    # Stop when the tree ends (at "English <word>" or blank/prose line).
    tree_langs = []
    for line in lines:
        s = line.strip()
        if not s:
            break
        if s.startswith("English "):
            break
        if s.startswith("From ") or s.startswith("Borrowed ") or s.startswith("Inherited "):
            break
        if s.startswith("Middle English ") or s.startswith("Proto-Indo-European ") or s.startswith("Proto-Italic "):
            continue
        for prefix, code in TREE_LANG_PREFIXES:
            if s.startswith(prefix):
                tree_langs.append((prefix.strip(), code))
                break
    if not tree_langs:
        return None
    # The tree runs oldest -> newest, so reverse it to get entry stratum first.
    rev = list(reversed(tree_langs))
    first_name, first_code = rev[0]
    # Old English (unless borrowed into OE from Old Norse like law/take).
    if first_code == "oe":
        if any(c == "on" for _, c in rev[1:]):
            return "on"
        return "oe"
    if first_code in ("on", "gm", "it", "es", "ja", "ce", "sa", "ar"):
        return first_code
    if first_code in ("fr", "la"):
        if any(c == "ar" for _, c in rev):
            return "ar"
        if any(c == "gr" for _, c in rev):
            return "gr"
        return first_code
    return first_code


def clean_parent_token(val):
    if not val or not isinstance(val, str):
        return None
    # Strip {{etymon}} annotations like "compute<id:calculate>" or "en:beauty".
    s = re.sub(r"<[^>]*>", "", val).strip().lower()
    if ":" in s:
        lang, rest = s.split(":", 1)
        if lang != "en":
            return None
        s = rest.strip()
    if not s or s.startswith("-") or s.endswith("-") or s.startswith("*") or " " in s:
        return None
    if ALPHA_RE.match(s) and len(s) >= 2:
        return s
    return None


def classify_templates(templates, etymology_text=""):
    """Classify a single Wiktionary entry's etymology_templates and tree text.

    Returns (origin_code_or_None, parent_lemmas_list).
    """
    chain = []
    parents = []
    saw_inh_oe = False

    DIRECT_NAMES = {
        "inh", "inherited", "inh-lite",
        "bor", "borrowed", "bor-lite", "lbor", "obor", "ubor", "slbor",
        "der", "derived", "der-lite", "der-lite/lang", "uder", "etyl",
    }
    AFFIX_NAMES = {
        "af", "affix", "suf", "suffix", "pre", "prefix", "con", "confix",
        "compound", "com", "surf", "blend", "clipping", "clip",
        "back-formation", "back-form", "backform", "univerbation", "univ", "deverbal",
    }

    for t in templates or []:
        name = (t.get("name") or "").rstrip("+").lower()
        args = t.get("args") or {}

        if name in DIRECT_NAMES:
            if name == "etyl":
                src = args.get("1")
            else:
                if args.get("1") and args.get("1") != "en":
                    continue
                src = args.get("2")
            if not src or src in PASS_THROUGH:
                continue
            mapped = map_lang_code(src)
            if not mapped:
                continue
            if name in ("inh", "inherited", "inh-lite") and mapped == "oe":
                saw_inh_oe = True
            chain.append((name, src, mapped))

        elif name in ("ety", "etymon"):
            if args.get("1") and args.get("1") != "en":
                continue
            # Scan positional arguments in order for ":inh"/":bor"/":lbor"/":der"
            # followed by "lang:word", or ":af"/":afeq"/":clip" followed by English stems.
            mode = None
            idx = 2
            while str(idx) in args:
                val = args[str(idx)]
                idx += 1
                if not isinstance(val, str):
                    continue
                s = val.strip()
                if s.startswith(":"):
                    mode = s[1:].lower()
                    continue
                if mode in ("inh", "bor", "lbor", "obor", "ubor", "slbor", "der", "from"):
                    clean = re.sub(r"<[^>]*>", "", s)
                    if ":" in clean:
                        src_lang = clean.split(":", 1)[0].strip()
                        mapped = map_lang_code(src_lang)
                        if mapped:
                            if mode == "inh" and mapped == "oe":
                                saw_inh_oe = True
                            chain.append((mode, src_lang, mapped))
                elif mode in ("af", "afeq", "clip", "blend", "back-form", "confix", "com", "compound"):
                    p = clean_parent_token(s)
                    if p:
                        parents.append(p)

        elif name in AFFIX_NAMES:
            # Handle {{surf|+pre|en|un|till}} as well as {{suf|en|beauty|ful}}.
            start_k = 2
            if args.get("1") and str(args.get("1")).startswith("+"):
                if args.get("2") and args.get("2") != "en":
                    continue
                start_k = 3
            else:
                if args.get("1") and args.get("1") != "en":
                    continue
            for k in range(start_k, start_k + 5):
                p = clean_parent_token(args.get(str(k)))
                if p:
                    parents.append(p)

        elif name in ("m", "l", "mention", "link", "alt form", "alt", "short for", "ellipsis"):
            if args.get("1") == "en":
                p = clean_parent_token(args.get("2"))
                if p:
                    parents.append(p)

    resolved = resolve_chain(chain, saw_inh_oe)
    if resolved:
        return resolved, parents

    # Fallback to Wiktionary's expanded {{etymon}} "Etymology tree" when templates
    # only pointed to Middle English and did not declare an English affixation
    # (so suffix branches like -ful in 'beautiful' do not override the root stem).
    if not parents:
        tree_origin = classify_etymology_tree_text(etymology_text)
        if tree_origin:
            return tree_origin, parents

    return None, parents


def load_target_vocab():
    unigrams = {}
    with open(UNIGRAM_PATH, "r", encoding="utf-8") as f:
        for idx, line in enumerate(f):
            w = line.strip().lower()
            if w and ALPHA_RE.match(w) and w not in unigrams:
                unigrams[w] = idx

    dic_words = set()
    for p in (DIC_2026_PATH, DIC_ORIG_PATH):
        if not os.path.exists(p):
            continue
        with open(p, "r", encoding="utf-8", errors="ignore") as f:
            next(f, None)
            for line in f:
                stem = line.strip().split("/")[0].lower()
                if ALPHA_RE.match(stem) and len(stem) >= 2:
                    dic_words.add(stem)

    return unigrams, dic_words


def load_wordnet_synonyms(xml_gz_path):
    """Parse Open English WordNet LMF XML into lowercase-only synsets by POS."""
    synset_lemmas = defaultdict(set)
    synset_pos = {}
    word_synsets = defaultdict(list)

    with gzip.open(xml_gz_path, "rb") as f:
        for _, elem in ET.iterparse(f, events=("end",)):
            if elem.tag == "LexicalEntry":
                lemma_el = elem.find("Lemma")
                if lemma_el is not None:
                    raw = (lemma_el.get("writtenForm") or "").strip()
                    pos = lemma_el.get("partOfSpeech") or ""
                    # Reject capitalized acronyms/proper nouns (e.g. DOE = Department of Energy).
                    if raw.islower() and ALPHA_RE.match(raw) and len(raw) >= 2:
                        for sense in elem.findall("Sense"):
                            ss = sense.get("synset")
                            if ss:
                                synset_lemmas[ss].add(raw)
                                synset_pos[ss] = pos
                                word_synsets[raw].append((pos, ss))
                elem.clear()
            elif elem.tag == "Synset":
                elem.clear()

    return synset_lemmas, synset_pos, word_synsets


def choose_best_parent(word, parents, origins):
    filtered = [p for p in parents if p != word and p not in COMMON_PREFIXES and p not in COMMON_SUFFIXES]
    candidates = filtered or [p for p in parents if p != word]
    known = [(p, origins[p]) for p in candidates if p in origins]
    if not known:
        return None
    if len(known) == 1:
        return known[0][1]
    if all(o in ("oe", "on", "gm") for _, o in known):
        for pref in ("oe", "on", "gm"):
            if any(o == pref for _, o in known):
                return pref
    known.sort(key=lambda po: (-len(po[0]), po[0]))
    return known[0][1]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kaikki_jsonl", help="Path to kaikki-English.jsonl")
    parser.add_argument("wordnet_xml_gz", help="Path to english-wordnet-2025.xml.gz")
    args = parser.parse_args()

    unigrams, dic_words = load_target_vocab()
    print(f"Loaded {len(unigrams):,} unigrams and {len(dic_words):,} dictionary stems", flush=True)

    best_direct = {}
    tree_fallback = {}
    parents_map = defaultdict(list)
    form_of_map = defaultdict(list)
    primary_pos = {}
    seen_entries = 0

    with open(args.kaikki_jsonl, "r", encoding="utf-8") as f:
        for line in f:
            seen_entries += 1
            if seen_entries % 400000 == 0:
                print(f"  scanned {seen_entries:,} Kaikki entries...", flush=True)
            d = json.loads(line)
            if d.get("lang_code") != "en":
                continue
            raw_word = d.get("word") or ""
            word = raw_word.strip().lower()
            if not ALPHA_RE.match(word) or len(word) > 28:
                continue
            pos = d.get("pos") or ""
            if pos in SKIP_POS:
                continue

            etym_num = d.get("etymology_number")
            etym_rank = 0 if (etym_num is None or etym_num == 1) else int(etym_num)
            is_name = 1 if (pos == "name" or (raw_word and raw_word[0].isupper())) else 0
            pos_rank = 0 if pos in ("noun", "verb", "adj", "adv") else (1 if pos in LEXICAL_POS else 2)
            prio = (is_name, etym_rank, pos_rank)

            if not is_name and etym_rank == 0 and word not in primary_pos and pos in ("noun", "verb", "adj", "adv"):
                primary_pos[word] = {"noun": "n", "verb": "v", "adj": "a", "adv": "r"}[pos]

            for sense in d.get("senses") or []:
                for fo in sense.get("form_of") or []:
                    base = (fo.get("word") or "").strip().lower()
                    if ALPHA_RE.match(base) and base != word:
                        if base not in form_of_map[word]:
                            form_of_map[word].append(base)
                for ao in sense.get("alt_of") or []:
                    base = (ao.get("word") or "").strip().lower()
                    if ALPHA_RE.match(base) and base != word:
                        if base not in form_of_map[word]:
                            form_of_map[word].append(base)

            tmpls = d.get("etymology_templates")
            etext = d.get("etymology_text") or ""
            if not tmpls and not etext.startswith("Etymology tree\n"):
                continue
            origin, parents = classify_templates(tmpls, etext)
            if origin:
                prev = best_direct.get(word)
                if prev is None or prio < prev[0]:
                    best_direct[word] = (prio, origin)
            elif etext.startswith("Etymology tree\n"):
                tf = classify_etymology_tree_text(etext)
                if tf:
                    prev_t = tree_fallback.get(word)
                    if prev_t is None or prio < prev_t[0]:
                        tree_fallback[word] = (prio, tf)
            if parents and etym_rank <= 1:
                for p in parents:
                    if p not in parents_map[word]:
                        parents_map[word].append(p)

    print(f"Scanned {seen_entries:,} entries: {len(best_direct):,} direct origins, "
          f"{len(parents_map):,} derivations, {len(form_of_map):,} inflections", flush=True)

    origins = {w: o for w, (_, o) in best_direct.items()}

    for rnd in range(6):
        added = 0
        for w, bases in form_of_map.items():
            if w in origins:
                continue
            for b in bases:
                if b in origins:
                    origins[w] = origins[b]
                    added += 1
                    break
        for w, plist in parents_map.items():
            if w in origins:
                continue
            resolved = choose_best_parent(w, plist, origins)
            if resolved:
                origins[w] = resolved
                added += 1
        print(f"  resolution round {rnd + 1}: +{added:,} words (total {len(origins):,})", flush=True)
        if added == 0:
            break

    # Resolve affixation cycles (e.g., photo <-> photograph) using the expanded tree fallback.
    cycle_added = 0
    for w, (_, tf) in tree_fallback.items():
        if w not in origins:
            origins[w] = tf
            cycle_added += 1
    if cycle_added:
        for _ in range(3):
            extra = 0
            for w, bases in form_of_map.items():
                if w not in origins:
                    for b in bases:
                        if b in origins:
                            origins[w] = origins[b]
                            extra += 1
                            break
            for w, plist in parents_map.items():
                if w not in origins:
                    r = choose_best_parent(w, plist, origins)
                    if r:
                        origins[w] = r
                        extra += 1
            cycle_added += extra
            if extra == 0:
                break
        print(f"  tree-fallback cycle pass: +{cycle_added:,} words (total {len(origins):,})", flush=True)

    keep_words = set()
    for w in unigrams:
        if w in origins and (len(w) >= 2 or w in ("a", "i")):
            keep_words.add(w)
    for w in dic_words:
        if w in origins and len(w) >= 2:
            keep_words.add(w)

    top2k = [w for w, r in unigrams.items() if r < 2000 and (len(w) >= 2 or w in ("a", "i"))]
    top10k = [w for w, r in unigrams.items() if r < 10000 and (len(w) >= 2 or w in ("a", "i"))]
    print(f"Coverage: top-2k = {sum(1 for w in top2k if w in origins)/len(top2k)*100:.1f}%, "
          f"top-10k = {sum(1 for w in top10k if w in origins)/len(top10k)*100:.1f}%, "
          f"top-30k = {sum(1 for w in unigrams if w in origins)/len(unigrams)*100:.1f}%, "
          f"kept total = {len(keep_words):,}", flush=True)

    print("Parsing Open English WordNet 2025...", flush=True)
    synset_lemmas, synset_pos, word_synsets = load_wordnet_synonyms(args.wordnet_xml_gz)

    GERMANIC_LIVING = {"oe", "on"}
    NON_GERMANIC = {"fr", "la", "gr", "it", "es", "ar", "ja", "ce", "sa", "ot"}

    anglo_map = {}
    for w, alts in CURATED_ANGLO.items():
        good = []
        for a in alts:
            parts = a.split()
            if all(origins.get(p) in GERMANIC_LIVING or p in ("up", "out", "on", "off", "to", "too") for p in parts):
                good.append(a)
        if good:
            anglo_map[w] = good[:3]

    for w, rank in unigrams.items():
        if rank > 25000 or len(w) < 4 or w in anglo_map:
            continue
        if origins.get(w) not in NON_GERMANIC:
            continue
        ss_entries = word_synsets.get(w)
        if not ss_entries:
            continue
        ppos = primary_pos.get(w)
        # Prefer synsets matching the word's primary POS (prevents noun 'piano' matching adv 'soft').
        if ppos:
            matching = [ss for pos, ss in ss_entries if pos == ppos or (ppos == "a" and pos == "s")]
            ss_list = matching if matching else [ss for _, ss in ss_entries]
        else:
            ss_list = [ss for _, ss in ss_entries]

        cand_scores = defaultdict(float)
        for ss_idx, ss in enumerate(ss_list[:2]):
            lemmas = synset_lemmas[ss]
            if len(lemmas) > 6:
                continue
            for lem in lemmas:
                if lem == w or lem in STOP_SYNONYMS:
                    continue
                if origins.get(lem) not in GERMANIC_LIVING:
                    continue
                lem_rank = unigrams.get(lem)
                if lem_rank is None or lem_rank > 10000:
                    continue
                if lem.startswith(w[:4]) or w.startswith(lem[:4]) or edit_dist_le1(w, lem):
                    continue
                score = (10.0 / (len(lemmas) + 1)) * (1.0 / (ss_idx + 1))
                if origins.get(lem) == "oe":
                    score *= 1.35
                if lem_rank < 3000:
                    score *= 1.25
                elif lem_rank > 7000:
                    score *= 0.6
                cand_scores[lem] += score

        if cand_scores:
            ranked_alts = sorted(cand_scores.items(), key=lambda kv: (-kv[1], unigrams.get(kv[0], 99999)))
            top_alts = [lem for lem, sc in ranked_alts[:3] if sc >= 1.6]
            if top_alts:
                anglo_map[w] = top_alts

    print(f"Built Anglo-Saxon/Germanic equivalents for {len(anglo_map):,} non-Germanic words", flush=True)

    by_code = defaultdict(list)
    for w in sorted(keep_words):
        by_code[origins[w]].append(w)

    order = ["oe", "on", "gm", "fr", "la", "gr", "it", "es", "ar", "ja", "ce", "sa", "ot"]
    out_lines = [
        "# McPhee English word origins and living Germanic equivalents",
        "# Sources: English Wiktionary via kaikki.org/wiktextract (CC BY-SA 4.0 / GFDL);",
        "#          Open English WordNet 2025 (CC BY 4.0).",
        "[origins]",
    ]
    for code in order:
        words = by_code.get(code, [])
        if words:
            out_lines.append(f"{code} " + " ".join(words))
    out_lines.append("[anglo]")
    for w in sorted(anglo_map.keys()):
        out_lines.append(f"{w}=" + ",".join(anglo_map[w]))

    os.makedirs(os.path.dirname(OUT_PATH), exist_ok=True)
    with open(OUT_PATH, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out_lines) + "\n")

    size = os.path.getsize(OUT_PATH)
    print(f"Wrote {OUT_PATH} ({size:,} bytes)")
    for code in order:
        print(f"  {code}: {len(by_code.get(code, [])):,}")

    audit = [
        "house", "begin", "walk", "walked", "went", "children", "better", "freedom",
        "kingdom", "understand", "church", "water", "heart", "world", "speak", "town", "until", "however",
        "sky", "window", "they", "take", "give", "get", "law", "skill", "happy", "want",
        "landscape", "sketch", "yacht", "cookie", "kindergarten",
        "beef", "royal", "people", "government", "commence", "justice", "beauty", "beautiful",
        "change", "very", "use", "money", "familiarity", "liberty", "available", "management", "store",
        "interrogate", "comprehend", "utilize", "demonstrate", "significant", "status", "focus", "video",
        "terminate", "area", "select", "previous", "computer", "plus", "radio",
        "democracy", "philosophy", "music", "history", "system", "method", "problem", "idea", "energy", "therapy", "photo",
        "algebra", "algorithm", "coffee", "sugar", "zero",
        "piano", "opera", "volcano", "canyon", "hurricane", "tsunami", "origami", "whiskey", "slogan", "jungle", "karma",
    ]
    print("\nGold-standard audit:")
    for w in audit:
        o = origins.get(w, "?")
        a = ", ".join(anglo_map.get(w, []))
        extra = f"  -> {a}" if a else ""
        print(f"  {w:15s} {o:4s}{extra}")


if __name__ == "__main__":
    main()
