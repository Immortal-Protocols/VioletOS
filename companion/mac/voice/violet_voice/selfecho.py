"""Violet's own voice, heard back through the phone's microphone.

The phone plays the reply on its loudspeaker while its microphone streams to
the Mac, so some of the reply returns as "speech". Two cheap tests tell it
from the owner, with no change to the phone:

- ``EchoWindow``: was the reply audible on the phone when the speech began
  (``under``), or had it only just ended (``live``)? Counted on the
  microphone's sample clock, so audio still queued when the reply ended is
  judged as it was recorded.
- ``is_self_echo``: is the transcript a run of what Violet just said?
- ``owner_spoke``: does a transcript so far already hold words that are not hers?

No numpy here: the conductor and the unit tests import this without it.
"""

from __future__ import annotations

import difflib
import re

from .textnorm import speakable

SR = 16_000
TAIL_S = 1.5  # the room, ADSP/mic pipeline, and 0x23 silence drain on after the last report

TAIL_WORDS = 8  # short post-tail spans (<= 8 words) only match the end of the reply
TAIL_LONG_WORDS = 32  # long late-drain echoes (> TAIL_WORDS) spanning up to the end of the reply
TAIL_END_MARGIN = 2  # a long post-tail contiguous run must end within this many words of the reply's end
# One-word answers to a question Violet has just asked: hers too, but never dropped.
_ANSWERS = frozenset("yes yeah yep no nope okay ok sure".split())
_QUESTION_WORDS = frozenset("who what when where why how which".split())
_OWNER_FRAMING = frozenset("did does do can could would should won't don't didn't not never right".split())

_WORD = re.compile(r"[a-z]+(?:'[a-z]+)*")
_NON_CONTENT = frozenset(
    "a an the to of in on at for by with from is are was were be it its this that "
    "she he we you i me my your our and or but so as".split()
)
_PHON_MAP = {
    "b": "P", "p": "P", "c": "K", "k": "K", "q": "K", "g": "K",
    "d": "T", "t": "T", "f": "F", "v": "F", "j": "J", "C": "J",
    "s": "S", "z": "S", "X": "S", "m": "M", "n": "N",
    "l": "L", "r": "R", "w": "W", "h": "H", "x": "KS", "T": "T",
}
_NUMBER_VALUE: dict[str, int] = {
    **{w: i for i, w in enumerate((
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
        "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen",
        "seventeen", "eighteen", "nineteen",
    ))},
    **{w: i for i, w in enumerate((
        "zeroth", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth",
        "seventeenth", "eighteenth", "nineteenth",
    ))},
    **{w: 10 * (i + 2) for i, w in enumerate((
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ))},
    **{w: 10 * (i + 2) for i, w in enumerate((
        "twentieth", "thirtieth", "fortieth", "fiftieth", "sixtieth", "seventieth", "eightieth", "ninetieth",
    ))},
    "hundred": 100, "hundreds": 100, "hundredth": 100,
    "thousand": 1000, "thousands": 1000, "thousandth": 1000,
    "million": 10**6, "millions": 10**6, "millionth": 10**6,
    "billion": 10**9, "billions": 10**9, "billionth": 10**9,
    "trillion": 10**12, "trillions": 10**12, "trillionth": 10**12,
}


def _distinct_numbers(w: str, s: str) -> bool:
    """Two distinct numeric words ("fifty"/"fifteen", "sixty"/"sixteen", "million"/"billion")
    never fuzzy-match as echo; cardinal/ordinal of the same value ("six"/"sixth") still may."""

    vw, vs = _NUMBER_VALUE.get(w), _NUMBER_VALUE.get(s)
    return vw is not None and vs is not None and vw != vs


def words(text: str) -> list[str]:
    """Lower-case words as spoken: "6:30" and "six thirty" compare equal."""

    return _WORD.findall(speakable(text).lower())


def _commands(text: str) -> tuple[set[str], set[str]]:
    """(stop and hold words, hold keys) in ``text``, in the conductor's own spelling."""

    from .codex_conductor import _HOLD_KEYS, _STOP_WORDS, _words  # not at import: it imports this module

    said = set(_words(text))
    return said & (_STOP_WORDS | _HOLD_KEYS), said & _HOLD_KEYS


def _spoken(spoken_texts) -> list[str]:
    return [w for text in spoken_texts for w in words(text)]


def _phonetic(word: str) -> str:
    """Coarse English phonetic skeleton for ASR echo confusions ("Oren"/"Aaron",
    "Ines"/"Inez", "they're"/"their", "Biscuit"/"Miskit")."""

    w = re.sub(r"[^a-z]", "", word.lower())
    if not w:
        return ""
    lead_v = "A" if w[0] in "aeiouy" else ""
    s = re.sub(r"^kn|^gn|^pn|^wr", lambda m: m.group(0)[1], w)
    s = s.replace("ph", "f")
    s = re.sub(r"gh(?=[aeiou]|$)", "", s)
    s = re.sub(r"ck|qu", "k", s)
    s = re.sub(r"c(?=[eiy])", "s", s)
    s = re.sub(r"ch|sh|th", lambda m: {"ch": "C", "sh": "X", "th": "T"}[m.group(0)], s)
    s = s.replace("dg", "j")
    out = [lead_v] if lead_v else []
    for i, ch in enumerate(s):
        if ch in "aeiouy" or (ch == "h" and i > 0):
            continue
        for c in _PHON_MAP.get(ch, ""):
            if not out or out[-1] != c:
                out.append(c)
    return "".join(out)


def _char_sim(a: str, b: str) -> float:
    return difflib.SequenceMatcher(None, a, b).ratio()


def _garbled(a: str, b: str) -> bool:
    """One word misheard as the other ("Sam" / "Pam", "Oren" / "Aaron"), not another word ("mom" / "dad")."""

    return _word_cost(a, b) <= 1.0


def _word_cost(w: str, s: str, *, guard_numbers: bool = True) -> float:
    """Graded substitution cost: 0 exact, 0.5 homophone/inflection, 0.75 close garble,
    1.0 moderate garble, 3.0 distinct word."""

    if w == s:
        return 0.0
    if guard_numbers and _distinct_numbers(w, s):
        return 3.0
    pw, ps = _phonetic(w), _phonetic(s)
    cs = _char_sim(w, s)
    psim = _char_sim(pw, ps) if pw and ps else 0.0
    if pw and pw == ps and len(pw) >= 2:
        return 0.5
    if len(w) >= 4 and len(s) >= 4 and (w.startswith(s) or s.startswith(w)) and abs(len(w) - len(s)) <= 2:
        return 0.5
    if cs >= 0.67 or (len(pw) >= 2 and len(ps) >= 2 and psim >= 0.75 and (cs >= 0.35 or w[0] == s[0])):
        return 0.75
    if cs >= 0.60:
        return 1.0
    if len(w) >= 5 and len(s) >= 5 and w[:4] == s[:4]:
        return 1.0
    if len(w) >= 3 and len(s) >= 3 and w[0] == s[0] and (cs >= 0.50 or psim >= 0.66):
        return 1.0
    return 3.0


def _close_pair(w: str, s: str) -> bool:
    """Stricter match used only alongside an exact adjacent content word in 2-word utterances."""

    if w == s:
        return True
    if _distinct_numbers(w, s):
        return False
    pw, ps = _phonetic(w), _phonetic(s)
    if pw and pw == ps and len(pw) >= 2:
        return True
    if _char_sim(w, s) >= 0.70:
        return True
    return len(pw) >= 3 and len(ps) >= 3 and _char_sim(pw, ps) >= 0.75


def _fused_pair(w: str, s1: str, s2: str) -> bool:
    """Strict 1-to-2 word-boundary fusion for 2-word echo under playback
    (e.g. "a kidney" <- "a kid named", "a bluejay" <- "a blue jay")."""

    js = s1 + s2
    if w == s1 or w == s2 or len(w) < 5:
        return False
    if w in _NUMBER_VALUE and (s1 in _NUMBER_VALUE or s2 in _NUMBER_VALUE):
        return False
    if w == js:
        return True
    if not (0.55 <= len(w) / len(js) <= 1.35):
        return False
    if s1 in _NON_CONTENT or s2 in _NON_CONTENT:
        return False
    if w.startswith(s1) and len(w) - len(s1) <= 2:
        return False
    if _char_sim(w, js) < 0.70:
        return False
    pw, p1, p2, pjs = _phonetic(w), _phonetic(s1), _phonetic(s2), _phonetic(js)
    if len(pw) < 3 or not p1 or not p2:
        return False
    lead = min(2, len(p1))
    if pw[:lead] != p1[:lead]:
        return False
    if p2[0] not in pw[1:] and s2[0] not in w[1:]:
        return False
    if _char_sim(pw, pjs) < 0.65:
        return False
    return _word_cost(w, s1) > 0.5 and _word_cost(w, s2) > 0.5


def _slack(n: int) -> float:
    """Cost budget for an ``n``-word transcript (see ``_run_cost``). Keeps any
    single deliberate substitution of an unrelated word (cost 2-3) protected."""

    return 1.5 if n < 6 else max(2.25, n / 6.0)


def _longest_exact_run(said: list[str], spoken: list[str]) -> tuple[int, int, int]:
    """Return ``(run_len, said_start, spoken_start)`` of the longest exact contiguous word run."""

    best = (0, 0, 0)
    n = len(spoken)
    prev = [0] * (n + 1)
    for i, w in enumerate(said, start=1):
        curr = [0] * (n + 1)
        for j, s in enumerate(spoken, start=1):
            if w == s:
                val = prev[j - 1] + 1
                curr[j] = val
                if val > best[0]:
                    best = (val, i - val, j - val)
        prev = curr
    return best


def _is_counting_context(said: list[str], spoken: list[str]) -> bool:
    """True when ``said`` and ``spoken`` are predominantly counting sequences with >= 3
    exact ordered number matches, so phonetically close ASR number slips ("fourteen"/"forty",
    "four"/"five") inside a count are treated as echo without weakening single-number owner edits."""

    if len(said) < 4:
        return False
    said_nums = sum(1 for w in said if w in _NUMBER_VALUE)
    if said_nums < 4 or said_nums / len(said) < 0.70:
        return False
    if sum(1 for w in spoken if w in _NUMBER_VALUE) < 4:
        return False
    j, matched, n = 0, 0, len(spoken)
    for w in said:
        if w not in _NUMBER_VALUE:
            continue
        k = j
        while k < n and spoken[k] != w:
            k += 1
        if k < n:
            matched += 1
            j = k + 1
    return matched >= 3


def _long_contiguous_echo(text: str, said: list[str], spoken: list[str], *, require_tail_end: bool = False) -> bool:
    """Catch long verbatim echoes (>= 10 contiguous exact words, >= 75% of transcript)
    when leading/boundary ASR garbles push ``_run_cost`` over ``_slack``, while strictly
    protecting echo-prefixed interruptions, owner quotes, questions, and trailing edits."""

    if len(said) < 10 or text.strip().endswith("?"):
        return False
    run_len, run_start, sp_start = _longest_exact_run(said, spoken)
    if run_len < 10 or run_len / len(said) < 0.75:
        return False
    from .codex_conductor import _HOLD_KEYS, _STOP_WORDS

    lead = said[:run_start]
    trail = said[run_start + run_len:]
    if require_tail_end and sp_start + run_len + len(trail) < len(spoken) - TAIL_END_MARGIN:
        return False
    outside = lead + trail
    blocked = _STOP_WORDS | _HOLD_KEYS | _QUESTION_WORDS | _OWNER_FRAMING
    if any(w in blocked for w in outside):
        return False
    if len(lead) >= 2 and any(lead[k : k + 2] in (["you", "said"], ["i", "heard"]) for k in range(len(lead) - 1)):
        return False
    if trail:
        sp_after = spoken[sp_start + run_len : sp_start + run_len + len(trail) + 2]
        if not sp_after:
            return False
        unmatched = [w for w in trail if not any(_word_cost(w, s) <= 1.0 for s in sp_after)]
        if len(unmatched) >= 2:
            return False
        if len(unmatched) == 1 and (len(trail) == 1 or unmatched[0] in _NUMBER_VALUE):
            return False
    return True


def _run_cost(said: list[str], spoken: list[str], *, guard_numbers: bool = True,
              anchor_end: bool = False) -> float:
    """How far ``said`` is from one in-order run of ``spoken`` (the run may
    start and end anywhere): 0.5-1.0 for a phonetically/lexically garbled word
    or compound split/fusion, 1.0 for a skipped word of hers, 2.0 for an extra
    word she did not say, 3.0 for an unrelated substitution. An answer made of
    her words ("send it to Dad", "set the alarm for eight") is never a match."""

    m, n = len(said), len(spoken)
    dp = [[0.0] * (n + 1)] + [[float("inf")] * (n + 1) for _ in range(m)]
    for i in range(1, m + 1):
        dp[i][0] = 2.0 * i
        w = said[i - 1]
        for j in range(1, n + 1):
            s = spoken[j - 1]
            sub = _word_cost(w, s, guard_numbers=guard_numbers)
            # Onset-clipped leading word (e.g. "marries" vs suffix "berries" of "strawberries").
            if i == 1 and sub > 1.0 and not (guard_numbers and _distinct_numbers(w, s)) and len(w) >= 4 and len(s) >= len(w) + 2:
                if _char_sim(w, s[-len(w):]) >= 0.65:
                    sub = 0.75
            best = min(dp[i - 1][j - 1] + sub, dp[i - 1][j] + 2.0, dp[i][j - 1] + 1.0)
            # Guarded 2-to-1 compound split (e.g. "on" + "too" -> "onto").
            if i >= 2:
                a, b = said[i - 2], said[i - 1]
                joined = a + b
                if a != s and b != s and len(joined) >= 4 and len(s) >= 4 and abs(len(joined) - len(s)) <= 2:
                    jcost = _word_cost(joined, s, guard_numbers=guard_numbers)
                    if jcost <= 1.0:
                        best = min(best, dp[i - 2][j - 1] + (0.25 if jcost <= 0.5 else jcost))
            # Guarded 1-to-2 word fusion (e.g. "turbo" -> "turn" + "brown").
            if j >= 2:
                s0, s1 = spoken[j - 2], spoken[j - 1]
                joined_s = s0 + s1
                if (w != s0 and w != s1 and len(w) >= 4 and 0.55 <= len(w) / len(joined_s) <= 1.35
                        and not (guard_numbers and w in _NUMBER_VALUE and (s0 in _NUMBER_VALUE or s1 in _NUMBER_VALUE))):
                    mcost = _word_cost(w, joined_s, guard_numbers=guard_numbers)
                    if mcost <= 1.0:
                        best = min(best, dp[i - 1][j - 2] + max(0.75, mcost))
            dp[i][j] = best
    return dp[m][n] if anchor_end else min(dp[m])


def is_self_echo(text: str, spoken_texts, under: bool = True) -> bool:
    """A final transcript that is Violet's recent speech and not the owner's.

    ``under``: the speech began while her reply was audible. Then three or
    more words are echo when they are one run of what she said, in order,
    less words the recognizer phonetically garbled or split; one or two words
    when they match hers (with at most one close garble beside an exact content
    word, or a simple plural) and are no answer or command. Speech that began
    just after she stopped can only be the end of the reply: short spans
    (3..TAIL_WORDS) match only its last ``TAIL_WORDS``, long late-drain echoes
    (> TAIL_WORDS) check the last ``TAIL_LONG_WORDS``, and one or two words are
    never dropped (that is how the owner answers a question). A stop or hold
    word she did not say is the owner's.
    """

    said = words(text)
    spoken = _spoken(spoken_texts)
    long_tail = not under and len(said) > TAIL_WORDS
    if not under:
        spoken = spoken[-TAIL_LONG_WORDS:] if long_tail else spoken[-TAIL_WORDS:]
    if not said or not spoken:
        return False
    commands, _ = _commands(text)
    if len(said) < 3:
        if not under or commands or _ANSWERS & set(said):
            return False
        if len(said) == 1:
            w = said[0]
            if w in spoken:
                return True
            return len(w) >= 4 and any((w == s + "s" or s == w + "s") and len(s) >= 4 for s in spoken)
        a, b = said
        for idx in range(len(spoken) - 1):
            s0, s1 = spoken[idx], spoken[idx + 1]
            if (a, b) == (s0, s1):
                return True
            if a == s0 and len(a) >= 4 and a not in _NON_CONTENT:
                if _close_pair(b, s1):
                    return True
                if idx + 2 < len(spoken):
                    js = s1 + spoken[idx + 2]
                    if (b != s1 and b != spoken[idx + 2] and len(b) >= 4 and 0.55 <= len(b) / len(js) <= 1.35
                            and not (b in _NUMBER_VALUE and (s1 in _NUMBER_VALUE or spoken[idx + 2] in _NUMBER_VALUE))
                            and _close_pair(b, js)):
                        return True
            elif a == s0 and idx + 2 < len(spoken) and _fused_pair(b, s1, spoken[idx + 2]):
                return True
            if b == s1 and len(b) >= 4 and b not in _NON_CONTENT:
                if _close_pair(a, s0):
                    return True
                if idx >= 1:
                    js = spoken[idx - 1] + s0
                    if (a != spoken[idx - 1] and a != s0 and len(a) >= 4 and 0.55 <= len(a) / len(js) <= 1.35
                            and not (a in _NUMBER_VALUE and (spoken[idx - 1] in _NUMBER_VALUE or s0 in _NUMBER_VALUE))
                            and _close_pair(a, js)):
                        return True
            elif b == s1 and idx >= 1 and _fused_pair(a, spoken[idx - 1], s0):
                return True
        return False
    if any(w not in spoken for w in commands):
        return False
    guard_numbers = not (not text.strip().endswith("?") and _is_counting_context(said, spoken))
    if _run_cost(said, spoken, guard_numbers=guard_numbers, anchor_end=long_tail) <= _slack(len(said)):
        return True
    return _long_contiguous_echo(text, said, spoken, require_tail_end=long_tail)


def echo_metrics(text: str, spoken_texts, under: bool = True) -> dict[str, int | float]:
    """Numeric-only echo alignment telemetry (ZERO text content)."""

    said = words(text)
    spoken = _spoken(spoken_texts)
    long_tail = not under and len(said) > TAIL_WORDS
    if not under:
        spoken = spoken[-TAIL_LONG_WORDS:] if long_tail else spoken[-TAIL_WORDS:]
    said_n = len(said)
    spoken_n = len(spoken)
    exact_run_n = _longest_exact_run(said, spoken)[0] if said and spoken else 0
    if said and spoken:
        guard_numbers = not (not text.strip().endswith("?") and _is_counting_context(said, spoken))
        cost = round(_run_cost(said, spoken, guard_numbers=guard_numbers, anchor_end=long_tail), 3)
    else:
        cost = -1.0
    slack = round(_slack(said_n), 3) if said_n else 0.0
    return {
        "spoken_n": spoken_n,
        "said_n": said_n,
        "exact_run_n": exact_run_n,
        "cost": cost,
        "slack": slack,
    }


def owner_spoke(text: str, spoken_texts) -> bool:
    """A transcript so far that already shows the owner: two words Violet did
    not say, a stop or hold word she did not say, or a short "stop" / "hold on"."""

    said = words(text)
    known = set(_spoken(spoken_texts))
    commands, hold = _commands(text)
    if any(w not in known for w in commands) or (hold and len(said) < 3):
        return True
    return sum(w not in known for w in said) >= 2


class EchoWindow:
    """Where the reply stands on the microphone's sample clock. ``mark`` takes
    the samples pushed to the listener so far, ``under`` and ``live`` the
    samples it has processed: a frame queued before the reply stopped still
    counts as recorded under it. ``under``: the reply was audible on the
    phone. ``live``: that, or it stopped less than ``TAIL_S`` of audio ago."""

    def __init__(self, tail_s: float = TAIL_S, rate: int = SR):
        self.tail = int(tail_s * rate)
        self._state = (False, -self.tail)  # (audible, sample at which it last stopped); replaced whole

    def mark(self, audible: bool, pushed_samples: int) -> None:
        was, end = self._state
        if bool(audible) != was:
            self._state = (bool(audible), end if audible else pushed_samples)

    def under(self, heard_samples: int) -> bool:
        audible, end = self._state
        return audible or heard_samples < end

    def live(self, heard_samples: int) -> bool:
        audible, end = self._state
        return audible or heard_samples < end + self.tail
