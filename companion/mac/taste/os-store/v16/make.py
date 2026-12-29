#!/usr/bin/env python3
"""Version 16 of the canvas, from its parts: python3 companion/mac/taste/os-store/v16/make.py

What is new lies in this folder; versions 15 to 11 are linked in from their own folders, unchanged. canvas16.js is made here from version 15's: the same canvas with one
version more on top. A new piece: its file into JS16 and a line in rows16.js. Pictures for far away: far/ID.webp."""
import os, re
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
def lines(f, starts):
    names = {}; exec('\n'.join(l for l in read(f).split('\n') if l.startswith(starts)), names); return names
N12 = lines('v12/make.py', ('CSS =', 'JS11 =', 'JS12 =', 'CSS12 =')); N13 = lines('v13/make.py', ('JS13 =', 'CSS13 =')); N14 = lines('v14/make.py', ('JS14 =', 'CSS14 =')); N15 = lines('v15/make.py', ('JS15 =', 'CSS15 ='))
JS16 = ['v16/' + f for f in ('belly16.js', 'ring16.js', 'control16.js', 'ways16.js')]
CSS16 = ['v16/look16.css']
have = lambda l: [f for f in l if os.path.exists(D + f)]; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
s = read('v15/canvas15.js')
for a, b in (
    ("// Version 15: what is new (from 414) on top; under it version 14", "// Made from v15/canvas15.js by make.py.\n// Version 16: what is new (from 435) on top; under it version 15 (414 to 434), version 14"),
    ("const NEW12 = [], group12", "/* version 16: one round body from every edge (belly16.js), the real ring (ring16.js) */\nconst NEW16 = [], group16 = (title, list) => NEW16.push({ title, list }), sheet16 = new CSSStyleSheet(); sheet16.replaceSync(document.getElementById('parts16').textContent)\nconst with16 = (piece) => (root) => { with15(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet16] }\nconst NEW12 = [], group12"),
    ("for (const rows of window.ROWS15 || []) rows()", "for (const rows of window.ROWS16 || []) rows()\nfor (const rows of window.ROWS15 || []) rows()"),
    ("const LINES15 = [", "const LINES16 = [['Control center'], ['Violet comes and goes'], [\"Violet's ring\"]]\nconst LINES15 = ["),
    ("block('part15-new', 'New', LINES15, NEW15, 'v15')", "block('part16-new', 'New', LINES16, NEW16, 'v16'); y += GAP11.part - 200; if (!window.ONLY14) block('part15-new', 'Version 15, as it was', LINES15, NEW15, 'v15')"),
    ("'os-store:v15:moved'", "'os-store:v16:moved'"),
): assert s.count(a) == 1, (a, s.count(a)); s = s.replace(a, b)
a = "dir === 'v15' ? with15(mount)"; assert s.count(a) == 1; s = s.replace(a, "dir === 'v16' ? with16(mount) : " + a)
open(D + 'v16/canvas16.js', 'w').write(s)
swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(JS16) + ['v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v16/canvas16.js']
page = read('v16/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', CSS16)): page = page.replace(a, text(b))
page = page.replace('/*HEADER*/', read('v16/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v16.html', 'w').write(page)
print('v16.html', len(page), len(have(JS16)), 'parts')
