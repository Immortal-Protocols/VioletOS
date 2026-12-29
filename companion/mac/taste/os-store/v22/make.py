#!/usr/bin/env python3
"""Version 22 of the canvas, from its parts: python3 companion/mac/taste/os-store/v22/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas22.js is made here from version 21's: the same canvas with one version more on top.
A part of it is a set: rows22-NAME.js says which pieces it has (group22(title, [[number, id, name, mount, width, height] …]), width 384 and height 824 if not said), NAME22.js draws them, NAME22.css is its
sheet, NAME/ its pictures and films. A set has a scope of its own; kit22.js is in it (read that first), and what the first line of its rows names:   // from: v18/control18.js v20/top20.js
Nothing here has to be told of a new set. Pictures for far away: far/ID.webp. all-*.js are made here."""
import os, re
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
o = {'__file__': D + 'v21/make.py'}; exec(read('v21/make.py').split('JS21 = []')[0], o)
names, n17, have = o['names'], o['n17'], o['have']
JS20, JS21 = o['JS20'], [f'v21/all-{k}.js' for k in o['SETS21']]
SETS22 = sorted(f[7:-3] for f in os.listdir(D + 'v22') if re.fullmatch(r'rows22-\w+\.js', f))
JS22 = []
for name in SETS22:
    rows = read(f'v22/rows22-{name}.js'); older = re.match(r'// from:(.*)', rows)
    parts = have(['v19/liquid19.js', 'v19/scene19.js'] + (older.group(1).split() if older else []) + ['v22/kit22.js', f'v22/{name}22.js'])
    open(D + f'v22/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(parts) + "\n'use strict'\n{ const group22 = (title, list) => GROUP22('" + name + "', title, list), group21 = () => 0, group20 = () => 0, HERE22 = 'v22/" + name + "/'\n" + '\n'.join(read(f) for f in parts) + '\n' + rows + '\n}\n')
    JS22.append(f'v22/all-{name}.js')
s = read('v21/canvas21.js')
for a, b in (
    ("// Made from v20/canvas20.js by make.py.\n// Version 21: what is new (from 590) on top;", "// Made from v21/canvas21.js by make.py.\n// Version 22: what is new (from 600) on top; under it version 21 (590 to 599),"),
    ("/* version 21: no shade, Violet at the thumb, one page off the other */\n", "/* version 22 */\nconst NEW22 = [], GROUP22 = (set, title, list) => { const g = NEW22.find((q) => q.title === title) || NEW22[NEW22.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set22 = set; return mount(root) }, ...more])) }\n/* version 21: no shade, Violet at the thumb, one page off the other */\n"),
    ("for (const rows of window.ROWS21 || []) rows()", "for (const rows of window.ROWS22 || []) rows()\nNEW22.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW22.sort((a, b) => a.list[0][0] - b.list[0][0])\nfor (const rows of window.ROWS21 || []) rows()"),
    ("const LINES21 = [", "const LINES22 = NEW22.map((g) => [g.title])\nconst LINES21 = ["),
    ("block('part21-new', 'New', LINES21, NEW21, 'v21')", "block('part22-new', 'New', LINES22, NEW22, 'v22'); y += GAP11.part - 200; block('part21-new', 'Version 21, as it was', LINES21, NEW21, 'v21')"),
    ("let x = 0, any = 0; for (const t of line)", "let x = 0, any = 0, tall = H7; for (const t of line)"),
    ("for (const [no, id, name, mount, w = W7] of g.list) { all11.push({ id, name: `${no} ${name}`, mount: dir === 'v21'", "for (const [no, id, name, mount, w = W7, hh = H7] of g.list) { tall = Math.max(tall, hh); all11.push({ id, name: `${no} ${name}`, mount: dir === 'v22' ? with22(mount) : dir === 'v21'"),
    ("w, h: H7, x, y: y + 214, dir }); x += w + GAP11.x } x += 170 } if (any) y += 214 + H7 + 200 }", "w, h: hh, x, y: y + 214, dir }); x += w + GAP11.x } x += 170 } if (any) y += 214 + tall + 200 }"),
    ("'os-store:v21:moved'", "'os-store:v22:moved'"),
    ("/* version 21's own sheets on top of those its parts are made from */\n", "/* version 22's own sheets on top of those its parts are made from */\nconst SHEETS22 = Object.fromEntries([...document.querySelectorAll('style[id^=parts22-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))\nconst with22 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS22[root._set22]] }\n/* version 21's own sheets on top of those its parts are made from */\n"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v22/canvas22.js', 'w').write(s)
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + n17['JS17'] + o['o']['JS18'] + o['o']['JS19'] + JS20 + JS21 + JS22 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v22/canvas22.js']
page = read('v21/page.html').replace('version 21', 'version 22').replace('<!--PARTS21-->', '<!--PARTS21-->\n<!--PARTS22-->')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
sheet = lambda v, k, l: f'<style id="parts{v}-{k}" media="not all">\n{text(l)}\n</style>'
sheets = lambda v, d, l=lambda f: f: '\n'.join(sheet(v, k, l(f)) for k, f in d.items())
page = page.replace('<!--PARTS18-->', sheets(18, o['o']['CSS18'], lambda f: ['v18/' + f])).replace('<!--PARTS19-->', sheets(19, o['o']['CSS19'], lambda l: ['v19/look19.css'] + ['v19/' + f for f in l])).replace('<!--PARTS20-->', sheets(20, o['o']['CSS20'])).replace('<!--PARTS21-->', sheets(21, o['CSS21'])).replace('<!--PARTS22-->', sheets(22, {k: ['v22/kit22.css', f'v22/{k}22.css'] for k in SETS22}))
page = page.replace('/*HEADER*/', read('v22/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v22.html', 'w').write(page)
print('v22.html', len(page), ' '.join(JS22))
