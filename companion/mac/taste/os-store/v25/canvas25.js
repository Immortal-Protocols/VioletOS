// Made from v24/canvas24.js by v25/make.py
// Made from v23/canvas23.js by make.py.
// Version 24: what is new (from 860) on top; under it what stays of version 23 (760 to 859); under it what stays of version 22 (600 to 756), under it version 21 (590 to 599), under it version 20 (552 to 583), under it version 19 (500 to 551), under it version 18 (454 to 499), under it version 17 (445 to 453), version 16 (435 to 444), version 15 (414 to 434), version 14 (390 to 413), version 13 (360 to 389), version 12 (314 to 357) and version 11, each from its own
// files. Far away every phone is a picture of itself (v15/far, v14/far …); what is near and to be seen comes alive, one after the other.
'use strict'
sheet7.replaceSync(document.getElementById('parts').textContent)
const W7 = 384, H7 = 824, STEP = 440, SOLO11 = new URLSearchParams(location.search).get('solo')
const shotBg = (id) => `<img class="bg" src="v7/looks/${id}.png" alt="" draggable="false">`
/** A phone with its liquid top: html goes into the screen, o: { dark, cls, band, kind (what the top says), pull, sl, tone, onagent, bright, life(root, dev, top) } */
const mountDev = (root, html, o = {}) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = dev7(html, o); const dev = root.querySelector('.dev'); life7(root); const top = (dev.top = top7(dev, { ...o, kind: o.kind || '', pull: o.pull !== false })); o.life?.(root, dev, top); return dev }
const topPiece = (kind, bg = 'os-home', o = {}) => (root) => mountDev(root, shotBg(bg) + (o.strip === false ? '' : '<i class="bgtop"></i>'), { kind, band: o.strip !== false, ...o })

const sheet12 = new CSSStyleSheet(); sheet12.replaceSync(document.getElementById('parts12').textContent)

/* ------------------------------------------------------------------ the pieces. group12(title, [[number, id, name, mount, width] …]); version 11's rows are its own (new11, old11) */
const NEW13 = [], group13 = (title, list) => NEW13.push({ title, list }), sheet13 = new CSSStyleSheet(); sheet13.replaceSync(document.getElementById('parts13').textContent)
/** A piece of version 12 with version 13's edge: the same on both sides of the camera */
const even13 = (piece) => (root) => { window.EVEN13 = 1; try { return piece(root) } finally { window.EVEN13 = 0 } }, with13 = (piece) => (root) => { const r = piece(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet13]; return r }
/* version 14: every key gives in instead of growing (touch14.js), the black at the top has no sides (edge14.js). calm14(piece) mounts a piece so, of whatever version it is */
const NEW14 = [], group14 = (title, list) => NEW14.push({ title, list }), sheet14 = new CSSStyleSheet(); sheet14.replaceSync(document.getElementById('parts14').textContent)
const calm14 = (piece) => (root) => { root._calm14 = 1; window.CALM14 = window.EVEN14 = 1; try { return piece(root) } finally { window.CALM14 = window.EVEN14 = 0 } }, with14 = (piece) => (root) => { const r = calm14(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet13, sheet14]; return r }
/* version 15: an edge of true curves, her word with a light (edge15.js). Keys as in version 14 */
const NEW15 = [], group15 = (title, list) => NEW15.push({ title, list }), sheet15 = new CSSStyleSheet(); sheet15.replaceSync(document.getElementById('parts15').textContent)
const with15 = (piece) => (root) => { root._calm14 = 1; window.CALM14 = window.EVEN15 = 1; try { piece(root) } finally { window.CALM14 = window.EVEN15 = 0 } root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet13, sheet14, sheet15] }
/* version 25 */
const NEW25 = [], GROUP25 = (set, title, list) => { const g = NEW25.find((q) => q.title === title) || NEW25[NEW25.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set25 = set; return mount(root) }, ...more])) }
/* version 24 */
const NEW24 = [], GROUP24 = (set, title, list) => { const g = NEW24.find((q) => q.title === title) || NEW24[NEW24.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set24 = set; return mount(root) }, ...more])) }
/* version 23 */
const NEW23 = [], GROUP23 = (set, title, list) => { const g = NEW23.find((q) => q.title === title) || NEW23[NEW23.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set23 = set; return mount(root) }, ...more])) }
/* version 22 */
const NEW22 = [], GROUP22 = (set, title, list) => { const g = NEW22.find((q) => q.title === title) || NEW22[NEW22.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set22 = set; return mount(root) }, ...more])) }
/* version 21: no shade, Violet at the thumb, one page off the other */
const NEW21 = [], GROUP21 = (set, title, list) => { const g = NEW21.find((q) => q.title === title) || NEW21[NEW21.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set21 = set; return mount(root) }, ...more])) }
/* version 20: what the owner picked, refined */
const NEW20 = [], GROUP20 = (set, title, list) => { const g = NEW20.find((q) => q.title === title) || NEW20[NEW20.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set20 = set; return mount(root) }, ...more])) }
/* version 19: a liquid that branches */
const NEW19 = [], GROUP19 = (set, title, list) => { const g = NEW19.find((q) => q.title === title) || NEW19[NEW19.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set19 = set; return mount(root) }, ...more])) }
/* version 18: lines, room, the agent, text, My Violet */
const NEW18 = [], GROUP18 = (set, title, list) => { const g = NEW18.find((q) => q.title === title) || NEW18[NEW18.push({ title, list: [] }) - 1]; g.list.push(...list.map(([n, id, name, mount, ...more]) => [n, id, name, (root) => { root._set18 = set; return mount(root) }, ...more])) }
/* version 17: a liquid one takes hold of (belly17.js) */
const NEW17 = [], group17 = (title, list) => NEW17.push({ title, list })
/* version 16: one round body from every edge (belly16.js), the real ring (ring16.js) */
const NEW16 = [], group16 = (title, list) => NEW16.push({ title, list }), sheet16 = new CSSStyleSheet(); sheet16.replaceSync(document.getElementById('parts16').textContent)
const with16 = (piece) => (root) => { with15(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet16] }
/* version 18's own sheet (the .css files of v18) on top of version 16's and 17's */
const SHEETS18 = Object.fromEntries(['main', 'agent', 'text', 'mine'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts18-' + k).textContent); return [k, s] }))
const with18 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18[root._set18]] }
/* version 19's own sheets on top of all before */
const SHEETS19 = Object.fromEntries(['ways', 'agent', 'store', 'system'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts19-' + k).textContent); return [k, s] }))
const with19 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[root._set19]] }
/* version 25's own sheets */
const SHEETS25 = Object.fromEntries([...document.querySelectorAll('style[id^=parts25-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))
const with25 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS25[root._set25]] }
/* version 24's own sheets on top of those its parts are made from */
const SHEETS24 = Object.fromEntries([...document.querySelectorAll('style[id^=parts24-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))
const with24 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS24[root._set24]] }
/* version 23's own sheets on top of those its parts are made from */
const SHEETS23 = Object.fromEntries([...document.querySelectorAll('style[id^=parts23-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))
const with23 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS23[root._set23]] }
/* version 22's own sheets on top of those its parts are made from */
const SHEETS22 = Object.fromEntries([...document.querySelectorAll('style[id^=parts22-]')].map((e) => { const s = new CSSStyleSheet(); s.replaceSync(e.textContent); return [e.id.slice(8), s] }))
const with22 = (piece) => (root) => { with16(piece)(root); root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19.system, SHEETS20.top, SHEETS22[root._set22]] }
/* version 21's own sheets on top of those its parts are made from */
const SHEETS21 = Object.fromEntries(['top', 'store'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts21-' + k).textContent); return [k, s] }))
const with21 = (piece) => (root) => { with16(piece)(root); const k = root._set21; root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[k === 'top' ? 'system' : 'store'], SHEETS21[k]] }
/* version 20's own sheets on top of those its parts are made from */
const SHEETS20 = Object.fromEntries(['top', 'agent', 'mine', 'store'].map((k) => { const s = new CSSStyleSheet(); s.replaceSync(document.getElementById('parts20-' + k).textContent); return [k, s] }))
const with20 = (piece) => (root) => { with16(piece)(root); const k = root._set20; root.adoptedStyleSheets = [...root.adoptedStyleSheets, SHEETS18.main, SHEETS18.agent, SHEETS18.mine, SHEETS19[k === 'store' ? 'store' : k === 'agent' ? 'agent' : 'system'], SHEETS20[k]] }
const NEW12 = [], group12 = (title, list) => NEW12.push({ title, list })
const NEW11 = [], OLD11 = [], new11 = (title, say, list, o = {}) => NEW11.push({ title, say, list, ...o }), old11 = (title, say, list, o = {}) => OLD11.push({ title, say, list: list.map(([n, id, name, mount, w]) => [id, name, mount, w, n]), ...o })
for (const rows of window.ROWS25 || []) rows()
NEW25.sort((a, b) => a.list[0][0] - b.list[0][0])
for (const rows of window.ROWS24 || []) rows()
NEW24.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW24.sort((a, b) => a.list[0][0] - b.list[0][0])
for (const rows of window.ROWS23 || []) rows()
NEW23.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW23.sort((a, b) => a.list[0][0] - b.list[0][0])
for (const rows of window.ROWS22 || []) rows()
{ const stays = new Set([632, 634, 637, 639, 651, 656, 670, 692, 740, 742, 743, 744, 745, 746, 747, 750, 754]); for (const g of NEW22) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW22.length - 1; i >= 0; i--) if (!NEW22[i].list.length) NEW22.splice(i, 1) }
NEW22.forEach((g) => g.list.sort((a, b) => a[0] - b[0])); NEW22.sort((a, b) => a.list[0][0] - b.list[0][0])
for (const rows of window.ROWS21 || []) rows()
NEW21.forEach((g) => g.list.sort((a, b) => a[0] - b[0]))
for (const rows of window.ROWS20 || []) rows()
NEW20.forEach((g) => g.list.sort((a, b) => a[0] - b[0]))
for (const rows of window.ROWS19 || []) rows()
NEW19.forEach((g) => /^OS|^Every|^In an/.test(g.title) && g.list.sort((a, b) => a[0] - b[0])) // two hands drew these: by their numbers
for (const rows of window.ROWS18 || []) rows()
for (const rows of window.ROWS17 || []) rows()
for (const rows of window.ROWS16 || []) rows()
for (const rows of window.ROWS15 || []) rows()
for (const rows of window.ROWS14 || []) rows()
for (const rows of window.ROWS13 || []) rows()
for (const rows of window.ROWS12 || []) rows()
for (const rows of window.ROWS11 || []) rows()

/* ------------------------------------------------------------------ where everything stands. New: groups side by side, five lines, each under its name. Version 11 as it was, three columns */
{ const stays = new Set([764, 790, 791, 811, 812, 820, 832, 833, 840]); for (const g of NEW23) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW23.length - 1; i >= 0; i--) if (!NEW23[i].list.length) NEW23.splice(i, 1) }
{ const stays = new Set([860, 861, 862, 863, 873, 874, 890, 891, 893, 894, 895, 896, 897, 898]); for (const g of NEW24) g.list = g.list.filter((p) => stays.has(p[0])); for (let i = NEW24.length - 1; i >= 0; i--) if (!NEW24[i].list.length) NEW24.splice(i, 1) }
const LINES25 = NEW25.map((g) => [g.title])
const LINES24 = NEW24.map((g) => [g.title])
const LINES23 = [NEW23.map((g) => g.title)]
const LINES22 = [NEW22.map((g) => g.title)]
const LINES21 = [['Control center'], ['Violet at your thumb', 'Swiping back'], ['OS Store: a change']].map((l) => l.filter((t) => NEW21.some((g) => g.title === t))).filter((l) => l.length)
const LINES20 = [['Control center', 'The top edge'], ['Violet'], ['My Violet', 'Storage and apps'], ['To have in the OS Store'], ['OS Store: a change'], ['Everywhere']].map((l) => l.filter((t) => NEW20.some((g) => g.title === t))).filter((l) => l.length)
const LINES19 = [['How it branches'], ['Violet branches'], ['She and you'], ['OS Store: ways in'], ['OS Store: a change'], ['Everywhere'], ['In an app']].map((l) => l.filter((t) => NEW19.some((g) => g.title === t))).filter((l) => l.length)
const LINES18 = [['Control center'], ['Pulled down', 'The top edge'], ['The agent'], ['Mod an app'], ['Text'], ['My Violet'], ['Stores and Home']].map((l) => l.filter((t) => NEW18.some((g) => g.title === t))).filter((l) => l.length)
const LINES17 = [['Violet from the top', 'Violet from the side'], ['Control center']]
const LINES16 = [['Control center'], ['Violet comes and goes'], ["Violet's ring"]]
const LINES15 = [['The way back'], ['The top'], ['Looking and deleting', 'Control center'], ['App Store, while it is fetched']]
const LINES14 = [['Control center', 'Keys and keyboard'], ['Talking and writing', 'My Violet'], ['The top, with more room'], ['Looking, tapping, deleting']]
const LINES13 = [['Control center'], ['Sliders', 'Talking'], ['The top, even on both sides'], ['My Violet'], ['Opening and closing']]
const LINES12 = [['App Store', 'Talking and writing'], ['Control center and night light'], ['The liquid'], ['Deleting an app', 'My Violet', 'Opening and closing'], ['Icons']]
const LAY11 = [
  ['part12-v11', 'Everything, version 11', NEW11, [
    ['App Store', [['App Store'], ['My apps']], 4],
    ['Agent and Home', [['Agent', 'Agent: what lives in it'], ['Agent: the model', 'Agent: your Mac'], ['Agent: it builds', 'Home and the agent']]],
    ['Settings, sliders, dark pages', [['Settings', 'Settings: Violet and privacy'], ['Settings: connections and display', 'Settings: phone'], ['Sliders', 'The liquid on a dark page']]]]],
  ['part12-old', 'And before', OLD11, [
    ['OS Store', [['OS Store'], ['Your page']], 4],
    ['Agent', [['Agent: pair it'], ['Agent: ask'], ['Agent: it works'], ['Agent: it answers']]],
    ['Stores, Settings, Time Machine, top edge', [['App Store', 'Settings', 'Time Machine', 'The top edge'], ['What the edge says']]]]]]
const all11 = [], GAP11 = { x: 56, y: 170, col: 420, row: 130, part: 420 }
{ const text = (id, t, x, y, w, h, c) => all11.push({ id, name: 'Heading · ' + t + ' ' + id, w, h, x, y, plain: true, mount: (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="${c}">${t}</div>` } })
  let y = 0; const block = (id, title, lines, groups, dir, wrap) => { text(id, title, 0, y, 2600, 262, 'big11'); y += 300; for (const line of lines) { let x = 0, any = 0, tall = H7; for (const t of line) { const g = groups.find((q) => q.title === t); if (!g?.list.length) continue; any = 1; text(`${id}-${t.toLowerCase().replace(/[^a-z]+/g, '-')}`, t, x, y, 384 * Math.max(2, g.list.length), 126, 'big11 md'); for (const [no, id, name, mount, w = W7, hh = H7] of g.list) { tall = Math.max(tall, hh); all11.push({ id, name: `${no} ${name}`, mount: dir === 'v25' ? with25(mount) : dir === 'v24' ? with24(mount) : dir === 'v23' ? with23(mount) : dir === 'v22' ? with22(mount) : dir === 'v21' ? with21(mount) : dir === 'v20' ? with20(mount) : dir === 'v19' ? with19(mount) : dir === 'v18' ? with18(mount) : dir === 'v17' || dir === 'v16' ? with16(mount) : dir === 'v15' ? with15(mount) : dir === 'v14' ? with14(mount) : dir === 'v13' ? with13(mount) : mount, w, h: hh, x, y: y + 214, dir }); x += w + GAP11.x } x += 170 } if (any) y += 214 + tall + 200 } }
  block('part25-new', 'New', LINES25, NEW25, 'v25'); y += GAP11.part - 200; block('part24-new', 'Version 24, what stays', LINES24, NEW24, 'v24'); y += GAP11.part - 200; block('part23-new', 'Version 23, what stays', LINES23, NEW23, 'v23'); y += GAP11.part - 200; block('part22-new', 'Version 22, what stays', LINES22, NEW22, 'v22'); y += GAP11.part - 200; block('part21-new', 'Version 21, as it was', LINES21, NEW21, 'v21'); y += GAP11.part - 200; block('part20-new', 'Version 20, as it was', LINES20, NEW20, 'v20'); y += GAP11.part - 200; block('part19-new', 'Version 19, as it was', LINES19, NEW19, 'v19'); y += GAP11.part - 200; block('part18-new', 'Version 18, as it was', LINES18, NEW18, 'v18'); y += GAP11.part - 200; block('part17-new', 'Version 17, as it was', LINES17, NEW17, 'v17'); y += GAP11.part - 200; block('part16-new', 'Version 16, as it was', LINES16, NEW16, 'v16'); y += GAP11.part - 200; if (!window.ONLY14) block('part15-new', 'Version 15, as it was', LINES15, NEW15, 'v15'); y += GAP11.part - 200; if (!window.ONLY14) { block('part14-new', 'Version 14, as it was', LINES14, NEW14, 'v14'); y += GAP11.part - 200 } if (!window.ONLY14) { block('part13-new', 'Version 13, as it was', LINES13, NEW13, 'v13'); y += GAP11.part - 200 } if (!window.ONLY14) block('part12-new', 'Version 12, as it was', LINES12, NEW12, 'v12')
  y += GAP11.part - 200
  if (!window.ONLY14) { let n = 236; const num = (rows) => rows.forEach((r) => (r.list = r.list.map(([id, name, mount, w = W7, no]) => ({ id: no ? 'o' + no : id, name: `${no || ++n} ${name}`, mount, w })))); num(NEW11); num(OLD11)
    const row = (r, x0, y0, wrap, rows0) => { const H = r.h || H7; all11.push({ id: 'row12-' + all11.length, name: 'Row · ' + r.title + (rows0 === OLD11 ? ', before' : ''), w: W7, h: H, x: x0, y: y0, plain: true, mount: (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="ttl7"><h2>${r.title}</h2>${r.say ? `<p>${r.say}</p>` : ''}</div>` } }); let x = x0 + W7 + GAP11.x, y = y0, right = x; r.list.forEach((p, i) => { if (i && i % wrap === 0) { x = x0 + W7 + GAP11.x; y += H + (r.h ? 80 : GAP11.y) } all11.push({ ...p, h: H, x, y }); x += p.w + GAP11.x; right = Math.max(right, x) }); return [right, y + H] }
    const xs = [0]; for (const [id, title, rows, cols] of LAY11) { text(id, title, 0, y, 2600, 262, 'big11'); let low = 0; cols.forEach(([name, lines, wrap = 99], c) => { let ly = y + 500, wide = 0; const x0 = xs[c]; text(`${id}-${c}`, name, x0, y + 280, 2200, 126, 'big11 md'); for (const line of lines) { let x = x0, bottom = ly; for (const t of line) { const r = rows.find((q) => q.title === t); if (!r) throw new Error('no row ' + t); r.laid = 1; const [right, b] = row(r, x, ly, wrap, rows); x = right + GAP11.row; bottom = Math.max(bottom, b); wide = Math.max(wide, right - x0) } ly = bottom + GAP11.y } low = Math.max(low, ly); if (xs.length === c + 1) xs.push(x0 + wide + GAP11.col); else xs[c + 1] = Math.max(xs[c + 1], x0 + wide + GAP11.col) }); const left = rows.filter((r) => !r.laid); if (left.length) throw new Error('not laid out: ' + left.map((r) => r.title)); y = low + GAP11.part } } }
/* It opens on what is new, large enough to be read; on a phone's own screen one phone fills the width. Only as long as nobody has moved the view on this version; Fit shows all of it */
const seen11 = 'os-store:v25:moved', open11 = (() => { const W = innerWidth, H = innerHeight, first = all11.find((p) => !p.plain); if (W < 700) { const z = Math.min(W * .86 / W7, (H - 96) / H7); return { x: (W - W7 * z) / 2 - first.x * z, y: 56 - first.y * z, z } } const z = Math.min(.66, Math.max(.44, W / 3200)); return { x: 44, y: 30, z } })()
let fresh11 = false; if (!SOLO11) try { fresh11 = !localStorage.getItem(seen11); if (fresh11) localStorage.setItem(`taste-canvas:v2:${location.pathname.replace(/[^/]*$/, '')}`, JSON.stringify({ v: 2, cam: open11 })) } catch {}

/* ------------------------------------------------------------------ far a picture, near alive. A phone that is not on the screen, or smaller than 120 there, is its own picture and
   nothing in it runs; the others are brought to life one after the other. After a minute without a hand everything rests, until something is touched */
const ALIVE11 = { on: .325, off: .3125 } // 120 of 384
const near11 = () => { const w = document.querySelector('.tc-world'); return w ? 1 / (parseFloat(w.style.getPropertyValue('--inv')) || 1) : 1 }
const inView11 = new IntersectionObserver((es) => { for (const e of es) e.target._p11.seen = e.isIntersecting })
const lazy11 = (p) => (root) => { if (p.plain) root.host.closest('.tc-item')?.classList.add('pln11'); if (SOLO11 || p.plain) return p.mount(root); root.adoptedStyleSheets = [sheet7]; p.root = root; p.host = root.host; p.host._p11 = p; p.img = new Image(); p.img.className = 'far11'; p.img.alt = ''; p.img.decoding = 'async'; p.img.src = `${p.dir || 'v11'}/far/${p.id}.webp`; root.append(p.img); p.host.classList.add('far'); inView11.observe(p.host) }
/** Everything in it that moves by itself: marks, rings, loops, the animations of the page; the agent inside an app too */
const parts11 = (root, f, a) => { for (const x of root.getAnimations?.() || []) a(x); for (const e of root.querySelectorAll('*')) { if (e._sight || e._lq || e._seen !== undefined) f(e); if (e.shadowRoot && e.localName === 'div') parts11(e.shadowRoot, f, a) } }
const rest11 = (p, on) => { if (!!p.rests === on) return; p.rests = on; parts11(p.root, (e) => { if (e._lq) return e._lq.see(!on); if (on) { inSight.unobserve(e); e._seen = false; e._sight?.(false) } else inSight.observe(e) }, (a) => { if (on) { if (a.playState === 'running') { a.pause(); a._p11 = 1 } } else if (a._p11) { a._p11 = 0; a.play() } }) }
if (!SOLO11) { let woke = performance.now(), idle = false
  const look = () => { const z = near11(); document.documentElement.classList.toggle('small11', z < .15); if (fresh11) { const w = document.querySelector('.tc-world'), m = w && w.style.visibility !== 'hidden' && w.style.transform.match(/translate\((-?[\d.e-]+)px, ?(-?[\d.e-]+)px\) scale\(([\d.e-]+)\)/); if (m && Math.abs(m[1] - open11.x) + Math.abs(m[2] - open11.y) + 400 * Math.abs(m[3] - open11.z) > 3) { fresh11 = false; try { localStorage.setItem(seen11, 1) } catch {} } }
    idle = performance.now() - woke > 60000; window.calm7 = idle; let one = null; for (const p of all11) { if (p.plain || !p.host) continue; const near = p.seen && z >= (p.live && !p.far ? ALIVE11.off : ALIVE11.on); if (p.live) { p.far = !near; if (p.host.classList.contains('far') === near) p.host.classList.toggle('far', !near); rest11(p, !near || idle) } else if (near && !idle && !one) one = p }
    if (one) { one.live = true; one.mount(one.root); one.root.append(one.img); one.host.classList.remove('far'); setTimeout(look, 30) } }
  for (const e of ['pointermove', 'pointerdown', 'wheel', 'keydown', 'touchstart']) addEventListener(e, () => { woke = performance.now(); if (idle) look() }, { passive: true, capture: true })
  setInterval(look, 180) }
for (const p of all11) { const t = document.createElement('template'); t.id = p.id; Object.assign(t.dataset, { name: p.name, w: p.w, x: p.x, y: p.y }); if (p.h) t.dataset.h = p.h; document.body.append(t); taste.setup(p.id, lazy11(p)) }
