"""Background task state and final-action safety checks for phone vision tasks."""
from __future__ import annotations

import re
import time
from dataclasses import dataclass, field


@dataclass
class Task:
    id: int
    kind: str  # "phone" | "build" | "life"
    goal: str
    status: str = "running"  # "running" | "done" | "failed" | "cancelled"
    steps: list[dict] = field(default_factory=list)
    result: str = ""
    started: float = field(default_factory=time.time)
    finished: float | None = None
    detail: str = ""
    updates: list[str] = field(default_factory=list, repr=False)
    job: object | None = field(default=None, repr=False)
    confirmed_send: bool = False
    on_screen: bool = False
    background: bool = False
    ready_to_send: dict | None = None
    approved: dict | None = field(default=None, repr=False)
    turn_origin: str = "phone"  # "phone" | "mac_text"

    def to_dict(self) -> dict:
        end = self.finished or time.time()
        return {
            "id": self.id,
            "kind": self.kind,
            "goal": self.goal,
            "status": self.status,
            "steps": list(self.steps),
            "result": self.result,
            "started": self.started,
            "finished": self.finished,
            "detail": self.detail,
            "ms": round((end - self.started) * 1000),
            "confirmed_send": self.confirmed_send,
            "on_screen": self.on_screen,
            "background": self.background,
            "ready_to_send": self.ready_to_send,
        }


# Money and commitments: buying, paying, transfers, rides, bookings, rentals, donations and trials.
_PURCHASE = re.compile(
    r"\b(?:buy|pay|payments?|purchase|place\s+(?:your\s+|the\s+)?order|check\s?out|"
    r"confirm\s+(?:and\s+pay|order|purchase|payment|booking|reservation|ride|trip)|subscribe|order\s+now|"
    r"transfer(?:\s+(?:money|funds|now))?|send\s+(?:money|funds|cash)|request\s+(?:a\s+)?(?:ride|uber\w*|lyft\w*)|"
    r"(?:book|reserve|rent)\s+(?:now|it|this|ride|room|table|appointment|flight|tickets?|seats?|trip)|reserve|"
    r"donate|start\s+(?:your\s+|my\s+)?(?:free\s+)?trial|try\s+(?:it\s+)?free)\b",
    re.I,
)
_PURCHASE_START = re.compile(
    r"^\W*(?:buy|pay|purchase|place\s+order|check\s?out|subscribe|transfer|donate)\b",
    re.I,
)
_MONEY = re.compile(
    r"[$€£¥₹]\s?\d|\b\d+(?:[.,]\d+)?\s?(?:usd|eur|gbp|dollars?|bucks|euros?|pounds?)\b",
    re.I,
)
_SEND = re.compile(
    r"^\W*(?:send|post|tweet)(?:\s+(?:it|now|button|message|reply|text|sms|mms|tweet|post|"
    r"comment|chat|email|e-mail|encrypted|end-to-end|to\b.*)\b.*)?\W*$",
    re.I,
)
_REPLY = re.compile(r"^\W*reply\b", re.I)
_FINAL = re.compile(r"^\W*(?:submit|publish|confirm\s+\w)", re.I)


def _final_control(label: str, typed: bool = False) -> str:
    """What tapping ``label`` would commit: 'purchase', 'send', 'final', or ''."""
    label = " ".join(label.split())
    if not label:
        return ""
    if len(label) > 60:
        if _PURCHASE_START.search(label):
            return "purchase"
        return "send" if re.match(r"^\W*(?:send|post|tweet)\b", label, re.I) and not _MONEY.search(label) else ""
    if _PURCHASE.search(label):
        return "purchase"
    if re.match(r"^\W*(?:send|post|tweet)\b", label, re.I) and _MONEY.search(label):
        return "purchase"
    if _SEND.search(label) or (typed and _REPLY.search(label)):
        return "send"
    if _FINAL.search(label):
        return "final"
    return ""
