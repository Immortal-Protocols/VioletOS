#!/usr/bin/env python3
"""Writes the flower's lines for the phone (apps/lib/violet/src/faceplate/flower/lines.rs) from parts.json, which cut.py makes: python3 cut.py && python3 rust.py"""
import json, os, re
H = os.path.dirname(os.path.abspath(__file__)) + '/'; d = json.load(open(H + 'parts.json'))
one = lambda p: re.sub(r'(?<![\d.])(-?\d+)(?![\d.])', r'\1.', '&[' + ', '.join(f'[{round(a, 1) + 0:g}, {round(b, 1) + 0:g}]' for a, b in p) + ']')
def drawing(name, high, q, full):
    return f"#[rustfmt::skip]\npub(super) const {name}: Drawing = Drawing {{\n    high: {high},\n    full: {full},\n    stem: {one(q['stem'])},\n    heart: {one(q['heart'])},\n    leaves: [{', '.join(one(l) for l in q['leaves'])}],\n    petals: [\n" + ''.join(f'        {one(l)},\n' for l in q['petals']) + '    ],\n};\n'
open(H + '../../../../apps/lib/violet/src/faceplate/flower/lines.rs', 'w').write('''//! The flower's lines: no. 339 of the owner's own drawings ("Infinite flowers", their tool of 24 December), the way the pen went, cut into its parts. Its foot is (0, 0), up is up.
//! Made from the drawing by docs/design/os-store/flower/{cut,rust}.py; nothing in here is written by hand.
use super::Drawing;

/// As it was drawn, its leaves small.
''' + drawing('LARGE', '120.', d['big'], 'false') + '\n/// For a sign among others: the same head on a shorter stem, and a leaf is one short stroke.\n' + drawing('SMALL', d['small']['high'], d['small'], 'true'))
