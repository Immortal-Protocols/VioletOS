#!/usr/bin/env python3
"""Framebuffer and touch regression viewer for tools/run.py on the AArch64 image."""
import hashlib
import json
import math
import mmap
import os
from pathlib import Path
import struct
import sys
import subprocess
import re

import time

from home_grid import apps, icon, max_scroll

WIDTH, HEIGHT = 720, 1600
SCANOUT, LOG = 0x39450000, 0x09220008
ROW = WIDTH * 4
output = Path(os.environ.get("FACEPLATE_CAPTURES", "build/faceplate-captures"))
output.mkdir(parents=True, exist_ok=True)
image_dir = Path(os.environ.get("FACEPLATE_IMAGE", "build/sel4/qemu-aarch64"))
names = apps((image_dir / "initfs.cpio").read_bytes())


def touch(x, y):
    os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))


def up():
    os.write(1, bytes(6))


def tap(x, y):
    touch(x, y)
    time.sleep(.12)
    up()


def type_letters(value):
    rows = [("qwertyuiop", 36, 1204), ("asdfghjkl", 72, 1308), ("zxcvbnm", 144, 1412)]
    for char in value:
        if char == " ":
            tap(325,1516)
        else:
            row, start, y = next(r for r in rows if char in r[0])
            tap(start + 72 * row.index(char), y)
        time.sleep(.12)


metrics = {}


def swipe_home(measure=None):
    stats_at = SCANOUT + ROW * HEIGHT + 64
    budget = lambda: struct.unpack_from("<8I", ram, stats_at)
    before = budget()
    touch(359, 1586)
    time.sleep(.10)
    for y in (1520, 1450, 1350, 1200, 1000, 840):
        touch(359, y)
        time.sleep(.035)
    up()
    time.sleep(1.6)
    if measure:
        after = budget()
        assert after[0] == 0x53504d43
        count = (after[2] - before[2]) & 0xffffffff
        ticks = (after[6] - before[6]) & 0xffffffff
        metrics[measure] = {"compositions": count, "mean_compositor_ms": round(ticks / max(1, count * after[1]), 2),
                            "compositions_over_8_ms": (after[3] - before[3]) & 0xffffffff}


def pixel(x, y):
    return struct.unpack_from("<I", ram, SCANOUT + y * ROW + x * 4)[0]


def wait_for(description, check, timeout=30):
    start = time.monotonic()
    while not check():
        if time.monotonic() - start >= timeout:
            raise AssertionError(description)
        time.sleep(.005)
    return (time.monotonic() - start) * 1000


def log_has(s):
    return s.encode() in ram[LOG:LOG + 4088]


CHASSIS = 0xffdddddb
KEY = 0xfff1f0ef
ACCENT = 0xffe0683a
STRONG = 0xff292827


def at_rest(scene, probes):
    """Require the exact edges and flat fills to hold across several presents."""
    since = None

    def settled():
        nonlocal since
        if not all(pixel(x, y) == color for x, y, color in probes):
            since = None
            return False
        now = time.monotonic()
        if since is None:
            since = now
        return now - since >= .3

    wait_for(scene + " settled at its full-screen bounds", settled)


def capture(name):
    (output / (name + ".bgra")).write_bytes(ram[SCANOUT:SCANOUT + ROW * HEIGHT])


def digest(y):
    return hashlib.sha256(ram[SCANOUT + ROW*y:SCANOUT + ROW*(y+1)]).digest()


def launch(name, ready):
    tap(*icon(names.index(name), names))
    wait_for(name + " launch", lambda: log_has(ready), 75)
    time.sleep(1.3)


def check_gestures():
    capture("home-bento")
    home = digest(520)
    launch("calculator", "calculator: ready")
    before = digest(945)
    capture("calculator-before-drag")
    keys = ["AC","±","%","÷","7","8","9","×","4","5","6","−","1","2","3","+","0",".","="]
    def enter(values):
        for key in values:
            i = keys.index(key)
            column = i % 4 + int(i > 16)
            tap(106 + 169 * column, 815 + 169 * (i // 4))
            time.sleep(.08)
        time.sleep(.5)
    enter(["1","2","6","×","7",".","5","="])
    capture("calculator")
    enter(["AC", *"123456789"])
    capture("calculator-long")
    enter(["AC"])
    # Read a strip of static app content. Clock and the home indicator are excluded.
    base = bytes(ram[SCANOUT + 740*ROW:SCANOUT + 800*ROW:40])
    touch(359, 1584)
    time.sleep(.13)
    touch(359, 1578)
    time.sleep(.16)
    assert base == bytes(ram[SCANOUT + 740*ROW:SCANOUT + 800*ROW:40]), "within the reference slop the app stays still"
    touch(359, 1570)
    latency = wait_for("crossing the reference slop must move the app", lambda: base != bytes(ram[SCANOUT + 740*ROW:SCANOUT + 800*ROW:40]), 5)
    metrics["calculator_slop_crossing_ms"] = round(latency, 2)
    capture("swipe-first-move")
    touch(359, 1530)
    time.sleep(.24)
    up()
    time.sleep(1)
    assert digest(945) == before, "a short paused drag must return to Calculator"
    capture("swipe-cancel")
    swipe_home("calculator")
    assert digest(520) == home, "the app must settle fully onto Home"
    capture("swipe-home")
    touch(206, 390)
    time.sleep(.12)
    touch(206, 398)
    time.sleep(.3)
    capture("home-search-first-move")
    touch(206, 570)
    time.sleep(.04)
    touch(206, 705)
    time.sleep(.04)
    up()
    wait_for("the search keyboard", lambda: pixel(690,1520) & 0xffffff == 0x292827)
    at_rest("Home Search", [(16,1144,0xffd0cfcd), (16,1159,0xffd0cfcd), (16,1194,KEY), (690,1520,STRONG)])
    capture("home-search")
    tap(60,1520)
    time.sleep(.65)
    capture("keyboard-numbers")
    tap(60,1520)
    tap(286,1412)
    tap(611,1200)
    time.sleep(.65)
    capture("home-search-typed")
    tap(360, 560)
    time.sleep(2.0)
    print(f"Swipe response after crossing the reference slop {latency:.1f} ms (QEMU host wall time). Short drag, return Home and pull-to-search passed.", file=sys.stderr, flush=True)


def check_apps():
    launch("settings", "settings: ready")
    at_rest("Settings", [(23, 460, CHASSIS), (24, 460, KEY), (480, 247, KEY)])
    capture("settings")
    tap(337,419)
    wait_for("real Wi-Fi scan", lambda: log_has("wifi: found"))
    at_rest("Wi-Fi", [(30,115,KEY),(110,475,CHASSIS),(27,604,KEY)])
    capture("settings-wifi")
    tap(55,118)
    at_rest("Settings menu", [(26,455,KEY),(26,274,KEY),(30,115,CHASSIS)])
    settings_rows = digest(430)
    tap(356, 669)  # Unavailable Hotspot row
    time.sleep(.4)
    assert digest(430) == settings_rows, "unavailable radio row unexpectedly navigated"
    tap(336,926)
    time.sleep(.9)
    capture("settings-agent")
    tap(55,118)
    at_rest("Settings menu", [(26,455,KEY),(26,274,KEY),(30,115,CHASSIS)])
    tap(337,1202)
    time.sleep(.9)
    capture("settings-display")
    tap(55,118)
    at_rest("Settings menu", [(26,455,KEY),(26,274,KEY),(30,115,CHASSIS)])
    tap(337,1320)
    time.sleep(.9)
    capture("settings-home")
    tap(55,118)
    at_rest("Settings menu", [(26,455,KEY),(26,274,KEY),(30,115,CHASSIS)])
    tap(355, 268)
    at_rest("Settings keyboard", [(690,1520,STRONG),(16,1194,KEY)])
    # Enter the reference query through the native keyboard.
    for x,y in [(215,1305),(74,1305),(252,1200),(575,1305)]:
        tap(x,y)
        time.sleep(.15)
    tap(660,1515)
    at_rest("Settings search result", [(26,421,KEY),(68,754,CHASSIS),(670,1515,CHASSIS)])
    capture("settings-search")
    swipe_home("settings")
    launch("store", "store: ready")
    at_rest("Store", [(23, 1490, CHASSIS), (24, 1490, ACCENT), (430, 395, KEY)])
    capture("store")
    tap(355,268)
    at_rest("Store keyboard", [(690,1520,STRONG),(16,1194,KEY)])
    type_letters("ca")
    tap(660,1516)
    time.sleep(.65)
    capture("store-search")
    tap(355,268)
    time.sleep(.5)
    tap(660,1412)
    tap(660,1412)
    type_letters("tides")
    tap(660,1516)
    at_rest("Store request for a missing app", [(656,405,STRONG),(485,535,CHASSIS)])
    capture("store-none")
    tap(355,268)
    time.sleep(.7)
    for _ in "tides":
        tap(660,1412)
        time.sleep(.12)
    tap(660,1516)
    time.sleep(.65)
    tap(355, 1494)
    time.sleep(1.3)
    capture("store-add")
    swipe_home("store")
    launch("music", "music: loaded")
    at_rest("Music shelf", [(23, 320, CHASSIS), (24, 320, KEY), (26, 1490, ACCENT)])
    capture("music-shelf")
    tap(328, 374)
    time.sleep(1.3)
    at_rest("Music tape", [(23, 390, CHASSIS), (24, 390, KEY), (26, 1490, ACCENT), (100, 1405, CHASSIS)])
    capture("music-tape")
    tap(380, 530)  # Grey room in Field tape
    wait_for("native reference track", lambda: log_has("music: playing local faceplate-tape-1"))
    time.sleep(1.4)
    at_rest("Music player", [(23, 1100, CHASSIS), (24, 1100, KEY), (215, 1370, STRONG)])
    capture("music-player")
    tap(48, 114)
    time.sleep(1.2)
    capture("music-mini")
    swipe_home("music")
    x, y = icon(names.index("calculator"), names)
    touch(x, y)
    wait_for("long press enters Home editing", lambda: log_has("home: editing"))
    up()
    time.sleep(.7)
    capture("home-edit")
    tap(360, 1512)
    time.sleep(.8)
    print("Settings, Store, Music and Home editing captured.", file=sys.stderr, flush=True)
    # The last tile below the fold is the unfetched application suggestion.
    touch(315, 1350)
    time.sleep(.1)
    for y in (1260,1100,900,670,440):
        touch(315,y)
        time.sleep(.045)
    up()
    time.sleep(.8)
    x,y=icon(len(names),names)
    tap(x,y-max_scroll(names))
    at_rest("Suggestion", [(50,1470,STRONG),(555,1440,ACCENT)])
    capture("suggestion")
    tap(614,1480)
    time.sleep(1.1)
    wait_for("suggestion removal returns to Home", lambda: pixel(674,133)==KEY)
    if max_scroll(names) > 0:
        touch(315,360)
        time.sleep(.1)
        for y in (416,530,660,780,900):
            touch(315,y)
            time.sleep(.045)
        up()
        time.sleep(.7)


def record_test_audio(card, duration):
    """Feed test PCM through the same 16-kHz capture ring as the interactive viewer."""
    enabled = lambda: struct.unpack_from("<I", card, 48)[0] & 1
    wait_for("Recorder owns the microphone", enabled, 12)
    sent = 0
    start = time.monotonic()
    while sent < duration * 16000:
        time.sleep(.008)
        due = min(int((time.monotonic() - start) * 16000), duration * 16000)
        written = struct.unpack_from("<I", card, 52)[0]
        for n in range(sent, due):
            level = 6000 + 5400 * math.sin(n / 1400)
            value = int(level * math.sin(2 * math.pi * 260 * n / 16000))
            struct.pack_into("<h", card, 9 * 4096 + 2 * (written % 4096), value)
            written += 1
        struct.pack_into("<I", card, 52, written)
        sent = due


def permit_location(app):
    signature = lambda: pixel(590,964) == 0xffd1b0fe and pixel(360,35) == 0xffd1b0fe
    at_rest(app + " permission", [(590,964,0xffd1b0fe),(360,35,0xffd1b0fe)])
    if app == "Maps":
        capture("location-prompt")
    # On a cold app switch the protected prompt can present before input focus settles.
    for _ in range(4):
        time.sleep(.65)
        tap(510,965)
        time.sleep(.75)
        if not signature():
            return
    raise AssertionError(app + " permission stayed visible after tapping Allow")


def check_row_delete(app, y, undo_x):
    before = digest(y)
    touch(641, y)
    time.sleep(.1)
    for x in (610,570,530,490,455):
        touch(x, y)
        time.sleep(.05)
    up()
    at_rest(app + " reveals Delete", [(571,y,0xffb8402f),(558,y,KEY),(672,y,0xffb8402f)])
    capture(app + "-swipe")
    if app == "recorder":
        touch(480,y)
        time.sleep(.1)
        for x in (370,245,139,68):
            touch(x,y)
            time.sleep(.06)
        at_rest("full-width Delete", [(49,y,0xffb8402f),(390,y,0xffb8402f)])
        capture("recorder-swipe-full")
        up()
    else:
        tap(662,y)
    wait_for(app + " offers Undo after deletion", lambda: pixel(418,95) == STRONG)
    tap(undo_x,119)
    wait_for(app + " restores the original row", lambda: digest(y) == before)


def check_other_apps():
    launch("maps", "maps: ready")
    permit_location("Maps")
    time.sleep(3.5)
    capture("maps")
    tap(365,1480)
    time.sleep(1.2)
    capture("maps-water")
    tap(89,1480)
    time.sleep(.5)
    tap(350,1316)
    time.sleep(1)
    capture("maps-list")
    tap(360,803)  # Water in the expanded tray
    time.sleep(.5)
    tap(226,920)
    time.sleep(1.3)
    capture("maps-card")
    tap(370,1480)
    wait_for("Maps hands the selected destination to Compass", lambda: log_has("compass: ready"), 45)
    permit_location("Compass")
    time.sleep(2.0)
    capture("compass-guidance")
    tap(53,117)
    time.sleep(2.1)
    # Back on Maps, close the expanded tray before moving in to street scale.
    tap(350,608)
    time.sleep(.6)
    tap(644,135)
    time.sleep(.6)
    for _ in range(3):
        tap(330,495)
        tap(330,495)
        time.sleep(.4)
    time.sleep(1.3)
    # Street scale must contain actual geometry after returning from Compass.
    colors = {pixel(x,y) for x in range(34,690,8) for y in range(260,970,13)}
    assert len(colors) > 16, "Maps lost the installed geometry after regaining focus"
    capture("maps-street")
    swipe_home("maps")
    launch("compass", "compass: ready")
    time.sleep(2.5)
    capture("compass")
    swipe_home("compass")
    launch("notes", "notes: ready")
    time.sleep(1.8)
    capture("notes")
    check_row_delete("notes",420,498)
    tap(200,420)
    time.sleep(1.5)
    capture("notes-note")
    swipe_home("notes")
    launch("recorder", "recorder: ready")
    time.sleep(1.6)
    capture("recorder-list")
    check_row_delete("recorder",287,561)
    tap(120,287)
    time.sleep(1.3)
    capture("recorder-detail")
    tap(55,116)
    time.sleep(.8)
    tap(294,1492)
    time.sleep(1.4)
    capture("recorder-microphone")
    with open(sys.argv[1], "r+b") as writable:
        with mmap.mmap(writable.fileno(), 11 * 4096, offset=0x09204000) as card:
            record_test_audio(card, 4)
            time.sleep(.25)
            capture("recorder-recording")
            tap(632,1492)
            wait_for("microphone stops after saving", lambda: not struct.unpack_from("<I", card, 48)[0] & 1)
    time.sleep(.75)
    capture("recorder-saved")
    swipe_home("recorder")
    launch("chess", "chess: ready")
    time.sleep(1.4)
    capture("chess")
    tap(540,1392)
    time.sleep(.5)
    capture("chess-face")
    tap(198,1392)
    time.sleep(.5)
    tap(402,898)
    time.sleep(.6)
    capture("chess-move")
    tap(402,730)
    time.sleep(.5)
    touch(318,478)  # Carry Black's d7 pawn to d5.
    time.sleep(.10)
    for y in (505,560,610,646):
        touch(318,y)
        time.sleep(.06)
    up()
    time.sleep(.6)
    tap(402,730)
    time.sleep(.15)
    tap(318,646)
    time.sleep(1.4)
    capture("chess-played")
    swipe_home("chess")
    launch("health", "health: ready")
    capture("health")
    swipe_home("health")


def check_agent():
    # The Store asks Home to launch Agent. Only the local test identity is paired.
    if {"abi64","c64"}.isdisjoint(names):
        capture("home-device-catalog")
    launch("store", "store: ready")
    tap(640, 400)
    wait_for("Store opens Agent with the Weather request", lambda: log_has("agent: pairing code"), 45)
    match = re.search(rb"agent: pairing code (\S+)", ram[LOG:LOG + 4088])
    assert match and b"violet-relay.test" in ram[LOG:LOG + 4088], "QEMU needs the dedicated test relay build"
    app = Path("build/mac-agent/Build/Products/Release/Violet Agent.app/Contents/MacOS/Violet Agent")
    companion = subprocess.Popen([str(app.resolve()), "--no-speech", "--pair", match[1].decode()],
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        wait_for("pair with the local companion", lambda: log_has("agent: paired with a new Mac"), 65)
        time.sleep(1.8)
        capture("agent-store-draft")
        tap(640,118)
        time.sleep(.4)
        tap(320,242)
        time.sleep(.8)
        at_rest("Agent", [(46, 1110, 0xff4a4947), (470, 1470, 0xff4a4947), (626,1510,ACCENT)])
        capture("agent-app")
        tap(72,1527)
        time.sleep(.8)
        capture("agent-app-attach")
        tap(200,1210)
        time.sleep(.6)
        capture("agent-chip")
        tap(91,1394)  # Remove the attachment chip.
        time.sleep(.4)
        tap(125,1452)  # Focus the composer after it returns to its resting height.
        at_rest("Agent keyboard", [(16,1194,0xff343432),(690,1520,0xffe8e8e7)])
        tap(37,1412)   # Sentence-initial capital.
        type_letters("where is the nearest water")
        time.sleep(.7)
        capture("agent-app-typing")
        swipe_home("agent")
    finally:
        companion.terminate()
        companion.wait(timeout=8)


with open(sys.argv[1], "rb") as guest:
    with mmap.mmap(guest.fileno(), 0, access=mmap.ACCESS_READ) as ram:
        wait_for("native Home", lambda: log_has("home: ready"), 90)
        time.sleep(1)
        suite = os.environ.get("FACEPLATE_SUITE", "all")
        if suite in ("all", "shell"):
            check_gestures()
            check_apps()
        if suite in ("all", "applications"):
            check_other_apps()
        if suite == "agent":
            check_agent()
        (output / ("frame-timings-" + suite + ".json")).write_text(json.dumps(metrics, indent=2) + "\n")
