#!/usr/bin/env python3
"""The words of the keyboard: packs tools/words/*.txt into apps/lib/violet/words/words.bin (docs/keyboard-words.md).

    python3 tools/build_words.py            writes words.bin
    python3 tools/build_words.py --check    says whether words.bin is what the lists make
    python3 tools/build_words.py --list de  prints every German form with its frequency (en: English)

The lists hold stems with how they are inflected; every form is made here, by rule. What the file looks like: `pack`.
"""
import math
import re
import struct
import sys
import unicodedata
from pathlib import Path

HOME = Path(__file__).resolve().parent / "words"
# (the lists stay here: what is built needs only the packed file, and the Mac carries the source of all that)
TO = Path(__file__).resolve().parent.parent / "apps/lib/violet/words/words.bin"
# how often a word of a band is written, in a million; the first words of a line with an order of its own more often than the last
BAND = {1: 14000.0, 2: 2600.0, 3: 620.0, 4: 130.0, 5: 26.0, 6: 6.0, 7: 2.0}
NONE = 255
CLASSES = ["other", "noun_m", "noun_f", "noun_n", "noun_pl", "adj", "adj_e", "adj_en", "adj_er", "adj_es", "adj_em", "v_inf", "v_ich", "v_du", "v_er",
           "v_part", "v_past", "v_zu", "name", "adv"]
CLASS = {name: i for i, name in enumerate(CLASSES)}


def lines(name):
    band = 5
    for raw in (HOME / name).read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("@"):
            band = int(line[1:])
            continue
        yield band, line


def umlaut(word):
    for i in range(len(word) - 1, -1, -1):
        c = word[i]
        if c in "aouAOU":
            if c == "u" and i and word[i - 1] in "aA":
                i -= 1
                c = word[i]
            to = {"a": "ä", "o": "ö", "u": "ü", "A": "Ä", "O": "Ö", "U": "Ü"}[c]
            if c == "a" and i and word[i - 1] == "a":  # Saal, Säle
                return word[:i - 1] + to + word[i + 1:]
            return word[:i] + to + word[i + 1:]
    return word


class Words(dict):
    """surface -> [frequency, class]"""

    def put(self, word, freq, cls="other"):
        if not word or freq <= 0:
            return
        was = self.get(word)
        if was is None:
            self[word] = [freq, cls]
        else:
            if freq > was[0] or was[1] == "other":
                was[1] = cls if cls != "other" else was[1]
            was[0] = max(was[0], freq) + min(was[0], freq) * 0.5


# ---------------------------------------------------------------- German verbs

SEPARABLE = "ab an auf aus bei durch ein fest fort her hin los mit nach um vor weg zu zurück zusammen wahr weiter".split()
UNSTRESSED = ("be", "ge", "er", "ver", "zer", "ent", "emp", "miss", "über", "unter", "wider", "hinter", "voll", "um", "wieder", "offen")
STRESSED = set("betteln beugen beben bellen beten erben ernten geizen gären ehren bersten umrühren gerben bessern".split())
WEAK_ALL_THE_SAME = set("beantragen beauftragen bereiten begleiten veranlassen verbreiten bewegen verheiraten vereinen übernachten überfordern gewöhnen erlauben beleidigen "
                        "beschaffen verschaffen beheben".split()) - {"beheben"}
APART_IN_V = {"abstauben": "ab", "anfeuern": "an", "anprobieren": "an", "aufmuntern": "auf", "ausbeuten": "aus", "einschüchtern": "ein", "nachahmen": "nach", "zusichern": "zu", "umrühren": "um",
              "wahrnehmen": "wahr", "einloggen": "ein"}
FORMS = {"inf": .24, "ich": .13, "du": .06, "er": .20, "ihr": .015, "past": .08, "pasts": .03, "past2": .004, "part": .20, "imp": .025, "konj": .006, "zu": .03}
CLS = {"inf": "v_inf", "ich": "v_ich", "du": "v_du", "er": "v_er", "ihr": "v_er", "past": "v_past", "pasts": "v_past", "past2": "v_past", "part": "v_part", "imp": "v_ich", "konj": "v_past", "zu": "v_zu"}


def takes_e(stem):
    return bool(re.search(r"[dt]$|[^lrmnhaeiouäöüy][mn]$", stem)) and not re.search(r"(ck|[aeiouäöü])n$", stem) or stem.endswith(("chn", "ckn", "ffn", "gn", "dn", "tm"))


def bare_part(part):
    return part[2:] if part.startswith("ge") else part


def weak(inf):
    """Every form: (kind, form)."""
    if inf == "knien":
        return [("inf", inf), ("ich", "knie"), ("du", "kniest"), ("er", "kniet"), ("past", "kniete"), ("pasts", "knieten"), ("part", "gekniet")]
    if inf.endswith(("eln", "ern")):
        stem = inf[:-1]
        ich = [stem[:-2] + stem[-1] + "e"] if inf.endswith("eln") else [stem + "e"]
        if inf.endswith("eln"):
            ich.append(stem + "e")
        t, st, te = stem + "t", stem + "st", stem + "te"
        imp = ich[0]
    else:
        stem = inf[:-2] if inf.endswith("en") else inf[:-1]
        e = "e" if takes_e(stem) else ""
        ich = [stem + "e"]
        t, te = stem + e + "t", stem + e + "te"
        st = stem + "t" if stem[-1] in "sßzx" else stem + e + "st"
        imp = stem if not e else stem + "e"
    plain = inf in STRESSED or not (inf.endswith("ieren") and len(inf) > 7 or inf.startswith(UNSTRESSED) and len(inf) > 5 or inf in ("interviewen", "prophezeien", "umarmen"))
    part = ("ge" if plain else "") + t
    out = [("inf", inf)] + [("ich", i) for i in ich] + [("du", st), ("er", t), ("past", te), ("pasts", te + "n"), ("past2", te + "st"), ("past2", te + "t"), ("part", part), ("imp", imp)]
    return out


def strong(inf, er, past, part, konj=None):
    stem = inf[:-2] if inf.endswith("en") else inf[:-1]
    e = "e" if takes_e(stem) else ""
    if stem.endswith("t") and not er.endswith("et"):
        du = er + "st"
    elif er.endswith("t") and er[-2] in "sßzx":
        du = er
    elif er.endswith("t"):
        du = er[:-1] + "st"
    elif er == "wird":
        du = "wirst"
    else:
        du = er + "st"
    ihr = inf[:-2] + e + "t" if inf.endswith("en") else stem + "t"
    out = [("inf", inf), ("ich", stem + "e"), ("du", du), ("er", er)]
    if ihr != er:
        out.append(("ihr", ihr))
    out.append(("past", past))
    if past.endswith("e"):
        out += [("pasts", past + "n"), ("past2", past + "st")]
    else:
        out += [("pasts", past + "en"), ("past2", past + ("est" if past[-1] in "sßzdt" else "st"))]
    out.append(("part", part))
    vowels = lambda w: re.sub(r"[^aeiouäöü]", "", w)
    changes = "i" in vowels(er)[:1] and vowels(inf)[:1] == "e"
    if changes:
        imp = er[:-1] if er.endswith("t") and not er.endswith("tt") else er
        out.append(("imp", imp))
    elif not e:
        out.append(("imp", stem))
    if konj:
        out += [("konj", konj), ("konj", konj + "n"), ("konj", konj + "st")]
    return out


def german_verbs(w):
    kind = None
    base, plain, later = {}, [], []
    for band, line in lines("de-verbs.txt"):
        if line in ("v", "st", "sp"):
            kind = line
        elif kind == "st":
            for item in line.split("/"):
                parts = item.split()
                if parts:
                    base[parts[0]] = strong(*parts)
                    plain.append((band, parts[0], base[parts[0]]))
        elif kind == "v":
            for inf in dict.fromkeys(line.split()):
                plain.append((band, inf, None))
        else:
            for item in line.split("/"):
                if ":" in item:
                    inf, how = item.split(":")
                    later += [(band, inf.strip(), h) for h in how.split()]
    base["haben"] = strong("haben", "hat", "hatte", "gehabt", "hätte")
    base["werden"] = strong("werden", "wird", "wurde", "geworden", "würde")
    both = {"schaffen", "hängen", "saugen"}
    hand = {"mögen", "übrigen", "werden", "haben"}

    def put(freq, forms, factor=1.0):
        for how, form in forms:
            # (nobody writes "ihr träumtet" to anybody; and what is rare stays out: the file has room for so many)
            if how == "past2" and (freq < 200 or form.endswith("t") and not form.endswith("st")) or how == "konj" and freq < 200 and form.endswith("st") or how == "imp" and form.endswith("ier"):
                continue
            w.put(form, freq * FORMS[how] * factor, CLS[how])

    def with_prefix(prefix, forms, apart):
        out = []
        for how, form in forms:
            if how == "part":
                out.append((how, prefix + (form if apart else bare_part(form))))
            elif how == "imp":
                if not apart:
                    out.append((how, prefix + form))
            else:
                out.append((how, prefix + form))
        if apart:
            out.append(("zu", prefix + "zu" + forms[0][1]))
        return out

    def going(inf, freq, factor=1.0):
        """fließend, fließende: of frequent verbs, for the others it is a chance"""
        if freq > 30:
            for end, share, cls in (("", .008, "adj"), ("e", .008, "adj_e"), ("en", .008, "adj_en"), ("er", .003, "adj_er"), ("es", .003, "adj_es")):
                w.put(inf + "d" + end, freq * share * factor, cls)

    seen = set()
    weak_base = {}
    for band, inf, forms in plain:
        if inf in hand:
            continue
        if forms is None:
            if inf in base and inf not in both:
                continue
            if inf in APART_IN_V:
                p = APART_IN_V[inf]
                rest = inf[len(p):]
                forms = with_prefix(p, base.get(rest) or weak(rest), True)
            else:
                cut = next((p for p in UNSTRESSED if inf.startswith(p) and inf[len(p):] in base), None)
                if cut and inf not in WEAK_ALL_THE_SAME and inf not in ("beten",):
                    forms = with_prefix(cut, base[inf[len(cut):]], False)
                elif inf == "missverstehen":
                    forms = with_prefix("miss", with_prefix("ver", base["stehen"], False), False)
                else:
                    forms = weak(inf)
                    weak_base[inf] = forms
        if (inf, forms is None) in seen:
            continue
        seen.add(inf)
        put(BAND[band] * 2.2, forms)
        going(forms[0][1], BAND[band] * 2.2)
    for band, inf, how in later:
        apart, prefix = how.endswith("+"), how[:-1]
        forms = base.get(inf) or weak_base.get(inf) or weak(inf)
        freq = BAND[band] * (1.5 if apart else 1.8)
        if prefix + inf in seen:
            continue
        seen.add(prefix + inf)
        made = with_prefix(prefix, forms, apart)
        if not apart:
            made = [(h, f) for h, f in made]
        put(freq, made, 0.8 if apart else 1.0)


# ---------------------------------------------------------------- German nouns

def ends_of(word, how, gender):
    """(plural, genitives, accusative of the weak ones)"""
    # (what cannot be right: -n goes on -e, -el, -er only; -e goes on none of these)
    if how == "n" and not word.endswith(("e", "el", "er")):
        how = "en"
    if how == "en" and word.endswith("e"):
        how = "n"
    if how == "e" and re.search(r"([^aeiouäöü]e[lrn]|[^e]e)$", word) and len(re.findall(r"[aeiouäöüy]+", word.lower())) > 1:
        how = "-"
    if how == "weak":
        weak_form = word + ("n" if word.endswith(("e", "ar")) and word != "Bar" else "en")
        gen = [weak_form + "s"] if word in ("Name", "Gedanke", "Glaube", "Wille", "Buchstabe", "Funke", "Friede") else []
        return weak_form, gen
    plural = {"e": lambda: word + ("se" if word.endswith("nis") else "e"), '"e': lambda: umlaut(word) + "e", "er": lambda: word + "er", '"er': lambda: umlaut(word) + "er", "n": lambda: word + "n",
              "en": lambda: word + ("se" if word.endswith("nis") else "en"), "ens": lambda: word + "en", "s": lambda: word + "s", "-": lambda: word, '"': lambda: umlaut(word), "0": lambda: None, "nen": lambda: word + "nen"}[how]()
    gen = []
    if gender in "rs":
        if word.endswith("nis"):
            gen = [word + "ses"]
        elif how == "ens":
            gen = [word + "ens"]
        elif how == "s" or word.endswith("ee"):
            gen = [word + "s"]
        elif word[-1] in "sßzx":
            gen = [word + "es"] if not word.endswith("us") else []
        elif len(re.findall(r"[aeiouäöüy]+", word.lower())) == 1 or word.endswith(("tag", "jahr", "buch", "haus", "kind", "bild", "geld", "land", "mann")):
            gen = [word + "es", word + "s"]
        else:
            gen = [word + "s"]
    return plural, gen


def german_nouns(w):
    cls = {"r": "noun_m", "e": "noun_f", "s": "noun_n"}
    for name in ("de-nouns.txt", "de-nouns2.txt"):
        for band, line in lines(name):
            head, *words = line.split()
            freq = BAND[band] * 0.9
            if head == "pl":
                for x in words:
                    w.put(x, freq * 0.8, "noun_pl")
                    if x[-1] not in "ns" and x not in ("Neujahr", "Silvester", "Spaghetti", "Leggings"):
                        w.put(x + "n", freq * 0.1, "noun_pl")
                continue
            if head == "irr":
                for item in words:
                    forms = item.split("|")
                    for i, form in enumerate(forms):
                        w.put(form, freq * (0.6 if i == 0 else 0.15), "noun_n" if form.endswith("um") else "noun_pl" if i > 1 else "noun_m" if form.endswith(("us", "er", "or")) else "noun_f")
                continue
            gender, how = head.split(":")
            for x in dict.fromkeys(words):
                plural, gen = ends_of(x, how, gender)
                w.put(x, freq * 0.62, cls[gender])
                for g in gen:
                    w.put(g, freq * 0.025, cls[gender])
                if plural and plural != x:
                    w.put(plural, freq * 0.26, "noun_pl")
                if plural and plural.endswith(("e", "el", "er")):
                    w.put(plural + "n", freq * 0.05, "noun_pl")


# ---------------------------------------------------------------- German adjectives

def adjective(word, compares, comp=None, sup=None, common=True):
    if word.endswith("el") and len(word) > 4 and not word.endswith("llel"):
        stem = word[:-2] + "l"
    elif word.endswith(("auer", "euer")):
        stem = word[:-2] + "r"
    elif word.endswith("e"):
        stem = word[:-1]
    else:
        stem = word
    kinds = {"e": "adj_e", "en": "adj_en", "er": "adj_er", "es": "adj_es", "em": "adj_em"}
    if comp is None:
        yield word, .42, "adj"
        for end, share in (("e", .2), ("en", .17), ("er", .06), ("es", .07), ("em", .02)):
            if not (word.endswith("e") and end == "e"):
                yield stem + end, share, kinds[end]
    if not compares:
        return
    root = umlaut(word) if compares == '"' else word
    comp = comp or (umlaut(stem) if compares == '"' else stem) + "er"
    yield comp, .05, "adj"
    for end, share in (("e", .012), ("en", .012), ("es", .006), ("er", .004)):
        if common or end in ("e", "en"):
            yield comp + end, share, kinds[end]
    if sup is None:
        if word.endswith("e"):
            sup = root[:-1] + "est"
        elif re.search(r"[dtsßzx]$|sch$", root) and not root.endswith(("end", "isch")) and root != "größ" or root.endswith("frisch"):
            sup = root + "est"
        else:
            sup = root + "st"
    for end, share in (("en", .03), ("e", .02), ("er", .004), ("es", .004)):
        if common or end in ("e", "en"):
            yield sup + end, share, kinds[end]


def german_adjectives(w):
    for band, line in lines("de-adj.txt"):
        head, *words = line.split()
        freq = BAND[band] * 1.5
        if head == "a|":
            pos, comp, sup = words
            for form, share, cls in adjective(pos, "+", comp, sup):
                w.put(form, freq * share * 2, cls)
            continue
        for x in dict.fromkeys(words):
            if head == "a0":
                w.put(x, freq * 0.4, "adj")
            else:
                for form, share, cls in adjective(x, {"a+": "+", 'a"': '"', "a": ""}[head], common=band < 6):
                    w.put(form, freq * share, cls)


def as_they_are(w, name, scale=1.0):
    for band, line in lines(name):
        words = line.split()
        for i, x in enumerate(words):
            # (the first of a line about three times as often as the last)
            fall = 1.7 * (0.33 ** (i / max(1, len(words) - 1)))
            w.put(x, BAND[band] * fall * scale, "noun_n" if x[0].isupper() and x[1:].islower() and name.startswith("de") else "other")


# a German form made by rule that is rarer than this (in a million) stays out: it is seldom right, and more seldom needed
LEAST = 0.14


ORDER = {}


def order_set(order):
    if not ORDER:
        ORDER.update((x, 1) for x in order)
    return ORDER


def german():
    w = Words()
    as_they_are(w, "de-small.txt")
    as_they_are(w, "de-more.txt", 0.7)
    for x, f in (("Sie", 1500), ("Ihnen", 400), ("Ihr", 160), ("Ihre", 220), ("Ihren", 90), ("Ihrem", 40), ("Ihrer", 60)):
        w.put(x, f)
    german_verbs(w)
    german_nouns(w)
    german_adjectives(w)
    # what is known of how often a word is written goes before what its band says
    order = list(dict.fromkeys(x for _, line in lines("de-often.txt") for x in line.split()))
    for place, x in enumerate(order):
        f = 105000.0 / (place + 5) ** 1.02
        if x in w:
            w[x][0] = f
        elif x[0].lower() + x[1:] not in w and x[0].upper() + x[1:] not in w:
            print("de-often.txt: not in the other lists:", x, file=sys.stderr)
            w.put(x, f)
    # (a band is a guess by ear: what is not in that list is less frequent than what is)
    least = 105000.0 / (len(order) + 5) ** 1.02
    for x in w:
        if x not in order_set(order) and w[x][0] > least * 1.6:
            w[x][0] = least * 1.6 * (w[x][0] / (least * 1.6)) ** 0.45
    out = {x for _, line in lines("de-not.txt") for x in line.split()}
    for x in [x for x, (f, _) in w.items() if f < LEAST or x in out]:
        del w[x]
    return w


def english():
    w = Words()
    as_they_are(w, "en-small.txt")
    for x in list(w):
        w[x][0] *= 1.15
    as_they_are(w, "en-more.txt", 0.8)
    for _, line in lines("en.txt"):
        head, *words = line.split()
        for x in words:
            w.put(x, float(head[1:]) * 0.8)
    cap = ("monday tuesday wednesday thursday friday saturday sunday january february march april may june july august september october november december christmas easter english german american chinese "
           "british european french spanish italian african asian latin").split()
    for x in cap:
        if x in w and x not in ("march", "may", "august"):
            f, c = w.pop(x)
            w.put(x.capitalize(), f, c)
    for x in ("tv", "pc", "uk", "usa", "eu", "ceo", "cv", "diy", "faq", "gps", "usb", "pdf", "html", "css", "url", "api", "ui", "ux", "id"):
        if x in w:
            f, c = w.pop(x)
            w.put(x.upper(), f, c)
    if "ios" in w:
        w.put("iOS", w.pop("ios")[0])
    return w


def names(de, en):
    share = {"first": 1.0, "sur": .5, "city": .8, "land": 1.0, "lang": 1.0, "mark": 1.0}
    only_en = set("first".split())
    for band, line in lines("names.txt"):
        head, *words = line.split()
        for i, x in enumerate(words):
            fall = 1.4 * (0.4 ** (i / max(1, len(words) - 1)))
            f = BAND[band] * share[head] * fall * 0.8
            if head == "lang" and x not in ("Hochdeutsch", "Plattdeutsch", "Schweizerdeutsch", "Deutscher", "Nikolaus", "Christkind", "Ostern", "Gott"):
                en.put(x, f * 2, "name")
                if x in ("Jesus", "Allah", "Santa", "Halloween", "April", "August", "September", "November"):
                    de.put(x, f, "name")
                continue
            cls = "name"
            de.put(x, f, cls)
            en.put(x, f * 0.8, cls)


# ---------------------------------------------------------------- the file

def fold(word):
    word = word.lower().replace("ß", "ss")
    word = "".join(c for c in unicodedata.normalize("NFD", word) if not unicodedata.combining(c))
    return "".join(c for c in word if "a" <= c <= "z")


def never(words):
    exact, begins = set(), []
    for _, line in lines("never.txt"):
        for x in line.split():
            if x.endswith("*"):
                begins.append(x[:-1])
            else:
                exact.add(x)
    begins = tuple(begins)
    return {w for w in words if w.lower() in exact or w.lower().startswith(begins)}


def cost(freq, total):
    """-ln p in tenths"""
    return min(NONE - 1, max(0, round(-10 * math.log(freq / total))))


def pairs(name, ids):
    """before -> [(after, share)], both as they are written"""
    table = {}
    for _, line in lines(name):
        before, after = line.split(":", 1)
        row = table.setdefault(before.strip(), {})
        fresh = [x for x in after.split() if x not in row]
        for i, x in enumerate(dict.fromkeys(fresh)):
            row[x] = 1.0 / (len(row) + 2.2) ** 0.9
    unknown = []
    out = {}

    def of(x):
        """as the lists have it: at the beginning of a sentence every word is written large"""
        return next((y for y in (x, x[0].lower() + x[1:], x[0].upper() + x[1:]) if y in ids), x)
    table = {b if b == "^" else of(b): {of(x): v for x, v in row.items()} for b, row in table.items()}
    for before, row in table.items():
        total = sum(row.values())
        # (what is not in the list has its share as well: the longer the list, the less)
        mass = 0.80 * len(row) / (len(row) + 5)
        key = before if before == "^" else before
        if key != "^" and key not in ids:
            unknown.append(key)
            continue
        got = [(x, v / total * mass) for x, v in row.items() if x in ids]
        unknown += [x for x in row if x not in ids]
        out[key] = got
    return out, sorted(set(unknown))


def varint(n):
    out = bytearray()
    while n > 127:
        out.append(n & 127 | 128)
        n >>= 7
    out.append(n)
    return bytes(out)


CAPITAL = ("noun_m", "noun_f", "noun_n", "noun_pl", "name")


def dress(letters, word, capital):
    """How a word is written, from the letters it is typed with: a bit for each of its first five a, o, u (it is an umlaut), one for each of its first two `ss` (it is an ß). None: that does not say it."""
    out, code, vowels, doubles, i = "", 0, 0, 0, 0
    text = word[0].lower() + word[1:] if capital and word[0] != word[0].lower() else word
    if capital != (word[0] != word[0].lower()):
        return None
    j = 0
    while j < len(text):
        c = text[j]
        if i >= len(letters):
            return None
        here = letters[i]
        if c == "ß" and letters[i:i + 2] == "ss":
            if doubles > 1:
                return None
            code |= 32 << doubles
            doubles += 1
            i, j = i + 2, j + 1
            continue
        if letters[i:i + 2] == "ss" and text[j:j + 2] == "ss":
            doubles += 1
            i, j = i + 2, j + 2
            continue
        if here in "aou":
            if c == {"a": "ä", "o": "ö", "u": "ü"}[here]:
                if vowels > 4:
                    return None
                code |= 1 << vowels
            elif c != here:
                return None
            vowels += 1
        elif c != here:
            return None
        i, j = i + 1, j + 1
    return code if i == len(letters) else None


def pack():
    """The file, one part after the other (apps/lib/violet/src/keyboard/lexicon.rs reads it):
    0 the tree of what is typed, each node before its children: a byte (its letter, 32: the last of its siblings, 64: it has children, 128: a word ends here), one with the least rare German and English word under it,
      and, where another sibling comes after its children, how many bytes and how many words those are;
    1 two bytes a word, in the order of the tree: its class (32: never proposed, 64: the last one typed so, 128: in both languages), and how rare it is (128: in English);
    2 how rare the ones of both languages are in English; 3 which are written with an umlaut or an ß (a bit each, and before every 256 how many there were), 4 where (`dress`); 5 the ones that are written in no such way;
    6 how unlikely three letters are after each other, in German and in English; 7 and 8 what comes after a word."""
    de, en = german(), english()
    names(de, en)
    total_de, total_en = sum(f for f, _ in de.values()), sum(f for f, _ in en.values())
    every = sorted(set(de) | set(en), key=lambda x: (fold(x), -(de.get(x, [0])[0] / total_de + en.get(x, [0])[0] / total_en), x))
    every = [x for x in every if fold(x)]
    assert len(every) < 65000 or "--list" in sys.argv, len(every)
    ids = {x: i for i, x in enumerate(every)}
    no = never(every)
    rare = [(cost(de[x][0], total_de) if x in de else NONE, cost(en[x][0], total_en) if x in en else NONE) for x in every]
    step = lambda r: min(127, max(0, round((r - 20) / 1.4)))
    record, second, odd, odd_text, bits, codes = bytearray(), bytearray(), bytearray(), bytearray(), bytearray(), bytearray()
    flags = []
    for i, x in enumerate(every):
        a, b = rare[i]
        name = (de.get(x) or en.get(x))[1]
        last = i + 1 == len(every) or fold(every[i + 1]) != fold(x)
        both = a != NONE and b != NONE
        record += bytes((CLASS[name] | (32 if x in no else 0) | (64 if last else 0) | (128 if both else 0), step(a) if a != NONE else 128 | step(b)))
        if both:
            second += struct.pack("<HB", i, step(b))
        code = dress(fold(x), x, name in CAPITAL)
        flags.append(1 if code else 0)
        if code is None:
            odd += struct.pack("<H", i)
            odd_text += x.encode() + b"\0"
            flags[-1] = 0
        elif code:
            codes.append(code)
    flags += [0] * (-len(flags) % 256)
    seen = 0
    for i in range(0, len(flags), 256):
        bits += struct.pack("<H", seen)
        for j in range(i, i + 256, 8):
            bits.append(sum(flags[j + k] << k for k in range(8)))
        seen += sum(flags[i:i + 256])
    # the tree of what is typed
    tree = {}
    for i, x in enumerate(every):
        at = tree
        for c in fold(x):
            at = at.setdefault(c, {})
        at.setdefault("", []).append(i)

    def level(r):
        return 15 if r == NONE else min(14, max(0, math.floor((r - 30) / 10)))

    count = [0]

    def lay(at, letter, last):
        """(bytes, words, least rare in German, in English)"""
        count[0] += 1
        own = at.get("", [])
        a = min([rare[i][0] for i in own if every[i] not in no] + [NONE])
        b = min([rare[i][1] for i in own if every[i] not in no] + [NONE])
        kids = sorted(c for c in at if c)
        inside, n = bytearray(), 0
        for k, c in enumerate(kids):
            part, words, x, y = lay(at[c], ord(c) - 97, k == len(kids) - 1)
            inside += part
            n += words
            a, b = min(a, x), min(b, y)
        head = bytearray((letter | (32 if last else 0) | (64 if kids else 0) | (128 if own else 0), level(a) << 4 | level(b)))
        if kids and not last:
            head += varint(len(inside)) + varint(n)
        return head + inside, n + len(own), a, b
    sys.setrecursionlimit(10000)
    nodes = lay(tree, 31, True)[0]
    # what letters follow each other: how much a word nobody knows looks like one
    three = bytearray()
    for w, total in ((de, total_de), (en, total_en)):
        n, two = {}, {}
        for x, (f, _) in w.items():
            # (by the forms there are more than by how often each is written)
            v = math.sqrt(f)
            t = "{{" + fold(x) + "{"
            for i in range(len(t) - 2):
                n[t[i:i + 3]] = n.get(t[i:i + 3], 0) + v
                two[t[i:i + 2]] = two.get(t[i:i + 2], 0) + v
        letters = "abcdefghijklmnopqrstuvwxyz{"
        cells = []
        for p in letters:
            for q in letters:
                t = two.get(p + q, 0)
                for r in letters:
                    cells.append(min(15, round(-math.log((n.get(p + q + r, 0) + 0.35) / (t + 0.35 * 27)) / 0.55)))
        cells += [0] * (len(cells) % 2)
        three += bytes(cells[i] | cells[i + 1] << 4 for i in range(0, len(cells), 2))
    # what follows a word
    groups, follow = bytearray(), bytearray()
    said, both, many = [], {}, 0
    for name in ("de-pairs.txt", "en-pairs.txt"):
        table, unknown = pairs(name, ids)
        said.append((name, len(table), sum(len(v) for v in table.values()), unknown))
        for before, row in table.items():
            both.setdefault(0xFFFE if before == "^" else ids[before], []).append((name, row))
    for before in sorted(both):
        rows, merged = both[before], {}
        for name, row in rows:
            for x, v in row:
                merged[x] = max(merged.get(x, 0), v / (len(rows) if before == 0xFFFE else 1))
        groups += struct.pack("<HH", before, many)
        for x, v in sorted(merged.items(), key=lambda t: -t[1]):
            follow += struct.pack("<HB", ids[x], min(255, max(1, round(-32 * math.log(v)))))
            many += 1
    groups += struct.pack("<HH", 0xFFFF, many)
    parts = [bytes(p) for p in (nodes, record, second, bits, codes, struct.pack("<H", len(odd) // 2) + odd + odd_text, three, groups, follow)]
    head = struct.pack("<8sII", b"VWORDS02", len(every), count[0])
    at, table = 16 + 8 * len(parts), b""
    for p in parts:
        table += struct.pack("<II", at, len(p))
        at += len(p)
    return head + table + b"".join(parts), dict(de=de, en=en, every=every, nodes=count[0], parts=[len(p) for p in parts], said=said, never=no)


if __name__ == "__main__":
    data, info = pack()
    if "--list" in sys.argv:
        for word, (freq, cls) in sorted(info[sys.argv[sys.argv.index("--list") + 1]].items(), key=lambda t: -t[1][0]):
            print(f"{word}\t{freq:.2f}\t{cls}")
        sys.exit()
    to = TO
    if "--check" in sys.argv:
        same = to.exists() and to.read_bytes() == data
        print("words.bin is what the lists make" if same else "words.bin is not what the lists make: python3 tools/build_words.py")
        sys.exit(not same)
    to.write_bytes(data)
    print(f"{len(info['de'])} German and {len(info['en'])} English forms, {len(info['every'])} in all; {info['nodes']} nodes; {len(data)} bytes {info['parts']}")
    for name, rows, n, unknown in info["said"]:
        print(f"{name}: {n} pairs after {rows} words; not in the lists: {' '.join(unknown)}")
