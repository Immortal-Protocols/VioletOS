#!/usr/bin/env python3
"""Version 25 of the canvas, from its parts: python3 companion/mac/taste/os-store/v25/make.py
Made as version 24 is (v24/make.py: read that first), and that one is made on the way. New: every set here moves by v25/kit25.js; the moves22 of before is moves22old in it."""
import os, re
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
q = {'__file__': D + 'v24/make.py'}; exec(open(D + 'v24/make.py').read(), q)
read, opens, have = (lambda f: open(D + f).read()), q['opens'], q['have']
SETS = ['ease', 'top', 'line', 'hold', 'keys']
# what the owner called good of version 24, or said nothing against (docs/design/os-store/v25.md); 866, 867: "don't bother"
STAYS = [860, 861, 862, 863, 873, 874, 890, 891, 893, 894, 895, 896, 897, 898]
def older(k):
    m = re.match(r'// from:(.*)', read(f'v25/rows25-{k}.js')); return m.group(1).split() if m else []
JS = []
for k in SETS:
    parts = have(['v19/liquid19.js', 'v19/scene19.js'] + [f for f in older(k) if not f.startswith('v24')] + ['v22/kit22.js', 'v25/kit25.js', 'v23/kit23.js', 'v24/flower339.js', 'v24/flower24.js'] + (['v24/line24.js'] if k == 'line' else []) + [f for f in older(k) if f.startswith('v24')] + [f'v25/{k}25.js'])
    text = '\n'.join(read(f).replace('const moves22 = ', 'const moves22old = ') if f == 'v22/kit22.js' else read(f) for f in parts)
    if k == 'hold':   # (nothing wiggles)
        a = 'const wiggle = () => { if (!raf && !still)'; assert text.count(a) == 1; text = text.replace(a, 'const wiggle = () => { if (false)')
    opens(D + f'v25/all-{k}.js', 'w').write('// Made by make.py from ' + ', '.join(parts) + "\n'use strict'\n{ const group25 = (title, list) => GROUP25('" + k + "', title, list), group24 = () => 0, group23 = () => 0, group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE24 = 'v24/', HERE23 = 'v23/agent/', HERE22 = 'v22/built/'\n" + text + '\n' + read(f'v25/rows25-{k}.js') + '\n}\n'); JS.append(f'v25/all-{k}.js')
s = read('v24/canvas24.js')
for a, b in (
    ("/* version 24 */\n", "/* version 25 */\nconst NEW25 = [], GROUP25 = (set, title, list) => { const g = NEW25.find((q) => q.title === title) || NEW25[NEW25.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set25 = set; return mount(root) }, ...more])) }\n/* version 24 */\n"),
    ("for (const rows of window.ROWS24 || []) rows()\n", "for (const rows of window.ROWS25 || []) rows()\nNEW25.sort((a, b) => a.list[0][0] - b.list[0][0])\nfor (const rows of window.ROWS24 || []) rows()\n"),
    ("const LINES24 = NEW24.map((g) => [g.title])\n", "{ const stays = new Set(" + str(STAYS) + "); for (const g of NEW24) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW24.length - 1; i >= 0; i--) if (!NEW24[i].list.length) NEW24.splice(i, 1) }\nconst LINES25 = NEW25.map((g) => [g.title])\nconst LINES24 = NEW24.map((g) => [g.title])\n"),
    ("mount: dir === 'v24' ? with24(mount)", "mount: dir === 'v25' ? with25(mount) : dir === 'v24' ? with24(mount)"),
    ("block('part24-new', 'New', LINES24, NEW24, 'v24')", "block('part25-new', 'New', LINES25, NEW25, 'v25'); y += GAP11.part - 200; block('part24-new', 'Version 24, what stays', LINES24, NEW24, 'v24')"),
    ("'os-store:v24:moved'", "'os-store:v25:moved'"),
    ("/* version 24's own sheets on top of those its parts are made from */\n", "/* version 25's own sheets */\nconst SHEETS25 = Object.fromEntries([...document.querySelectorAll('style[id^=parts25-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))\nconst with25 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS25[root._set25]] }\n/* version 24's own sheets on top of those its parts are made from */\n"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
opens(D + 'v25/canvas25.js', 'w').write("// Made from v24/canvas24.js by v25/make.py\n" + s)
page = read('v24.html'); a = '<script src="v24/canvas24.js"></script>'; assert page.count(a) == 1
page = page.replace(a, '\n'.join(f'<script src="{f}"></script>' for f in JS + ['v25/canvas25.js']))
css = lambda k: '\n'.join(read(f) for f in have(['v22/kit22.css'] + [f.replace('.js', '.css') for f in older(k) if os.path.exists(D + f.replace('.js', '.css'))] + ['v23/kit23.css', f'v25/{k}25.css']))
first = page.index('<style id="parts24-'); page = page[:first] + '\n'.join(f'<style id="parts25-{k}" media="not all">\n{css(k)}\n</style>' for k in SETS) + '\n' + page[first:]
head = page.index('From:   v23'); end = page.index('-->', head); page = page[:head] + read('v25/header.txt').strip() + '\n' + page[end:]
opens(D + 'v25.html', 'w').write(page.replace('version 24', 'version 25', 1)); print('v25.html', len(page), ' '.join(JS))
