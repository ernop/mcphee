#!/usr/bin/env python3
"""Build vendor/etymology/en-origins.txt and vendor/etymology/en-thesaurus.txt
from English Wiktionary (via Kaikki/Wiktextract JSONL or JSONL.gz),
Open English WordNet 2026 (CC BY 4.0), and McPhee's vendored dictionaries.

Produces two shared plain-text assets consumed by both Web McPhee and Android:
  1. vendor/etymology/en-origins.txt (loaded at startup when origins are enabled)
     [origins]  grouped word lists per origin code (oe, on, gm, fr, la, gr, it,
                es, ar, ja, ce, sa, ot)
     [anglo]    living Germanic equivalents for non-Germanic words (word=alt1,alt2)

  2. vendor/etymology/en-thesaurus.txt (lazy-loaded on first word-chooser request)
     [roots]    lemma<TAB>entryCode<TAB>deepCode<TAB>ancestry
     [infl]     v<TAB>lemma<TAB>past<TAB>part<TAB>pres3<TAB>gerund
                n<TAB>lemma<TAB>plural
                a<TAB>lemma<TAB>comp<TAB>sup
     [senses]   S<TAB>pos<TAB>gloss<TAB>w1,w2,...      (symmetric synset cluster)
                D<TAB>head<TAB>pos<TAB>gloss<TAB>a1,... (directed sense expansion)

Usage:
  python3 scripts/build-etymology.py <kaikki-English.jsonl[.gz]> <english-wordnet-2026.xml.gz>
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
ORIGINS_OUT_PATH = os.path.join(ROOT, "vendor", "etymology", "en-origins.txt")
THESAURUS_OUT_PATH = os.path.join(ROOT, "vendor", "etymology", "en-thesaurus.txt")

ALPHA_RE = re.compile(r"^[a-z]+$")
CLEAN_WHITESPACE_RE = re.compile(r"\s+")

PASS_THROUGH = {"en", "enm", "en-ear", "ine-pro", "mul", "und", "qfa-sub", "qfa-not"}
SCOTS_INTERMEDIARY = {"sco", "gmw-msc", "gmw-esc"}

OE_CODES = {"ang", "gmw-pro", "gem-pro"}
ON_CODES = {"non", "gmq-pro", "gmq-oda", "gmq-osw", "gmq"}
GM_CODES = {
    "nl", "dum", "odt", "gml", "nds", "nds-de", "nds-nl",
    "de", "gmh", "goh", "sco", "gmw-msc", "gmw-esc", "ofs", "osx", "fy", "stq", "frr",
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

LANG_DISPLAY = {
    "ang": "Old English",
    "gmw-pro": "Proto-West Germanic",
    "gem-pro": "Proto-Germanic",
    "non": "Old Norse",
    "gmq-pro": "Proto-Norse",
    "gmq-oda": "Old Danish",
    "gmq-osw": "Old Swedish",
    "sco": "Scots",
    "gmw-msc": "Middle Scots",
    "gmw-esc": "Early Scots",
    "nl": "Dutch",
    "dum": "Middle Dutch",
    "de": "German",
    "gmh": "Middle High German",
    "goh": "Old High German",
    "gml": "Middle Low German",
    "nds": "Low German",
    "fro": "Old French",
    "xno": "Anglo-Norman",
    "frm": "Middle French",
    "fr": "French",
    "pro": "Old Occitan",
    "oc": "Occitan",
    "la": "Latin",
    "la-med": "Medieval Latin",
    "la-lat": "Late Latin",
    "la-vul": "Vulgar Latin",
    "la-ecc": "Ecclesiastical Latin",
    "la-new": "New Latin",
    "la-ren": "Renaissance Latin",
    "la-cla": "Classical Latin",
    "grc": "Ancient Greek",
    "grc-koi": "Koine Greek",
    "gkm": "Byzantine Greek",
    "el": "Greek",
    "it": "Italian",
    "es": "Spanish",
    "es-ear": "Early Modern Spanish",
    "osp": "Old Spanish",
    "pt": "Portuguese",
    "roa-oit": "Old Italian",
    "ar": "Arabic",
    "ja": "Japanese",
    "ga": "Irish",
    "sga": "Old Irish",
    "gd": "Scottish Gaelic",
    "cy": "Welsh",
    "sa": "Sanskrit",
    "hi": "Hindi",
    "he": "Hebrew",
    "fa": "Persian",
    "ru": "Russian",
    "zh": "Chinese",
    "tr": "Turkish",
    "ota": "Ottoman Turkish",
}

CODE_FALLBACK_DISPLAY = {
    "oe": "Old English",
    "on": "Old Norse",
    "gm": "Germanic",
    "fr": "French",
    "la": "Latin",
    "gr": "Greek",
    "it": "Italian",
    "es": "Spanish",
    "ar": "Arabic",
    "ja": "Japanese",
    "ce": "Celtic",
    "sa": "Sanskrit",
    "ot": "Other",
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
    ("Middle Scots ", "gm"),
    ("Early Scots ", "gm"),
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

# Prose cues that introduce a semantic calque or cross-language comparison rather
# than a direct borrowing chain (e.g., Latin subiectus calquing Ancient Greek).
CALQUE_CONTEXT_RE = re.compile(
    r"(?:calqu(?:e|ed|ing)|loan\s+translation|translat(?:ing|ed|ion)|render(?:ing|ed)|"
    r"modell?ed|patterned|equivalent|parallel|analogous|compare\b|see\s+also|"
    r"cognate|influenc(?:ed|e)|on\s+the\s+model)"
    r"(?:\s+(?:of|from|on|after|to|with|by|in|a|an|the|itself)){0,4}$",
    re.IGNORECASE,
)

LEXICAL_POS = {"noun", "verb", "adj", "adv", "prep", "conj", "pron", "det", "num", "intj", "article", "particle"}
SKIP_POS = {"symbol", "character", "punct", "abbrev", "affix", "prefix", "suffix", "infix", "circumfix", "interfix", "phrase", "proverb", "contraction"}

WIKT_POS_TO_SHORT = {
    "noun": "n",
    "verb": "v",
    "adj": "a",
    "adv": "r",
}

EXCLUDED_SYN_TAGS = {
    "obsolete", "archaic", "dated", "slang", "vulgar", "offensive", "derogatory",
    "rare", "dialectal", "humorous", "nonstandard", "misspelling", "colloquial",
    "informal", "jocular", "childish", "pejorative", "historical", "regional",
    "eye-dialect", "euphemistic", "taboo", "proscribed", "uncommon", "dialect",
}

EXCLUDED_FORM_TAGS = {
    "archaic", "obsolete", "dated", "rare", "dialectal", "nonstandard",
    "misspelling", "colloquial", "informal", "slang", "humorous", "proscribed",
    "uncommon", "regional", "eye-dialect", "table-tags", "inflection-template",
    "error-unknown-tag", "canonical", "alternative",
}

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
    "conquer": ["overrun", "overcome", "overthrow"],
    "construct": ["build", "make"],
    "consume": ["eat", "drink"],
    "cordial": ["warm", "friendly"],
    "corporeal": ["bodily"],
    "courageous": ["bold", "fearless"],
    "deceive": ["mislead"],
    "defeat": ["overcome", "beat"],
    "demonstrate": ["show"],
    "depart": ["leave", "go"],
    "desire": ["wish", "want"],
    "destroy": ["break", "wreck"],
    "difficult": ["hard"],
    "diminish": ["lessen", "shrink"],
    "discover": ["find"],
    "display": ["show"],
    "distant": ["far"],
    "domestic": ["home", "household"],
    "edifice": ["building"],
    "elevate": ["lift", "raise"],
    "elucidate": ["clear up"],
    "employ": ["use", "hire"],
    "encounter": ["meet"],
    "endeavor": ["try", "strive"],
    "enormous": ["huge", "great"],
    "entire": ["whole"],
    "erroneous": ["wrong"],
    "establish": ["set up", "found"],
    "evident": ["clear", "plain"],
    "examine": ["look at", "weigh"],
    "excessive": ["too much"],
    "exhibit": ["show"],
    "expedite": ["speed up"],
    "exterior": ["outer", "outside"],
    "fabricate": ["make", "forge"],
    "facilitate": ["help", "ease"],
    "fatal": ["deadly"],
    "fatigue": ["weariness"],
    "feasible": ["workable"],
    "felicity": ["happiness"],
    "ferocious": ["fierce", "wild"],
    "final": ["last"],
    "fortitude": ["strength", "grit"],
    "fortunate": ["lucky"],
    "fraternal": ["brotherly"],
    "frequent": ["often"],
    "frigid": ["cold", "icy"],
    "fundamental": ["deep", "root"],
    "futile": ["empty", "hollow"],
    "generous": ["giving", "openhanded"],
    "genuine": ["true", "real"],
    "gratitude": ["thanks"],
    "habitat": ["home", "ground"],
    "hasten": ["hurry"],
    "illuminate": ["light", "brighten"],
    "illustrate": ["show"],
    "immediate": ["right away"],
    "immense": ["great", "vast"],
    "impede": ["block", "hinder"],
    "inaccurate": ["wrong"],
    "inadequate": ["short", "lacking"],
    "inquire": ["ask"],
    "inquiry": ["asking"],
    "inspect": ["look over"],
    "instant": ["flash", "blink"],
    "insufficient": ["not enough"],
    "intelligent": ["smart", "wise", "sharp"],
    "interior": ["inner", "inside"],
    "interrogate": ["ask"],
    "intimidate": ["scare", "browbeat"],
    "intrepid": ["bold", "fearless"],
    "investigate": ["look into"],
    "juvenile": ["young"],
    "labor": ["work", "toil"],
    "laconic": ["short", "terse"],
    "lament": ["mourn", "weep"],
    "liberate": ["free"],
    "liberty": ["freedom"],
    "locate": ["find"],
    "lucid": ["clear", "bright"],
    "luminous": ["bright", "shining"],
    "magnificent": ["great", "bright"],
    "maintain": ["keep", "hold"],
    "malady": ["illness", "sickness"],
    "maternal": ["motherly"],
    "maximum": ["most", "highest"],
    "melancholy": ["sadness", "gloom"],
    "mendacious": ["lying", "untrue"],
    "minimal": ["least", "smallest"],
    "minimum": ["least", "lowest"],
    "modify": ["shift", "reshape"],
    "monitor": ["watch", "track"],
    "monotonous": ["dull", "flat"],
    "mortal": ["deadly"],
    "multitude": ["crowd", "throng"],
    "mundane": ["worldly", "everyday"],
    "narrate": ["tell"],
    "necessary": ["needed"],
    "nocturnal": ["nightly"],
    "notify": ["tell", "warn"],
    "numerous": ["many"],
    "obscure": ["dim", "hidden", "dark"],
    "observe": ["watch", "see"],
    "obtain": ["get", "win"],
    "obvious": ["clear", "plain"],
    "occupy": ["hold", "fill"],
    "occur": ["happen"],
    "odor": ["smell"],
    "omit": ["leave out", "skip"],
    "opaque": ["cloudy", "dark"],
    "operate": ["run", "work"],
    "opulent": ["wealthy"],
    "origin": ["root", "birth", "start"],
    "paternal": ["fatherly"],
    "perceive": ["see", "feel"],
    "perform": ["do"],
    "peril": ["harm", "threat"],
    "perish": ["die"],
    "permit": ["let", "allow"],
    "perpetual": ["endless"],
    "persist": ["keep on", "hold out"],
    "persuade": ["win over"],
    "pertinent": ["fitting"],
    "physician": ["healer"],
    "placid": ["still", "mild"],
    "portion": ["share"],
    "possess": ["have", "own", "hold"],
    "postpone": ["put off"],
    "potent": ["strong", "mighty"],
    "precede": ["come before"],
    "precipitate": ["hasten", "bring on"],
    "precise": ["sharp"],
    "predict": ["foretell"],
    "preserve": ["keep", "hold"],
    "prevent": ["stop", "ward off"],
    "previous": ["earlier", "last"],
    "primary": ["first", "main"],
    "principal": ["main", "first"],
    "prior": ["earlier"],
    "proceed": ["go on"],
    "proclaim": ["call out"],
    "procure": ["get", "fetch"],
    "profound": ["deep"],
    "prohibit": ["forbid", "ban"],
    "prolong": ["stretch", "draw out"],
    "prominent": ["standing out"],
    "prompt": ["quick", "swift"],
    "propagate": ["spread"],
    "proper": ["fitting", "right"],
    "prosper": ["thrive"],
    "protect": ["shield", "ward"],
    "protrude": ["stick out"],
    "provide": ["give"],
    "proximity": ["nearness"],
    "prudent": ["wise", "wary"],
    "purchase": ["buy"],
    "pursue": ["follow", "hunt"],
    "rapid": ["fast", "swift", "quick"],
    "receive": ["get", "take"],
    "recent": ["new", "fresh"],
    "recite": ["tell"],
    "recollect": ["recall", "think back"],
    "rectify": ["right", "fix"],
    "reduce": ["cut", "lessen"],
    "reflect": ["mirror", "think"],
    "refuse": ["turn down"],
    "regal": ["kingly"],
    "regret": ["rue", "sorrow"],
    "reject": ["turn down", "cast off"],
    "relinquish": ["give up", "yield"],
    "remain": ["stay", "bide"],
    "remedy": ["heal", "help"],
    "remorse": ["sorrow", "guilt"],
    "remove": ["take away", "lift"],
    "renown": ["fame"],
    "repair": ["mend"],
    "reply": ["answer"],
    "request": ["ask"],
    "require": ["need"],
    "reside": ["live", "dwell"],
    "residence": ["home", "dwelling"],
    "resilient": ["tough", "hardy"],
    "resolve": ["settle"],
    "respond": ["answer"],
    "response": ["answer"],
    "restore": ["give back", "mend"],
    "restrain": ["hold back", "bind"],
    "retain": ["keep", "hold"],
    "retire": ["withdraw", "step back"],
    "retreat": ["fall back"],
    "retrieve": ["fetch", "get back"],
    "reveal": ["show", "bare"],
    "revere": ["look up to"],
    "reverse": ["turn back", "flip"],
    "revive": ["wake", "bring back"],
    "rigorous": ["strict", "stern", "harsh"],
    "robust": ["strong", "hardy", "stout"],
    "rotate": ["spin", "turn"],
    "royal": ["kingly"],
    "rudimentary": ["rough", "early"],
    "rural": ["country"],
    "sacred": ["holy"],
    "sagacious": ["wise", "shrewd"],
    "salient": ["sharp", "standing out"],
    "sanctuary": ["haven", "shelter"],
    "sanguine": ["hopeful", "warm"],
    "satiate": ["fill"],
    "scarcity": ["want", "dearth"],
    "scrutinize": ["look closely"],
    "seclude": ["shut off"],
    "select": ["pick", "choose"],
    "sentiment": ["feeling"],
    "separate": ["split", "part"],
    "serene": ["still", "calm"],
    "severe": ["harsh", "stern", "sharp"],
    "significant": ["meaningful", "weighty"],
    "similar": ["like", "akin"],
    "simultaneous": ["at once"],
    "singular": ["lone", "odd"],
    "sinister": ["dark", "grim"],
    "solitary": ["lone", "alone"],
    "solitude": ["loneliness"],
    "somber": ["dark", "grim", "bleak"],
    "sovereign": ["king", "overlord"],
    "spacious": ["roomy", "wide"],
    "sparse": ["thin", "scarce"],
    "spectacle": ["sight", "show"],
    "splendid": ["bright", "grand"],
    "spontaneous": ["unplanned"],
    "stagnant": ["still", "stale"],
    "statute": ["law"],
    "sterile": ["barren", "bare"],
    "stimulate": ["stir", "spur"],
    "stipulate": ["set down"],
    "strenuous": ["hard", "heavy"],
    "stringent": ["tight", "stern"],
    "subdue": ["overcome", "tame", "quell"],
    "subjugate": ["overcome", "yoke", "tame"],
    "subsequent": ["later", "next", "following"],
    "subside": ["sink", "die down"],
    "substantial": ["heavy", "weighty", "solid"],
    "substitute": ["swap", "stand in"],
    "subterranean": ["underground"],
    "subtle": ["fine", "slight", "thin"],
    "succinct": ["short", "brief"],
    "sufficient": ["enough"],
    "summit": ["top", "peak"],
    "summon": ["call", "send for"],
    "superficial": ["shallow", "skin-deep"],
    "superfluous": ["spare", "unneeded"],
    "superior": ["better", "higher"],
    "supplant": ["take over"],
    "supplement": ["add to"],
    "suppress": ["hold down", "quell"],
    "supreme": ["highest", "utmost"],
    "surmount": ["overcome", "get over"],
    "surpass": ["outdo", "beat"],
    "surplus": ["leftover", "spare"],
    "surrender": ["give up", "yield"],
    "surveillance": ["watch"],
    "suspend": ["hang", "hold off"],
    "sustain": ["hold up", "keep up"],
    "swift": ["fast", "quick"],
    "synchronize": ["match up"],
    "tacit": ["unspoken"],
    "tangible": ["real", "solid"],
    "tedious": ["tiresome", "dull"],
    "temperate": ["mild"],
    "temporary": ["short", "brief"],
    "tenacious": ["tough", "dogged"],
    "terminate": ["end", "stop"],
    "terrestrial": ["earthly"],
    "timid": ["shy"],
    "tolerate": ["bear", "put up with"],
    "torpid": ["sluggish", "dull"],
    "total": ["whole", "full"],
    "tranquil": ["still", "quiet"],
    "transcend": ["rise above"],
    "transfer": ["move", "hand over"],
    "transform": ["reshape", "turn"],
    "transient": ["brief", "fleeting"],
    "transmit": ["send"],
    "transparent": ["clear", "see-through"],
    "transport": ["carry", "haul"],
    "tremendous": ["huge", "great"],
    "trivial": ["small", "slight"],
    "turbulent": ["rough", "wild", "stormy"],
    "ubiquitous": ["everywhere"],
    "ultimate": ["last", "utmost"],
    "unanimous": ["of one mind"],
    "unify": ["bind", "knit"],
    "unique": ["lone", "unmatched"],
    "universal": ["worldwide"],
    "urban": ["town"],
    "utilize": ["use"],
    "vacant": ["empty", "bare"],
    "vacillate": ["waver"],
    "vague": ["dim", "hazy"],
    "valiant": ["bold", "stout"],
    "valid": ["sound"],
    "vanish": ["fade", "go away"],
    "vanquish": ["overcome", "beat", "overthrow"],
    "variable": ["shifting"],
    "vast": ["wide", "great"],
    "vehement": ["fierce", "heated"],
    "velocity": ["speed"],
    "venerable": ["old", "wise"],
    "venerate": ["look up to"],
    "veracious": ["truthful"],
    "verbose": ["wordy"],
    "verify": ["check"],
    "vernacular": ["everyday speech"],
    "versatile": ["handy"],
    "vertical": ["upright"],
    "vestige": ["trace", "mark"],
    "vex": ["irk", "trouble"],
    "viable": ["workable"],
    "vibrant": ["bright", "lively"],
    "vicinity": ["neighborhood"],
    "vicious": ["fierce", "wicked"],
    "victorious": ["winning"],
    "vigilant": ["watchful", "wary"],
    "vigorous": ["strong", "lively", "hale"],
    "vile": ["foul", "wicked"],
    "vindicate": ["clear", "free"],
    "violent": ["fierce", "wild", "rough"],
    "virtuous": ["good", "upright"],
    "viscous": ["thick", "sticky"],
    "visible": ["seen", "open"],
    "vital": ["living", "needed"],
    "vivid": ["bright", "sharp", "lively"],
    "vociferous": ["loud"],
    "void": ["empty", "hollow"],
    "volatile": ["shifting", "flighty"],
    "voluminous": ["bulky", "big"],
    "voluntary": ["free", "willing"],
    "voracious": ["greedy", "hungry"],
    "vulnerable": ["open", "weak"],
    "zealous": ["eager", "keen"],
}

STOP_SYNONYMS = {
    "be", "do", "go", "get", "make", "take", "have", "give", "put", "set",
    "run", "come", "see", "know", "say", "tell", "let", "keep", "hold",
    "bring", "turn", "play", "work", "move", "live", "stand", "fall", "cut",
    "draw", "break", "pass", "pull", "push", "drop", "hit", "pick", "bear",
    "cast", "hang", "lead", "read", "send", "show", "shut", "stay", "throw",
    "way", "man", "day", "time", "year", "thing", "world", "life", "word",
    "head", "hand", "eye", "foot", "back", "side", "end", "top", "out",
    "up", "down", "off", "in", "on", "by", "at", "to", "for", "from",
    "well", "just", "now", "then", "here", "there", "so", "too", "yet",
    "soft", "hard", "fast", "slow", "mean", "fine", "fair", "right", "left",
}


def open_text_auto(path):
    if path.endswith(".gz"):
        return gzip.open(path, "rt", encoding="utf-8")
    return open(path, "r", encoding="utf-8")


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
    # Only Old English ("ang") and Proto-Germanic ("gem") map to Old English;
    # modern/medieval West Germanic sub-codes (gmw-msc Middle Scots, gmw-ecg, etc.)
    # belong in "gm" unless explicitly listed in OE_CODES (gmw-pro).
    if prefix in ("ang", "gem"):
        return "oe"
    if prefix == "gmw":
        return "gm"
    if prefix in ("non", "gmq"):
        return "on"
    if prefix in ("fr", "fro", "frm", "xno", "roa"):
        return "fr"
    if prefix in ("es", "osp", "pt"):
        return "es"
    if prefix in ("it", "vec", "nap", "scn"):
        return "it"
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


def is_calque_or_compare_mention(etymology_text, expansion):
    """Return True if a template's expansion sits inside a calque/comparison
    clause rather than a direct borrowing chain (e.g. Latin subiectus calquing
    Ancient Greek hypokeimenon)."""
    if not etymology_text or not expansion:
        return False
    probe = expansion.strip()
    if len(probe) < 6:
        return False
    idx = etymology_text.find(probe)
    if idx <= 0:
        return False
    before = etymology_text[max(0, idx - 90):idx]
    # Trim trailing open-parens or punctuation before checking the cue.
    before_clean = re.sub(r"[\s(\[\u201c\"',;:]+$", "", before)
    return bool(CALQUE_CONTEXT_RE.search(before_clean))


ANCESTRY_NOISE_TERMS = {"-", "borrowed", "derived", "inherited", "from", "see", "nocap", "1", "0"}


def clean_etym_term(raw_term):
    if not raw_term or not isinstance(raw_term, str):
        return ""
    # Strip nested {{ety}} annotations like "object<ety:inh<la-med:obiectum>>" or "çucrebor."
    t = raw_term.split("<", 1)[0].strip()
    t = re.sub(r"(?:bor|der|inh)\.$", "", t).strip()
    t = re.sub(r"[\t\r\n]+", " ", t)
    if not t or t.lower() in ANCESTRY_NOISE_TERMS or t.startswith("*") or "=" in t or len(t) > 24:
        return ""
    return t


def format_ancestry(chain):
    """Format a concise human-readable etymology chain from verified templates."""
    if not chain:
        return ""
    steps = []
    seen_langs = set()
    for _rel, raw_lang, mapped, term in chain:
        # Skip verbose Proto-West Germanic / Proto-Germanic tails once Old English is recorded.
        if raw_lang in ("gmw-pro", "gem-pro") and "Old English" in seen_langs:
            continue
        label = LANG_DISPLAY.get(raw_lang)
        if not label:
            if mapped == "ot":
                continue
            label = CODE_FALLBACK_DISPLAY.get(mapped)
        if not label or label in seen_langs:
            continue
        seen_langs.add(label)
        clean_term = clean_etym_term(term)
        if clean_term:
            steps.append(f"{label} {clean_term}")
        else:
            steps.append(label)
        if len(steps) >= 3:
            break
    out = " < ".join(steps)
    if len(out) > 76:
        out = out[:75].rstrip()
    return out


def resolve_chain(chain, saw_inh_oe):
    """Turn an ordered ancestry list [(rel, raw_lang, mapped, term), ...] into
    (entry_code, deep_code, ancestry_str)."""
    if saw_inh_oe:
        if any(m == "on" for _, _, m, _ in chain):
            return "on", "on", format_ancestry(chain)
        return "oe", "oe", format_ancestry(chain)
    if not chain:
        return None, None, ""

    # Scots (Middle Scots / Early Scots / Scots) frequently relayed French/Latin
    # loanwords into English (e.g., narrative < Middle Scots < Middle French < Latin).
    # When the chain continues to a non-Germanic source, skip Scots as intermediary.
    effective = chain
    if chain[0][1] in SCOTS_INTERMEDIARY:
        non_gm = [item for item in chain[1:] if item[2] not in ("oe", "on", "gm")]
        if non_gm:
            effective = non_gm

    first_rel, first_src, first_mapped, _ = effective[0]
    deep_mapped = effective[-1][2]
    # Prefer the deepest classical/source stratum among meaningful chain entries.
    for _, _, m, _ in reversed(effective):
        if m in ("gr", "la", "ar", "sa", "ja", "ce", "oe", "on"):
            deep_mapped = m
            break

    ancestry = format_ancestry(chain)

    # Famous Arabic loanwords that passed through Dutch/Italian/French/Latin (coffee, zero, algebra, sugar).
    if first_mapped in ("fr", "la", "it", "es", "gm") and any(m == "ar" for _, _, m, _ in effective):
        return "ar", "ar", ancestry
    # Direct entry stratum controls for Old Norse, Dutch/German, Italian, Spanish, Japanese, Celtic, Sanskrit, Arabic.
    if first_mapped in ("on", "gm", "it", "es", "ja", "ce", "sa", "ar"):
        return first_mapped, deep_mapped, ancestry

    # When entering via French or Latin, true Greek etymons (democracy, philosophy, music, system, therapy) -> gr.
    if first_mapped in ("fr", "la"):
        if any(m == "gr" for _, _, m, _ in effective):
            return "gr", "gr", ancestry
        # Preserve entry stratum (fr vs la) while recording deeper Latin root for fr<la words.
        deep = "la" if (first_mapped == "fr" and any(m == "la" for _, _, m, _ in effective)) else first_mapped
        return first_mapped, deep, ancestry

    return first_mapped, deep_mapped, ancestry


def classify_etymology_tree_text(text):
    """Extract ancestry chain from Wiktionary's expanded {{etymon}} 'Etymology tree' block."""
    if not text or not text.startswith("Etymology tree\n"):
        return None, None, ""
    lines = text.split("\n")[1:]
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
                term = s[len(prefix):].split("(")[0].strip()
                tree_langs.append((prefix.strip(), code, term))
                break
    if not tree_langs:
        return None, None, ""
    rev = list(reversed(tree_langs))
    # Skip Scots intermediary in tree text too.
    if rev[0][0] in ("Middle Scots", "Early Scots", "Scots"):
        non_gm = [x for x in rev[1:] if x[1] not in ("oe", "on", "gm")]
        if non_gm:
            rev = non_gm
    first_name, first_code, _ = rev[0]
    fake_chain = [("tree", name, code, term) for name, code, term in rev]
    ancestry_steps = []
    seen = set()
    for name, _, term in rev:
        if name in seen:
            continue
        seen.add(name)
        t_clean = term.split()[0] if term else ""
        if t_clean and len(t_clean) <= 22 and not t_clean.startswith("*"):
            ancestry_steps.append(f"{name} {t_clean}")
        else:
            ancestry_steps.append(name)
        if len(ancestry_steps) >= 3:
            break
    ancestry = " < ".join(ancestry_steps)[:76]

    if first_code == "oe":
        if any(c == "on" for _, c, _ in rev[1:]):
            return "on", "on", ancestry
        return "oe", "oe", ancestry
    if first_code in ("on", "gm", "it", "es", "ja", "ce", "sa", "ar"):
        return first_code, rev[-1][1], ancestry
    if first_code in ("fr", "la"):
        if any(c == "ar" for _, c, _ in rev):
            return "ar", "ar", ancestry
        if any(c == "gr" for _, c, _ in rev):
            return "gr", "gr", ancestry
        deep = "la" if (first_code == "fr" and any(c == "la" for _, c, _ in rev)) else first_code
        return first_code, deep, ancestry
    return first_code, rev[-1][1], ancestry


def clean_parent_token(val):
    if not val or not isinstance(val, str):
        return None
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

    Returns (entry_code_or_None, deep_code_or_None, ancestry_str, parent_lemmas_list).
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
        expansion = t.get("expansion") or ""

        if name in DIRECT_NAMES:
            if name == "etyl":
                src = args.get("1")
                term = ""
            else:
                if args.get("1") and args.get("1") != "en":
                    continue
                src = args.get("2")
                term = args.get("4") or args.get("3") or ""
            if not src or src in PASS_THROUGH:
                continue
            mapped = map_lang_code(src)
            if not mapped:
                continue
            # Ignore templates appearing inside a calque / loan-translation / comparison note
            # (fixes Latin words like subject/object/conscience that calque Greek terms).
            if name in ("der", "derived", "der-lite", "der-lite/lang", "uder") and is_calque_or_compare_mention(etymology_text, expansion):
                continue
            if name in ("inh", "inherited", "inh-lite") and mapped == "oe":
                saw_inh_oe = True
            chain.append((name, src, mapped, term))

        elif name in ("ety", "etymon"):
            if args.get("1") and args.get("1") != "en":
                continue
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
                    clean = s.split("<", 1)[0]
                    if ":" in clean:
                        src_lang, raw_term = clean.split(":", 1)
                        src_lang = src_lang.strip()
                        mapped = map_lang_code(src_lang)
                        if mapped:
                            if mode == "inh" and mapped == "oe":
                                saw_inh_oe = True
                            chain.append((mode, src_lang, mapped, clean_etym_term(raw_term)))
                elif mode in ("af", "afeq", "clip", "blend", "back-form", "confix", "com", "compound"):
                    p = clean_parent_token(s)
                    if p:
                        parents.append(p)

        elif name in AFFIX_NAMES:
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

    entry_code, deep_code, ancestry = resolve_chain(chain, saw_inh_oe)
    if entry_code:
        return entry_code, deep_code, ancestry, parents

    if not parents:
        te, td, ta = classify_etymology_tree_text(etymology_text)
        if te:
            return te, td, ta, parents

    return None, None, "", parents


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


def clean_gloss(raw, max_len=64):
    if not raw:
        return ""
    s = CLEAN_WHITESPACE_RE.sub(" ", raw.replace("\t", " ")).strip()
    # Strip trailing period and parenthetical examples if long.
    if s.endswith("."):
        s = s[:-1].strip()
    if len(s) > max_len:
        # Prefer cutting at semicolon or clause boundary.
        semi = s.find(";")
        if 12 <= semi <= max_len:
            s = s[:semi].strip()
        else:
            cut = s.rfind(" ", 0, max_len - 1)
            s = (s[:cut] if cut > 16 else s[: max_len - 1]).rstrip(",;:") + "..."
    return s


def load_wordnet(xml_gz_path):
    """Parse Open English WordNet 2026 LMF XML into synsets, glosses, and relations."""
    synset_lemmas = defaultdict(list)
    synset_pos = {}
    synset_gloss = {}
    synset_similar = defaultdict(list)
    synset_hypernyms = defaultdict(list)
    synset_hyponyms = defaultdict(list)
    word_synsets = defaultdict(list)

    with gzip.open(xml_gz_path, "rb") as f:
        for _, elem in ET.iterparse(f, events=("end",)):
            if elem.tag == "LexicalEntry":
                lemma_el = elem.find("Lemma")
                if lemma_el is not None:
                    raw = (lemma_el.get("writtenForm") or "").strip()
                    pos = lemma_el.get("partOfSpeech") or ""
                    norm_pos = "a" if pos == "s" else pos
                    if raw.islower() and ALPHA_RE.match(raw) and len(raw) >= 2 and norm_pos in ("n", "v", "a", "r"):
                        for sense in elem.findall("Sense"):
                            ss = sense.get("synset")
                            if ss:
                                if raw not in synset_lemmas[ss]:
                                    synset_lemmas[ss].append(raw)
                                word_synsets[raw].append((norm_pos, ss))
                elem.clear()
            elif elem.tag == "Synset":
                ss = elem.get("id")
                pos = elem.get("partOfSpeech") or ""
                norm_pos = "a" if pos == "s" else pos
                synset_pos[ss] = norm_pos
                d_el = elem.find("Definition")
                synset_gloss[ss] = clean_gloss(d_el.text if d_el is not None else "")
                for rel in elem.findall("SynsetRelation"):
                    rt = rel.get("relType")
                    tgt = rel.get("target")
                    if not tgt:
                        continue
                    if rt == "similar":
                        synset_similar[ss].append(tgt)
                    elif rt == "hypernym":
                        synset_hypernyms[ss].append(tgt)
                    elif rt == "hyponym":
                        synset_hyponyms[ss].append(tgt)
                elem.clear()

    return (
        synset_lemmas,
        synset_pos,
        synset_gloss,
        synset_similar,
        synset_hypernyms,
        synset_hyponyms,
        word_synsets,
    )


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


def extract_inflections(pos_short, forms):
    """Extract clean single-word inflections for verb/noun/adj from Kaikki `forms`."""
    if not forms:
        return {}
    out = {}
    for item in forms:
        form = (item.get("form") or "").strip().lower()
        tags = set(item.get("tags") or ())
        if not form or not ALPHA_RE.match(form) or len(form) > 28:
            continue
        if tags & EXCLUDED_FORM_TAGS:
            continue
        if pos_short == "v":
            if "third-person" in tags and "singular" in tags and "present" in tags and "pres3" not in out:
                out["pres3"] = form
            elif "participle" in tags and "present" in tags and "gerund" not in out:
                out["gerund"] = form
            elif "participle" in tags and "past" in tags and "part" not in out:
                out["part"] = form
            elif "past" in tags and "participle" not in tags and "past" not in out:
                out["past"] = form
        elif pos_short == "n":
            if "plural" in tags and "plural" not in out:
                out["plural"] = form
        elif pos_short == "a":
            if "comparative" in tags and "comp" not in out:
                out["comp"] = form
            elif "superlative" in tags and "sup" not in out:
                out["sup"] = form
    return out


def has_bad_tag(tags):
    if not tags:
        return False
    for t in tags:
        if t and t.lower() in EXCLUDED_SYN_TAGS:
            return True
    return False


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kaikki_jsonl", help="Path to kaikki-English.jsonl or .jsonl.gz")
    parser.add_argument("wordnet_xml_gz", help="Path to english-wordnet-2026.xml.gz")
    args = parser.parse_args()

    unigrams, dic_words = load_target_vocab()
    living_vocab = set(unigrams.keys()) | dic_words
    print(f"Loaded {len(unigrams):,} unigrams and {len(dic_words):,} dictionary stems", flush=True)

    best_direct = {}      # word -> (prio, entry_code, deep_code, ancestry)
    tree_fallback = {}    # word -> (prio, entry_code, deep_code, ancestry)
    parents_map = defaultdict(list)
    form_of_map = defaultdict(list)
    primary_pos = {}
    infl_verbs = {}       # lemma -> dict(past, part, pres3, gerund)
    infl_nouns = {}       # lemma -> plural
    infl_adjs = {}        # lemma -> (comp, sup)

    # Track Wiktionary slang/informal/obsolete-only words per POS so we never
    # recommend slang/informal words like noun 'licking' for 'defeat'.
    wikt_clean_pos = set()        # (word, pos_short) that has >=1 non-bad sense
    wikt_seen_pos = set()         # (word, pos_short) that has >=1 sense total
    # Wiktionary sense-level & top-level synonyms: (word, pos_short) -> list of (gloss, [syns])
    wikt_senses = defaultdict(list)
    seen_entries = 0

    with open_text_auto(args.kaikki_jsonl) as f:
        for line in f:
            seen_entries += 1
            if seen_entries % 300000 == 0:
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
            pos_short = WIKT_POS_TO_SHORT.get(pos)

            if not is_name and etym_rank == 0 and word not in primary_pos and pos_short:
                primary_pos[word] = pos_short

            # Collect inflections for non-proper-noun living vocabulary words.
            if not is_name and pos_short and word in living_vocab:
                infl = extract_inflections(pos_short, d.get("forms"))
                if pos_short == "v" and infl:
                    cur = infl_verbs.setdefault(word, {})
                    for k, v in infl.items():
                        cur.setdefault(k, v)
                elif pos_short == "n" and "plural" in infl and word not in infl_nouns:
                    infl_nouns[word] = infl["plural"]
                elif pos_short == "a" and ("comp" in infl or "sup" in infl) and word not in infl_adjs:
                    infl_adjs[word] = (infl.get("comp", ""), infl.get("sup", ""))

            # Collect form_of / alt_of, sense cleanliness, and Wiktionary synonyms.
            senses_list = d.get("senses") or []
            entry_top_syns = []
            if not is_name and pos_short and word in living_vocab:
                for syn in d.get("synonyms") or []:
                    sw = (syn.get("word") or "").strip().lower()
                    if sw != word and ALPHA_RE.match(sw) and sw in living_vocab and not has_bad_tag(syn.get("tags")):
                        if sw not in entry_top_syns:
                            entry_top_syns.append(sw)

            for sense in senses_list:
                s_tags = sense.get("tags") or []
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

                if not is_name and pos_short and word in living_vocab:
                    if not (sense.get("form_of") or sense.get("alt_of")):
                        wikt_seen_pos.add((word, pos_short))
                        if not has_bad_tag(s_tags):
                            wikt_clean_pos.add((word, pos_short))
                    if not has_bad_tag(s_tags):
                        s_syns = []
                        for syn in sense.get("synonyms") or []:
                            sw = (syn.get("word") or "").strip().lower()
                            if sw != word and ALPHA_RE.match(sw) and sw in living_vocab and not has_bad_tag(syn.get("tags")):
                                if sw not in s_syns:
                                    s_syns.append(sw)
                        if s_syns:
                            glosses = sense.get("glosses") or []
                            g_text = clean_gloss(glosses[0] if glosses else "")
                            wikt_senses[(word, pos_short)].append((g_text, s_syns))

            if entry_top_syns and not is_name and pos_short:
                # Attach top-level Wiktionary synonyms to the first gloss or general sense.
                first_gloss = ""
                for sense in senses_list:
                    if not has_bad_tag(sense.get("tags") or []) and sense.get("glosses"):
                        first_gloss = clean_gloss(sense["glosses"][0])
                        break
                wikt_senses[(word, pos_short)].append((first_gloss, entry_top_syns))

            tmpls = d.get("etymology_templates")
            etext = d.get("etymology_text") or ""
            if not tmpls and not etext.startswith("Etymology tree\n"):
                continue
            entry_code, deep_code, ancestry, parents = classify_templates(tmpls, etext)
            if entry_code:
                prev = best_direct.get(word)
                if prev is None or prio < prev[0]:
                    best_direct[word] = (prio, entry_code, deep_code, ancestry)
            elif etext.startswith("Etymology tree\n"):
                te, td, ta = classify_etymology_tree_text(etext)
                if te:
                    prev_t = tree_fallback.get(word)
                    if prev_t is None or prio < prev_t[0]:
                        tree_fallback[word] = (prio, te, td, ta)
            if parents and etym_rank <= 1:
                for p in parents:
                    if p not in parents_map[word]:
                        parents_map[word].append(p)

    print(
        f"Scanned {seen_entries:,} entries: {len(best_direct):,} direct origins, "
        f"{len(parents_map):,} derivations, {len(form_of_map):,} inflections, "
        f"{len(infl_verbs):,} verbs, {len(infl_nouns):,} nouns, {len(infl_adjs):,} graded adjs",
        flush=True,
    )

    origins = {w: info[1] for w, info in best_direct.items()}
    deep_origins = {w: info[2] for w, info in best_direct.items()}
    ancestry_map = {w: info[3] for w, info in best_direct.items() if info[3]}

    def propagate_pass(rounds):
        total_added = 0
        for rnd in range(rounds):
            added = 0
            for w, bases in form_of_map.items():
                if w in origins:
                    continue
                for b in bases:
                    if b in origins:
                        origins[w] = origins[b]
                        deep_origins[w] = deep_origins.get(b, origins[b])
                        if b in ancestry_map:
                            ancestry_map[w] = ancestry_map[b]
                        added += 1
                        break
            for w, plist in parents_map.items():
                if w in origins:
                    continue
                resolved = choose_best_parent(w, plist, origins)
                if resolved:
                    origins[w] = resolved
                    # Inherit deep origin from matching parent when available.
                    parent_match = next((p for p in plist if origins.get(p) == resolved), None)
                    deep_origins[w] = deep_origins.get(parent_match, resolved) if parent_match else resolved
                    if parent_match and parent_match in ancestry_map and w not in ancestry_map:
                        ancestry_map[w] = ancestry_map[parent_match]
                    added += 1
            total_added += added
            if added == 0:
                break
        return total_added

    prop1 = propagate_pass(6)
    print(f"  derivation/inflection propagation: +{prop1:,} words (total {len(origins):,})", flush=True)

    cycle_added = 0
    for w, (_, te, td, ta) in tree_fallback.items():
        if w not in origins:
            origins[w] = te
            deep_origins[w] = td
            if ta:
                ancestry_map[w] = ta
            cycle_added += 1
    if cycle_added:
        cycle_added += propagate_pass(3)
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
    print(
        f"Coverage: top-2k = {sum(1 for w in top2k if w in origins)/len(top2k)*100:.1f}%, "
        f"top-10k = {sum(1 for w in top10k if w in origins)/len(top10k)*100:.1f}%, "
        f"top-30k = {sum(1 for w in unigrams if w in origins)/len(unigrams)*100:.1f}%, "
        f"kept total = {len(keep_words):,}",
        flush=True,
    )

    print("Parsing Open English WordNet 2026...", flush=True)
    (
        synset_lemmas,
        synset_pos,
        synset_gloss,
        synset_similar,
        synset_hypernyms,
        synset_hyponyms,
        word_synsets,
    ) = load_wordnet(args.wordnet_xml_gz)

    def is_clean_for_pos(w, pos_short):
        if w not in living_vocab:
            return False
        if (w, pos_short) in wikt_seen_pos and (w, pos_short) not in wikt_clean_pos:
            return False
        return True

    def word_rank(w):
        return unigrams.get(w, 99999)

    GERMANIC_LIVING = {"oe", "on"}
    NON_GERMANIC = {"fr", "la", "gr", "it", "es", "ar", "ja", "ce", "sa", "ot"}

    # ---------- 1. Build clean [anglo] equivalents for en-origins.txt ----------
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
        ppos = primary_pos.get(w)
        cand_scores = defaultdict(float)

        ss_entries = word_synsets.get(w) or []
        if ppos:
            matching = [(pos, ss) for pos, ss in ss_entries if pos == ppos]
            ss_list = matching if matching else ss_entries
        else:
            ss_list = ss_entries

        for ss_idx, (pos_s, ss) in enumerate(ss_list[:2]):
            lemmas = [lm for lm in synset_lemmas[ss] if is_clean_for_pos(lm, pos_s)]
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

        # Also check Wiktionary sense-specific synonyms for primary POS.
        if ppos:
            for _g, s_syns in wikt_senses.get((w, ppos), [])[:3]:
                for lem in s_syns:
                    if lem == w or lem in STOP_SYNONYMS:
                        continue
                    if origins.get(lem) not in GERMANIC_LIVING:
                        continue
                    lem_rank = unigrams.get(lem)
                    if lem_rank is None or lem_rank > 10000:
                        continue
                    if lem.startswith(w[:4]) or w.startswith(lem[:4]) or edit_dist_le1(w, lem):
                        continue
                    if not is_clean_for_pos(lem, ppos):
                        continue
                    sc = 2.0 * (1.25 if lem_rank < 3000 else 1.0)
                    cand_scores[lem] += sc

        if cand_scores:
            ranked_alts = sorted(cand_scores.items(), key=lambda kv: (-kv[1], word_rank(kv[0])))
            top_alts = [lem for lem, sc in ranked_alts[:3] if sc >= 1.6]
            if top_alts:
                anglo_map[w] = top_alts

    print(f"Built Anglo-Saxon/Germanic equivalents for {len(anglo_map):,} non-Germanic words", flush=True)

    # ---------- 2. Write vendor/etymology/en-origins.txt ----------
    by_code = defaultdict(list)
    for w in sorted(keep_words):
        by_code[origins[w]].append(w)

    order = ["oe", "on", "gm", "fr", "la", "gr", "it", "es", "ar", "ja", "ce", "sa", "ot"]
    orig_lines = [
        "# McPhee English word origins and living Germanic equivalents",
        "# Sources: English Wiktionary via kaikki.org/wiktextract (CC BY-SA 4.0 / GFDL);",
        "#          Open English WordNet 2026 (CC BY 4.0).",
        "[origins]",
    ]
    for code in order:
        words = by_code.get(code, [])
        if words:
            orig_lines.append(f"{code} " + " ".join(words))
    orig_lines.append("[anglo]")
    for w in sorted(anglo_map.keys()):
        orig_lines.append(f"{w}=" + ",".join(anglo_map[w]))

    os.makedirs(os.path.dirname(ORIGINS_OUT_PATH), exist_ok=True)
    with open(ORIGINS_OUT_PATH, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(orig_lines) + "\n")

    print(f"Wrote {ORIGINS_OUT_PATH} ({os.path.getsize(ORIGINS_OUT_PATH):,} bytes)", flush=True)

    # ---------- 3. Build lazy-loaded bidirectional vendor/etymology/en-thesaurus.txt ----------
    # Keep living English synonyms present in unigrams (top 30k) OR dictionary stems with known origins.
    def keep_syn_word(w, pos_short):
        if w not in origins:
            return False
        if not is_clean_for_pos(w, pos_short):
            return False
        # Require word to be in top 30k unigrams OR in en_US_2026.dic so archaic/obscure jargon stays out.
        return w in unigrams or w in dic_words

    sym_senses = []  # list of (pos, gloss, [members])
    sym_members_by_head = defaultdict(set)  # (word, pos) -> set of symmetric synonyms already covered
    seen_sym_key = set()
    used_lemmas = set()

    # 3a. Symmetric Open English WordNet 2026 synsets (2+ clean living members).
    for ss, raw_members in synset_lemmas.items():
        pos_s = synset_pos.get(ss, "")
        if pos_s not in ("n", "v", "a", "r"):
            continue
        members = [w for w in raw_members if keep_syn_word(w, pos_s)]
        # Deduplicate while preserving order, then sort by frequency rank so top words come first.
        members = sorted(set(members), key=lambda w: (word_rank(w), w))
        if len(members) < 2:
            continue
        # Only keep synsets where at least one member is in top 30k unigrams.
        if not any(w in unigrams for w in members):
            continue
        if len(members) > 16:
            members = members[:16]
        key = (pos_s, tuple(members))
        if key in seen_sym_key:
            continue
        seen_sym_key.add(key)
        gloss = synset_gloss.get(ss, "")
        sym_senses.append((pos_s, gloss, members))
        used_lemmas.update(members)
        for m in members:
            sym_members_by_head[(m, pos_s)].update(members)

    # 3b. Directed sense expansions:
    #     - Wiktionary sense-specific synonyms (retains richness like conquer -> overrun, defeat -> vanquish/overcome/beat)
    #     - OEWN adjective `similar` links (connects happy -> glad/blissful/fortunate, big -> large/great/sizable)
    #     - OEWN 1-hop verb/noun hypernym/troponym bridges ONLY for headwords whose direct synsets are small or
    #       monocultural (e.g., conquer -> overcome, defeat, overthrow, subjugate, vanquish, dominate, invade, occupy)
    #     - Curated plain-English bridges where not already covered
    dir_senses = []  # list of (head, pos, gloss, [alts])
    seen_dir_by_head = defaultdict(list)  # (head, pos) -> list of set(alts)

    def add_directed(head, pos_s, gloss, alts):
        clean_alts = []
        for a in alts:
            if a == head or not keep_syn_word(a, pos_s):
                continue
            if a not in clean_alts:
                clean_alts.append(a)
        clean_alts.sort(key=lambda w: (word_rank(w), w))
        if not clean_alts:
            return
        if len(clean_alts) > 14:
            clean_alts = clean_alts[:14]
        alt_set = set(clean_alts)
        # Skip if every candidate is already covered by symmetric synsets for (head, pos).
        if alt_set.issubset(sym_members_by_head.get((head, pos_s), set())):
            return
        # Skip if completely subsumed by an existing directed row for (head, pos).
        for prev in seen_dir_by_head[(head, pos_s)]:
            if alt_set.issubset(prev):
                return
        seen_dir_by_head[(head, pos_s)].append(alt_set)
        dir_senses.append((head, pos_s, gloss, clean_alts))
        used_lemmas.add(head)
        used_lemmas.update(clean_alts)

    # Wiktionary synonyms for all top-30k living headwords.
    for (head, pos_s), sense_items in sorted(wikt_senses.items()):
        if head not in unigrams or head not in origins:
            continue
        for g_text, s_syns in sense_items:
            add_directed(head, pos_s, g_text, s_syns)

    # OEWN adjective `similar` and verb/noun 1-hop bridges for top-20k headwords.
    for head, rank in sorted(unigrams.items(), key=lambda kv: kv[1]):
        if rank > 20000 or head not in origins:
            continue
        for pos_s, ss in word_synsets.get(head, [])[:4]:
            direct_members = [w for w in synset_lemmas[ss] if w != head and keep_syn_word(w, pos_s)]
            gloss = synset_gloss.get(ss, "")
            if pos_s == "a":
                sim_words = []
                for tgt in synset_similar.get(ss, [])[:6]:
                    for w in synset_lemmas.get(tgt, [])[:3]:
                        if w != head and w in unigrams and keep_syn_word(w, "a") and w not in direct_members:
                            sim_words.append(w)
                if sim_words:
                    add_directed(head, "a", gloss, direct_members + sim_words)
            elif pos_s == "v":
                # Check immediate hypernyms & tight hyponyms (troponyms) when direct synset lacks
                # cross-origin breadth (e.g. conquer's synsets lack Germanic counterparts).
                has_germ = any(origins.get(w) in ("oe", "on", "gm") for w in direct_members)
                has_rom = any(origins.get(w) in ("fr", "la", "gr") for w in direct_members)
                if len(direct_members) < 4 or not (has_germ and has_rom):
                    bridge = list(direct_members)
                    for tgt in synset_hypernyms.get(ss, [])[:2]:
                        for w in synset_lemmas.get(tgt, [])[:4]:
                            if w != head and w not in STOP_SYNONYMS and word_rank(w) <= 12000 and keep_syn_word(w, "v"):
                                bridge.append(w)
                    for tgt in synset_hyponyms.get(ss, [])[:6]:
                        t_lems = synset_lemmas.get(tgt, [])
                        if len(t_lems) <= 4:
                            for w in t_lems[:3]:
                                if w != head and w not in STOP_SYNONYMS and word_rank(w) <= 12000 and keep_syn_word(w, "v"):
                                    bridge.append(w)
                    # Only emit bridge if it actually adds new candidates beyond direct_members.
                    if len(set(bridge) - set(direct_members)) >= 1:
                        add_directed(head, "v", gloss, bridge)
            elif pos_s == "n":
                # For single-word noun synsets (like liberty or democracy), include close 1-hop hypernym/hyponym
                # siblings when very tight (<=3 lemmas) and common.
                if len(direct_members) == 0:
                    bridge = []
                    for tgt in synset_hypernyms.get(ss, [])[:1]:
                        for w in synset_lemmas.get(tgt, [])[:3]:
                            if w != head and w not in STOP_SYNONYMS and word_rank(w) <= 8000 and keep_syn_word(w, "n"):
                                bridge.append(w)
                    if bridge:
                        add_directed(head, "n", gloss, bridge)

    # Ensure curated Anglo-Saxon pairs appear in directed thesaurus entries too.
    for head, alts in CURATED_ANGLO.items():
        if head not in origins:
            continue
        ppos = primary_pos.get(head, "v")
        single_alts = [a for a in alts if " " not in a and a in origins]
        if single_alts:
            add_directed(head, ppos, "plain-English Germanic alternative", single_alts)

    # Also include top 15k words in [roots] so inspecting any common word shows its ancestry
    # even if it has no synonym cluster.
    for w, r in unigrams.items():
        if r < 15000 and w in origins:
            used_lemmas.add(w)

    # Build [roots], [infl], and [senses] lines.
    thes_lines = [
        "# McPhee bidirectional etymology-grouped thesaurus and inflection table",
        "# Sources: English Wiktionary via kaikki.org/wiktextract (CC BY-SA 4.0 / GFDL);",
        "#          Open English WordNet 2026 (CC BY 4.0).",
        "[roots]",
    ]
    for w in sorted(used_lemmas):
        ec = origins.get(w)
        if not ec:
            continue
        dc = deep_origins.get(w, ec)
        anc = ancestry_map.get(w, "")
        thes_lines.append(f"{w}\t{ec}\t{dc}\t{anc}")

    thes_lines.append("[infl]")
    verb_count = 0
    for w in sorted(used_lemmas):
        iv = infl_verbs.get(w)
        if iv:
            past = iv.get("past", "")
            part = iv.get("part", "")
            pres3 = iv.get("pres3", "")
            gerund = iv.get("gerund", "")
            if past or part or pres3 or gerund:
                thes_lines.append(f"v\t{w}\t{past}\t{part}\t{pres3}\t{gerund}")
                verb_count += 1
    noun_count = 0
    for w in sorted(used_lemmas):
        pl = infl_nouns.get(w)
        if pl and pl != w:
            thes_lines.append(f"n\t{w}\t{pl}")
            noun_count += 1
    adj_count = 0
    for w in sorted(used_lemmas):
        ia = infl_adjs.get(w)
        if ia and (ia[0] or ia[1]):
            thes_lines.append(f"a\t{w}\t{ia[0]}\t{ia[1]}")
            adj_count += 1

    thes_lines.append("[senses]")
    for pos_s, gloss, members in sym_senses:
        thes_lines.append(f"S\t{pos_s}\t{gloss}\t" + ",".join(members))
    for head, pos_s, gloss, alts in dir_senses:
        thes_lines.append(f"D\t{head}\t{pos_s}\t{gloss}\t" + ",".join(alts))

    with open(THESAURUS_OUT_PATH, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(thes_lines) + "\n")

    thes_size = os.path.getsize(THESAURUS_OUT_PATH)
    print(
        f"Wrote {THESAURUS_OUT_PATH} ({thes_size:,} bytes): "
        f"{len(used_lemmas):,} roots, {verb_count:,} verb/{noun_count:,} noun/{adj_count:,} adj infls, "
        f"{len(sym_senses):,} symmetric + {len(dir_senses):,} directed senses",
        flush=True,
    )

    for code in order:
        print(f"  {code}: {len(by_code.get(code, [])):,}")

    audit = [
        "house", "begin", "walk", "walked", "went", "children", "better", "freedom",
        "kingdom", "understand", "church", "water", "heart", "world", "speak", "town", "until", "however",
        "sky", "window", "they", "take", "give", "get", "law", "skill", "happy", "want",
        "landscape", "sketch", "yacht", "cookie", "kindergarten",
        "beef", "royal", "people", "government", "commence", "justice", "beauty", "beautiful",
        "conquer", "defeat", "narrative", "subject", "subjected", "object", "conscience", "story",
        "interrogate", "comprehend", "utilize", "demonstrate", "significant", "status", "focus", "video",
        "democracy", "philosophy", "music", "history", "system", "method", "problem", "idea", "energy", "therapy", "photo",
        "algebra", "algorithm", "coffee", "sugar", "zero",
        "piano", "opera", "volcano", "canyon", "hurricane", "tsunami", "origami", "whiskey", "slogan", "jungle", "karma",
    ]
    print("\nGold-standard audit:")
    for w in audit:
        o = origins.get(w, "?")
        d = deep_origins.get(w, "?")
        anc = ancestry_map.get(w, "")
        a = ", ".join(anglo_map.get(w, []))
        extra = f" | anglo: {a}" if a else ""
        anc_s = f" | {anc}" if anc else ""
        print(f"  {w:15s} {o:3s} (deep {d:3s}){extra}{anc_s}")


if __name__ == "__main__":
    main()
