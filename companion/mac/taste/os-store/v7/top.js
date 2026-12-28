// Version 7: the top edge. The black of the phone runs down into the screen when something has to be said, holds the camera
// like a drop at rest, and can be pulled down with a finger. What stands in it never touches the camera (180, 12, r 10):
// words begin 10 under it, or stand to its left and right.
'use strict'

/* ------------------------------------------------------------------ the shapes. w: half the width, h: how deep, r: the lower corners, k: how wide it runs out to the sides, bow: the belly */
const REST7 = { x: 180, w: 15, h: 26, r: 15, k: 22, bow: 0, film: 0 }
const G7 = {
  word: { w: 97, h: 32, r: 17, k: 26 }, ring: { w: 28, h: 39, r: 28, k: 34 }, ringword: { w: 42, h: 62, r: 34, k: 40 }, line: { w: 166, h: 45, r: 23, k: 18 },
  msg: { w: 149, h: 98, r: 42, k: 58 }, big: { w: 150, h: 150, r: 48, k: 60 }, ask: { w: 152, h: 184, r: 54, k: 62 }, bow: { w: 158, h: 108, r: 92, k: 96, bow: 30 }, open: { w: 152, h: 604, r: 62, k: 62 },
}
const bars7 = (n = 5, c = '') => `<span class="bars ${c}" data-bars>${'<i></i>'.repeat(n)}</span>`
const arc7 = (p, r = 17, a = '') => `<svg class="arc7" viewBox="-30 -30 60 60" ${a} aria-hidden="true"><circle r="${r}" stroke="#fff" stroke-opacity=".22"/><circle r="${r}" stroke="#fff" stroke-dasharray="${(2 * Math.PI * r).toFixed(1)}" stroke-dashoffset="${(2 * Math.PI * r * (1 - p)).toFixed(1)}" transform="rotate(-90)" data-arc="${r}"/></svg>`
const row7 = (sign, a, b, key = '', c = '') => `<div class="mrow ${c}">${sign}${w7(a, b)}${key}</div>`
const cap7 = (t, a = '', c = '') => `<button class="cap ${c}" ${a}>${t}</button>`

/* ------------------------------------------------------------------ what it can say. Each: its shape, what stands in it */
const K7 = {
  // very small, while Violet does something: the word to the left of the camera, something that moves to its right
  listening: () => ({ g: G7.word, html: `<div class="wd"><span>Listening</span>${bars7(5)}</div>`, wave: 2.4 }),
  thinking: () => ({ g: G7.word, html: `<div class="wd"><span>Thinking</span><span class="dots7"><i></i><i></i><i></i></span></div>` }),
  working: () => ({ g: G7.word, html: `<div class="wd"><span>Working</span><span data-pct>62%</span></div>` }),
  // the ring of the agent, round the camera
  ringlisten: () => ({ g: G7.ring, html: `<div class="rg">${ring7(54, 'listen')}</div>`, voice: 1 }), ringthink: () => ({ g: G7.ring, html: `<div class="rg">${ring7(54, 'think')}</div>` }), ringwork: () => ({ g: G7.ring, html: `<div class="rg">${arc7(.62, 16.5)}</div>` }),
  ringwlisten: () => ({ g: G7.ringword, html: `<div class="rg">${ring7(54, 'listen')}</div><p class="under">Listening</p>`, voice: 1 }), ringwthink: () => ({ g: G7.ringword, html: `<div class="rg">${ring7(54, 'think')}</div><p class="under">Thinking</p>` }), ringwwork: () => ({ g: G7.ringword, html: `<div class="rg">${arc7(.62, 16.5)}</div><p class="under">62%</p>` }),
  // something was changed on the phone, and one touch takes it back: the four ways to come
  on: () => ({ g: G7.msg, html: row7(M7('drops', 32), 'Droplet volume is on', 'Press a volume key', cap7('Undo', 'data-x')) }),
  onbow: () => ({ g: G7.bow, html: `<div class="cen"><b>Droplet volume is on</b><span>Press a volume key</span>${cap7('Undo', 'data-x')}</div>` }),
  online: () => ({ g: G7.line, html: `<div class="ln">${M7('drops', 22)}<span>Droplet volume</span><button data-x>Undo</button></div>` }),
  onfloat: () => ({ g: REST7, float: { y: 74, w: 156, h: 33, r: 33 }, html: `<div class="mrow fl">${M7('drops', 34)}${w7('Droplet volume is on', 'Press a volume key')}${cap7('Undo', 'data-x')}</div>` }),
  // messages
  mara: () => ({ g: G7.msg, html: row7(face7('Mara', 42), 'Mara', 'Are you still coming tonight?') }),
  timer: () => ({ g: G7.msg, html: `<div class="mrow">${w7('Tea')}<span class="fig7" data-timer>3:12</span>${cap7('Stop', 'data-x')}</div>` }),
  music: () => ({ g: G7.msg, html: `<div class="mrow">${w7('Tin roof', 'Side A, 2 December')}<span class="trio"><button>${I7('prev', 22)}</button><button class="hot">${I7('pause', 22, 2)}</button><button>${I7('next', 22)}</button></span></div>` }),
  volume: () => ({ g: { w: 149, h: 92, r: 42, k: 58 }, html: `<div class="tank wide" data-tank=".58">${I7('sound', 22)}<i></i></div>` }),
  charge: () => ({ g: G7.msg, html: `<div class="mrow"><span class="cell"><i></i></span>${w7('Charging', 'Full at 16:40')}<span class="fig7">91</span></div>` }),
  low: () => ({ g: G7.msg, html: `<div class="mrow"><span class="fig7 lead">12</span>${w7('per cent left', 'About 50 minutes')}${cap7('Save', 'data-x')}</div>` }),
  need: () => ({ g: G7.ask, html: `<div class="cen ask">${ring7(34, 'hand')}<b>Install Bigger drops?</b><span>Your phone restarts once.</span><div class="two">${cap7('Not now', 'data-x')}${cap7('Install', 'data-x', 'white')}</div></div>` }),
  ready: () => ({ g: G7.msg, html: row7(ring7(38, 'idle'), 'Tide Table is ready', 'Built in 3 minutes', cap7('Open', 'data-x', 'white')) }),
  update: () => ({ g: G7.ask, html: `<div class="cen ask up"><b>Violet 21 is here</b><span>Your changes come along.</span><div class="two">${cap7('Tonight', 'data-x')}${cap7('Now', 'data-x', 'white')}</div></div>` }),
  rec: () => ({ g: G7.msg, html: `<div class="mrow">${bars7(9, 'tall')}<span class="fig7" data-up>0:42</span>${cap7('Stop', 'data-x')}</div>` }),
  install: () => ({ g: { w: 149, h: 94, r: 42, k: 58 }, html: `<div class="mrow">${M7('plant', 38)}${w7('Installing Night', 'Building the apps')}<span class="pc7" data-pct>34%</span></div>` }),
  mac: () => ({ g: G7.msg, html: `<div class="mrow">${I7('mac', 30, 1.5)}${w7('Your Mac is asleep', 'Violet goes on when it wakes')}</div>` }),
  copied: () => ({ g: G7.word, html: `<div class="wd"><span>Copied</span>${I7('check', 15, 2)}</div>` }),
  torch: () => ({ g: G7.word, html: `<div class="wd"><span>Torch</span><span>On</span></div>` }),
}

/* ------------------------------------------------------------------ the whole of it, pulled down */
const TILE7 = (sign, a, b, c = '') => `<div class="note7">${sign}${w7(a, b)}${c}</div>`
const PANEL7 = () => `<div class="pan">
  <div class="clock7">14:02</div><p class="day7">Thursday 24 December</p>
  <div class="four7">${[['wifi', 1, 'Wi-Fi'], ['blue', 0, 'Bluetooth'], ['torch', 0, 'Torch'], ['hush', 1, 'Quiet']].map(([n, on, t]) => `<button class="${on ? 'on' : ''}" aria-label="${t}" aria-pressed="${!!on}">${I7(n, 26)}</button>`).join('')}</div>
  <div class="tanks"><div class="tank" data-tank=".72">${I7('sun', 22)}<i></i></div><div class="tank" data-tank=".45">${I7('sound', 22)}<i></i></div></div>
  <div class="notes7">${TILE7(ring7(36, 'build'), 'Bigger drops', 'Building', '<span class="pc7">62%</span>')}${TILE7(face7('Mara', 40), 'Mara', 'Coming tonight?', '<em>13:50</em>')}${TILE7(M7('music', 34), 'Tin roof', 'Side A', `<span class="mini">${I7('pause', 20, 2)}</span>`)}</div>
</div><i class="grab7"></i>`

/* ------------------------------------------------------------------ a tank: what is in it is liquid too. Drag along it */
const tank7 = (el, fn) => { const lvl = el.querySelector('i'), W = () => el.offsetWidth; let v = +el.dataset.tank, was = v, t0 = performance.now(), slosh = 0, raf = 0
  const draw = () => { const w = W() || 264, h = el.offsetHeight || 52, x = clamp(v, 0, 1) * w, a = slosh, t = (performance.now() - t0) / 1000, r = 26; const pts = []; for (let y = 0; y <= h; y += 4) { const u = y / h - .5, men = Math.max(0, 1 - 4 * u * u) * Math.min(9, x * .2, (w - x) * .4 + 1); pts.push(`${(x - 6 + men + a * Math.sin(y * .11 + t * 13)).toFixed(1)} ${y}`) } lvl.style.clipPath = `path('M0 0L${pts.join('L')}L0 ${h}Z')`; el.style.setProperty('--ink', x > 38 ? '#000' : '#fff') }
  const calm = () => { raf = 0; slosh *= .93; draw(); if (Math.abs(slosh) > .06) raf = requestAnimationFrame(calm); else { slosh = 0; draw() } }, s = spring7(v, (n) => { slosh = clamp(slosh + (n - was) * 26, -5, 5); was = v = n; draw(); if (!raf && !still) raf = requestAnimationFrame(calm); fn?.(v) }, .3, .8)
  let from = 0; finger7(el, { down: () => { from = s.v; return true }, move: (dx) => { const x = from + dx / W(); s.hold(x < 0 ? x * .25 : x > 1 ? 1 + (x - 1) * .25 : x) }, end: (vx) => s.to(clamp(s.v + (vx / W()) * .08, 0, 1), vx / W()), tap: (x) => s.to(clamp(x / W(), 0, 1)) }); requestAnimationFrame(draw); return s }

/* ------------------------------------------------------------------ the edge of one phone */
const top7 = (dev, { kind = '', pull = true, onopen } = {}) => {
  const edge = dev.querySelector('.edge'); if (!edge) return null
  const dark = dev.classList.contains('dk'), l = liquid(edge, { ink: dark ? 'dark' : '#000', z: 1, rest: REST7 }), box = document.createElement('div'); box.className = 'in7'; edge.append(box)
    let now = '', card = null, timer = 0, open = false, panel = null, voice = 0
  // what stands in it is cut by the liquid itself, and what is pulled down is there where the liquid already is
  l.onframe((d, P) => { box.style.clipPath = d ? `path('${d}')` : 'inset(50%)'; if (open && panel) { const w = P.w.v, h = P.h.v; panel.style.opacity = (clamp((w - 118) / 32, 0, 1) * clamp((h - 90) / 260, 0, 1)).toFixed(3); panel.style.transform = `translateY(${(Math.min(0, h - G7.open.h) * .16).toFixed(1)}px) scale(${Math.min(1.02, .82 + .18 * (w / G7.open.w)).toFixed(4)})` } })
  const leave = (c) => { if (!c) return; c.classList.remove('here'); c.classList.add('gone'); setTimeout(() => c.remove(), 260) }
  const put = (html, late) => { const c = document.createElement('div'); c.className = 'card7'; c.innerHTML = html; box.append(c); life7(c); c.querySelectorAll('[data-tank]').forEach((t) => tank7(t)); c.querySelectorAll('[data-x]').forEach((b) => b.addEventListener('click', (e) => { e.stopPropagation(); api.hide() })); if (still || !late) c.classList.add('here'); else setTimeout(() => c.classList.add('here'), late); return c }
  const busy = (g) => dev.classList.toggle('busy', !!g && g.w > 110)
  let floats = null
  const letFall = (F, quick) => { floats = F; if (quick || still) return l.drop(0, { on: true, x: 180, y: F.y, w: F.w, h: F.h, r: F.r, k: 34 }, undefined, true); l.drop(0, { on: true, x: 180, y: 10, w: 15, h: 13, r: 13, k: 34 }, undefined, true); l.drop(0, { y: F.y, w: 24, h: 21, r: 21, k: 34 }, [.5, .7]); setTimeout(() => floats && l.drop(0, { w: F.w, h: F.h, r: F.r }, [.46, .68]), 150) }
  const rise = () => { if (!floats) return; floats = null; l.drop(0, { w: 20, h: 16, r: 16 }, [.3, .9]); setTimeout(() => !floats && l.drop(0, { y: 4, w: 14, h: 10, r: 10 }, [.34, .8]), 110); setTimeout(() => { if (!floats && l.drops[0]) { l.drops[0].on = false; l.kick('h', 160) } }, 330) }
  const clock = loop7(edge, (t) => { if (!card) return; const b = card.querySelector('[data-bars]'); if (b) [...b.children].forEach((x, i) => { const a = .28 + .72 * Math.abs(Math.sin(t * (3.1 + i * .7) + i * 1.7) * Math.sin(t * 1.3 + i * .6)); x.style.transform = `scaleY(${a.toFixed(3)})` }); const r = card.querySelector('os-ring'); if (r && voice) r.r?.push(.25 + .55 * Math.abs(Math.sin(t * 2.3) * Math.sin(t * 5.1)))
    const tm = card.querySelector('[data-timer]'); if (tm) { const s = 192 - Math.floor(t % 190); const x = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; if (tm.textContent !== x) tm.textContent = x } const u = card.querySelector('[data-up]'); if (u) { const s = 42 + Math.floor(t); const x = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; if (u.textContent !== x) u.textContent = x } })
  const api = { l, edge, get kind() { return now }, get open() { return open },
    show(k, { quick = false, stay = 0, spr } = {}) { const K = K7[k](); clearTimeout(timer); if (open) api.close(true); now = k; leave(card); voice = K.voice || 0; card = put(K.html, quick ? 0 : K.float ? 260 : 120); busy(K.g); if (K.float) letFall(K.float, quick); else rise(); l.wave(K.wave || 0); const g = { ...REST7, ...K.g }; if (quick || still) l.set(g); else { if (l.P.h.v < 40 && g.h > 60) { l.P.w.v = Math.max(l.P.w.v, 22); l.P.r.v = 44; l.P.k.v = 34 } l.to(g, spr) } if (stay) timer = setTimeout(() => api.hide(), stay); return api },
    hide() { clearTimeout(timer); now = ''; rise(); leave(card); card = null; voice = 0; l.wave(0); busy(null); l.to({ ...REST7 }, [.44, .8]).to({ r: REST7.r }, [.95, 1]); return api },
    pulldown(quick) { if (!panel) { panel = document.createElement('div'); panel.className = 'panel7'; panel.innerHTML = PANEL7(); box.append(panel); life7(panel); panel.querySelectorAll('[data-tank]').forEach((t) => tank7(t)); panel.querySelectorAll('.four7 button').forEach((b) => b.addEventListener('click', () => { const on = b.classList.toggle('on'); b.setAttribute('aria-pressed', on) })); panel.querySelector('.grab7').addEventListener('click', () => api.close()) } leave(card); card = null; now = ''; l.wave(0); open = true; dev.classList.add('busy', 'lower7'); rise(); panel.classList.add('here'); quick ? l.set({ ...REST7, ...G7.open }) : l.to({ x: 180, ...G7.open }, [.5, .84]); onopen?.(true) },
    close(silent) { open = false; if (panel) { panel.classList.remove('here'); panel.style.opacity = panel.style.transform = '' } dev.classList.remove('lower7', 'busy'); if (!silent) l.to({ ...REST7 }, [.42, .92]).to({ r: REST7.r }, [.95, 1]); onopen?.(false) },
    destroy() { clock() },
  }
  if (pull) { const grip = document.createElement('div'); grip.className = 'grip7'; edge.append(grip); let h0 = 0, gone = false
    // where a finger takes hold of it: the edge, what hangs from it, or the lower end of the whole of it
    const size = () => { const g = now && K7[now]?.().g, f = now && K7[now]?.().float, h = f ? f.y + f.h : g?.h || 0, big = g && (f ? 160 : g.w) > 110; Object.assign(grip.style, open ? { top: '540px', height: '84px', left: '0', width: '360px' } : { top: '0', height: `${Math.max(46, h + 8)}px`, left: big || !now ? '0' : '60px', width: big || !now ? '360px' : '240px' }) }
    // how it gives: the first points follow the finger, then it grows heavier; let go past 190 and all of it comes
    api.drag = (x, dy) => { const p = Math.max(0, dy), a = clamp(p / 200, 0, 1), h = h0 > 40 ? h0 - 26 : 0; dev.classList.add('busy'); l.pull(clamp(x, 70, 290), 20 + h + p * .94, mix(96, 176, a)); l.set({ k: mix(l.P.k.to, 60, a * .4) }); if (p > 56 && card) { leave(card); card = null } }
    finger7(grip, { down: () => { h0 = now ? l.P.h.v : 26; gone = false; return true },
      move: (dx, dy, x, y) => { if (gone) return
        if (open) { const h = clamp(G7.open.h + (dy < 0 ? dy : dy * .22), 40, 660); l.set({ h, w: mix(60, G7.open.w, clamp((h - 60) / 300, 0, 1)) }); return }
        if (dy < 0) { if (now && !K7[now]().float) { l.letGo(true); l.set({ h: Math.max(24, h0 + dy) }); if (card) card.style.opacity = clamp(1 + dy / 60, 0, 1) } return }
        api.drag(x, dy); if (dy > 196) { gone = true; const y1 = 20 + dy * .94; l.letGo(true); l.set({ x: mix(180, x, .3), w: Math.max(120, l.P.w.v), h: y1 + 6, r: 92, k: 84 }); api.pulldown() } },
      end: (vx, vy, g) => { if (gone) return; if (open) { const h = l.P.h.v + (vy / 1000) * 150; h < 440 ? api.close() : l.to(G7.open, [.42, .8]); return }
        if (g.py > 0 && g.py + (vy / 1000) * 190 > 150) { l.letGo(true); l.set({ w: Math.max(110, l.P.w.v), h: 20 + g.py * .94, r: 88, k: 84 }); return api.pulldown() }
        l.letGo(); if (!now) { dev.classList.remove('busy'); return l.to({ ...REST7 }, [.42, .62]) }
        if (card) card.style.opacity = ''; if (g.py + (vy / 1000) * 120 < -26 || !card) api.hide(); else { l.to({ ...REST7, ...K7[now]().g }, [.4, .66]); busy(K7[now]().g) } },
      tap: () => { if (open) api.close(); else l.kick('bow', 260) } })
    const wrapS = (n) => { const f = api[n]; api[n] = (...a) => { const r = f.apply(api, a); size(); return r } }; ['show', 'hide', 'pulldown', 'close'].forEach(wrapS); api.size = size; size() }
  if (kind) api.show(kind, { quick: true })
  return api
}
