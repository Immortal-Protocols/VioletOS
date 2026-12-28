#!/usr/bin/env python3
"""Version 21 of the canvas, from its parts: python3 companion/mac/taste/os-store/v21/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas21.js is made here from version 20's: the same canvas with one version more on top.
Two parts, each with a scope and a sheet of its own (SETS21, CSS21): top (control center, Violet at the thumb), store (a change in the OS Store, and one page off the other).
A new piece: its file into SETS21, its sheet NAME21.css, a line in rows21-NAME.js. A part may use the functions of the older files named first in its list: they are copied into its scope.
Pictures for far away: far/ID.webp. all-*.js are made here too."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
o = {'__file__': D + 'v20/make.py'}; exec(read('v20/make.py').split('JS20 = []')[0], o); names, n17, have = o['names'], o['n17'], o['have']
JS20 = [f'v20/all-{k}.js' for k in o['SETS20']]
SETS21 = {'top': ['v18/control18.js', 'v18/edge18.js', 'v20/top20.js', 'v20/try20.js', 'v21/top21.js', 'v21/thumb21.js'], 'store': ['v19/store19.js', 'v19/doors19.js', 'v21/pics21.js', 'v20/store20.js', 'v21/store21.js']}
CSS21 = {'top': ['v20/top20.css', 'v21/top21.css'], 'store': ['v20/store20.css', 'v21/store21.css']}
# what is another one than in version 20, in the copy of its files this version is made from
PATCH21 = {'v20/store20.js': [
    # no words under the phone, and so much larger is it
    ("""${both ? `<span class="yt20 l" style="top:${foot + 14}px;left:${180 - w / 4 - 52}px">Yours</span><span class="yt20 r" style="top:${foot + 14}px;left:${180 + w / 4 - 52}px">Theirs</span>` : ''}""", ""),
    ("figs = foot + (both ? 52 : 24)", "figs = foot + (t.stars ? 28 : 32)"), ("const LEAF20 = { W: 234, SMALL: 180, TOP: 108 }", "const LEAF20 = { W: 234, SMALL: 180, TOP: 120 }"),
    (", say: (q) => { l.style.opacity = mix(.28, 1, smooth19(0, .24, q)).toFixed(3); r.style.opacity = mix(.28, 1, smooth19(0, .24, 1 - q)).toFixed(3) } }) : null", ", cut: t.cut ?? .5, down: t.down ?? .5 }) : null"),
    # what one would see nothing of cannot be tried: one key, as wide as both
    ("`<button class=\"k20 tr20\" data-try style=\"top:${y}px\">Try</button>`}<button class=\"k20 w gt20\" data-do", "`<button class=\"k20 tr20\" data-try style=\"top:${y}px\" ${t.blind ? 'hidden' : ''}>Try</button>`}<button class=\"k20 w gt20 ${t.blind ? 'all21' : ''}\" data-do"),
    (": 'No restart needed', k); quick", ": t.blind || 'No restart needed', k); quick"),
    # under the large phone the text begins right below the glass: no line of it is cut at the foot
    ("<div style=\"padding-top:${y + 115}px\"><p class=\"tx20\">", "<div style=\"padding-top:${y + (t.stars ? 115 : 131)}px\"><p class=\"tx20\">"),
    # the line stands where it hides nothing of what matters
    ("const seam20 = (p, host, { w, yours, theirs, dark = 0,", "const seam20 = (p, host, { w, yours, theirs, dark = 0, cut = .5, down = .5,"), ("...disc19(x, h / 2, S.R * s)", "...disc19(x, h * down, S.R * s)"), ("px, ${h / 2}px) translate(-50%, -50%)`; sign", "px, ${h * down}px) translate(-50%, -50%)`; sign"), ("mid = w / 2; host.classList", "mid = cut ? w * cut : -S.OUT; host.classList"),
    # what is tried shows itself
    ("S.trying = id; const over", "S.trying = id; shows21(home, id); const over"),
    # one page off the other: with the round corners of the glass, a soft wide shadow, the one under it 30 % of the way and 10 % darker
    ("b.style.transform = `translateX(${(-100 * (1 - q)).toFixed(2)}px)`; b.style.filter = q > .999 ? '' : `brightness(${mix(.86, 1, q).toFixed(3)})` }", "b.style.transform = `translateX(${(-108 * (1 - q)).toFixed(2)}px)`; b.style.filter = q > .999 ? '' : `brightness(${mix(.9, 1, q).toFixed(3)})`; a.classList.toggle('on21', x > .01) }"),
    ("slide.to({ x: 372 }, [.28, 1], v ? { x: v } : undefined)", "slide.to({ x: 372 }, [.3, .92], v ? { x: v } : undefined)"), ("o.take(Math.max(0, x - 9))", "o.take(Math.max(0, x - 9 * (1 - smooth19(9, 60, x))))"), ("o.let(Math.max(0, z[1] - 9)", "o.let(Math.max(0, z[1])"),
    ("'card', 'thumb', 'plant'", "'slim', 'thumb', 'plant'"), ("`<img src=\"v20/store/${n}.webp\"", "`<img src=\"${PICS21[n] || 'v20/store/' + n}.webp\""),
]}
def part(f):
    t = read(f)
    for a, b in PATCH21.get(f, []): assert t.count(a) == 1, (f, a[:70], t.count(a)); t = t.replace(a, b)
    return t
JS21 = []
for name, parts in SETS21.items():
    parts = have(parts + [f'v21/rows21-{name}.js'])
    if any(f.startswith('v21/') for f in parts):
        open(D + f'v21/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(parts) + "\n'use strict'\n{ const group21 = (title, list) => GROUP21('" + name + "', title, list), group20 = () => 0\n" + '\n'.join(part(f) for f in parts) + '\n}\n')
        JS21.append(f'v21/all-{name}.js')
s = read('v20/canvas20.js')
for a, b in (
    ("// Made from v19/canvas19.js by make.py.\n// Version 20: what is new (from 552) on top; under it version 19 (500 to 551),", "// Made from v20/canvas20.js by make.py.\n// Version 21: what is new (from 590) on top; under it version 20 (552 to 583), under it version 19 (500 to 551),"),
    ("/* version 20: what the owner picked, refined */\n", "/* version 21: no shade, Violet at the thumb, one page off the other */\nconst NEW21 = [], GROUP21 = (set, title, list) => { const g = NEW21.find((q) => q.title === title) || NEW21[NEW21.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set21 = set; return mount(root) }, ...more])) }\n/* version 20: what the owner picked, refined */\n"),
    ("for (const rows of window.ROWS20 || []) rows()", "for (const rows of window.ROWS21 || []) rows()\nNEW21.forEach((g) => g.list.sort((a, b) => a[0] - b[0]))\nfor (const rows of window.ROWS20 || []) rows()"),
    ("const LINES20 = [", "const LINES21 = [['Control center'], ['Violet at your thumb', 'Swiping back'], ['OS Store: a change']].map((l) => l.filter((t) => NEW21.some((g) => g.title === t))).filter((l) => l.length)\nconst LINES20 = ["),
    ("block('part20-new', 'New', LINES20, NEW20, 'v20')", "block('part21-new', 'New', LINES21, NEW21, 'v21'); y += GAP11.part - 200; block('part20-new', 'Version 20, as it was', LINES20, NEW20, 'v20')"),
    ("'os-store:v20:moved'", "'os-store:v21:moved'"),
    ("/* version 20's own sheets on top of those its parts are made from */\n", "/* version 21's own sheets on top of those its parts are made from */\nconst SHEETS21 = Object.fromEntries(['top', 'store'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts21-' + k).textContent); return [k, s] }))\nconst with21 = (piece) => (root) => { with16(piece)(root); const k = root._set21; root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[k === 'top' ? 'system' : 'store'], SHEETS21[k]] }\n/* version 20's own sheets on top of those its parts are made from */\n"),
    ("dir === 'v20' ? with20(mount)", "dir === 'v21' ? with21(mount) : dir === 'v20' ? with20(mount)"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
open(D + 'v21/canvas21.js', 'w').write(s)
N12, N13, N14, N15 = names['N12'], names['N13'], names['N14'], names['N15']; swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(N15['JS15']) + have(names['JS16']) + n17['JS17'] + o['JS18'] + o['JS19'] + JS20 + JS21 + ['v17/rows17.js', 'v16/rows16.js', 'v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v21/canvas21.js']
page = read('v21/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', N15['CSS15']), ('/*PARTS16*/', names['CSS16'])): page = page.replace(a, text(b))
sheet = lambda v, k, l: f'<style id="parts{v}-{k}" media="not all">\n{text(l)}\n</style>'
sheets = lambda v, d, l=lambda f: f: '\n'.join(sheet(v, k, l(f)) for k, f in d.items())
page = page.replace('<!--PARTS18-->', sheets(18, o['CSS18'], lambda f: ['v18/' + f])).replace('<!--PARTS19-->', sheets(19, o['CSS19'], lambda l: ['v19/look19.css'] + ['v19/' + f for f in l])).replace('<!--PARTS20-->', sheets(20, o['CSS20'])).replace('<!--PARTS21-->', sheets(21, CSS21))
page = page.replace('/*HEADER*/', read('v21/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v21.html', 'w').write(page)
print('v21.html', len(page), ' '.join(JS21))
