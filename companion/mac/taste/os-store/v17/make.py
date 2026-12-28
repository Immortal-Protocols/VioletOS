#!/usr/bin/env python3
"""Version 17 of the canvas, from its parts: python3 companion/mac/taste/os-store/v17/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas17.js is made here from version 16's: the same canvas with
one version more on top. A new piece: its file into JS17 and a line in rows17.js. Pictures for far away: far/ID.webp."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
names = {'__file__': D + 'v16/make.py'}; exec(read('v16/make.py').split("s = read('v15/canvas15.js')")[0].replace('import os, re', 'import os, re'), names)
JS17 = ['v17/' + f for f in ('belly17.js', 'control17.js', 'ways17.js')]
s = read('v16/canvas16.js')
for a, b in (
    ("// Made from v15/canvas15.js by make.py.\n// Version 16: what is new (from 435) on top; under it version 15 (414 to 434), version 14", "// Made from v16/canvas16.js by make.py.\n// Version 17: what is new (from 445) on top; under it version 16 (435 to 444), version 15 (414 to 434), version 14"),
    ("/* version 16: one round body from every edge (belly16.js), the real ring (ring16.js) */", "/* version 17: a liquid one takes hold of (belly17.js) */\nconst NEW17 = [], group17 = (title, list) => NEW17.push({ title, list })\n/* version 16: one round body from every edge (belly16.js), the real ring (ring16.js) */"),
    ("for (const rows of window.ROWS16 || []) rows()", "for (const rows of window.ROWS17 || []) rows()\nfor (const rows of window.ROWS16 || []) rows()"),
    ("const LINES16 = [", "const LINES17 = [['Violet from the top', 'Violet from the side'], ['Control center']]\nconst LINES16 = ["),
    ("block('part16-new', 'New', LINES16, NEW16, 'v16')", "block('part17-new', 'New', LINES17, NEW17, 'v17'); y += GAP11.part - 200; block('part16-new', 'Version 16, as it was', LINES16, NEW16, 'v16')"),
    ("'os-store:v16:moved'", "'os-store:v17:moved'"),
    ("dir === 'v16' ? with16(mount)", "dir === 'v17' || dir === 'v16' ? with16(mount)"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v17/canvas17.js', 'w').write(s)
have = lambda l: [f for f in l if os.path.exists(D + f)]
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + JS17 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v17/canvas17.js']
page = read('v17/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
page = page.replace('/*HEADER*/', read('v17/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v17.html', 'w').write(page)
print('v17.html', len(page), len(JS17), 'parts')
