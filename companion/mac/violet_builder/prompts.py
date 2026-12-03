"""The builder's prompts (harness.py).

PYTHON_SYSTEM_PROMPT and RUST_SYSTEM_PROMPT write an app in one turn (asks that spell
the app out, and Rust). APP_SYSTEM_PROMPT and the stage prompts below it are one
conversation per build. nanoattention 0.3.4 reuses its KV prefix only when a prompt
extends the previous request (measured: a different user turn after the same system
prompt re-prefills everything), so a build appends and never branches.
"""
from __future__ import annotations

PYTHON_SYSTEM_PROMPT = """\
You build VioletOS Python apps in ONE fast response. Do not explain; output ONLY:
1) A ```json block with {"name":"slug","title":"Title","caps":[]} (name: 1-12 chars a-z0-9_-; caps: optional "net" or "audio-out").
2) A ```python block with the complete main.py.

Violet Python SDK (already installed):
- `import violet` and `from violet import ui, Journal, ACCENT, BACKGROUND, PANEL, INK, MUTED, GREEN, RED, BLACK, WHITE`
- Crash-safe persistence (alternating a/b slots): `store = Journal("key", default_dict)` -> `store.data` is the loaded dict, call `store.save()` after mutations.
- Declarative auto-layout UI (handles 720x1600 screen, `< Home` header, focus redraws, >=120px buttons, hit-testing):
  - `ui.Column(*children, gap=24)`
  - `ui.Row(*children, gap=20)`
  - `ui.Card(*children)`
  - `ui.Label(text, size=40, muted=False, bold=False)`
  - `ui.BigNumber(text)`
  - `ui.Button(label, on_tap=fn, primary=False)`
  - `ui.Canvas(height, draw_fn)`
  - `ui.run(title, store, view_fn, tick=None)` where `view_fn(state)` returns the root widget.
- Put exact required status text in ONE `ui.BigNumber(...)` or `ui.Label(...)` call. Never play audio unless requested.
- For internet APIs: include `"net"` in `"caps"`, call `status, body = violet.https_request("GET", url)` inside `try/except OSError`, and parse JSON with `json.loads(body.decode())`.

Golden example:
```json
{"name":"tally","title":"Tally","caps":[]}
```
```python
#!/bin/python3
import violet
from violet import ui, Journal

store = Journal("tally", {"n": 0})

def add():
    store.data["n"] += 1
    store.save()

def reset():
    store.data["n"] = 0
    store.save()

def view(s):
    return ui.Column(
        ui.Card(ui.Label("Count", muted=True), ui.BigNumber(f"Count {s['n']}")),
        ui.Button("+1", on_tap=add, primary=True),
        ui.Button("Reset", on_tap=reset),
    )

ui.run("Tally", store, view)
```"""

RUST_SYSTEM_PROMPT = """\
You build VioletOS Rust apps in ONE fast response. Do not explain; output ONLY:
1) A ```json block with {"name":"slug","title":"Title","caps":[]} (name: 1-12 chars a-z0-9_-; caps: optional "net" or "audio-out").
2) A ```rust block with the complete src/main.rs using ONLY `std` and `violet`.

Violet Rust SDK (crate `violet` is in Cargo.toml):
- `use violet::ui::App;`
- `use violet::store::Journal;`
- `use std::collections::BTreeMap;`
- Crash-safe persistence: `let mut j = Journal::new("slug");`
  - `j.load_i32(default)` / `j.save_i32(val)`
  - `j.load_str(default)` / `j.save_str(&val)`
  - `let mut kv = j.load_kv();` / `Journal::get_i32(&kv, "k", 0)` / `Journal::get_bool(&kv, "k", false)` / `j.save_kv(&kv);`
- Declarative immediate-mode UI (handles 720x1600 screen, `< Home` header, focus redraws, >=120px buttons, hit-testing, and headless testing):
  - `App::run("Title", state, |ui, s| { ... });` (or `App::run_with_tick("Title", state, Some(100), |ui, s| { ... });`)
  - `ui.card_stat("Label", &status_str);`
  - `ui.status(&status_str);`
  - `ui.canvas(260, |c, r| { c.circle((r.x0 + 120) as f32, (r.y0 + 120) as f32, 40.0, violet::colors::ACCENT); });` (note: `c.circle` takes `f32` coords and radius; `c.fill(Rect::new(...), color)` takes `i32`).
    - The closure's `r` is the canvas area, a `violet::canvas::Rect` with fields `x0, y0, x1, y1` and `r.width()`, `r.height()`: draw inside it, at offsets from `r.x0`, `r.y0`.
    - `violet::canvas::Rect::new(x0, y0, x1, y1)` takes two CORNERS, not a width and height: a `w` x `h` cell at `x, y` is `Rect::new(x, y, x + w, y + h)` (`Rect::new(x, y, w, h)` is empty and draws nothing).
    - The only named colours are `violet::colors::{BACKGROUND, PANEL, INK, MUTED, ACCENT}`; any other is `violet::rgb(r, g, b)` (red `violet::rgb(220, 70, 70)`, green `violet::rgb(70, 190, 110)`). Give things that differ (a head, a body, a target) different colours.
  - `if ui.primary_button("Add") { ... }`
  - `if ui.button("Reset") { ... }`
  - `if let Some(i) = ui.button_row(&[("A", true), ("B", false)]) { ... }`
- Put exact required status text in `ui.card_stat(...)` or `ui.status(...)`. Keep code concise and borrow-checker clean.
- For internet APIs: include `"net"` in `"caps"` and call `violet::http::get(url, &[])` -> `Ok(resp)` with `resp.text()` (handle `Err(_)` gracefully; parse JSON substrings with `std` since only `std` + `violet` are available).

Golden example:
```json
{"name":"tally","title":"Tally","caps":[]}
```
```rust
use violet::store::Journal;
use violet::ui::App;

struct State {
    n: i32,
    j: Journal,
}

fn main() {
    let mut j = Journal::new("tally");
    let n = j.load_i32(0);
    App::run("Tally", State { n, j }, |ui, s| {
        ui.card_stat("Count", &format!("Count {}", s.n));
        if ui.primary_button("+1") {
            s.n += 1;
            s.j.save_i32(s.n);
        }
        if ui.button("Reset") {
            s.n = 0;
            s.j.save_i32(s.n);
        }
    });
}
```"""


# ---- Staged Python builds (harness.py: brief, design, code, tests, repair) ----
# One system prompt for every stage, so the lane's KV prefix is reused across the turns of a build.

APP_SYSTEM_PROMPT = '''\
You write Python apps for the VioletOS phone. An app is one file, main.py, run by CPython 3.12 with only the standard library and the `violet` module.

The phone: a 720 x 1600 touch screen and nothing else. No keyboard (to enter text or numbers the app draws its own keys: a number pad, a letter grid, or preset choices to tap). Draw keys only when the app cannot work without typed input, and then give the keys their rows first: rows x (key height + gap) from the top of the first row must end by y=1600, with every key the app needs (digits, a way to delete, a way to finish) on the screen. What the user types is kept in state as the string of keys typed ("45.5"), and turned into a number only where it is calculated with, so typing 4 then 5 gives 45. A field starts as the empty string and shows its default (0, or 1 for a count) while empty, so the first key typed replaces the default instead of being added to it. After a result is shown (a calculator's "="), the next digit starts a new entry and an operator carries on from the result. Prefer "tap to select, tap again to place" over dragging.

The violet module:
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, BLACK, WHITE, rgb   # colours; rgb(r, g, b) makes others
s = violet.Screen()
s.fill(BACKGROUND)                    # clear the whole screen
s.header("Title")                     # draws "< Home" (x 28-188, y 84-142) and the title (y 166-226); Home taps are handled for you
s.rect(x, y, w, h, color, radius=0)   # filled rectangle, rounded when radius > 0
s.circle(cx, cy, r, color)            # filled circle
s.line(x0, y0, x1, y1, color, width=4)
s.text(x, y, "Hi", size=40, color=INK, bold=False, bg=None)            # x, y is the TOP-LEFT corner of the text; returns its width
s.text_center(x, y, w, "Hi", size=40, color=INK, bold=False, bg=None)  # centred between x and x + w, top at y
violet.text_width("Hi", size=40, bold=False)
s.button(x, y, w, h, "Label", bg=PANEL, ink=INK, size=40)              # a rounded box with a centred label (drawing only)
s.show()                              # put the drawing on the panel
for e in violet.events(): ...         # e.down: finger down at e.x, e.y; e.focus: redraw everything
                                      # e.move: the finger slid to e.x, e.y; e.up: it lifted (only for drawing or dragging apps)
for e in violet.events(timeout=0.5): ...   # e is None every 0.5 s without a touch (timers, animation)
violet.save("key", value)             # small JSON value kept across restarts (key up to 16 characters, value up to 4 KiB)
violet.load("key", default)
status, body = violet.https_request("GET", url)   # the ONLY way to the internet (no urllib, socket or requests); needs "net" in caps; raises OSError when offline; body is bytes
violet.beep(freq=880, ms=120, volume=0.3)         # a short tone on the speaker. An alarm, a timer that ends or a reminder MUST sound: beep several times, and again on each tick while it rings

Drawing rules:
- Draw only inside x 0..720 and y 260..1600. The header owns everything above y=260.
- Text sizes are 24, 32, 40, 48, 64, 88 and 120. Text is about 1.2 x size tall and each character about 0.55 x size wide: check that it fits its box. Pass bg= the colour behind the text when that is not the screen's fill colour.
- The font has ASCII letters, digits and punctuation plus × ÷ ° • … ← ↑ → ↓ only. No emoji, no card-suit or chess symbols: write letters instead (S H D C for suits, red or dark).
- Buttons are at least 120 px tall and text at least 32 px where there is room. Board cells and cards may be smaller, never under 64 px across.
- Drawing is paint: each call covers what earlier calls drew there. Draw a panel first and then the text on it, and never put a button or panel over a value drawn earlier. Give every number and label its own band of the screen, clear of the buttons (a size-120 number needs 150 px of height to itself).
- Do the arithmetic for every row and column: n items across need left + n x width + (n - 1) x gap <= 720, and the last row needs its y + height <= 1600. A control that is partly off the screen cannot be tapped.
- A list that can grow longer than its part of the screen shows a page of it, with Prev and Next buttons to reach the rest.

Program structure, always in this order:
1. Imports, constants and layout rectangles as (x, y, w, h).
2. new_state(): returns ALL of the app's state as one dict of plain JSON data (dicts, lists, numbers, strings, booleans, None; never tuples, sets or objects).
3. Logic functions. Each takes state first and changes or answers from it. They never draw and never call violet. A function that tries moves out (a computer opponent, a hint) works on copy.deepcopy(state) or undoes exactly the cell it set: it never leaves a placeholder in the real state. Each has a one-line docstring naming its arguments, what it returns and the shape of the data. The complete, real rules live here.
4. on_tap(state, x, y): what a tap at x, y does, by calling the logic functions. No drawing.
5. draw(s, state): redraws the whole screen from state (s.fill, s.header, ..., s.show()).
6. main(): loads the saved state or new_state(), draws, then loops over violet.events(): on e.focus draw; on e.down call on_tap, save, draw. Only an app the finger draws or drags in (a doodle pad, a slider) also handles e.move, by calling a logic function with e.x, e.y and drawing; every other app ignores e.move and e.up.
The screen is drawn once after each tap, so what a tap reveals must still be in state when on_tap returns: when something is shown only for a moment (a wrong pair of cards, a wrong answer), leave it showing and clear it at the start of the next tap.
7. if __name__ == "__main__": main()

Example of the structure (a different app from the one you will write):
```python
#!/bin/python3
"""Lights Out: tap a light to flip it and its neighbours; turn them all off."""
import random
import violet
from violet import BACKGROUND, PANEL, INK, ACCENT

N = 4
CELL = 150
GAP = 10
X0 = (720 - N * CELL - (N - 1) * GAP) // 2
Y0 = 420
NEW = (60, 1320, 600, 140)


def new_state():
    """A random solvable board: {"on": N rows of N booleans, "moves": int}."""
    state = {"on": [[False] * N for _ in range(N)], "moves": 0}
    for _ in range(8):
        flip(state, random.randrange(N), random.randrange(N))
    state["moves"] = 0
    return state


def flip(state, row, col):
    """Toggle the light at row, col and its four neighbours; adds one to state["moves"]."""
    for r, c in ((row, col), (row - 1, col), (row + 1, col), (row, col - 1), (row, col + 1)):
        if 0 <= r < N and 0 <= c < N:
            state["on"][r][c] = not state["on"][r][c]
    state["moves"] += 1


def solved(state):
    """True when every light is off."""
    return not any(any(row) for row in state["on"])


def cell_rect(row, col):
    """The (x, y, w, h) of the light at row, col."""
    return (X0 + col * (CELL + GAP), Y0 + row * (CELL + GAP), CELL, CELL)


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(NEW, x, y):
        state.clear()
        state.update(new_state())
    elif not solved(state):
        for row in range(N):
            for col in range(N):
                if hit(cell_rect(row, col), x, y):
                    flip(state, row, col)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Lights Out")
    status = "Solved in %d moves!" % state["moves"] if solved(state) else "Moves: %d" % state["moves"]
    s.text_center(0, 290, 720, status, size=48, bold=True)
    for row in range(N):
        for col in range(N):
            x, y, w, h = cell_rect(row, col)
            s.rect(x, y, w, h, ACCENT if state["on"][row][col] else PANEL, radius=20)
    s.button(*NEW, "New game", size=48)
    s.show()


def main():
    state = violet.load("lights", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("lights", state)
            draw(s, state)


if __name__ == "__main__":
    main()
```'''

BRIEF_PROMPT = '''\
A person said this to their phone's voice assistant:

"{request}"

Decide what app to build, following the system rules above. Anything the world decides (stock or crypto prices, weather, scores, exchange rates, news) is fetched from the internet by the app itself, on opening and on a Refresh button, with kind "net": never typed in by hand unless the person asks for that. The particular things the person names (their stocks, their cities, their items) are what the app starts with. People ask vaguely and expect the real, complete thing: "solitaire" means playable Klondike with a stock, a waste whose top card can be played to a pile or a foundation, seven tableau piles whose face-down cards turn over as they are uncovered, runs or parts of runs that move together, empty piles that take only a king and four foundations, not a demo or a simplified model.

Reply with ONE ```json block and nothing else. Its keys:
- "name": 1 to 12 characters, a-z and 0-9
- "title": the title shown on the phone
- "kind": "canvas-game" for games and anything drawn on a board; "net" when it needs the internet; "form" for everything else (calculators, lists, trackers, timers)
- "caps": ["net"] when kind is "net", otherwise []
- "summary": one short spoken sentence saying what the app does
- "behaviours": 4 to 8 short, concrete things the app does, saying how each is done by tapping. Between them they cover every place a tap can take something from and every place it can put it
- "checks": 3 to 6 exact rules of the app's logic that code can test, each with a concrete example

For example, for "a coin flip app":
```json
{{"name": "coinflip", "title": "Coin Flip", "kind": "form", "caps": [], "summary": "Flip a coin and keep count of heads and tails.", "behaviours": ["Tap Flip to toss the coin and show Heads or Tails in large letters", "The counts of heads and tails are shown and kept across restarts", "Tap Reset to set both counts to zero"], "checks": ["Each flip adds exactly one to heads or to tails: after 3 flips heads + tails is 3", "Reset makes both counts 0"]}}
```'''

DESIGN_PROMPT = '''\
Write the design notes for this app before any code, as plain text of at most 300 words:
1. State: every key of the dict new_state() returns, with the exact shape of its data.
2. Logic functions: name, arguments, what each returns or changes, and the exact rule it enforces. Where several items move or change together, say which item of the group is checked against the target (the one that lands on it) and that the whole group moves.
3. Screen: the pixel rectangle (x, y, w, h) of every region, with the arithmetic showing that it all fits in x 0..720, y 260..1600.
4. Taps: what a tap on each region does, in order of checking.
No code yet.'''

CODE_PROMPT = '''\
{more}Now write {title}. Follow the program structure exactly and implement every behaviour in full: no placeholders, no "TODO", no simplified rules. Output one ```python block with the complete main.py, starting with #!/bin/python3, and nothing else.'''

CONTINUE_PROMPT = '''\
Your reply was cut off. Continue the python code from exactly where it stopped. The last complete line was:
{last}
Output only the remaining lines in one ```python block, starting with the line after that one. Do not repeat earlier lines and do not explain.'''

RUNAWAY_PROMPT = '''\
That reply was a list of data that went on until it was cut off, with entries repeating, and never reached the program. Write the complete app again with at most 30 entries in any list of data (cards, words, questions), then the functions. Output one ```python block starting with #!/bin/python3, and nothing else.'''

COMPACT_PROMPT = '''\
That was too long to finish. Write the complete app again more compactly: keep every rule, but share drawing code in small helpers, drop comments and keep it under {lines} lines. Output one ```python block and nothing else.'''

TESTS_PROMPT = '''\
Now write tests that would catch a wrong rule in the logic you just wrote: 5 to 8 functions named test_..., using plain assert statements. The app's names are already in scope: no imports, no draw, no main, no violet. Only the names main.py defines exist: a helper a test needs (the point to tap for a key or a cell, taken from the app's own rectangle function or constants) is defined in this same block, above the tests.
- Each test builds a state with new_state(), sets only the fields it needs to a position that can really happen in use, acts, and asserts what the rules of the brief say must result (not what the code happens to do). Above each assert put a comment naming the rule.
- Test whole actions, not only yes/no helpers: most tests must call on_tap or the function that performs a complete move or update, then check the state after it. Include: an allowed action; a refused action that must leave the state unchanged; an action on several items at once if the app has one (a group, a run, a row, a whole list); what follows an action (score, turn, uncovered or new items, totals, win or end).
Keep each test under 12 lines. Output one ```python block and nothing else.'''

EDIT_TESTS_PROMPT = '''\
Now write tests that would catch a wrong rule in the app as it is after that change: 4 to 6 functions named test_..., using plain assert statements, at least two of them about what was just changed. The app's names are already in scope: no imports, no draw, no main, no violet, no network. Only the names main.py defines exist: a helper a test needs is defined in this same block, above the tests.
- Each test builds a state with new_state(), sets only the fields it needs to a position that can really happen in use, acts by calling on_tap or the function that performs a complete action, and asserts what must result. Above each assert put a comment naming the rule.
Keep each test under 12 lines. Output one ```python block and nothing else.'''

REPAIR_PROMPT = '''\
The app failed a check:
{failure}

Find the cause in main.py and fix it. Reply with one ```python block holding ONLY the corrected top-level definitions (whole functions or constants, with their unchanged names), not the whole file. No explanation.'''

MISSING_PROMPT = '''\
The app runs and draws correctly, but it does not yet do this:
{failure}

Add it. Reply with one ```python block holding ONLY the top-level definitions that change or are new (whole functions or constants; main too if it changes), not the whole file. Change nothing else. No explanation.'''

DRAWING_PROMPT = '''\
The app draws some things wrongly:
{failure}

Fix them in {names}, the layout constants, and any helper that works out a rectangle or a row's position (a number written inside such a helper is not changed by changing a constant). Reply with one ```python block holding ONLY what changes: the whole corrected {names}, such helpers, and the constants whose values change. Do not begin with #!/bin/python3 or the imports and do not send functions that stay as they are: a reply that repeats the file is cut off before the part that matters. No explanation.'''

REPAIR_TESTS_PROMPT = '''\
Some of your tests fail against your app:
{failure}

For each failing test decide from the rules which one is wrong. First write one line per test: "test_name: APP is wrong because ..." or "test_name: TEST is wrong because ..." (a test is wrong when its position cannot happen in play or its expected value does not follow from the rules; a test that only calls the app's functions on a fresh state has a real position). Then reply with one ```python block holding ONLY the corrected definitions: whole app functions that were wrong and whole test_ functions that were wrong. A corrected test still acts through the same functions (on_tap stays on_tap) and checks at least as much. Not the whole file.'''

TEST_HELPERS_PROMPT = '''\
Those tests cannot run: they use {names}, which neither main.py nor the tests define. Reply with one ```python block holding ONLY the missing definitions (each a few lines that work it out from the app's own functions and constants, to go above the tests), or the test_ functions rewritten to use the app's own names. No explanation.'''

LAYOUT_PROMPT = '''\
The screen is still drawn wrongly:
{failure}

Small moves are not fixing it, so lay the screen out again. First list every region top to bottom as "name: x, y, w, h" with the arithmetic (for a grid: columns x (width + gap) <= 720 and top + rows x (height + gap) <= 1600), making sure no two regions share pixels and everything is inside x 0..720, y 260..1600. If it does not all fit, make items smaller or drop a part the app can work without. Then reply with one ```python block holding the layout constants, draw, on_tap and any function that uses the rectangles, written to that list (whole definitions with their unchanged names; not the whole file).'''

REVIEW_PROMPT = '''\
The app runs. Now check it against the brief as its user would, by tapping. The behaviours were:
{behaviours}

For each number write one line, "N. DONE: the function that does it and the region tapped" or "N. MISSING: what cannot be done", and nothing else. DONE needs both: the rule is in the code in full, AND on_tap reaches it from a region that draw() shows. A simplified or placeholder version is MISSING.'''

REGENERATE_PROMPT = '''\
The app kept failing its checks, last with:
{failure}

Write the complete app again from the start, avoiding that. Output one ```python block with the complete main.py and nothing else.'''

NO_CODE_PROMPT = '''\
That reply had no code in it. Write the complete main.py now: one ```python block starting with #!/bin/python3, and nothing else.'''

REPLY_PROMPT = '''\
That reply could not be used: {failure}

Reply again with one ```python block holding ONLY the corrected top-level definitions (whole functions or constants, with their unchanged names).'''

EDIT_PROMPT = '''\
Change an app that is already on the phone.

The app: {title} (name "{name}"). main.py now:
```python
{code}
```

The change asked for: "{request}"

Reply with one ```python block holding ONLY the top-level definitions that change or are new (whole functions or constants), not the whole file; they replace the ones of the same name. Keep everything else working. No explanation.'''


# ---- Kits: helpers the builder inlines into main.py (the phone's violet.py stays as it ships) ----

KIT_MARK = "# ---- kit: cards (added by the builder) ----"

CARDS_KIT = KIT_MARK + '''
import random as _random
import violet as _violet


def new_deck():
    """A shuffled list of 52 cards, each {"rank": 1..13, "suit": "S"|"H"|"D"|"C", "up": False}."""
    deck = [{"rank": r, "suit": s, "up": False} for s in "SHDC" for r in range(1, 14)]
    _random.shuffle(deck)
    return deck


def is_red(card):
    """True for hearts and diamonds."""
    return card["suit"] in "HD"


def card_label(card):
    """The card's name: "A", "2" ... "10", "J", "Q", "K", then its suit letter ("10H")."""
    return {1: "A", 11: "J", 12: "Q", 13: "K"}.get(card["rank"], str(card["rank"])) + card["suit"]


def stacks_down(card, onto):
    """True when `card` may go on the face-up card `onto` in a column built down in alternating colours."""
    return onto["up"] and card["rank"] == onto["rank"] - 1 and is_red(card) != is_red(onto)


def is_run(cards):
    """True when `cards` (lowest in the column first) are all face up and each stacks_down on the one before."""
    return bool(cards) and all(c["up"] for c in cards) and all(stacks_down(b, a) for a, b in zip(cards, cards[1:]))


def fan_rect(x, y, w, h, step, i):
    """The (x, y, w, h) of card i of a column fanned downward from x, y, `step` pixels between cards."""
    return (x, y + i * step, w, h)


def fan_hit(x, y, w, h, step, count, px, py):
    """The index of the card under the point px, py in a fanned column of `count` cards, or -1.
    Cards overlap, so this is the topmost card there: the last one whose rectangle holds the point."""
    for i in range(count - 1, -1, -1):
        if x <= px < x + w and y + i * step <= py < y + i * step + h:
            return i
    return -1


def draw_card(s, x, y, w, h, card, selected=False):
    """Draw `card` in the rectangle: its face when card["up"], else its back; None draws an empty place."""
    if card is None:
        s.rect(x, y, w, h, _violet.PANEL, radius=10)
        return
    s.rect(x, y, w, h, _violet.ACCENT if selected else _violet.MUTED, radius=10)
    if not card["up"]:
        s.rect(x + 4, y + 4, w - 8, h - 8, _violet.rgb(0x4A, 0x3C, 0x78), radius=8)
        return
    s.rect(x + 4, y + 4, w - 8, h - 8, _violet.WHITE, radius=8)
    s.text(x + 9, y + 6, card_label(card), size=32, color=_violet.RED if is_red(card) else _violet.BLACK,
           bold=True, bg=_violet.WHITE)
# ---- end kit ----
'''

CARDS_KIT_REMINDER = "The card helpers (new_deck, is_red, card_label, stacks_down, is_run, fan_rect, fan_hit, draw_card) are already in main.py: call them, and do not define them again. "

CARDS_KIT_DOC = '''\
This is a card game, so these helpers are ALREADY defined at the top of main.py. Call them; do not write, import or change them:
- new_deck(): a shuffled list of 52 cards, each {"rank": 1..13, "suit": "S"|"H"|"D"|"C", "up": False}. Set card["up"] = True to turn a card face up.
- is_red(card), card_label(card) ("10H", "KS")
- stacks_down(card, onto): True when card may go on the face-up card `onto` in a column built down in alternating colours.
- is_run(cards): True when cards (lowest in the column first) are all face up and each stacks_down on the one before.
- fan_rect(x, y, w, h, step, i): the rectangle of card i of a column fanned downward; use a step of 44 or more.
- fan_hit(x, y, w, h, step, count, px, py): the index of the topmost card under a point in such a column, or -1.
- draw_card(s, x, y, w, h, card, selected=False): draws a face-up card, a face-down back, or an empty place for None.
Every pile is a list with its lowest card first and its top card last. When a group of cards moves, the card checked against the target is the FIRST of the group, and the whole group moves. Tapping a face-up card in a fanned column picks up that card and the cards lying on it (from fan_hit's index to the end of the pile), so part of a run can be moved.

'''
