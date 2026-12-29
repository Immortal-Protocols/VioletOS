#!/usr/bin/env python3
"""Version 20 of the canvas, from its parts: python3 companion/mac/taste/os-store/v20/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas20.js is made here from version 19's: the same canvas with one version more on top.
Four parts, each with a scope and a sheet of its own (SETS20, CSS20): top (control center, the top edge), agent, mine (My Violet, storage, adding an app), store (the OS Store and what it has).
A new piece: its file into SETS20, its sheet NAME20.css, a line in rows20-NAME.js. A part may use the functions of the older files named first in its list: they are copied into its scope.
Pictures for far away: far/ID.webp. all-*.js are made here too."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
n17 = {'__file__': D + 'v17/make.py'}; exec(read('v17/make.py').split("s = read('v16/canvas16.js')")[0], n17); names = n17['names']
have = lambda l: [f for f in l if os.path.exists(D + f)]
JS18, CSS18 = [f'v18/all-{k}.js' for k in ('main', 'agent', 'text', 'mine')], {'main': 'control18.css', 'agent': 'agent18.css', 'text': 'text18.css', 'mine': 'mine18.css'}
JS19, CSS19 = ['v19/liquid19.js', 'v19/scene19.js'] + [f'v19/all-{k}.js' for k in ('ways', 'agent', 'store', 'system')], {'ways': ['ways19.css'], 'agent': ['agent19.css'], 'store': ['store19.css', 'doors19.css'], 'system': ['system19.css', 'keys19.css']}
SETS20 = {'top': ['v18/control18.js', 'v18/edge18.js', 'v20/top20.js', 'v20/try20.js'], 'agent': ['v18/agent18.js', 'v20/agent20.js'], 'mine': ['v18/mine18.js', 'v20/mine20.js'], 'store': ['v19/store19.js', 'v19/doors19.js', 'v20/store20.js']}
CSS20 = {'top': ['v20/top20.css'], 'agent': ['v20/agent20.css'], 'mine': ['v20/mine20.css'], 'store': ['v20/store20.css']}
JS20 = []
for name, parts in SETS20.items():
    parts = have(parts + [f'v20/rows20-{name}.js'])
    if any(f.startswith('v20/') for f in parts):
        open(D + f'v20/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(parts) + "\n'use strict'\n{ const group20 = (title, list) => GROUP20('" + name + "', title, list)\n" + '\n'.join(read(f) for f in parts) + '\n}\n')
        JS20.append(f'v20/all-{name}.js')
s = read('v19/canvas19.js')
for a, b in (
    ("// Made from v18/canvas18.js by make.py.\n// Version 19: what is new (from 500) on top; under it version 18 (454 to 499),", "// Made from v19/canvas19.js by make.py.\n// Version 20: what is new (from 552) on top; under it version 19 (500 to 551), under it version 18 (454 to 499),"),
    ("/* version 19: a liquid that branches */\n", "/* version 20: what the owner picked, refined */\nconst NEW20 = [], GROUP20 = (set, title, list) => { const g = NEW20.find((q) => q.title === title) || NEW20[NEW20.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set20 = set; return mount(root) }, ...more])) }\n/* version 19: a liquid that branches */\n"),
    ("for (const rows of window.ROWS19 || []) rows()", "for (const rows of window.ROWS20 || []) rows()\nNEW20.forEach((g) => g.list.sort((a, b) => a[0] - b[0]))\nfor (const rows of window.ROWS19 || []) rows()"),
    ("const LINES19 = [", "const LINES20 = [['Control center', 'The top edge'], ['Violet'], ['My Violet', 'Storage and apps'], ['To have in the OS Store'], ['OS Store: a change'], ['Everywhere']].map((l) => l.filter((t) => NEW20.some((g) => g.title === t))).filter((l) => l.length)\nconst LINES19 = ["),
    ("block('part19-new', 'New', LINES19, NEW19, 'v19')", "block('part20-new', 'New', LINES20, NEW20, 'v20'); y += GAP11.part - 200; block('part19-new', 'Version 19, as it was', LINES19, NEW19, 'v19')"),
    ("'os-store:v19:moved'", "'os-store:v20:moved'"),
    ("const NEW12 = [], group12 =", "/* version 20's own sheets on top of those its parts are made from */\nconst SHEETS20 = Object.fromEntries(['top', 'agent', 'mine', 'store'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts20-' + k).textContent); return [k, s] }))\nconst with20 = (piece) => (root) => { with16(piece)(root); const k = root._set20; root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[k === 'store' ? 'store' : k === 'agent' ? 'agent' : 'system'], SHEETS20[k]] }\nconst NEW12 = [], group12 ="),
    ("dir === 'v19' ? with19(mount)", "dir === 'v20' ? with20(mount) : dir === 'v19' ? with19(mount)"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v20/canvas20.js', 'w').write(s)
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + n17['JS17'] + JS18 + JS19 + JS20 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v20/canvas20.js']
page = read('v20/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
sheet = lambda v, k, l: f'<style id="parts{v}-{k}" media="not all">\n{text(l)}\n</style>'
page = page.replace('<!--PARTS18-->', '\n'.join(sheet(18, k, ['v18/' + f]) for k, f in CSS18.items())).replace('<!--PARTS19-->', '\n'.join(sheet(19, k, ['v19/look19.css'] + ['v19/' + f for f in l]) for k, l in CSS19.items())).replace('<!--PARTS20-->', '\n'.join(sheet(20, k, l) for k, l in CSS20.items()))
page = page.replace('/*HEADER*/', read('v20/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v20.html', 'w').write(page)
print('v20.html', len(page), ' '.join(JS20))
