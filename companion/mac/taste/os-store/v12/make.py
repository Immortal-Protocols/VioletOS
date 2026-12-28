#!/usr/bin/env python3
"""Version 12 of the canvas, from its parts: python3 companion/mac/taste/os-store/v12/make.py

What is new lies in this folder: shape.js, touch.js, words.js (the laws), edge.js (the liquid), and the pieces. Version 11 is linked in from its own
folder, unchanged. A new piece: its file into JS12 and a line in rows12.js. Pictures for far away: far/ID.webp, taken from ?solo=ID."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
CSS = ['v8/parts.css', 'v8/stores.css', 'v8/agent.css', 'v8/time.css', 'v9/stores.css', 'v10/settings.css', 'v11/base.css', 'v11/store.css', 'v11/settings.css', 'v11/agent.css']
JS11 = ['v10/marks.js', 'v11/signs.js', 'v11/ring.js', 'v8/parts.js', 'v11/flower.js', 'v11/slider.js', 'v11/top.js', 'v8/agent.js', 'v8/stores.js', 'v8/time.js', 'v9/stores.js', 'v9/volume.js', 'v10/light.js', 'v11/flow.js', 'v10/parts.js', 'v10/settings.js', 'v10/free.js', 'v11/book.js', 'v11/store.js', 'v11/settings.js', 'v11/sliders.js', 'v11/living.js', 'v11/pair.js', 'v11/agent.js', 'v11/home.js']
JS12 = ['v12/' + f for f in ('shape.js', 'touch.js', 'words.js', 'signs.js', 'edge.js', 'dictate.js', 'talk.js', 'wordsup.js', 'home.js', 'night.js', 'control.js', 'control2.js', 'cases.js', 'cases2.js', 'see.js', 'figs.js', 'open.js', 'delete.js', 'keys.js', 'shop.js', 'days.js', 'hub.js', 'calm.js', 'shift.js', 'sets.js', 'icons.js', 'leads.js')]
CSS12 = ['v12/' + f for f in ('look.css', 'talk.css', 'control.css', 'pieces.css', 'open.css', 'shop.css', 'hub.css', 'icons.css')]
have = lambda l: [f for f in l if os.path.exists(D + f)]; text = lambda l: '\n'.join(open(D + f).read().strip() for f in have(l))
page = open(D + 'v12/page.html').read().replace('/*PARTS*/', text(CSS)).replace('/*PARTS12*/', text(CSS12)).replace('/*HEADER*/', open(D + 'v12/header.txt').read().strip())
page = page.replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in JS11 + have(JS12) + ['v12/rows12.js', 'v11/rows.js', 'v11/liked.js', 'v12/canvas12.js']))
open(D + 'v12.html', 'w').write(page)
print('v12.html', len(page), len(have(JS12)), 'parts')
