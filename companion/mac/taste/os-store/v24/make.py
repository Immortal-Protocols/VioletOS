#!/usr/bin/env python3
"""Version 24 of the canvas, from its parts: python3 companion/mac/taste/os-store/v24/make.py

What is new lies in this folder; the versions before are linked in from their own folders, unchanged. canvas24.js is made here from version 23's: the same canvas with one version more on top.
A part of it is a set: rows24-NAME.js says which pieces it has (group24(title, [[number, id, name, mount, width, height] …]), width 384 and height 824 if not said), NAME24.js draws them, NAME24.css is its
sheet, NAME/ its pictures and films. A set has a scope of its own; v22/kit22.js and v23/kit23.js are in it (read those first), and what the first line of its rows names:   // from: v22/stores22.js
Of version 23 only what stays is shown under it (STAYS); all of it is still behind the arrow that goes back a version. Pictures for far away: far/ID.webp. all-*.js are made here."""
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
o = {'__file__': D + 'v23/make.py', 'open': opens}; exec(read('v23/make.py').split("# version 22's own page is made there")[0], o)
have = o['have']
SETS24 = sorted(f[7:-3] for f in os.listdir(D + 'v24') if re.fullmatch(r'rows24-\w+\.js', f))
# what the owner liked of version 23, or said nothing against (their words are in docs/design/os-store/v24.md)
STAYS = [764, 790, 791, 811, 812, 820, 832, 833, 840]
JS24 = []
for name in SETS24:
    rows = read(f'v24/rows24-{name}.js'); older = re.match(r'// from:(.*)', rows)
    parts = have(['v19/liquid19.js', 'v19/scene19.js'] + (older.group(1).split() if older else []) + ['v22/kit22.js', 'v23/kit23.js', 'v24/flower339.js', 'v24/flower24.js', f'v24/{name}24.js'])
    opens(D + f'v24/all-{name}.js', 'w').write("// Made by make.py from " + ', '.join(parts) + "\n'use strict'\n{ const group24 = (title, list) => GROUP24('" + name + "', title, list), group23 = () => 0, group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE24 = 'v24/" + name + "/', HERE23 = 'v23/agent/', HERE22 = 'v22/built/'\n" + '\n'.join(read(f) for f in parts) + '\n' + rows + '\n}\n')
    JS24.append(f'v24/all-{name}.js')
s = read('v23/canvas23.js')
for a, b in (
    ("// Made from v22/canvas22.js by make.py.\n// Version 23: what is new (from 760) on top;", "// Made from v23/canvas23.js by make.py.\n// Version 24: what is new (from 860) on top; under it what stays of version 23 (760 to 859);"),
    ("/* version 23 */\n", "/* version 24 */\nconst NEW24 = [], GROUP24 = (set, title, list) => { const g = NEW24.find((q) => q.title === title) || NEW24[NEW24.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set24 = set; return mount(root) }, ...more])) }\n/* version 23 */\n"),
    ("for (const rows of window.ROWS23 || []) rows()\n", "for (const rows of window.ROWS24 || []) rows()\nNEW24.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW24.sort((a, b) => a.list[0][0] - b.list[0][0])\nfor (const rows of window.ROWS23 || []) rows()\n"),
    ("const LINES23 = NEW23.map((g) => [g.title])\n", "{ const stays = new Set(" + str(STAYS) + "); for (const g of NEW23) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW23.length - 1; i >= 0; i--) if (!NEW23[i].list.length) NEW23.splice(i, 1) }\nconst LINES24 = NEW24.map((g) => [g.title])\nconst LINES23 = [NEW23.map((g) => g.title)]\n"),
    ("mount: dir === 'v23' ? with23(mount)", "mount: dir === 'v24' ? with24(mount) : dir === 'v23' ? with23(mount)"),
    ("block('part23-new', 'New', LINES23, NEW23, 'v23')", "block('part24-new', 'New', LINES24, NEW24, 'v24'); y += GAP11.part - 200; block('part23-new', 'Version 23, what stays', LINES23, NEW23, 'v23')"),
    ("'os-store:v23:moved'", "'os-store:v24:moved'"),
    ("/* version 23's own sheets on top of those its parts are made from */\n", "/* version 24's own sheets on top of those its parts are made from */\nconst SHEETS24 = Object.fromEntries([...document.querySelectorAll('style[id^=parts24-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))\nconst with24 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS24[root._set24]] }\n/* version 23's own sheets on top of those its parts are made from */\n"),
): assert s.count(a) == 1, (a[:80], s.count(a)); s = s.replace(a, b)
opens(D + 'v24/canvas24.js', 'w').write(s)
js = [f for f in o['js'] if f != 'v23/canvas23.js']; at = js.index('v17/rows17.js'); js = js[:at] + JS24 + js[at:] + ['v24/canvas24.js']
# version 23's own page is made there; here it is taken as it is, with one more set of sheets and other scripts
page = read('v23.html'); first = page.index('<script src="v10/marks.js">'); page = page[:first] + '<script src="v24/rest24.js"></script>\n' + '\n'.join(f'<script src="{f}"></script>' for f in js) + page[page.rindex('</script>') + 9:]
older = lambda k: (lambda m: [f.replace('.js', '.css') for f in m.group(1).split() if os.path.exists(D + f.replace('.js', '.css'))] if m else [])(re.match(r'// from:(.*)', read(f'v24/rows24-{k}.js')))
sheets = '\n'.join(f'<style id="parts24-{k}" media="not all">\n' + '\n'.join(read(f) for f in have(['v22/kit22.css'] + older(k) + ['v23/kit23.css', f'v24/{k}24.css'])) + '\n</style>' for k in SETS24)
first = page.index('<style id="parts23-'); page = page[:first] + sheets + '\n' + page[first:]
head = page.index('From:   v22'); end = page.index('-->', head); page = page[:head] + read('v24/header.txt').strip() + '\n' + page[end:]
page = page.replace('version 23', 'version 24', 1) if '<title>' in page else page
opens(D + 'v24.html', 'w').write(page)
print('v24.html', len(page), ' '.join(JS24))
