#!/usr/bin/env python3
"""Version 13 of the canvas, from its parts: python3 companion/mac/taste/os-store/v13/make.py

What is new lies in this folder; versions 12 and 11 are linked in from their own folders, unchanged. Only their edge gets a switch (edge12.js, made here), so
that a piece of version 12 can stand with version 13's top. A new piece: its file into JS13 and a line in rows13.js. Pictures for far away: far/ID.webp."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
src = read('v12/make.py'); names = {}
exec('\n'.join(l for l in src.split('\n') if l.startswith(('CSS =', 'JS11 =', 'JS12 =', 'CSS12 ='))), names)
JS13 = ['v13/' + f for f in ('liquid13.js', 'edge12.js', 'even.js', 'words.js', 'sliders.js', 'control.js', 'talk.js', 'top.js', 'open.js', 'hub.js')]
CSS13 = ['v13/' + f for f in ('look.css', 'hub.css')]
have = lambda l: [f for f in l if os.path.exists(D + f)]; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
one = 'const edge12 = (dev, o = {}) => {'; e = read('v12/edge.js'); assert one in e
open(D + 'v13/edge12.js', 'w').write("// Made from v12/edge.js by make.py: the same, with a switch. A piece that is mounted with even13() (canvas13.js) gets version 13's edge (even.js).\n" + e.replace(one, 'const edge12 = (dev, o = {}) => (window.EVEN13 ? edge13(dev, o) : edge120(dev, o)), edge120 = (dev, o = {}) => {'))
js12 = ['v13/edge12.js' if f == 'v12/edge.js' else f for f in names['JS12']]; new = [f for f in have(JS13) if f != 'v13/edge12.js']
page = read('v13/page.html').replace('/*PARTS*/', text(names['CSS'])).replace('/*PARTS12*/', text(names['CSS12'])).replace('/*PARTS13*/', text(CSS13)).replace('/*HEADER*/', read('v13/header.txt').strip())
page = page.replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in names['JS11'] + have(js12) + new + ['v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v13/canvas13.js']))
open(D + 'v13.html', 'w').write(page)
print('v13.html', len(page), len(new), 'parts')
