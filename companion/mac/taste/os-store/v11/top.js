// Version 11: the top edge. As in version 9, and new: the sliders are boxes like the cards beside them (slider.js); on a dark page the whole
// shape has one solid colour, no gradient: #2B2B2B, black again when it is at rest (or, the other way, black with a line of #3A3A3A round it);
// what Violet says of itself up there (Listening, Thinking, Working) leads to the agent, by a tap and by a pull. The clock comes everywhere else.
'use strict'

/* ------------------------------------------------------------------ the shapes. w: half the width, h: how deep, r: the lower corners, k: how wide it runs out to the sides.
   h is never chosen: the last row's foot plus its gap. r: the corner of what stands in it plus that gap, times 1.268 for the curve */
const SQ = 1.268, REST7 = { x: 180, w: 14.2, h: 36, r: 14.2, k: 22, bow: 0, film: 0 }
const G7 = {
  word: { w: 97, h: 36, r: 18, k: 26 },
  msg: { w: 149, h: 97, r: 33 * SQ, k: 58 }, // a key of 38 (19), 14 round it; a sign of 42 (21), 12 round it
  slide: { w: 149, h: 122, r: 41 * SQ, k: 60 }, // a slider is a card: 66 high, corner 27, 14 round it
  ask: { w: 149, h: 200, r: 37 * SQ, k: 62 }, // two keys of 46 (23), 14 round them
  open: { w: 152, h: 586, r: 41 * SQ, k: 62 }, // tiles (27), 14 round them
}
const bars7 = (n = 5, c = '') => `<span class="bars ${c}" data-bars>${'<i></i>'.repeat(n)}</span>`
const cap7 = (t, a = '', c = '') => `<button class="cap ${c}" ${a}>${t}</button>`
const box8 = (x) => `<span class="box">${x}</span>`
const row8 = (sign, a, b, key = '') => `<div class="mrow ${sign ? 'sg' : ''} ${key ? 'ky' : ''}">${sign ? box8(sign) : ''}${w7(a, b)}${key}</div>`
const ask8 = (sign, a, b, no, yes) => `<div class="ask8"><div class="sign">${sign}</div><h2>${a}</h2><p>${b}</p><div class="two">${cap7(no, 'data-x')}${cap7(yes, 'data-x', 'white')}</div></div>`
/** A slider. kind: row (the system's), tall (it fills from below), line (a line that grows under the finger) */
const slide8 = (kind, icon, v, c = '') => kind === 'tall' ? `<div class="tl8 ${c}" data-sl="tall" style="--v:${v}" role="slider" aria-label="${icon}" tabindex="0"><i></i>${I7(icon, 20, 1.7)}</div>` : kind === 'line' ? `<div class="ln8 ${c}" data-sl="line" style="--v:${v}" role="slider" aria-label="${icon}" tabindex="0">${I7(icon, 20, 1.7)}<u></u><b>${Math.round(v * 100)}</b></div>` : `<div class="sl8 ${c}" data-sl="row" style="--v:${v}" role="slider" aria-label="${icon}" tabindex="0"><i></i>${I7(icon, 20, 1.7)}<b>${Math.round(v * 100)}</b></div>`
const wireSl = (el) => { const kind = el.dataset.sl, b = el.querySelector('b'); const draw = (v) => { const c = clamp(v, 0, 1); el.style.setProperty('--v', c.toFixed(4)); el.setAttribute('aria-valuenow', Math.round(c * 100)); if (b) { b.textContent = Math.round(c * 100); if (kind === 'row') { const W = el.offsetWidth, x = 52 + (W - 56) * c, out = W - x >= 46; b.classList.toggle('in', !out); b.style.right = `${out ? 20 : W - x + 14}px`; b.style.opacity = !out && x < 84 ? 0 : 1 } } if (kind === 'tall') el.style.setProperty('--ink', c > .27 ? '#000' : '#fff') }
  const s = spring7(+el.style.getPropertyValue('--v') || 0, draw, .28, .9), len = () => (kind === 'tall' ? el.offsetHeight : kind === 'line' ? el.offsetWidth - 82 : el.offsetWidth - 56); let from = 0; requestAnimationFrame(() => draw(s.v))
  finger7(el, { down: () => { from = s.v; el.classList.add('held'); addEventListener('pointerup', () => el.classList.remove('held'), { once: true, capture: true }); return true }, move: (dx, dy) => s.hold(clamp(from + (kind === 'tall' ? -dy : dx) / len(), 0, 1)), end: (vx, vy) => s.to(clamp(s.v + ((kind === 'tall' ? -vy : vx) / len()) * .06, 0, 1)), tap: (x, y) => s.to(clamp(kind === 'tall' ? 1 - y / el.offsetHeight : (x - (kind === 'line' ? 40 : 28)) / len(), 0, 1)) })
  el.addEventListener('keydown', (e) => { const d = { ArrowUp: .05, ArrowRight: .05, ArrowDown: -.05, ArrowLeft: -.05 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); s.to(clamp(s.goal + d, 0, 1)) } }); return s }

/* ------------------------------------------------------------------ what it can say. Each: its shape, what stands in it */
const K7 = {
  // very small, while Violet does something: the word to the left of the camera, something that moves to its right
  listening: () => ({ g: G7.word, html: `<div class="wd"><span>Listening</span>${bars7(5)}</div>`, wave: 2.4 }),
  thinking: () => ({ g: G7.word, html: `<div class="wd"><span>Thinking</span><span class="dots7"><i></i><i></i><i></i></span></div>` }),
  speaking: () => ({ g: G7.word, html: `<div class="wd"><span>Speaking</span>${bars7(5)}</div>`, wave: 1.6 }),
  working: () => ({ g: G7.word, html: `<div class="wd"><span>Working</span><span data-pct>62%</span></div>` }),
  // something was changed on the phone, and one touch takes it back
  on: () => ({ g: G7.msg, html: row8(M7('drops', 32), 'Droplet volume is on', 'Press a volume key', cap7('Undo', 'data-x')) }),
  // messages
  mara: () => ({ g: G7.msg, html: row8(face7('Mara', 42), 'Mara', 'Are you still coming tonight?') }),
  timer: () => ({ g: G7.msg, html: `<div class="mrow ky"><span class="fig7" data-timer style="flex:1">3:12</span>${cap7('Stop', 'data-x')}</div>` }),
  music: () => ({ g: G7.msg, html: `<div class="mrow ky">${w7('Tin roof', 'Side A')}${cap7(I7('pause', 20, 2.1), 'aria-label="Pause"', 'white round')}${cap7(I7('next', 20), 'aria-label="Next"', 'round')}</div>` }),
  volume: () => ({ g: G7.slide, html: '<div class="sv11" data-sl11="sound"></div>' }),
  charge: () => ({ g: G7.msg, html: `<div class="mrow">${w7('Charging', 'Full at 16:40')}<span class="fig7">91</span></div>` }),
  low: () => ({ g: G7.msg, html: `<div class="mrow ky"><span class="fig7">12</span>${w7('per cent left', 'About 50 minutes')}${cap7('Save', 'data-x')}</div>` }),
  need: () => ({ g: G7.ask, html: ask8(ring7(30, 'hand'), 'Install Bigger drops?', 'Your phone restarts once.', 'Not now', 'Install') }),
  update: () => ({ g: G7.ask, html: ask8(M7('system', 30), 'Violet 21 is here', 'Your changes come along.', 'Tonight', 'Now') }),
  ready: () => ({ g: G7.msg, html: row8(ring7(34, 'idle'), 'Tide Table is ready', 'Built in 3 minutes', cap7('Open', 'data-x', 'white')) }),
  install: () => ({ g: G7.msg, html: `<div class="mrow sg">${box8(M7('plant', 34))}${w7('Installing Night', 'Building the apps')}<span class="pc7" data-pct>34%</span></div>` }),
  mac: () => ({ g: G7.msg, html: row8(I7('mac', 28, 1.6), 'Your Mac is asleep', 'Violet goes on when it wakes') }),
  copied: () => ({ g: G7.word, html: `<div class="wd"><span>Copied</span>${I7('check', 15, 2)}</div>` }),
}

/* ------------------------------------------------------------------ the whole of it, pulled down. sl: how brightness and volume are set */
const TILE7 = (sign, a, b, c = '') => `<div class="note7">${box8(sign)}${w7(a, b)}${c}</div>`
const KEYS8 = [['wifi', 1, 'Wi-Fi'], ['blue', 0, 'Bluetooth'], ['torch', 0, 'Torch'], ['hush', 1, 'Quiet']], keys8 = () => KEYS8.map(([n, on, t]) => `<button class="${on ? 'on' : ''}" aria-label="${t}" aria-pressed="${!!on}">${I7(n, 26)}</button>`).join('')
const PANEL7 = () => `<div class="pan"><div class="clock7">14:02</div><p class="day7">Thursday 24 December</p>
  <div class="four7">${keys8()}</div><div class="sls"><div data-sl11="sun"></div><div data-sl11="sound"></div></div>
  <div class="notes7">${TILE7(ring7(34, 'build'), 'Bigger drops', 'Building', '<span class="pc7">62%</span>')}${TILE7(face7('Mara', 42), 'Mara', 'Coming tonight?', '<em>13:50</em>')}${TILE7(M7('music', 32), 'Tin roof', 'Side A', I7('pause', 20, 2.1))}</div></div><i class="grab7"></i>`

/* ------------------------------------------------------------------ the edge of one phone */
const GREY11 = [43, 43, 43], AGENT11 = ['listening', 'thinking', 'speaking', 'working'] // what is the agent's
const top7 = (dev, { kind = '', pull = true, onopen, sl = 'A', tone = 'grey', onagent, bright } = {}) => {
  const edge = dev.querySelector('.edge'); if (!edge) return null
  const dark = dev.classList.contains('dk'), l = liquid(edge, { ink: dark ? 'dark' : '#000', z: 1, rest: REST7, corner: 49.5 }), box = document.createElement('div'); box.className = 'in7'; edge.append(box)
  // how it looks on a dark page: from black to one grey as soon as it is more than the drop; or black with a line round it
  const ink = l.svg.lastElementChild; if (dark) { ink.setAttribute('fill', '#000'); if (tone === 'line') { ink.setAttribute('stroke', '#3a3a3a'); ink.setAttribute('stroke-width', 1) } l.onframe((d, P) => { const t = Math.max(clamp((P.w.v - 18) / 26, 0, 1), clamp((P.h.v - 38) / 22, 0, 1)); if (tone === 'line') ink.setAttribute('stroke-opacity', t.toFixed(2)); else ink.setAttribute('fill', `rgb(${GREY11.map((c) => Math.round(c * t)).join()})`) }) }
  // brightness and volume: one of each in a phone, wherever they stand
  const set = (dev.set11 ||= { sun: .72, sound: 6 / 15 }), sliders = (box) => box.querySelectorAll('[data-sl11]').forEach((el) => { const k = el.dataset.sl11, vol = k === 'sound', pop = el.classList.contains('sv11'); slider11(el, { kind: sl, box: 'card', w: pop ? 270 : 276, icon: vol ? 'sound' : 'sun', label: vol ? 'Volume' : 'Brightness', steps: vol ? 15 : 0, room: 9, get: () => set[k], set: (v) => { set[k] = v; if (!vol) bright?.(v); dev.querySelectorAll(`[data-sl11="${k}"], [data-k11="${k}"]`).forEach((x) => x !== el && x._sl?.sync()) }, give: pop ? (g) => { if (g !== el._g) { el._g = g; l.set({ x: 180 + g / 2, w: G7.slide.w + Math.abs(g) / 2 }) } } : null }) })
  let now = '', card = null, timer = 0, open = false, panel = null, voice = 0, full = G7.open.h
  // what stands in it is cut by the liquid itself, and what is pulled down is there where the liquid already is
  l.onframe((d, P) => { box.style.clipPath = d ? `path('${d}')` : 'inset(50%)'; if (open && panel) { const w = P.w.v, h = P.h.v; panel.style.opacity = (clamp((w - 118) / 32, 0, 1) * clamp((h - 90) / 260, 0, 1)).toFixed(3); panel.style.transform = `translateY(${(Math.min(0, h - full) * .16).toFixed(1)}px) scale(${Math.min(1.02, .82 + .18 * (w / G7.open.w)).toFixed(4)})` } })
  const leave = (c) => { if (!c) return; c.classList.remove('here'); c.classList.add('gone'); setTimeout(() => c.remove(), 260) }
  const put = (html, late) => { const c = document.createElement('div'); c.className = 'card7'; c.innerHTML = html; box.append(c); life7(c); sliders(c); c.querySelectorAll('[data-x]').forEach((b) => b.addEventListener('click', (e) => { e.stopPropagation(); api.hide() })); if (still || !late) c.classList.add('here'); else setTimeout(() => c.classList.add('here'), late); return c }
  const busy = (g) => dev.classList.toggle('busy', !!g && g.w > 110)
  const clock = loop7(edge, (t) => { if (!card) return; const b = card.querySelector('[data-bars]'); if (b) [...b.children].forEach((x, i) => { const a = .28 + .72 * Math.abs(Math.sin(t * (3.1 + i * .7) + i * 1.7) * Math.sin(t * 1.3 + i * .6)); x.style.transform = `scaleY(${a.toFixed(3)})` })
    const tm = card.querySelector('[data-timer]'); if (tm) { const s = 192 - Math.floor(t % 190); const x = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; if (tm.textContent !== x) tm.textContent = x } })
  const api = { l, edge, get kind() { return now }, get open() { return open },
    show(k, { quick = false, stay = 0, spr } = {}) { const K = K7[k](); clearTimeout(timer); if (open) api.close(true); now = k; leave(card); card = put(K.html, quick ? 0 : 120); busy(K.g); l.wave(K.wave || 0); const g = { ...REST7, ...K.g }; if (quick || still) l.set(g); else { if (l.P.h.v < 50 && g.h > 60) { l.P.w.v = Math.max(l.P.w.v, 22); l.P.r.v = 44; l.P.k.v = 34 } l.to(g, spr) } if (stay) timer = setTimeout(() => api.hide(), stay); return api },
    hide() { clearTimeout(timer); now = ''; leave(card); card = null; l.wave(0); busy(null); l.to({ ...REST7 }, [.44, .8]).to({ r: REST7.r }, [.95, 1]); return api },
    pulldown(quick) { if (!panel) { panel = document.createElement('div'); panel.className = 'panel7'; panel.innerHTML = PANEL7(); box.append(panel); life7(panel); sliders(panel); panel.querySelectorAll('.four7 button, .fr8 button').forEach((b) => b.addEventListener('click', () => { const on = b.classList.toggle('on'); b.setAttribute('aria-pressed', on) })); panel.querySelector('.grab7').addEventListener('click', () => api.close()); const p = panel.querySelector('.pan'); full = 46 + p.offsetHeight + 14; panel.querySelector('.grab7').style.top = `${full - 9}px` } leave(card); card = null; now = ''; l.wave(0); open = true; dev.classList.add('busy', 'lower7'); panel.classList.add('here'); const g = { ...G7.open, h: full }; quick ? l.set({ ...REST7, ...g }) : l.to({ x: 180, ...g }, [.5, .84]); onopen?.(true) },
    close(silent) { open = false; if (panel) { panel.classList.remove('here'); panel.style.opacity = panel.style.transform = '' } dev.classList.remove('lower7', 'busy'); if (!silent) l.to({ ...REST7 }, [.42, .92]).to({ r: REST7.r }, [.95, 1]); onopen?.(false) },
    destroy() { clock() },
  }
  if (pull) { const grip = document.createElement('div'); grip.className = 'grip7'; edge.append(grip); let h0 = 0, gone = false
    // where a finger takes hold of it: the edge, what hangs from it, or the lower end of the whole of it
    const size = () => { const g = now && K7[now]?.().g, h = g?.h || 0, big = g && g.w > 110; Object.assign(grip.style, open ? { top: `${full - 36}px`, height: '64px', left: '0', width: '360px' } : { top: '0', height: `${Math.max(36, h + 8)}px`, left: big || !now ? '0' : '60px', width: big || !now ? '360px' : '240px' }) }
    // how it gives: the first points follow the finger, then it grows heavier; let go past 190 and all of it comes
    api.drag = (x, dy) => { const p = Math.max(0, dy), a = clamp(p / 200, 0, 1), h = h0 > 40 ? h0 - 36 : 0; dev.classList.add('busy'); l.pull(clamp(x, 70, 290), 27 + h + p * .94, mix(96, 176, a)); l.set({ k: mix(l.P.k.to, 60, a * .4) }); if (p > 56 && card && !(AGENT11.includes(now) && onagent)) { leave(card); card = null } }
    finger7(grip, { down: () => { h0 = now ? l.P.h.v : 36; gone = false; return true },
      move: (dx, dy, x, y) => { if (gone) return
        if (open) { const h = clamp(full + (dy < 0 ? dy : dy * .22), 40, full + 60); l.set({ h, w: mix(60, G7.open.w, clamp((h - 60) / 300, 0, 1)) }); return }
        if (dy < 0) { if (now) { l.letGo(true); l.set({ h: Math.max(36, h0 + dy) }); if (card) card.style.opacity = clamp(1 + dy / 60, 0, 1) } return }
        api.drag(x, dy); if (AGENT11.includes(now) && onagent) { if (dy > 150) { gone = true; l.letGo(true); l.to({ ...REST7, ...K7[now]().g }, [.4, .66]); dev.classList.remove('busy'); onagent(dy) } return } if (dy > 196) { gone = true; const y1 = 27 + dy * .94; l.letGo(true); l.set({ x: mix(180, x, .3), w: Math.max(120, l.P.w.v), h: y1 + 6, r: 92, k: 84 }); api.pulldown() } },
      end: (vx, vy, g) => { if (gone) return; if (AGENT11.includes(now) && onagent && !open && g.py > 0) { l.letGo(); dev.classList.remove('busy'); l.to({ ...REST7, ...K7[now]().g }, [.4, .66]); if (g.py + (vy / 1000) * 190 > 60) onagent(g.py); return } if (open) { const h = l.P.h.v + (vy / 1000) * 150; h < full * .73 ? api.close() : l.to({ ...G7.open, h: full }, [.42, .8]); return }
        if (g.py > 0 && g.py + (vy / 1000) * 190 > 150) { l.letGo(true); l.set({ w: Math.max(110, l.P.w.v), h: 27 + g.py * .94, r: 88, k: 84 }); return api.pulldown() }
        l.letGo(); if (!now) { dev.classList.remove('busy'); return l.to({ ...REST7 }, [.42, .62]) }
        if (card) card.style.opacity = ''; if (g.py + (vy / 1000) * 120 < -26 || !card) api.hide(); else { l.to({ ...REST7, ...K7[now]().g }, [.4, .66]); busy(K7[now]().g) } },
      tap: () => { if (open) api.close(); else if (AGENT11.includes(now) && onagent) onagent(0); else l.kick('bow', 260) } })
    const wrapS = (n) => { const f = api[n]; api[n] = (...a) => { const r = f.apply(api, a); size(); return r } }; ['show', 'hide', 'pulldown', 'close'].forEach(wrapS); api.size = size; size() }
  if (kind) api.show(kind, { quick: true })
  return api
}
