// Version 8: which screens stand on the canvas, their numbers (on from 140), and where.
'use strict'
sheet7.replaceSync(document.getElementById('parts').textContent)
const W7 = 384, H7 = 824, STEP = 440

/* ------------------------------------------------------------------ what lies under the edge in the examples: real screens of the phone */
const shotBg = (id) => `<img class="bg" src="v7/looks/${id}.png" alt="" draggable="false">`
const mountDev = (root, html, o = {}) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = dev7(html, o); const dev = root.querySelector('.dev'); life7(root); const top = (dev.top = top7(dev, { kind: o.kind || '', pull: o.pull !== false })); o.life?.(root, dev, top); return dev }
const topPiece = (kind, bg = 'os-home', o = {}) => (root) => mountDev(root, shotBg(bg) + (o.strip === false ? '' : '<i class="bgtop"></i>'), { kind, band: o.strip !== false, ...o })
// only the upper part of a phone, for what is small: it goes on below, out of the picture
const cutPiece = (kind, bg, o = {}) => (root) => { topPiece(kind, bg, o)(root); root.firstElementChild.classList.add('cut') }

/* ------------------------------------------------------------------ live: the top edge. It plays by itself until somebody touches it */
const SAY7 = [['Violet', [['listening', 'Listening'], ['thinking', 'Thinking'], ['working', 'Working'], ['need', 'It asks you'], ['ready', 'It is ready'], ['install', 'Installing'], ['mac', 'The Mac is asleep']]], ['The phone', [['on', 'It is on'], ['mara', 'Mara wrote'], ['timer', 'A timer'], ['music', 'Music'], ['volume', 'Volume'], ['charge', 'Charging'], ['low', 'Little left'], ['update', 'A new Violet']]]]
const liveTop = (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="live7">${dev7(shotBg('os-home') + '<i class="bgtop"></i>')}<div class="say77"><h2>Pull the top edge down</h2><p>With the mouse, anywhere on it. Push it back up. Or choose what it says:</p>${SAY7.map(([g, l]) => `<div><span>${g}</span><p>${l.map(([k, t]) => `<button data-say="${k}">${t}</button>`).join('')}</p></div>`).join('')}<div><span></span><p><button data-say="">Nothing</button><button data-say="open">All of it</button></p></div></div></div>`
  const dev = root.querySelector('.dev'), top = (dev.top = top7(dev)), bs = [...root.querySelectorAll('[data-say]')], order = ['timer', 'thinking', 'volume', 'mara', 'need', 'charge', 'music', 'update', 'on', 'listening']; life7(root); let i = -1, auto = !still, next = 1.4
  const say = (k) => { bs.forEach((b) => b.classList.toggle('sel', b.dataset.say === k)); if (k === 'open') return top.pulldown(); if (top.open) top.close(); k ? top.show(k) : top.hide() }
  root.querySelector('.live7').addEventListener('pointerdown', () => (auto = false), true); bs.forEach((b) => b.addEventListener('click', () => say(b.dataset.say)))
  setInterval(() => { const at = top.open ? 'open' : top.kind; bs.forEach((b) => b.classList.toggle('sel', b.dataset.say === at && !!at)) }, 250)
  loop7(root.querySelector('.say77'), (t) => { if (!auto || t < next) return; if (top.kind) { say(''); next = t + .75 } else { i = (i + 1) % order.length; say(order[i]); next = t + 2.9 } }) }
const liveAgent = (root) => { const w = document.createElement('div'); w.className = 'live7'; root.adoptedStyleSheets = [sheet7]; const host = document.createElement('div'), sr = host.attachShadow({ mode: 'open' }); w.append(host); w.insertAdjacentHTML('beforeend', `<div class="say77"><h2>The whole agent, live</h2><p>Tap through it. Or go straight to:</p>${[['Pair', ['first', 'scan', 'paired', 'mac']], ['Ask', ['home', 'type', 'voice', 'dictate', 'plus']], ['It works', ['think', 'plan', 'build', 'steps', 'add']], ['It answers', ['need', 'done', 'broke', 'chats', 'who', 'asleep']]].map(([g, l]) => `<div><span>${g}</span><p>${l.map((k) => `<button data-say="${k}">${AN7[k]}</button>`).join('')}</p></div>`).join('')}</div>`); root.append(w)
  agent7('home')(sr); const dev = sr.querySelector('.dev'), bs = [...w.querySelectorAll('[data-say]')]; bs.forEach((b) => b.addEventListener('click', () => dev.go(b.dataset.say))); setInterval(() => { const at = dev.at7?.(); bs.forEach((b) => b.classList.toggle('sel', b.dataset.say === at)) }, 300) }
const AN7 = { first: 'Not paired yet', scan: 'Read the Mac’s code', show: 'Show a code to the Mac', paired: 'Paired', mac: 'Your Mac', who: 'Who answers', asleep: 'The Mac is asleep', home: 'The first page', type: 'You type', plus: 'Add something', dictate: 'You dictate', voice: 'You talk', speak: 'Violet talks', think: 'It thinks', plan: 'It says what it would do', more: 'You want it different', build: 'It builds, and you watch', steps: 'What it did', add: 'You add something meanwhile', need: 'It asks before it installs', done: 'Before and after', broke: 'It did not work', stopped: 'You stopped it', chats: 'Your chats', talk: 'Only a question' }

const ROWS7 = []
const row = (title, say, list, o = {}) => ROWS7.push({ title, say, list, ...o })
const openTop = (sl) => (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = dev7(shotBg('os-home') + '<i class="bgtop"></i>'); const dev = root.querySelector('.dev'); life7(root); const top = (dev.top = top7(dev, { sl })); top.pulldown(true) }
row('The top edge, once more', 'New sliders, and one measure for everything that stands in it.', [
  ['t-live', 'Try it: pull the top edge', liveTop, 780], ['t-row', 'Sliders as the system has them', openTop('row')], ['t-side', 'The same, side by side', openTop('side')], ['t-tall', 'Sliders that fill from below', openTop('tall')], ['t-line', 'Sliders as a line', openTop('line')],
])
row('What it says', 'The same room left, right and below, in every message.', [
  ['n-timer', 'A timer', cutPiece('timer', 'notes')], ['n-volume', 'Volume', cutPiece('volume', 'music')], ['n-charge', 'Charging', cutPiece('charge', 'os-home')], ['n-low', 'Little left', cutPiece('low', 'calculator')], ['n-music', 'Music', cutPiece('music', 'mulholland')], ['n-mara', 'Someone wrote', cutPiece('mara', 'sunslip')], ['n-on', 'It is on', cutPiece('on', 'os-droplet-volume')],
  ['n-up', 'A new Violet', cutPiece('update', 'notes')], ['n-need', 'Violet asks you', cutPiece('need', 'sunslip')], ['n-ready', 'It is ready', cutPiece('ready', 'music')], ['n-inst', 'Installing', cutPiece('install', 'os-home')], ['n-mac', 'The Mac is asleep', cutPiece('mac', 'os-home')], ['s-l', 'Listening', cutPiece('listening', 'music')], ['s-t', 'Thinking', cutPiece('thinking', 'notes')],
], { h: 330, wrap: 7 })
row('App Store, the first page', 'Categories always in sight. Nothing larger than a name.', [['h-foot', '91 again: at your thumb', store7(H7S.foot)], ['h-signs', '91 with the signs of 95', store7(H7S.signs)], ['h-tiles', '95 for apps', store7(H7S.tiles)], ['o-home', 'OS Store, in the system’s sizes', store7(osHome())], ['i-have', 'Installed', store7(HAVE7())]])
row('One thing, and Mod', 'As 99, without What’s new. Mod is a key of its own again.', [['c-app', 'An app', store7(pageOf(SUN8))], ['c-app2', 'The same page, further down', store7(pageOf(SUN8), { at: 560 })], ['c-os', 'A change', store7(pageOf(DROP8))], ['m-out', 'Mod under the forks, as before', treeCard(false), 384, 0], ['m-in', 'Mod as one of the forks', treeCard(true), 384, 0]])
row('Your page', 'Five things on it are yours. Only they can be changed.', [['y-page', 'Yours, before it is in', store7(YOURS())], ['y-edit', 'Edit: what is yours', store7(EDIT8())], ['y-name', 'Edit: the name', store7(EDIT8('name'))], ['y-cat', 'Edit: the category', store7(EDIT8('cat'))]])
row('Time Machine', 'The phones of 108, the wheel of 111.', [['tm', 'Try it: turn the wheel', time7('wheel')], ['tm-ask', 'Go back: it floats', (root) => { const S = T7.wheel(); mountDev(root, S.html + ASK7(), { dark: true, top: true }); S.life(root); root.host7.set(4) }], ['corner', 'The corner, before and now', corner8, 760, 0]])

// the second column: the agent
const ag = (ids, first = []) => [...first, ...ids.map((k) => ['a-' + k, AN7[k], agent7(k, { stay: true })])]
row('The agent: pair it', 'The picture says it. Two lines under it are enough.', ag(['first', 'scan', 'show', 'paired', 'mac', 'who'], [['a-live', 'Try it: the whole agent', liveAgent, 780]]), { col: 1 })
row('The agent: ask', 'The keyboard is only keys. The ring is smaller while you talk.', ag(['home', 'type', 'plus', 'dictate', 'voice', 'speak', 'chats']), { col: 1 })
row('The agent: it works', 'The ring stands over its words. What it does is said at the top.', ag(['think', 'plan', 'more', 'build', 'steps', 'add', 'stopped']), { col: 1 })
row('The agent: it answers', 'Nothing happens to your phone before you say so.', ag(['need', 'done', 'broke', 'talk', 'asleep']), { col: 1 })

const NUM7 = {}
{ let n = 139; const ys = [0, 0], X0 = [0, 5320] // two columns, so all of it fits a wide screen
  ROWS7.forEach(({ title, say, list, h = H7, wrap = 99, room = 0, col = 0 }, r) => {
    const cut = h === 330, x0 = X0[col], y = ys[col]; piece('row-' + r, title, W7, cut || room ? 330 : H7, x0, y, (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="ttl7 ${cut || room ? 'low' : ''}"><h2>${title}</h2><p>${say}</p></div>` })
    let x = x0 + STEP, line = 0; list.forEach(([id, name, mount, w = W7, hh = h], c) => { if (c && c % wrap === 0) { x = x0 + STEP; line++ } NUM7[id] = ++n; piece(id, `${n} ${name}`, w, hh, x, y + line * 510, mount); x += w + STEP - W7 })
    ys[col] += (room || (cut ? 330 : H7)) + line * 510 + 170 }) }

/* ------------------------------------------------------------------ far away nothing has to move: rings and drawings rest when the canvas is small;
   and nobody looks at what nobody has touched for a minute: then everything rests (a laptop's battery), until the next movement */
{ let woke = performance.now(), held = []; const roots = () => [document, ...[...document.querySelectorAll('.tc-preview')].map((p) => p.shadowRoot).filter(Boolean)]
  const look = () => { const w = document.querySelector('.tc-world'); if (!w) return; const idle = performance.now() - woke > 60000, calm = idle || 1 / (parseFloat(w.style.getPropertyValue('--inv')) || 1) < .24
    if (idle !== !!held.idle) { if (idle) { held = roots().flatMap((r) => r.getAnimations()).filter((a) => a.playState === 'running'); held.forEach((a) => a.pause()) } else { held.forEach((a) => a.play()); held = [] } held.idle = idle }
    if (calm === window.calm7) return; window.calm7 = calm; document.querySelectorAll('.tc-preview').forEach((p) => p.shadowRoot?.querySelectorAll('os-ring').forEach((r) => (calm || !r._seen ? r.r?.stop() : r.r?.start()))) }
  for (const e of ['pointermove', 'pointerdown', 'wheel', 'keydown']) addEventListener(e, () => { const was = held.idle; woke = performance.now(); if (was) look() }, { passive: true, capture: true })
  setInterval(look, 500) }
for (const p of pieces7) { const t = document.createElement('template'); t.id = p.id; Object.assign(t.dataset, { name: p.name, w: p.w, x: p.x, y: p.y }); if (p.h) t.dataset.h = p.h; document.body.append(t); taste.setup(p.id, p.mount) }
