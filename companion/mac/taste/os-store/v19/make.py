#!/usr/bin/env python3
"""Version 19 of the canvas, from its parts: python3 companion/mac/taste/os-store/v19/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas19.js is made here from version 18's: the same canvas with one version more on top.
liquid19.js (a liquid that branches) and scene19.js (a phone with it, a finger, her key) belong to all parts. A new piece: its file into SETS19, its sheet NAME19.css, a line in rows19-NAME.js.
Pictures for far away: far/ID.webp. all-*.js are made here too."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
n17 = {'__file__': D + 'v17/make.py'}; exec(read('v17/make.py').split("s = read('v16/canvas16.js')")[0], n17); names = n17['names']
have = lambda l: [f for f in l if os.path.exists(D + f)]
JS18, CSS18 = [f'v18/all-{k}.js' for k in ('main', 'agent', 'text', 'mine')], {'main': 'control18.css', 'agent': 'agent18.css', 'text': 'text18.css', 'mine': 'mine18.css'}
# Each part has its own scope with its rows in it, and its own sheet: two of them may call something by the same name.
SETS19 = {'ways': ['ways19.js'], 'agent': ['agent19.js', 'point19.js', 'deep19.js'], 'store': ['store19.js', 'doors19.js', 'rows19-doors.js'], 'system': ['../v18/control18.js', 'system19.js', 'keys19.js', 'rows19-keys.js']}
CSS19 = {'ways': ['ways19.css'], 'agent': ['agent19.css'], 'store': ['store19.css', 'doors19.css'], 'system': ['system19.css', 'keys19.css']}
JS19 = ['v19/liquid19.js', 'v19/scene19.js']
for name, parts in SETS19.items():
    parts = have(['v19/' + f for f in parts + [f'rows19-{name}.js']])
    if parts:
        open(D + f'v19/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(f[4:] for f in parts) + "\n'use strict'\n{ const group19 = (title, list) => GROUP19('" + name + "', title, list)\n" + '\n'.join(read(f) for f in parts) + '\n}\n')
        JS19.append(f'v19/all-{name}.js')
s = read('v18/canvas18.js')
for a, b in (
    ("// Made from v17/canvas17.js by make.py.\n// Version 18: what is new (from 454) on top;", "// Made from v18/canvas18.js by make.py.\n// Version 19: what is new (from 500) on top; under it version 18 (454 to 499),"),
    ("/* version 18: lines, room, the agent, text, My Violet */\n", "/* version 19: a liquid that branches */\nconst NEW19 = [], GROUP19 = (set, title, list) => { const g = NEW19.find((q) => q.title === title) || NEW19[NEW19.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set19 = set; return mount(root) }, ...more])) }\n/* version 18: lines, room, the agent, text, My Violet */\n"),
    ("for (const rows of window.ROWS18 || []) rows()", "for (const rows of window.ROWS19 || []) rows()\nNEW19.forEach((g) => /^OS|^Every|^In an/.test(g.title) && g.list.sort((a, b) => a[0] - b[0])) // two hands drew these: by their numbers\nfor (const rows of window.ROWS18 || []) rows()"),
    ("const LINES18 = [", "const LINES19 = [['How it branches'], ['Violet branches'], ['She and you'], ['OS Store: ways in'], ['OS Store: a change'], ['Everywhere'], ['In an app']].map((l) => l.filter((t) => NEW19.some((g) => g.title === t))).filter((l) => l.length)\nconst LINES18 = ["),
    ("block('part18-new', 'New', LINES18, NEW18, 'v18')", "block('part19-new', 'New', LINES19, NEW19, 'v19'); y += GAP11.part - 200; block('part18-new', 'Version 18, as it was', LINES18, NEW18, 'v18')"),
    ("'os-store:v18:moved'", "'os-store:v19:moved'"),
    ("const NEW12 = [], group12 =", "/* version 19's own sheets on top of all before */\nconst SHEETS19 = Object.fromEntries(['ways', 'agent', 'store', 'system'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts19-' + k).textContent); return [k, s] }))\nconst with19 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[root._set19]] }\nconst NEW12 = [], group12 ="),
    ("dir === 'v18' ? with18(mount)", "dir === 'v19' ? with19(mount) : dir === 'v18' ? with18(mount)"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v19/canvas19.js', 'w').write(s)
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + n17['JS17'] + JS18 + JS19 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v19/canvas19.js']
page = read('v19/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
sheet = lambda v, k, l: f'<style id="parts{v}-{k}" media="not all">\n{text(l)}\n</style>'
page = page.replace('<!--PARTS18-->', '\n'.join(sheet(18, k, ['v18/' + f]) for k, f in CSS18.items())).replace('<!--PARTS19-->', '\n'.join(sheet(19, k, ['v19/look19.css'] + ['v19/' + f for f in l]) for k, l in CSS19.items()))
page = page.replace('/*HEADER*/', read('v19/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v19.html', 'w').write(page)
print('v19.html', len(page), ' '.join(JS19))
