// Version 9: which screens stand on the canvas, their numbers (on from 202), and where.
'use strict'
sheet7.replaceSync(document.getElementById('parts').textContent)
const W7 = 384, H7 = 824, STEP = 440

const shotBg = (id) => `<img class="bg" src="v7/looks/${id}.png" alt="" draggable="false">`
/** A phone with its liquid top: html goes into the screen, o: { dark, cls, band, kind (what the top says), pull, life(root, dev, top) } */
const mountDev = (root, html, o = {}) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = dev7(html, o); const dev = root.querySelector('.dev'); life7(root); const top = (dev.top = top7(dev, { kind: o.kind || '', pull: o.pull !== false })); o.life?.(root, dev, top); return dev }
/** A real screen with something the top says over it: topPiece('volume', 'music') */
const topPiece = (kind, bg = 'os-home', o = {}) => (root) => mountDev(root, shotBg(bg) + (o.strip === false ? '' : '<i class="bgtop"></i>'), { kind, band: o.strip !== false, ...o })

/* ------------------------------------------------------------------ the rows. row(title, one line, [[id, name, mount(root), width, height] …], { col: 0 or 1 }): the numbers go on by themselves, in this order */
const ROWS9 = []
const row = (title, say, list, o = {}) => ROWS9.push({ title, say, list, ...o })
row('Behind the phone key', '159 as one phone. The key at the top left opens what is on it, and leads back.', [['p-live', 'Try it: 159, all of it', thumb9({ play: 'phone' })], ['p-have', 'Installed, behind the phone key', thumb9({ at: 'have' })], ['p-lead', 'Leaderboard, behind the phone key', thumb9({ at: 'lead' })]])
row('The glass runs open', 'Its circle stays, and is the left end of the field. Touch it on its way: it turns round.', [['f-top', 'At the top: the search opens', three9({ front: 'free', play: 'search' })], ['f-thumb', 'At your thumb: the search opens', thumb9({ play: 'search' })]])
row('160 with words only', 'No signs over the categories. The head is lower, the phones begin higher.', [['w-bar', 'Words in a bar', three9({ front: 'bar' })], ['w-free', 'Words alone', three9({ front: 'free' })]], { col: 1 })
row('161, two in a row', 'Never three. Four ways to lay it out.', [['t-twos', 'Two of each category', three9({ front: 'twos', play: 'all' })], ['t-rows', 'Rows to push, two at a time', three9({ front: 'rows', play: 'all' })], ['t-ones', 'One phone for each category', three9({ front: 'ones', play: 'all' })], ['t-all', 'All of them, by category', three9({ front: 'all', play: 'all' })]], { col: 1 })
row('The volume bar', '', [['v-slide', 'Volume, with weight', weight9, 464]])
// the next pieces of this version go here, one row(...) each

{ let n = 201; const ys = [0, 0], X0 = [0, 2060]
  ROWS9.forEach(({ title, say, list, col = 0 }, r) => { const x0 = X0[col], y = ys[col]; piece('row9-' + r, title, W7, H7, x0, y, (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="ttl7"><h2>${title}</h2>${say ? `<p>${say}</p>` : ''}</div>` })
    let x = x0 + STEP; for (const [id, name, mount, w = W7, h = H7] of list) { piece(id, `${++n} ${name}`, w, h, x, y, mount); x += w + STEP - W7 } ys[col] += H7 + 170 }) }

/* ------------------------------------------------------------------ far away nothing has to move, and nobody looks at what nobody has touched for a minute: then everything rests (a laptop's battery) */
{ let woke = performance.now(), held = []; const roots = () => [document, ...[...document.querySelectorAll('.tc-preview')].map((p) => p.shadowRoot).filter(Boolean)]
  const look = () => { const w = document.querySelector('.tc-world'); if (!w) return; const idle = performance.now() - woke > 60000, calm = idle || 1 / (parseFloat(w.style.getPropertyValue('--inv')) || 1) < .2
    if (idle !== !!held.idle) { if (idle) { held = roots().flatMap((r) => r.getAnimations()).filter((a) => a.playState === 'running'); held.forEach((a) => a.pause()) } else { held.forEach((a) => a.play()); held = [] } held.idle = idle }
    if (calm === window.calm7) return; window.calm7 = calm; document.querySelectorAll('.tc-preview').forEach((p) => p.shadowRoot?.querySelectorAll('os-ring').forEach((r) => (calm || !r._seen ? r.r?.stop() : r.r?.start()))) }
  for (const e of ['pointermove', 'pointerdown', 'wheel', 'keydown']) addEventListener(e, () => { const was = held.idle; woke = performance.now(); if (was) look() }, { passive: true, capture: true })
  setInterval(look, 500) }
for (const p of pieces7) { const t = document.createElement('template'); t.id = p.id; Object.assign(t.dataset, { name: p.name, w: p.w, x: p.x, y: p.y }); if (p.h) t.dataset.h = p.h; document.body.append(t); taste.setup(p.id, p.mount) }
