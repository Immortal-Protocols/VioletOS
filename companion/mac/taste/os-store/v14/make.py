#!/usr/bin/env python3
"""Version 14 of the canvas, from its parts: python3 companion/mac/taste/os-store/v14/make.py

What is new lies in this folder; versions 13, 12 and 11 are linked in from their own folders, unchanged. Two parts of version 12 get a switch, and version 13's
liquid can hang from the top edge alone; all three are made here from the old files (touch14.js, edge12.js, liquid14.js), so that every older piece stays as it was.
A new piece: its file into JS14 and a line in rows14.js. Pictures for far away: far/ID.webp."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
def lines(f, starts):
    names = {}; exec('\n'.join(l for l in read(f).split('\n') if l.startswith(starts)), names); return names
N12 = lines('v12/make.py', ('CSS =', 'JS11 =', 'JS12 =', 'CSS12 =')); N13 = lines('v13/make.py', ('JS13 =', 'CSS13 ='))
JS14 = ['v14/' + f for f in ('liquid14.js', 'edge14.js', 'sliders14.js', 'control14.js', 'keys14.js', 'talk14.js', 'top14.js', 'hub14.js')]
CSS14 = ['v14/look14.css']
have = lambda l: [f for f in l if os.path.exists(D + f)]; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
def made(to, src, say, swaps):
    s = read(src)
    for a, b in swaps: assert s.count(a) == 1, (src, a, s.count(a)); s = s.replace(a, b)
    open(D + to, 'w').write(f'// Made from {src} by make.py: {say}\n' + s)
made('v14/touch14.js', 'v12/touch.js', 'the same, with a switch. In a piece that is mounted with calm14() (canvas14.js) a key gives in (keys14.js: press14).', [("const press12 = (el, o = {}) => {", "const press12 = (el, o = {}) => (window.CALM14 || el.getRootNode?.()?._calm14 ? press14(el, o) : press120(el, o)), press120 = (el, o = {}) => {")])
made('v14/edge12.js', 'v12/edge.js', 'the same, with a switch: a piece of version 13 gets its edge (even13), one of version 14 its own (calm14).', [("const edge12 = (dev, o = {}) => {", "const edge12 = (dev, o = {}) => (window.EVEN14 ? edge14(dev, o) : window.EVEN13 ? edge13(dev, o) : edge120(dev, o)), edge120 = (dev, o = {}) => {")])
made('v14/liquid14.js', 'v13/liquid13.js', "the same, but what it hangs from is only the glass's top edge: its sides stay free (sides: true gives them back).", [("window.liquid13 = (host, { ink = '#000', rest = REST, z = 20, soft = true, corner = 48 } = {}) => {", "window.liquid14 = (host, { ink = '#000', rest = REST, z = 20, soft = true, corner = 48, sides = false } = {}) => {"), ("const walls = ink !== 'dark'", "const walls = sides"),
  ("ft.d * (1 - Math.sin(u * Math.PI / 2) ** ft.e)", "ft.d * hill14(u)")])
swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v14/edge12.js'}
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(JS14) + ['v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v14/canvas14.js']
page = read('v14/page.html').replace('/*PARTS*/', text(N12['CSS'])).replace('/*PARTS12*/', text(N12['CSS12'])).replace('/*PARTS13*/', text(N13['CSS13'])).replace('/*PARTS14*/', text(CSS14)).replace('/*HEADER*/', read('v14/header.txt').strip())
page = page.replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v14.html', 'w').write(page)
print('v14.html', len(page), len(have(JS14)), 'parts')
