#!/usr/bin/env python3
"""Version 15 of the canvas, from its parts: python3 companion/mac/taste/os-store/v15/make.py

What is new lies in this folder; versions 14 to 11 are linked in from their own folders, unchanged. Three parts are made here from older ones: the switch that says
which edge a piece gets (edge12.js), the window of an app over a Home that stands still (open15.js, version 13's with other numbers) and the control center with rows that
come one by one (control15.js, version 14's). A new piece: its file into JS15 and a line in rows15.js. Pictures for far away: far/ID.webp."""
import os, re
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
read = lambda f: open(D + f).read()
def lines(f, starts):
    names = {}; exec('\n'.join(l for l in read(f).split('\n') if l.startswith(starts)), names); return names
N12 = lines('v12/make.py', ('CSS =', 'JS11 =', 'JS12 =', 'CSS12 =')); N13 = lines('v13/make.py', ('JS13 =', 'CSS13 =')); N14 = lines('v14/make.py', ('JS14 =', 'CSS14 ='))
JS15 = ['v15/' + f for f in ('liquid15.js', 'ring15.js', 'edge15.js', 'top15.js', 'open15.js', 'ways15.js', 'look15.js', 'control15.js', 'shop15.js')]
CSS15 = ['v15/look15.css']
have = lambda l: [f for f in l if os.path.exists(D + f)]; text = lambda l: '\n'.join(read(f).strip() for f in have(l))
def made(to, src, say, swaps, only=None):
    s = read(src)
    if only: s = s[s.index(only):]; s = s[:re.search(r'\n(?=\n|/\* =|const |//)', s[1:]).start() + 1] + '\n'
    for a, b in swaps: assert s.count(a) == 1, (src, a, s.count(a)); s = s.replace(a, b)
    open(D + to, 'w').write(f"// Made from {src} by make.py: {say}\n" + ("'use strict'\n" if only else '') + s)
made('v15/edge12.js', 'v12/edge.js', 'the same, with a switch: every piece gets the edge of its own version.', [("const edge12 = (dev, o = {}) => {", "const edge12 = (dev, o = {}) => (window.EVEN15 ? edge15(dev, o) : window.EVEN14 ? edge14(dev, o) : window.EVEN13 ? edge13(dev, o) : edge120(dev, o)), edge120 = (dev, o = {}) => {")])
made('v15/open15.js', 'v13/open.js', 'the window of an app; its numbers come from outside (OPEN15 in ways15.js), and Home may stand NEAR as large behind it.', [("const water13 = (p) => { const O = OPEN13, W", "const window15 = (p, O) => { const W"), ("H.style.visibility = big ? 'hidden' : ''\n", "H.style.visibility = big ? 'hidden' : ''; H.style.scale = O.NEAR === 1 ? '' : mix(1, O.NEAR, clamp(v.f, 0, 1)).toFixed(4)\n")], only='const water13 = ')
made('v15/control15.js', 'v14/control14.js', 'the control center as wide as the glass; its rows come one after the other, each as soon as the black is under it.', [("const control14 = ({", "const control15 = ({"),
  ("A.style.opacity = ia.toFixed(3); A.style.filter = ia > .995 ? '' : `blur(${(7 * (1 - ia)).toFixed(1)}px)`; A.style.visibility = ia < .01 ? 'hidden' : '';", "const goes = 1 - ramp12(t2, .02, .28); [...A.children].forEach((e, i) => { const y0 = Y[i], y1 = y0 + (i ? SL : KS), o = ramp12(s, y0 + (y1 - y0) * .35, y1 + 16) * goes; e.style.opacity = o.toFixed(3); e.style.filter = o > .995 ? '' : `blur(${(7 * (1 - o)).toFixed(1)}px)` }); A.style.visibility = goes < .01 || s < 40 ? 'hidden' : '';"),
  ("A.style.transform = keys ? `translateY(${(Math.min(0, ((hang ? l._base : s) - BASE) * .42) - 34 * ramp12(t2, 0, .5)).toFixed(1)}px)`", "A.style.transform = keys ? `translateY(${(-34 * ramp12(t2, 0, .5)).toFixed(1)}px)`"), ("const l = liquid14(host", "const l = liquid15(host")], only='const control14 = ')
open(D + 'v15/control15.js', 'a').write("/** The slider of version 14 with firm ends: past them nothing gives, and nothing swings back */\nconst firm15 = (el, o) => boxSlider14(el, o, { ...SL14.A, GIVE: .0001, THIN: 0 }, SL14.A.GROW)\n")
swap = {'v12/touch.js': 'v14/touch14.js', 'v12/edge.js': 'v15/edge12.js'}
js = N12['JS11'] + [swap.get(f, f) for f in have(N12['JS12'])] + [f for f in have(N13['JS13']) if f != 'v13/edge12.js'] + have(N14['JS14']) + have(JS15) + ['v15/rows15.js', 'v14/rows14.js', 'v13/rows13.js', 'v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v15/canvas15.js']
page = read('v15/page.html')
for a, b in (('/*PARTS*/', N12['CSS']), ('/*PARTS12*/', N12['CSS12']), ('/*PARTS13*/', N13['CSS13']), ('/*PARTS14*/', N14['CSS14']), ('/*PARTS15*/', CSS15)): page = page.replace(a, text(b))
page = page.replace('/*HEADER*/', read('v15/header.txt').strip()).replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in js))
open(D + 'v15.html', 'w').write(page)
print('v15.html', len(page), len(have(JS15)), 'parts')
