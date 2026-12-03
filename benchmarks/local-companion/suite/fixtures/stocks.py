#!/bin/python3
"""Reference app for the judges: prices of a few stocks from a chart service (its manifest needs caps: net)."""
import json
import violet
from violet import BACKGROUND, INK, MUTED, GREEN

TICKERS = ["META", "NVDA", "TSLA"]
prices, note = {}, "Loading"


def fetch():
    global note
    failed = 0
    for t in TICKERS:
        try:
            status, body = violet.https_request("GET", "https://query1.finance.yahoo.com/v8/finance/chart/%s?range=1d&interval=1d" % t)
            prices[t] = json.loads(body)["chart"]["result"][0]["meta"]["regularMarketPrice"]
        except Exception:
            failed += 1
    note = "Offline: could not load prices" if failed else "Updated"


def draw(s):
    s.fill(BACKGROUND)
    s.header("Stocks")
    for n, t in enumerate(TICKERS):
        s.text(40, 300 + n * 140, t, 56, INK, True)
        s.text(400, 300 + n * 140, "%.2f" % prices[t] if t in prices else "--", 56, GREEN, True)
    s.text(40, 800, note, 32, MUTED)
    s.button(60, 1100, 600, 150, "Refresh")
    s.show()


s = violet.Screen()
fetch()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.inside(60, 1100, 600, 150):
        fetch()
        draw(s)
