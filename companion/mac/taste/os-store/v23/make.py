#!/usr/bin/env python3
"""Version 23 of the canvas, from its parts: python3 companion/mac/taste/os-store/v23/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas23.js is made here from version 22's: the same canvas with one version more on top.
A part of it is a set: rows23-NAME.js says which pieces it has (group23(title, [[number, id, name, mount, width, height] …]), width 384 and height 824 if not said), NAME23.js draws them, NAME23.css is its
sheet, NAME/ its pictures and films. A set has a scope of its own; v22/kit22.js and v23/kit23.js are in it (read those first), and what the first line of its rows names:   // from: v22/stores22.js
Of version 22 only what stays is shown under it (STAYS); all of it is still behind the arrow that goes back a version. Pictures for far away: far/ID.webp. all-*.js are made here."""
import os, re
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
class Whole:
    """Several make the page at once: a file is written only if it is another, and all of it in one go."""
    def __init__(self, f): self.f = f
    def write(self, t):
        if not os.path.exists(self.f) or open(self.f).read() != t:
            with open(f'{self.f}.{os.getpid()}', 'w') as w: w.write(t)
            os.replace(f'{self.f}.{os.getpid()}', self.f)
opens = lambda f, mode='r', **k: Whole(f) if mode == 'w' else open(f, mode, **k)
o = {'__file__': D + 'v22/make.py', 'open': opens}; exec(read('v22/make.py').split("page = read('v21/page.html')")[0], o)
have = o['have']
SETS23 = sorted(f[7:-3] for f in os.listdir(D + 'v23') if re.fullmatch(r'rows23-\w+\.js', f))
# what the owner liked of version 22, or said nothing against (their words are in docs/design/os-store/v23.md)
STAYS = [632, 634, 637, 639, 651, 656, 670, 692, 740, 742, 743, 744, 745, 746, 747, 750, 754]
JS23 = []
for name in SETS23:
    rows = read(f'v23/rows23-{name}.js'); older = re.match(r'// from:(.*)', rows)
    parts = have(['v19/liquid19.js', 'v19/scene19.js'] + (older.group(1).split() if older else []) + ['v22/kit22.js', 'v23/kit23.js', f'v23/{name}23.js'])
    opens(D + f'v23/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(parts) + "\n'use strict'\n{ const group23 = (title, list) => GROUP23('" + name + "', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/" + name + "/', HERE22 = 'v22/built/'\n" + '\n'.join(read(f) for f in parts) + '\n' + rows + '\n}\n')
    JS23.append(f'v23/all-{name}.js')
s = read('v22/canvas22.js')
for a, b in (
    ("// Made from v21/canvas21.js by make.py.\n// Version 22: what is new (from 600) on top;", "// Made from v22/canvas22.js by make.py.\n// Version 23: what is new (from 760) on top; under it what stays of version 22 (600 to 756),"),
    ("/* version 22 */\n", "/* version 23 */\nconst NEW23 = [], GROUP23 = (set, title, list) => { const g = NEW23.find((q) => q.title === title) || NEW23[NEW23.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set23 = set; return mount(root) }, ...more])) }\n/* version 22 */\n"),
    ("for (const rows of window.ROWS22 || []) rows()\n", "for (const rows of window.ROWS23 || []) rows()\nNEW23.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW23.sort((a, b) => a.list[0][0] - b.list[0][0])\nfor (const rows of window.ROWS22 || []) rows()\n{ const stays = new Set(" + str(STAYS) + "); for (const g of NEW22) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW22.length - 1; i >= 0; i--) if (!NEW22[i].list.length) NEW22.splice(i, 1) }\n"),
    ("const LINES22 = NEW22.map((g) => [g.title])\n", "const LINES23 = NEW23.map((g) => [g.title])\nconst LINES22 = [NEW22.map((g) => g.title)]\n"),
    ("mount: dir === 'v22' ? with22(mount)", "mount: dir === 'v23' ? with23(mount) : dir === 'v22' ? with22(mount)"),
    ("block('part22-new', 'New', LINES22, NEW22, 'v22')", "block('part23-new', 'New', LINES23, NEW23, 'v23'); y += GAP11.part - 200; block('part22-new', 'Version 22, what stays', LINES22, NEW22, 'v22')"),
    ("'os-store:v22:moved'", "'os-store:v23:moved'"),
    ("/* version 22's own sheets on top of those its parts are made from */\n", "/* version 23's own sheets on top of those its parts are made from */\nconst SHEETS23 = Object.fromEntries([...document.querySelectorAll('style[id^=parts23-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))\nconst with23 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS23[root._set23]] }\n/* version 22's own sheets on top of those its parts are made from */\n"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
opens(D + 'v23/canvas23.js', 'w').write(s)
js = [f for f in o['js'] if f != 'v22/canvas22.js']; at = js.index('v17/rows17.js'); js = js[:at] + JS23 + js[at:] + ['v23/canvas23.js']
# version 22's own page is made there; here it is taken as it is, with one more set of sheets and other scripts
page = read('v22.html'); first = page.index('<script src="v10/marks.js">'); page = page[:first] + '\n'.join(f'<script src="{f}"></script>' for f in js) + page[page.rindex('</script>') + 9:]
older = lambda k: (lambda m: [f.replace('.js', '.css') for f in m.group(1).split() if os.path.exists(D + f.replace('.js', '.css'))] if m else [])(re.match(r'// from:(.*)', read(f'v23/rows23-{k}.js')))
sheets = '\n'.join(f'<style id="parts23-{k}" media="not all">\n' + '\n'.join(read(f) for f in have(['v22/kit22.css'] + older(k) + ['v23/kit23.css', f'v23/{k}23.css'])) + '\n</style>' for k in SETS23)
first = page.index('<style id="parts22-'); page = page[:first] + sheets + '\n' + page[first:]
head = page.index('From:   v21'); end = page.index('-->', head); page = page[:head] + read('v23/header.txt').strip() + '\n' + page[end:]
page = page.replace('version 22', 'version 23', 1) if '<title>' in page else page
opens(D + 'v23.html', 'w').write(page)
print('v23.html', len(page), ' '.join(JS23))
