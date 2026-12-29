#!/usr/bin/env python3
"""Version 11 of the canvas, from its parts: python3 companion/mac/taste/os-store/v11/make.py

A new piece: its file into this folder and into JS below, and a line in rows.js. The numbers go on by themselves.
Pictures for far away (far/ID.webp) are taken by the canvas's own page, one by one (?solo=ID)."""
import os
D = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..') + '/'
CSS = ['v8/parts.css', 'v8/stores.css', 'v8/agent.css', 'v8/time.css', 'v9/stores.css', 'v10/settings.css', 'v11/base.css', 'v11/store.css', 'v11/settings.css', 'v11/agent.css']
JS = ['v10/marks.js', 'v11/signs.js', 'v11/ring.js', 'v8/parts.js', 'v11/flower.js', 'v11/slider.js', 'v11/top.js', 'v8/agent.js', 'v8/stores.js', 'v8/time.js', 'v9/stores.js', 'v9/volume.js', 'v10/light.js', 'v11/flow.js', 'v10/parts.js', 'v10/settings.js', 'v10/free.js', 'v11/book.js', 'v11/store.js', 'v11/settings.js', 'v11/sliders.js', 'v11/living.js', 'v11/pair.js', 'v11/agent.js', 'v11/home.js']
JS = [f for f in JS if os.path.exists(D + f)]; CSS = [f for f in CSS if os.path.exists(D + f)]
page = open(D + 'v11/page.html').read()
page = page.replace('/*PARTS*/', '\n'.join(open(D + f).read().strip() for f in CSS)).replace('/*HEADER*/', open(D + 'v11/header.txt').read().strip())
page = page.replace('<!--SCRIPTS-->', '\n'.join(f'<script src="{f}"></script>' for f in JS + ['v11/rows.js', 'v11/liked.js', 'v11/canvas11.js']))
open(D + 'v11.html', 'w').write(page)
print('v11.html', len(page))
