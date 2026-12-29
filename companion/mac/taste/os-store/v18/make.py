#!/usr/bin/env python3
"""Version 18 of the canvas, from its parts: python3 companion/mac/taste/os-store/v18/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas18.js is made here from version 17's: the same canvas with
one version more on top. A new piece: its file into SETS18 (a sheet into CSS18) and a line in one of the rows files: rows18.js (control center, top edge, Home), rows18-agent.js,
rows18-text.js, rows18-mine.js (My Violet, stores). Pictures for far away: far/ID.webp. all-*.js are made here too."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
n17 = {'__file__': D + 'v17/make.py'}; exec(read('v17/make.py').split("s = read('v16/canvas16.js')")[0], n17); names = n17['names']
have = lambda l: [f for f in l if os.path.exists(D + f)]
# Each part has its own scope with its rows in it, and its own sheet: two of them may call something by the same name.
SETS18 = {'main': ['control18.js', 'edge18.js', 'open18.js', 'rows18.js'], 'agent': ['agent18.js', 'rows18-agent.js'], 'text': ['text18.js', 'rows18-text.js'], 'mine': ['mine18.js', 'shop18.js', 'rows18-mine.js']}
JS18 = []
for name, parts in SETS18.items():
    parts = have(['v18/' + f for f in parts])
    if parts:
        open(D + f'v18/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(f[4:] for f in parts) + "\n'use strict'\n{ const group18 = (title, list) => GROUP18('" + name + "', title, list)\n" + '\n'.join(read(f) for f in parts) + '\n}\n')
        JS18.append(f'v18/all-{name}.js')
CSS18 = {'main': 'control18.css', 'agent': 'agent18.css', 'text': 'text18.css', 'mine': 'mine18.css'}
s = read('v17/canvas17.js')
for a, b in (
    ("// Made from v16/canvas16.js by make.py.\n// Version 17: what is new (from 445) on top; under it version 16 (435 to 444)", "// Made from v17/canvas17.js by make.py.\n// Version 18: what is new (from 454) on top; under it version 17 (445 to 453), version 16 (435 to 444)"),
    ("/* version 17: a liquid one takes hold of (belly17.js) */", "/* version 18: lines, room, the agent, text, My Violet */\nconst NEW18 = [], GROUP18 = (set, title, list) => { const g = NEW18.find((q) => q.title === title) || NEW18[NEW18.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set18 = set; return mount(root) }, ...more])) }\n/* version 17: a liquid one takes hold of (belly17.js) */"),
    ("for (const rows of window.ROWS17 || []) rows()", "for (const rows of window.ROWS18 || []) rows()\nfor (const rows of window.ROWS17 || []) rows()"),
    ("const LINES17 = [", "const LINES18 = [['Control center'], ['Pulled down', 'The top edge'], ['The agent'], ['Mod an app'], ['Text'], ['My Violet'], ['Stores and Home']].map((l) => l.filter((t) => NEW18.some((g) => g.title === t))).filter((l) => l.length)\nconst LINES17 = ["),
    ("block('part17-new', 'New', LINES17, NEW17, 'v17')", "block('part18-new', 'New', LINES18, NEW18, 'v18'); y += GAP11.part - 200; block('part17-new', 'Version 17, as it was', LINES17, NEW17, 'v17')"),
    ("'os-store:v17:moved'", "'os-store:v18:moved'"),
    ("const NEW12 = [], group12 =", "/* version 18's own sheet (the .css files of v18) on top of version 16's and 17's */\nconst SHEETS18 = Object.fromEntries(['main', 'agent', 'text', 'mine'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts18-' + k).textContent); return [k, s] }))\nconst with18 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18[root._set18]] }\nconst NEW12 = [], group12 ="),
    ("dir === 'v17' || dir === 'v16' ? with16(mount)", "dir === 'v18' ? with18(mount) : dir === 'v17' || dir === 'v16' ? with16(mount)"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v18/canvas18.js', 'w').write(s)
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + n17['JS17'] + JS18 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v18/canvas18.js']
page = read('v18/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
page = page.replace('<!--PARTS18-->', '\n'.join(f'<style id="parts18-{k}" media="not all">\n{text(["v18/" + f])}\n</style>' for k, f in CSS18.items()))
page = page.replace('/*HEADER*/', read('v18/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v18.html', 'w').write(page)
print('v18.html', len(page), ' '.join(JS18))
