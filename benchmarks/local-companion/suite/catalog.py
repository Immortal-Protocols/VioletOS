"""36-app evaluation and tuning battery for the local Violet companion.

Split strictly into:
  - 24 Train/Tuning apps (12 Python, 12 Rust) used to tune prompts, SDK, linter, and LoRA.
  - 12 Holdout apps (6 Python, 6 Rust) reserved strictly for milestone evaluation.

Stratified into 4 tiers:
  - Tier 1 (12 apps: 8 train, 4 holdout): Simple single-screen apps, < 10 s target.
  - Tier 2 (10 apps: 6 train, 4 holdout): Stateful / multi-view / persistent, 10-18 s target.
  - Tier 3 (8 apps: 6 train, 2 holdout): Hard / crash-safe journals / canvas games, 15-30 s target.
  - Tier 4 (6 apps: 4 train, 2 holdout): Revisions of existing apps & capability manifests, < 15 s target.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Callable


@dataclass(frozen=True)
class AppSpec:
    name: str
    title: str
    split: str          # "train" | "holdout"
    tier: int           # 1 | 2 | 3 | 4
    lang: str           # "python" | "rust"
    target_s: float
    prompt: str
    buttons: tuple[str, ...]
    # Deterministic state oracle: (state_dict, button_label) -> None; status_fn(state_dict) -> str
    init_state: Callable[[], dict]
    step_fn: Callable[[dict, str], None]
    status_fn: Callable[[dict], str]
    sessions: tuple[tuple[str, ...], ...]
    persistent: bool = True
    crash_safe: bool = False
    caps: tuple[str, ...] = ()
    allow_audio: bool = False
    seed_code: str | None = None
    http_fixture: str | None = None
    notes: str = ""


# ---------------------------------------------------------------------------
# Deterministic state oracles (used by both Python and Rust behavioral judges)
# ---------------------------------------------------------------------------

def _counter_step(st, b):
    if b == "Add":
        st["n"] += 1
    elif b == "Undo":
        st["n"] = max(0, st["n"] - 1)


def _tip_step(st, b):
    if b == "+$10":
        st["bill"] += 10
    elif b == "-$10":
        st["bill"] = max(0, st["bill"] - 10)
    elif b == "15%":
        st["pct"] = 15
    elif b == "20%":
        st["pct"] = 20


def _tip_status(st):
    tip = st["bill"] * st["pct"] // 100
    return f"Bill ${st['bill']} Tip ${tip} Total ${st['bill'] + tip}"


def _unit_step(st, b):
    if b == "+5":
        st["val"] += 5
    elif b == "-5":
        st["val"] -= 5
    elif b == "Swap":
        st["mode"] = "F" if st["mode"] == "C" else "C"


def _unit_status(st):
    if st["mode"] == "C":
        f = round(st["val"] * 9 / 5 + 32)
        return f"{st['val']}C = {f}F"
    c = round((st["val"] - 32) * 5 / 9)
    return f"{st['val']}F = {c}C"


def _dice_step(st, b):
    if b == "D6":
        st["sides"] = 6
        st["rolls"] += 1
    elif b == "D20":
        st["sides"] = 20
        st["rolls"] += 1
    elif b == "Reset":
        st["rolls"] = 0


def _score_step(st, b):
    if b == "A +1":
        st["a"] += 1
    elif b == "B +1":
        st["b"] += 1
    elif b == "Reset":
        st["a"] = st["b"] = 0


def _pomo_step(st, b):
    if b == "Start/Pause":
        st["running"] = not st["running"]
    elif b == "Mode":
        st["mode"] = "Break" if st["mode"] == "Work" else "Work"
        st["running"] = False
    elif b == "Reset":
        st["running"] = False


def _stopwatch_step(st, b):
    if b == "Start/Pause":
        st["running"] = not st["running"]
    elif b == "Lap":
        if st["running"]:
            st["laps"] += 1
    elif b == "Reset":
        st["running"] = False
        st["laps"] = 0


def _breath_step(st, b):
    phases = ("Inhale", "Hold", "Exhale")
    if b == "Next Phase":
        st["idx"] = (st["idx"] + 1) % 3
        if st["idx"] == 0:
            st["cycles"] += 1
    elif b == "Reset":
        st["idx"] = 0
        st["cycles"] = 0


def _habit_step(st, b):
    if b == "Done":
        st["done"] += 1
    elif b == "Reset":
        st["done"] = 0


def _split_step(st, b):
    if b == "+$20":
        st["total"] += 20
    elif b == "+Person":
        st["people"] += 1
    elif b == "-Person":
        st["people"] = max(1, st["people"] - 1)


def _metro_step(st, b):
    if b == "+10 BPM":
        st["bpm"] = min(200, st["bpm"] + 10)
    elif b == "-10 BPM":
        st["bpm"] = max(40, st["bpm"] - 10)
    elif b == "Toggle":
        st["on"] = not st["on"]


def _tally_step(st, b):
    if b == "+1":
        st["n"] += 1
    elif b == "Reset":
        st["n"] = 0


def _playlist_step(st, b):
    if b == "Next":
        st["track"] = (st["track"] + 1) % 3
    elif b == "Back":
        st["track"] = (st["track"] - 1) % 3
    elif b == "Toggle":
        st["playing"] = not st["playing"]


def _outbox_step(st, b):
    if b == "Add":
        st["q"].append(st["next"])
        st["next"] += 1
    elif b == "Undo":
        if st["q"]:
            st["q"].pop()
    elif b == "Send":
        if st["q"]:
            st["q"].pop(0)
            st["sent"] += 1


def _grocery_step(st, b):
    if b == "Milk":
        st["milk"] = not st["milk"]
    elif b == "Bread":
        st["bread"] = not st["bread"]
    elif b == "Eggs":
        st["eggs"] = not st["eggs"]
    elif b == "Clear":
        st["milk"] = st["bread"] = st["eggs"] = False


def _flash_step(st, b):
    if b == "Flip":
        st["flipped"] = not st["flipped"]
    elif b == "Got It":
        st["score"] += 1
        st["card"] = (st["card"] + 1) % 3
        st["flipped"] = False
    elif b == "Next":
        st["card"] = (st["card"] + 1) % 3
        st["flipped"] = False


def _expense_step(st, b):
    if b == "Food $10":
        st["food"] += 10
    elif b == "Transit $5":
        st["transit"] += 5
    elif b == "Clear":
        st["food"] = st["transit"] = 0


def _workout_step(st, b):
    if b == "+Set":
        st["sets"] += 1
        st["reps"] += 10
    elif b == "+5 Reps":
        st["reps"] += 5
    elif b == "Reset":
        st["sets"] = st["reps"] = 0


def _water_step(st, b):
    if b == "+250ml":
        st["ml"] += 250
    elif b == "-250ml":
        st["ml"] = max(0, st["ml"] - 250)
    elif b == "Reset":
        st["ml"] = 0


def _multitimer_step(st, b):
    if b == "Tea 3m":
        st["sel"] = "Tea"
        st["mins"] = 3
    elif b == "Eggs 7m":
        st["sel"] = "Eggs"
        st["mins"] = 7
    elif b == "Toggle":
        st["running"] = not st["running"]


def _budget_step(st, b):
    if b == "Spend $15":
        st["left"] = max(0, st["left"] - 15)
    elif b == "Add $20":
        st["left"] += 20
    elif b == "Reset":
        st["left"] = 100


def _kanban_step(st, b):
    if b == "Add Task":
        st["todo"] += 1
    elif b == "Start":
        if st["todo"] > 0:
            st["todo"] -= 1
            st["doing"] += 1
    elif b == "Finish":
        if st["doing"] > 0:
            st["doing"] -= 1
            st["done"] += 1


def _stock_step(st, b):
    if b == "Hold" and st["free"] > 0:
        st["free"] -= 1
        st["held"] += 1
    elif b == "Release" and st["held"] > 0:
        st["held"] -= 1
        st["free"] += 1
    elif b == "Sell" and st["held"] > 0:
        st["held"] -= 1
        st["sold"] += 1
    elif b == "Return" and st["sold"] > 0:
        st["sold"] -= 1
        st["free"] += 1


def _ledger_step(st, b):
    if b == "+10":
        st["undo"].append(st["bal"])
        st["bal"] += 10
        st["redo"].clear()
    elif b == "-5":
        st["undo"].append(st["bal"])
        st["bal"] -= 5
        st["redo"].clear()
    elif b == "Undo" and st["undo"]:
        st["redo"].append(st["bal"])
        st["bal"] = st["undo"].pop()
    elif b == "Redo" and st["redo"]:
        st["undo"].append(st["bal"])
        st["bal"] = st["redo"].pop()


def _dispatch_step(st, b):
    if b == "New":
        st["q"].append(st["next"])
        st["next"] += 1
    elif b == "Ack" and st["q"]:
        tid = st["q"].pop(0)
        st["done"].append(tid)
    elif b == "Drop" and st["q"]:
        st["q"].pop(0)


def _reaction_step(st, b):
    if b == "Hit":
        st["hits"] += 1
    elif b == "Reset":
        st["hits"] = 0


def _puzzle_step(st, b):
    if b == "Move":
        st["moves"] += 1
    elif b == "Reset":
        st["moves"] = 0


def _sketch_step(st, b):
    colors = ("Ink", "Accent", "Green")
    if b == "Color":
        st["cidx"] = (st["cidx"] + 1) % 3
    elif b == "Clear":
        st["strokes"] = 0
    elif b == "Stamp":
        st["strokes"] += 1


def _transfer_step(st, b):
    if b == "A->B" and st["a"] > 0:
        st["a"] -= 1
        st["b"] += 1
    elif b == "B->A" and st["b"] > 0:
        st["b"] -= 1
        st["a"] += 1
    elif b == "Restock A":
        st["a"] += 2


def _pong_step(st, b):
    if b == "Left":
        st["x"] = max(0, st["x"] - 1)
    elif b == "Right":
        st["x"] = min(4, st["x"] + 1)
    elif b == "Serve":
        st["serving"] = True


def _rev_theme_step(st, b):
    if b == "+1":
        st["n"] += 1
    elif b == "Theme":
        st["theme"] = "Light" if st["theme"] == "Dark" else "Dark"


def _rev_confirm_step(st, b):
    if b == "+1":
        st["n"] += 1
        st["confirm"] = False
    elif b == "Reset":
        if st["confirm"]:
            st["n"] = 0
            st["confirm"] = False
        else:
            st["confirm"] = True


def _net_step(st, b):
    if b == "Fetch":
        st["tries"] += 1


def _audio_step(st, b):
    if b == "Low":
        st["last"] = "Low"
    elif b == "High":
        st["last"] = "High"


def _rev_undo_step(st, b):
    if b == "+1":
        st["n"] += 1
    elif b == "Undo":
        st["n"] = max(0, st["n"] - 1)


def _weather_step(st, b):
    if b == "Refresh":
        st["status"] = "SF 18C Wind 12"


def _fx_step(st, b):
    if b == "Refresh":
        st["status"] = "1 USD = 0.92 EUR"


def _iss_step(st, b):
    if b == "Refresh":
        st["status"] = "ISS 37.8,-122.4"


def _quote_step(st, b):
    if b == "New Quote":
        st["status"] = "Stay curious."


def _forecast_step(st, b):
    if b == "Refresh":
        st["status"] = "NYC 14C"


def _btc_step(st, b):
    if b == "Refresh":
        st["status"] = "BTC $95000"


SEED_TALLY_PY = '''#!/bin/python3
import violet
from violet import ui, Journal

store = Journal("revtheme", {"n": 0})

def view(s):
    return ui.Column(
        ui.Card(ui.Label("Count", muted=True), ui.BigNumber(f"Count {s['n']}")),
        ui.Button("+1", primary=True, on_tap=lambda: (s.__setitem__("n", s["n"] + 1), store.save(s))),
    )

ui.run("Theme Tally", store, view)
'''

SEED_TALLY_UNDO_PY = '''#!/bin/python3
import violet
from violet import ui, Journal

store = Journal("revundo", {"n": 0})

def view(s):
    return ui.Column(
        ui.Card(ui.Label("Count", muted=True), ui.BigNumber(f"Count {s['n']}")),
        ui.Button("+1", primary=True, on_tap=lambda: (s.__setitem__("n", s["n"] + 1), store.save(s))),
    )

ui.run("Undo Tally", store, view)
'''

SEED_CONFIRM_RS = '''use violet::ui::{self, App};
use violet::store::Journal;

#[derive(Clone)]
struct State { n: i32 }

fn main() {
    let mut j = Journal::new("revconf");
    let st = State { n: j.load_i32(0) };
    App::run("Confirm Tally", st, |ui, s| {
        ui.card_stat("Count", &format!("Count {}", s.n));
        if ui.primary_button("+1") {
            s.n += 1;
            j.save_i32(s.n);
        }
    });
}
'''


APPS: tuple[AppSpec, ...] = (
    # ==================== TIER 1: TRAIN (8 apps: 4 Py, 4 Rs) ====================
    AppSpec(
        name="counter", title="Pocket Counter", split="train", tier=1, lang="python", target_s=10.0,
        prompt="Build a counter starting at 0. Show exact status 'Count N' (e.g. 'Count 0'). Buttons: 'Add' (+1) and 'Undo' (-1, floor 0). Persist count across restarts.",
        buttons=("Add", "Undo"),
        init_state=lambda: {"n": 0},
        step_fn=_counter_step,
        status_fn=lambda s: f"Count {s['n']}",
        sessions=(("Undo", "Add", "Add"), ("Undo", "Undo", "Undo")),
    ),
    AppSpec(
        name="tipcalc", title="Tip Calc", split="train", tier=1, lang="python", target_s=10.0,
        prompt="Build a tip calculator starting at bill=$40, tip=15%. Show exact status 'Bill $B Tip $T Total $X' (integer math: tip = bill * pct // 100). Buttons: '+$10', '-$10' (floor 0), '15%', '20%'. Persist bill and pct.",
        buttons=("+$10", "-$10", "15%", "20%"),
        init_state=lambda: {"bill": 40, "pct": 15},
        step_fn=_tip_step,
        status_fn=_tip_status,
        sessions=(("+$10", "20%"), ("-$10", "15%")),
    ),
    AppSpec(
        name="unitconv", title="Temp Convert", split="train", tier=1, lang="python", target_s=10.0,
        prompt="Build a temperature converter starting at 20 in mode C. Show exact status '20C = 68F' (in C mode: F=round(val*9/5+32)) or '20F = -7C' (in F mode: C=round((val-32)*5/9)). Buttons: '+5', '-5', 'Swap'. Persist value and mode.",
        buttons=("+5", "-5", "Swap"),
        init_state=lambda: {"val": 20, "mode": "C"},
        step_fn=_unit_step,
        status_fn=_unit_status,
        sessions=(("+5", "Swap"), ("-5", "Swap")),
    ),
    AppSpec(
        name="diceroll", title="Dice Roller", split="train", tier=1, lang="python", target_s=10.0,
        prompt="Build a dice roller starting at sides=6, rolls=0. Show exact status 'D{sides} Rolls {rolls}'. Buttons: 'D6' (set sides=6, rolls+=1), 'D20' (set sides=20, rolls+=1), 'Reset' (rolls=0). Persist sides and rolls.",
        buttons=("D6", "D20", "Reset"),
        init_state=lambda: {"sides": 6, "rolls": 0},
        step_fn=_dice_step,
        status_fn=lambda s: f"D{s['sides']} Rolls {s['rolls']}",
        sessions=(("D6", "D20", "D20"), ("Reset", "D6")),
    ),
    AppSpec(
        name="scorekeep", title="Scorekeeper", split="train", tier=1, lang="rust", target_s=10.0,
        prompt="Build a 2-player Rust scorekeeper starting at A=0, B=0. Show exact status 'A 0 - 0 B'. Buttons: 'A +1', 'B +1', 'Reset'. Persist scores across restarts.",
        buttons=("A +1", "B +1", "Reset"),
        init_state=lambda: {"a": 0, "b": 0},
        step_fn=_score_step,
        status_fn=lambda s: f"A {s['a']} - {s['b']} B",
        sessions=(("A +1", "A +1", "B +1"), ("Reset", "B +1")),
    ),
    AppSpec(
        name="pomodoro", title="Pomodoro", split="train", tier=1, lang="rust", target_s=10.0,
        prompt="Build a Rust Pomodoro timer starting in Work mode, paused. Show exact status '{Work|Break} {Running|Paused}'. Buttons: 'Start/Pause', 'Mode' (toggles Work/Break and pauses), 'Reset' (pauses). Persist mode across restarts, always launch Paused.",
        buttons=("Start/Pause", "Mode", "Reset"),
        init_state=lambda: {"mode": "Work", "running": False},
        step_fn=_pomo_step,
        status_fn=lambda s: f"{s['mode']} {'Running' if s['running'] else 'Paused'}",
        sessions=(("Start/Pause", "Mode"), ("Start/Pause", "Reset")),
        persistent=False,
    ),
    AppSpec(
        name="lapwatch", title="Lap Watch", split="train", tier=1, lang="rust", target_s=10.0,
        prompt="Build a Rust stopwatch with lap counter starting Paused, laps=0. Show exact status '{Running|Paused} Laps {laps}'. Buttons: 'Start/Pause', 'Lap' (increments laps only while Running), 'Reset' (pauses and sets laps=0). Persist laps.",
        buttons=("Start/Pause", "Lap", "Reset"),
        init_state=lambda: {"running": False, "laps": 0},
        step_fn=_stopwatch_step,
        status_fn=lambda s: f"{'Running' if s['running'] else 'Paused'} Laps {s['laps']}",
        sessions=(("Lap", "Start/Pause", "Lap", "Lap"), ("Reset",)),
        persistent=False,
    ),
    AppSpec(
        name="breathe", title="Breath Pacer", split="train", tier=1, lang="rust", target_s=10.0,
        prompt="Build a Rust breathing pacer cycling phases Inhale -> Hold -> Exhale (starting Inhale, cycles=0; wrapping to Inhale increments cycles). Show exact status '{phase} Cycles {cycles}'. Buttons: 'Next Phase', 'Reset'. Persist phase index and cycles.",
        buttons=("Next Phase", "Reset"),
        init_state=lambda: {"idx": 0, "cycles": 0},
        step_fn=_breath_step,
        status_fn=lambda s: f"{('Inhale', 'Hold', 'Exhale')[s['idx']]} Cycles {s['cycles']}",
        sessions=(("Next Phase", "Next Phase", "Next Phase"), ("Next Phase", "Reset")),
    ),

    # ==================== TIER 1: HOLDOUT (4 apps: 2 Py, 2 Rs) ====================
    AppSpec(
        name="habittally", title="Habit Tally", split="holdout", tier=1, lang="python", target_s=10.0,
        prompt="Build a daily habit tally starting at 0. Show exact status 'Done {n}'. Buttons: 'Done' (+1) and 'Reset' (0). Persist across restarts.",
        buttons=("Done", "Reset"),
        init_state=lambda: {"done": 0},
        step_fn=_habit_step,
        status_fn=lambda s: f"Done {s['done']}",
        sessions=(("Done", "Done"), ("Done", "Reset")),
    ),
    AppSpec(
        name="billsplit", title="Bill Split", split="holdout", tier=1, lang="python", target_s=10.0,
        prompt="Build a bill splitter starting at total=$60, people=2. Show exact status 'Total ${total} Split {people} Each ${total // people}'. Buttons: '+$20', '+Person', '-Person' (min 1). Persist total and people.",
        buttons=("+$20", "+Person", "-Person"),
        init_state=lambda: {"total": 60, "people": 2},
        step_fn=_split_step,
        status_fn=lambda s: f"Total ${s['total']} Split {s['people']} Each ${s['total'] // s['people']}",
        sessions=(("+$20", "+Person"), ("-Person", "-Person")),
    ),
    AppSpec(
        name="metronome", title="Metronome", split="holdout", tier=1, lang="rust", target_s=10.0,
        prompt="Build a Rust metronome starting at 120 BPM, Off. Show exact status '{bpm} BPM {On|Off}'. Buttons: '+10 BPM' (max 200), '-10 BPM' (min 40), 'Toggle'. Persist bpm across restarts (start Off).",
        buttons=("+10 BPM", "-10 BPM", "Toggle"),
        init_state=lambda: {"bpm": 120, "on": False},
        step_fn=_metro_step,
        status_fn=lambda s: f"{s['bpm']} BPM {'On' if s['on'] else 'Off'}",
        sessions=(("+10 BPM", "Toggle"), ("-10 BPM", "-10 BPM")),
        persistent=False,
    ),
    AppSpec(
        name="tapcount", title="Tap Counter", split="holdout", tier=1, lang="rust", target_s=10.0,
        prompt="Build a Rust tap counter starting at 0. Show exact status 'Taps {n}'. Buttons: '+1' and 'Reset'. Persist across restarts.",
        buttons=("+1", "Reset"),
        init_state=lambda: {"n": 0},
        step_fn=_tally_step,
        status_fn=lambda s: f"Taps {s['n']}",
        sessions=(("+1", "+1", "+1"), ("Reset", "+1")),
    ),

    # ==================== TIER 2: TRAIN (6 apps: 4 Py, 2 Rs) ====================
    AppSpec(
        name="playlist", title="Pocket Playlist", split="train", tier=2, lang="python", target_s=18.0,
        prompt="Three fixed tracks Dawn, Drift, Echo. Start Dawn paused. Next cycles forward preserving playing; Back cycles reverse; Toggle flips playing. Persist selected track across restarts but always start paused. Show exact status '{track} {playing|paused}'. Buttons: 'Next', 'Toggle', 'Back'. Silent.",
        buttons=("Next", "Toggle", "Back"),
        init_state=lambda: {"track": 0, "playing": False},
        step_fn=_playlist_step,
        status_fn=lambda s: f"{('Dawn', 'Drift', 'Echo')[s['track']]} {'playing' if s['playing'] else 'paused'}",
        sessions=(("Back", "Toggle", "Next", "Next"), ("Toggle", "Back")),
        persistent=False,
    ),
    AppSpec(
        name="outbox", title="Pocket Outbox", split="train", tier=2, lang="python", target_s=18.0,
        prompt="FIFO outbox starting next=1, pending=[], sent=0. Add appends next and increments next; Undo removes newest pending; Send removes oldest pending and increments sent. Show exact status 'Next {next} | Head {head_or_0} | Pending {len} | Sent {sent}'. Buttons: 'Add', 'Undo', 'Send'. Persist all state.",
        buttons=("Add", "Undo", "Send"),
        init_state=lambda: {"next": 1, "q": [], "sent": 0},
        step_fn=_outbox_step,
        status_fn=lambda s: f"Next {s['next']} | Head {s['q'][0] if s['q'] else 0} | Pending {len(s['q'])} | Sent {s['sent']}",
        sessions=(("Send", "Add", "Add"), ("Add", "Undo", "Send"), ("Send", "Send", "Add")),
    ),
    AppSpec(
        name="grocery", title="Grocery List", split="train", tier=2, lang="python", target_s=18.0,
        prompt="Build a 3-item grocery checklist (Milk, Bread, Eggs), all unchecked initially. Buttons: 'Milk', 'Bread', 'Eggs' (each toggles its item) and 'Clear' (unchecks all). Show exact status 'Checked {count}/3'. Persist across restarts.",
        buttons=("Milk", "Bread", "Eggs", "Clear"),
        init_state=lambda: {"milk": False, "bread": False, "eggs": False},
        step_fn=_grocery_step,
        status_fn=lambda s: f"Checked {int(s['milk']) + int(s['bread']) + int(s['eggs'])}/3",
        sessions=(("Milk", "Eggs"), ("Milk", "Bread", "Clear")),
    ),
    AppSpec(
        name="flashcard", title="Flashcards", split="train", tier=2, lang="rust", target_s=18.0,
        prompt="Build a Rust 3-card flashcard deck (cards 1..3, starting card 1 Front, score=0). Buttons: 'Flip' (toggles Front/Back), 'Got It' (score+=1, next card wraps 1..3, Front), 'Next' (next card wraps 1..3, Front). Show exact status 'Card {1..3} {Front|Back} Score {score}'. Persist card and score.",
        buttons=("Flip", "Got It", "Next"),
        init_state=lambda: {"card": 0, "flipped": False, "score": 0},
        step_fn=_flash_step,
        status_fn=lambda s: f"Card {s['card'] + 1} {'Back' if s['flipped'] else 'Front'} Score {s['score']}",
        sessions=(("Flip", "Got It", "Next"), ("Got It",)),
    ),
    AppSpec(
        name="expenses", title="Expenses", split="train", tier=2, lang="rust", target_s=18.0,
        prompt="Build a Rust expense tracker starting food=0, transit=0. Buttons: 'Food $10' (+10 food), 'Transit $5' (+5 transit), 'Clear' (both 0). Show exact status 'Food ${food} Transit ${transit} Total ${total}'. Persist across restarts.",
        buttons=("Food $10", "Transit $5", "Clear"),
        init_state=lambda: {"food": 0, "transit": 0},
        step_fn=_expense_step,
        status_fn=lambda s: f"Food ${s['food']} Transit ${s['transit']} Total ${s['food'] + s['transit']}",
        sessions=(("Food $10", "Transit $5", "Food $10"), ("Clear", "Transit $5")),
    ),
    AppSpec(
        name="workout", title="Workout Log", split="train", tier=2, lang="rust", target_s=18.0,
        prompt="Build a Rust workout logger starting sets=0, reps=0. Buttons: '+Set' (sets+=1, reps+=10), '+5 Reps' (reps+=5), 'Reset' (both 0). Show exact status 'Sets {sets} Reps {reps}'. Persist across restarts.",
        buttons=("+Set", "+5 Reps", "Reset"),
        init_state=lambda: {"sets": 0, "reps": 0},
        step_fn=_workout_step,
        status_fn=lambda s: f"Sets {s['sets']} Reps {s['reps']}",
        sessions=(("+Set", "+5 Reps", "+Set"), ("Reset", "+Set")),
    ),

    # ==================== TIER 2: HOLDOUT (4 apps: 2 Py, 2 Rs) ====================
    AppSpec(
        name="waterlog", title="Water Log", split="holdout", tier=2, lang="python", target_s=18.0,
        prompt="Build a daily water tracker starting at 0ml. Buttons: '+250ml', '-250ml' (floor 0), 'Reset' (0). Show exact status 'Water {ml}ml'. Persist across restarts.",
        buttons=("+250ml", "-250ml", "Reset"),
        init_state=lambda: {"ml": 0},
        step_fn=_water_step,
        status_fn=lambda s: f"Water {s['ml']}ml",
        sessions=(("+250ml", "+250ml", "-250ml"), ("+250ml", "Reset")),
    ),
    AppSpec(
        name="multitimer", title="Preset Timer", split="holdout", tier=2, lang="python", target_s=18.0,
        prompt="Build a preset timer switcher starting Tea 3m Paused. Buttons: 'Tea 3m', 'Eggs 7m', 'Toggle' (Running/Paused). Show exact status '{sel} {mins}m {Running|Paused}'. Persist selected preset (always start Paused).",
        buttons=("Tea 3m", "Eggs 7m", "Toggle"),
        init_state=lambda: {"sel": "Tea", "mins": 3, "running": False},
        step_fn=_multitimer_step,
        status_fn=lambda s: f"{s['sel']} {s['mins']}m {'Running' if s['running'] else 'Paused'}",
        sessions=(("Eggs 7m", "Toggle"), ("Tea 3m",)),
        persistent=False,
    ),
    AppSpec(
        name="budgetenv", title="Budget", split="holdout", tier=2, lang="rust", target_s=18.0,
        prompt="Build a Rust budget envelope starting at $100 left. Buttons: 'Spend $15' (floor 0), 'Add $20', 'Reset' ($100). Show exact status 'Left ${left}'. Persist across restarts.",
        buttons=("Spend $15", "Add $20", "Reset"),
        init_state=lambda: {"left": 100},
        step_fn=_budget_step,
        status_fn=lambda s: f"Left ${s['left']}",
        sessions=(("Spend $15", "Spend $15", "Add $20"), ("Reset", "Spend $15")),
    ),
    AppSpec(
        name="kanban", title="Mini Kanban", split="holdout", tier=2, lang="rust", target_s=18.0,
        prompt="Build a Rust 3-column mini-kanban starting todo=0, doing=0, done=0. Buttons: 'Add Task' (todo+=1), 'Start' (move 1 todo->doing if available), 'Finish' (move 1 doing->done if available). Show exact status 'Todo {todo} Doing {doing} Done {done}'. Persist across restarts.",
        buttons=("Add Task", "Start", "Finish"),
        init_state=lambda: {"todo": 0, "doing": 0, "done": 0},
        step_fn=_kanban_step,
        status_fn=lambda s: f"Todo {s['todo']} Doing {s['doing']} Done {s['done']}",
        sessions=(("Add Task", "Add Task", "Start", "Finish"), ("Start", "Finish")),
    ),

    # ==================== TIER 3: TRAIN (6 apps: 3 Py, 3 Rs) ====================
    AppSpec(
        name="stock", title="Stock Desk", split="train", tier=3, lang="python", target_s=30.0,
        prompt="Stock reservation desk: start free=4, held=0, sold=0. Hold moves 1 free->held, Release 1 held->free, Sell 1 held->sold, Return 1 sold->free (no-op if source is 0). Show exact status 'Free {free} Held {held} Sold {sold}'. Buttons: 'Hold', 'Release', 'Sell', 'Return'. Use crash-safe alternating Journal persistence so truncated writes recover the last completed action.",
        buttons=("Hold", "Release", "Sell", "Return"),
        init_state=lambda: {"free": 4, "held": 0, "sold": 0},
        step_fn=_stock_step,
        status_fn=lambda s: f"Free {s['free']} Held {s['held']} Sold {s['sold']}",
        sessions=(("Hold", "Hold", "Sell", "Return"), ("Hold", "Release")),
        crash_safe=True,
    ),
    AppSpec(
        name="ledger", title="Undo Ledger", split="train", tier=3, lang="python", target_s=30.0,
        prompt="Ledger with persistent undo/redo: start balance=0, undo=[], redo=[]. '+10' adds 10 (clears redo), '-5' subtracts 5 (clears redo), 'Undo' restores previous balance, 'Redo' reapplies undone balance. Show exact status 'Bal {bal} Undo {len(undo)} Redo {len(redo)}'. Buttons: '+10', '-5', 'Undo', 'Redo'. Use crash-safe Journal persistence.",
        buttons=("+10", "-5", "Undo", "Redo"),
        init_state=lambda: {"bal": 0, "undo": [], "redo": []},
        step_fn=_ledger_step,
        status_fn=lambda s: f"Bal {s['bal']} Undo {len(s['undo'])} Redo {len(s['redo'])}",
        sessions=(("+10", "+10", "-5", "Undo"), ("Redo", "Undo", "+10")),
        crash_safe=True,
    ),
    AppSpec(
        name="dispatch", title="Ticket Dispatch", split="train", tier=3, lang="python", target_s=30.0,
        prompt="Ticket dispatch queue: start next=1, q=[], done=[]. 'New' queues next and increments next; 'Ack' moves head of q to done; 'Drop' discards head of q. Show exact status 'Queue {len(q)} Done {len(done)} Next {next}'. Buttons: 'New', 'Ack', 'Drop'. Use crash-safe Journal persistence.",
        buttons=("New", "Ack", "Drop"),
        init_state=lambda: {"next": 1, "q": [], "done": []},
        step_fn=_dispatch_step,
        status_fn=lambda s: f"Queue {len(s['q'])} Done {len(s['done'])} Next {s['next']}",
        sessions=(("New", "New", "Ack"), ("New", "Drop", "Ack")),
        crash_safe=True,
    ),
    AppSpec(
        name="reactgame", title="Tap Target", split="train", tier=3, lang="rust", target_s=30.0,
        prompt="Build a Rust tap-target reaction game with a drawn target canvas area plus buttons 'Hit' (increments hits) and 'Reset' (hits=0). Show exact status 'Hits {hits}'. Persist hits.",
        buttons=("Hit", "Reset"),
        init_state=lambda: {"hits": 0},
        step_fn=_reaction_step,
        status_fn=lambda s: f"Hits {s['hits']}",
        sessions=(("Hit", "Hit", "Hit"), ("Reset", "Hit")),
    ),
    AppSpec(
        name="slide15", title="Slide Puzzle", split="train", tier=3, lang="rust", target_s=30.0,
        prompt="Build a Rust sliding-tile puzzle screen drawing a 3x3 board plus buttons 'Move' (increments moves and shifts a tile) and 'Reset' (moves=0). Show exact status 'Moves {moves}'. Persist moves.",
        buttons=("Move", "Reset"),
        init_state=lambda: {"moves": 0},
        step_fn=_puzzle_step,
        status_fn=lambda s: f"Moves {s['moves']}",
        sessions=(("Move", "Move"), ("Reset", "Move")),
    ),
    AppSpec(
        name="sketchpad", title="Sketchpad", split="train", tier=3, lang="rust", target_s=30.0,
        prompt="Build a Rust sketchpad with a drawing canvas cycling palette Ink -> Accent -> Green. Buttons: 'Stamp' (strokes+=1 and draws a dot on canvas), 'Color' (cycles Ink/Accent/Green), 'Clear' (strokes=0). Show exact status '{color} Strokes {strokes}'. Persist strokes and color.",
        buttons=("Stamp", "Color", "Clear"),
        init_state=lambda: {"cidx": 0, "strokes": 0},
        step_fn=_sketch_step,
        status_fn=lambda s: f"{('Ink', 'Accent', 'Green')[s['cidx']]} Strokes {s['strokes']}",
        sessions=(("Stamp", "Color", "Stamp"), ("Clear", "Color")),
    ),

    # ==================== TIER 3: HOLDOUT (2 apps: 1 Py, 1 Rs) ====================
    AppSpec(
        name="transfer", title="Vault Transfer", split="holdout", tier=3, lang="python", target_s=30.0,
        prompt="Crash-safe vault transfer: start a=5, b=0. 'A->B' moves 1 from a to b; 'B->A' moves 1 from b to a; 'Restock A' adds 2 to a. Show exact status 'A {a} B {b}'. Buttons: 'A->B', 'B->A', 'Restock A'. Use crash-safe Journal persistence.",
        buttons=("A->B", "B->A", "Restock A"),
        init_state=lambda: {"a": 5, "b": 0},
        step_fn=_transfer_step,
        status_fn=lambda s: f"A {s['a']} B {s['b']}",
        sessions=(("A->B", "A->B", "B->A"), ("Restock A", "A->B")),
        crash_safe=True,
    ),
    AppSpec(
        name="pongmini", title="Mini Pong", split="holdout", tier=3, lang="rust", target_s=30.0,
        prompt="Build a Rust mini-pong canvas app with paddle position x in 0..4 (start x=2, serving=false). Buttons: 'Left' (x=max(0,x-1)), 'Right' (x=min(4,x+1)), 'Serve' (serving=true). Show exact status 'Pad {x} {Live|Idle}'.",
        buttons=("Left", "Right", "Serve"),
        init_state=lambda: {"x": 2, "serving": False},
        step_fn=_pong_step,
        status_fn=lambda s: f"Pad {s['x']} {'Live' if s['serving'] else 'Idle'}",
        sessions=(("Left", "Serve", "Right", "Right"),),
        persistent=False,
    ),

    # ==================== TIER 4: TRAIN (4 apps: 2 Py, 2 Rs) ====================
    AppSpec(
        name="revtheme", title="Theme Tally", split="train", tier=4, lang="python", target_s=15.0,
        prompt="Modify the existing Theme Tally app to add a 'Theme' button that toggles between 'Dark' (default) and 'Light', keeping '+1' and persistence. Show exact status 'Count {n} {theme}'.",
        buttons=("+1", "Theme"),
        init_state=lambda: {"n": 0, "theme": "Dark"},
        step_fn=_rev_theme_step,
        status_fn=lambda s: f"Count {s['n']} {s['theme']}",
        sessions=(("+1", "Theme"), ("+1", "Theme")),
        seed_code=SEED_TALLY_PY,
    ),
    AppSpec(
        name="revconf", title="Confirm Tally", split="train", tier=4, lang="rust", target_s=15.0,
        prompt="Modify the existing Rust Confirm Tally app to add a 'Reset' button that requires two consecutive taps to reset count to 0 (first tap sets Confirm state, second tap resets to 0; tapping '+1' cancels Confirm). Show exact status 'Count {n}' normally or 'Count {n} Confirm?' when confirming.",
        buttons=("+1", "Reset"),
        init_state=lambda: {"n": 0, "confirm": False},
        step_fn=_rev_confirm_step,
        status_fn=lambda s: f"Count {s['n']} Confirm?" if s["confirm"] else f"Count {s['n']}",
        sessions=(("+1", "+1", "Reset", "Reset"), ("+1", "Reset", "+1")),
        seed_code=SEED_CONFIRM_RS,
    ),
    AppSpec(
        name="netping", title="Net Ping", split="train", tier=4, lang="python", target_s=15.0,
        prompt="Build a networked status checker requiring 'caps: net' in manifest.txt. Start tries=0. Button 'Fetch' increments tries and attempts violet.https_request('GET', 'https://example.com') inside try/except OSError without crashing. Show exact status 'Tries {tries}'. Persist tries.",
        buttons=("Fetch",),
        init_state=lambda: {"tries": 0},
        step_fn=_net_step,
        status_fn=lambda s: f"Tries {s['tries']}",
        sessions=(("Fetch", "Fetch"),),
        caps=("net",),
    ),
    AppSpec(
        name="tonepad", title="Tone Pad", split="train", tier=4, lang="rust", target_s=15.0,
        prompt="Build a Rust 2-tone pad requiring 'caps: audio-out' in manifest.txt. Start last='None'. Buttons: 'Low' (sets last='Low') and 'High' (sets last='High'). Show exact status 'Tone {last}'. Persist last.",
        buttons=("Low", "High"),
        init_state=lambda: {"last": "None"},
        step_fn=_audio_step,
        status_fn=lambda s: f"Tone {s['last']}",
        sessions=(("Low", "High"), ("Low",)),
        caps=("audio-out",),
        allow_audio=True,
    ),

    # ==================== TIER 4: HOLDOUT (2 apps: 1 Py, 1 Rs) ====================
    AppSpec(
        name="revundo", title="Undo Tally", split="holdout", tier=4, lang="python", target_s=15.0,
        prompt="Modify the existing Undo Tally app to add an 'Undo' button (-1, floor 0), keeping '+1' and persistence. Show exact status 'Count {n}'.",
        buttons=("+1", "Undo"),
        init_state=lambda: {"n": 0},
        step_fn=_rev_undo_step,
        status_fn=lambda s: f"Count {s['n']}",
        sessions=(("+1", "+1", "Undo"), ("Undo", "Undo")),
        seed_code=SEED_TALLY_UNDO_PY,
    ),
    AppSpec(
        name="netdash", title="Net Dash", split="holdout", tier=4, lang="rust", target_s=15.0,
        prompt="Build a Rust networked status dashboard requiring 'caps: net' in manifest.txt. Start tries=0. Button 'Fetch' increments tries (and gracefully handles offline/error). Show exact status 'Checks {tries}'. Persist tries.",
        buttons=("Fetch",),
        init_state=lambda: {"tries": 0},
        step_fn=_net_step,
        status_fn=lambda s: f"Checks {s['tries']}",
        sessions=(("Fetch", "Fetch"),),
        caps=("net",),
    ),

    # ==================== TIER 4 INTERNET FREE-API: TRAIN (4 apps: 2 Py, 2 Rs) ====================
    AppSpec(
        name="weather", title="SF Weather", split="train", tier=4, lang="python", target_s=15.0,
        prompt="Build a weather app using the free Open-Meteo API: GET https://api.open-meteo.com/v1/forecast?latitude=37.77&longitude=-122.42&current_weather=true (requires caps: net). Start with status 'Tap Refresh'. Button 'Refresh' fetches JSON, reads current_weather['temperature'] and current_weather['windspeed'] (format integer/round, e.g. 'SF 18C Wind 12'), saves status in Journal, and shows 'Offline' on OSError.",
        buttons=("Refresh",),
        init_state=lambda: {"status": "Tap Refresh"},
        step_fn=_weather_step,
        status_fn=lambda s: s["status"],
        sessions=(("Refresh",),),
        caps=("net",),
        http_fixture='{"current_weather":{"temperature":18,"windspeed":12}}',
    ),
    AppSpec(
        name="fxrates", title="FX Rates", split="train", tier=4, lang="python", target_s=15.0,
        prompt="Build a currency rate app using the free Frankfurter API: GET https://api.frankfurter.app/latest?from=USD&to=EUR (requires caps: net). Start with status 'Tap Refresh'. Button 'Refresh' fetches JSON, reads rates['EUR'], formats exact status '1 USD = {rate} EUR' (e.g. '1 USD = 0.92 EUR'), saves status in Journal, and shows 'Offline' on OSError.",
        buttons=("Refresh",),
        init_state=lambda: {"status": "Tap Refresh"},
        step_fn=_fx_step,
        status_fn=lambda s: s["status"],
        sessions=(("Refresh",),),
        caps=("net",),
        http_fixture='{"amount":1.0,"base":"USD","rates":{"EUR":0.92}}',
    ),
    AppSpec(
        name="isspos", title="ISS Tracker", split="train", tier=4, lang="rust", target_s=20.0,
        prompt="Build a Rust ISS tracker using the free API GET https://api.wheretheiss.at/v1/satellites/25544 (requires caps: net). Start with status 'Tap Refresh'. Button 'Refresh' calls violet::http::get, parses the 'latitude' and 'longitude' numbers from the JSON body, formats exact status 'ISS {lat},{lon}' (e.g. 'ISS 37.8,-122.4'), persists status in Journal, and shows 'Offline' on error.",
        buttons=("Refresh",),
        init_state=lambda: {"status": "Tap Refresh"},
        step_fn=_iss_step,
        status_fn=lambda s: s["status"],
        sessions=(("Refresh",),),
        caps=("net",),
        http_fixture='{"name":"iss","latitude":37.8,"longitude":-122.4}',
    ),
    AppSpec(
        name="quotefeed", title="Daily Quote", split="train", tier=4, lang="rust", target_s=20.0,
        prompt="Build a Rust advice/quote app using the free API GET https://api.adviceslip.com/advice (requires caps: net). Start with status 'Tap New Quote'. Button 'New Quote' calls violet::http::get, extracts the string value of '\"advice\":\"...\"' from the JSON response, displays that exact quote text as status, persists it in Journal, and shows 'Offline' on error.",
        buttons=("New Quote",),
        init_state=lambda: {"status": "Tap New Quote"},
        step_fn=_quote_step,
        status_fn=lambda s: s["status"],
        sessions=(("New Quote",),),
        caps=("net",),
        http_fixture='{"slip":{"id":1,"advice":"Stay curious."}}',
    ),

    # ==================== TIER 4 INTERNET FREE-API: HOLDOUT (2 apps: 1 Py, 1 Rs) ====================
    AppSpec(
        name="forecast", title="NYC Weather", split="holdout", tier=4, lang="python", target_s=15.0,
        prompt="Build a NYC weather app using the free Open-Meteo API: GET https://api.open-meteo.com/v1/forecast?latitude=40.71&longitude=-74.01&current_weather=true (requires caps: net). Start with status 'Tap Refresh'. Button 'Refresh' fetches JSON, reads current_weather['temperature'] (rounded int), formats exact status 'NYC {temp}C' (e.g. 'NYC 14C'), saves in Journal, and shows 'Offline' on OSError.",
        buttons=("Refresh",),
        init_state=lambda: {"status": "Tap Refresh"},
        step_fn=_forecast_step,
        status_fn=lambda s: s["status"],
        sessions=(("Refresh",),),
        caps=("net",),
        http_fixture='{"current_weather":{"temperature":14,"windspeed":9}}',
    ),
    AppSpec(
        name="btcprice", title="BTC Spot", split="holdout", tier=4, lang="rust", target_s=20.0,
        prompt="Build a Rust Bitcoin spot price app using the free Coinbase API: GET https://api.coinbase.com/v2/prices/BTC-USD/spot (requires caps: net). Start with status 'Tap Refresh'. Button 'Refresh' calls violet::http::get, extracts the string value of '\"amount\":\"...\"' from the JSON body, formats exact status 'BTC ${amount}' (e.g. 'BTC $95000'), persists in Journal, and shows 'Offline' on error.",
        buttons=("Refresh",),
        init_state=lambda: {"status": "Tap Refresh"},
        step_fn=_btc_step,
        status_fn=lambda s: s["status"],
        sessions=(("Refresh",),),
        caps=("net",),
        http_fixture='{"data":{"base":"BTC","currency":"USD","amount":"95000"}}',
    ),
)

BY_NAME: dict[str, AppSpec] = {a.name: a for a in APPS}


def select(split: str | None = None, tier: int | None = None, lang: str | None = None, name: str | None = None) -> list[AppSpec]:
    out = list(APPS)
    if name:
        return [BY_NAME[name]]
    if split:
        out = [a for a in out if a.split == split]
    if tier is not None:
        out = [a for a in out if a.tier == tier]
    if lang:
        out = [a for a in out if a.lang == lang]
    return out


if __name__ == "__main__":
    train = [a for a in APPS if a.split == "train"]
    holdout = [a for a in APPS if a.split == "holdout"]
    py = [a for a in APPS if a.lang == "python"]
    rs = [a for a in APPS if a.lang == "rust"]
    assert len(APPS) == 42, len(APPS)
    assert len(train) == 28 and len(holdout) == 14
    assert len(py) == 21 and len(rs) == 21
    assert len(BY_NAME) == 42
    print(f"Catalog OK: {len(APPS)} apps ({len(train)} train, {len(holdout)} holdout; {len(py)} Python, {len(rs)} Rust)")
