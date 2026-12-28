// Version 10: which screens stand on the canvas, their numbers (on from 214), and where.
'use strict'
sheet7.replaceSync(document.getElementById('parts').textContent)
const W7 = 384, H7 = 824, STEP = 440
const shotBg = (id) => `<img class="bg" src="v7/looks/${id}.png" alt="" draggable="false">`
/** A phone with its liquid top: html goes into the screen, o: { dark, cls, band, kind (what the top says), pull, life(root, dev, top) } */
const mountDev = (root, html, o = {}) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = dev7(html, o); const dev = root.querySelector('.dev'); life7(root); const top = (dev.top = top7(dev, { kind: o.kind || '', pull: o.pull !== false })); o.life?.(root, dev, top); return dev }

const ROWS10 = [], row = (title, say, list, o = {}) => ROWS10.push({ title, say, list, ...o })
// by itself: through a few of the places and back
const tour10 = (c) => [[2, () => c.open('look', c.el('look'))], [4.4, () => c.c.set('gap', 14)], [5.6, () => c.c.set('gap', 4)], [6.8, () => c.back()], [8.6, () => c.open('charge', c.el('charge'))], [12.4, () => c.back()], [14.2, () => c.open('conn', c.el('conn'))], [17, () => c.back()], [19.5]]
const type10 = (c, root) => [[2, () => c.search(true)], ...[...'dark'].map((x, i) => [3 + i * .19, () => { press9(root.querySelector(`[data-k="${x}"]`)); c.key(x) }]), [5.2, () => root.querySelector('[data-hits] .sw10')?.click()], [7.6, () => root.querySelector('[data-hits] .sw10')?.click()], [9.4, () => c.search(false)], [12]]
row('Settings: the first page', 'Eight places instead of eighteen rows. What a place says stands on it. Three ways.', [['s-tiles', 'Boxes, as on Home', set10({ first: 'tiles' })], ['s-names', 'Names, as New in the OS Store', set10({ first: 'names' })], ['s-phone', 'Your phone, then the names', set10({ first: 'phone' })], ['s-live', 'Try it: all of Settings', set10({ first: 'tiles', play: tour10 })]])
row('The pages', 'Each begins with what matters most, large. A box grows into its page and goes back into it.', [['p-conn', 'Connections', set10({ at: 'conn' })], ['p-look', 'Look', set10({ at: 'look' })], ['p-sound', 'Sound', set10({ at: 'sound' })], ['p-violet', 'Violet', set10({ at: 'violet' })], ['p-apps', 'Apps', set10({ at: 'apps' })], ['p-app', 'One app', set10({ at: 'app:8' })]])
row('The pages, further', '', [['p-lock', 'Lock', set10({ at: 'lock' })], ['p-charge', 'Battery', set10({ at: 'charge' })], ['p-phone', 'This phone', set10({ at: 'phone' })], ['p-time', 'Time and city', set10({ at: 'time' })], ['p-none', 'Not built yet', set10({ at: 'none:hotspot' })], ['p-dark', 'Look, in the dark', set10({ at: 'look', st: { dark: 1 } })]])
row('The search', 'It brings the control itself, right over the field.', [['q-dark', 'Type dark, and switch it there', set10({ play: type10 })], ['q-vol', 'Volume, set in the search', set10({ q: 'vol' })], ['q-none', 'Nothing found', set10({ q: 'sand' })]], { col: 1 })
row('Free flow', 'Nothing lies over what scrolls. It runs to the glass, under the time and the camera.', [['f-app', 'App Store, half way', FREE10.app({ scroll: 254, play: stroll10([254, 420, 0]) })], ['f-made', 'Made by you, half way', FREE10.made({ scroll: 398, play: stroll10([398, 380, 3]) })], ['f-set', 'A long page of Settings', set10({ at: 'look', scroll: 430 })], ['f-foot', 'The App Store with a free foot', FREE10.app({ scroll: 254, free: true })]], { col: 1 })
// the next pieces of this version go here, one row(...) each

{ let n = 213; const ys = [0, 0], X0 = [0, 3180]
  ROWS10.forEach(({ title, say, list, col = 0 }, r) => { const x0 = X0[col], y = ys[col]; piece('row10-' + r, title, W7, H7, x0, y, (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="ttl7"><h2>${title}</h2>${say ? `<p>${say}</p>` : ''}</div>` })
    let x = x0 + STEP; for (const [id, name, mount, w = W7, h = H7] of list) { piece(id, `${++n} ${name}`, w, h, x, y, mount); x += w + STEP - W7 } ys[col] += H7 + 170 }) }

/* ------------------------------------------------------------------ far away nothing has to move, and nobody looks at what nobody has touched for a minute: then everything rests (a laptop's battery) */
{ let woke = performance.now(), held = []; const roots = () => [document, ...[...document.querySelectorAll('.tc-preview')].map((p) => p.shadowRoot).filter(Boolean)]
  const look = () => { const w = document.querySelector('.tc-world'); if (!w) return; const idle = performance.now() - woke > 60000, calm = idle || 1 / (parseFloat(w.style.getPropertyValue('--inv')) || 1) < .2
    if (idle !== !!held.idle) { if (idle) { held = roots().flatMap((r) => r.getAnimations()).filter((a) => a.playState === 'running'); held.forEach((a) => a.pause()) } else { held.forEach((a) => a.play()); held = [] } held.idle = idle }
    if (calm === window.calm7) return; window.calm7 = calm; document.querySelectorAll('.tc-preview').forEach((p) => p.shadowRoot?.querySelectorAll('os-ring').forEach((r) => (calm || !r._seen ? r.r?.stop() : r.r?.start()))) }
  for (const e of ['pointermove', 'pointerdown', 'wheel', 'keydown']) addEventListener(e, () => { const was = held.idle; woke = performance.now(); if (was) look() }, { passive: true, capture: true })
  setInterval(look, 500) }
for (const p of pieces7) { const t = document.createElement('template'); t.id = p.id; Object.assign(t.dataset, { name: p.name, w: p.w, x: p.x, y: p.y }); if (p.h) t.dataset.h = p.h; document.body.append(t); taste.setup(p.id, p.mount) }
