// Version 23: Violet's ring is a system. The ring itself is ring/engine23.js, the same sums as on the phone; the letters are the phone's own (ring/letters.webp, drawn by apps/lib/violet/src/faceplate/sets.rs).
'use strict'
/* what is said, as loudness: [when, how loud, how long] of each syllable, and after how long it is said again */
const VOICE23 = {
  you: { all: 3.4, of: [[.10, .82, .20], [.34, .46, .10], [.47, .34, .08], [.60, 1, .30], [.98, .42, .10], [1.12, .48, .09], [1.26, .95, .22], [1.54, .52, .16]] },
  her: { all: 3.8, of: [[.08, .78, .22], [.36, .9, .16], [.56, .6, .14], [.80, .34, .08], [.92, .4, .08], [1.06, .5, .10], [1.2, 1, .18], [1.42, .55, .14], [1.66, .86, .18], [1.88, .6, .12], [2.08, .92, .26]] },
}
const loud23 = (who, t) => { const v = VOICE23[who]; t %= v.all; let l = 0; for (const [a, h, d] of v.of) { const x = t - a; if (x > 0) l = Math.max(l, h * Math.min(1, x / .045) * Math.exp(-Math.max(0, x - d) * 13) * (1 - .22 * Math.min(1, x / d))) } return l }
/* what is fetched comes in steps */
const steps23 = (t) => { let v = 0; for (const [a, p] of [[0, .05], [.8, .14], [1.6, .31], [2.3, .38], [3.1, .58], [3.8, .64], [4.6, .86], [5.4, 1]]) if (t >= a) v = p; return v }

/* the letters as the phone draws them: each a row of eight, at rest and then as it draws itself; its box is 160 of the 192 of a field */
const ROW23 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789*', LETTERS23 = new Image(), INKED23 = {}
LETTERS23.src = HERE23 + 'letters.webp'
const inked23 = (ink) => { if (!LETTERS23.complete || !LETTERS23.naturalWidth) return null; if (!INKED23[ink]) { const c = document.createElement('canvas'), g = c.getContext('2d'); c.width = LETTERS23.naturalWidth; c.height = LETTERS23.naturalHeight; g.drawImage(LETTERS23, 0, 0); g.globalCompositeOperation = 'source-in'; g.fillStyle = ink; g.fillRect(0, 0, c.width, c.height); INKED23[ink] = c } return INKED23[ink] }
/** A letter in a box `side` wide at (x, y), t seconds after it began to draw itself (Infinity: it stands) */
const letter23 = (g, c, x, y, side, t, ink) => { if (t < 0) return; const im = inked23(ink); if (!im) return; const k = t >= .7 ? 0 : 1 + Math.floor(t / .1), o = side / 10; g.drawImage(im, k * 192, ROW23.indexOf(c) * 192, 192, 192, x - o, y - o, side + 2 * o, side + 2 * o) }
/** Where a letter 48 across stands on a tile of Home: what one sees of it begins under the first letter of the name, 24 in, and ends 24 over the foot (home/src/tile.rs, `optical`) */
const SEEN23 = {}, onTile23 = (c) => { if (!SEEN23[c] && LETTERS23.naturalWidth) { let l = 192, low = 0; try { const k = document.createElement('canvas'), q = k.getContext('2d', { willReadFrequently: true }); k.width = k.height = 192; q.drawImage(LETTERS23, 0, ROW23.indexOf(c) * 192, 192, 192, 0, 0, 192, 192); const d = q.getImageData(0, 0, 192, 192).data; for (let i = 0; i < 192 * 192; i++) if (d[4 * i + 3] > 96) { l = Math.min(l, i % 192); low = Math.max(low, Math.floor(i / 192) + 1) } } catch { l = 27; low = 165 } const half = (v) => Math.round(v * 2) / 2; SEEN23[c] = [half(24 - (l - 16) * .3), half(166 - 24 - (low - 16) * .3)] } return SEEN23[c] || [21, 97] }
/** The shape round (x, y), `h` high, whose outline is that line */
const shape23 = (g, line, x, y, h) => { g.beginPath(); for (let i = 0; i < 180; i++) { const p = on23(line, i / 180); i ? g.lineTo(x + p[0] * h, y + p[1] * h) : g.moveTo(x + p[0] * h, y + p[1] * h) } g.closePath() }
/** What a made23 has become: the tile with its letter, or the phone. dark: on black */
const thing23 = (g, m, x, y, S, letter, dark, seen = 1) => {
  if (m.is === null) return; const t = m.is, [w, h] = m.stands(S), a = sm23(0, .34, t) * seen; g.globalAlpha = a
  if (m.what === 'app') { g.fillStyle = dark ? '#171717' : '#f0f0f0'; shape23(g, LINE23.tile, x, y, h); g.fill(); g.globalAlpha = seen; const side = w / 2; letter23(g, letter, x - side / 2, y - side / 2, side, t - .16, dark ? '#ececec' : '#1c1c1c') } else {
    const e = w * .021 + 1; g.fillStyle = dark ? '#3a3a3a' : '#000'; shape23(g, LINE23.phone, x, y, h); g.fill(); g.fillStyle = dark ? '#171717' : '#f0f0f0'; g.beginPath(); g.roundRect(x - w / 2 + e, y - h / 2 + e, w - 2 * e, h - 2 * e, h * .082 - e); g.fill(); g.fillStyle = '#000'; g.beginPath(); g.roundRect(x - h * .03, y - h / 2 + e, h * .06, h * .092 - e, [0, 0, h * .03, h * .03]); g.fill() }
  g.globalAlpha = 1
}
/** A canvas over all of el, in its own points; draw(g, t, dt) with every picture while it is seen */
const over23 = (el, w, h, draw) => { const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); c.width = Math.round(w * D); c.height = Math.round(h * D); c.setAttribute('aria-hidden', 'true'); c.style.cssText = `position:absolute;left:0;top:0;width:${w}px;height:${h}px;pointer-events:none`; el.append(c); let at = 0
  loop7(c, (t, dt) => { dt = still ? 0 : dt * (window.slow12 || 1); at += dt; g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); draw(g, at, dt) }); LETTERS23.addEventListener('load', () => still && draw(g, 0, 0)); return c }

/* ================================================================== 800: EVERY STATE BESIDE THE OTHERS, all alive, white on black and the same black on white */
const STATES23 = ['At rest', 'She listens', 'She thinks', 'She speaks', 'She makes an app', 'She fetches', 'She waits for you', 'It is done', 'It failed']
const system23 = (cell = 168, S = 158, H = 236) => (root) => {
  const W = STATES23.length * cell; root.innerHTML = `<div class="sy23" style="width:${W}px"><div class="k" style="height:${H}px"></div><div class="w" style="height:${H + 48}px"><div class="n">${STATES23.map((t) => `<span style="width:${cell}px">${t}</span>`).join('')}</div></div></div>`
  /* each has its own time, so nothing ever begins at once with another */
  const plain = (mode, feed) => { const r = ring23({ t: 5 + 3 * Math.random() }); r.set(mode); if (still) { r.settle(mode, 7); if (mode === 'speak') for (let i = 0; i < 12; i++) { r.push(.6); r.step(1 / 60) } } return { step: (dt, t) => { feed?.(r, t); r.step(dt) }, draw: (g, x, y, ink) => r.draw(g, x, y, S, ink) } }
  /* one that ends: it goes, and begins anew */
  const again = (make, all, off = 0) => { let q = make(), t = off; return { step: (dt) => { t += dt; if (t > all) { q = make(); t = 0 } q.step(dt, t) }, draw: (g, x, y, ink, dark) => q.draw(g, x, y, ink, dark, sm23(all, all - .45, t)) } }
  const all = [
    plain('rest'), plain('listen', (r, t) => r.push(loud23('you', t))), plain('think'), plain('speak', (r, t) => r.push(loud23('her', t))),
    again(() => { const m = made23('app', { side: S, share: still ? .6 : 0 }); return { step: (dt, t) => m.step(cl23(.02 + t / 9.5 * .9, 0, .9), 'goes', dt), draw: (g, x, y, ink, _, seen) => m.draw(g, x, y, S, ink, seen) } }, 11.5),
    again(() => { const r = ring23({ t: 4 }); r.set('fetch'); if (still) { r.fetched(.6); r.settle('fetch', 7) } return { step: (dt, t) => { r.fetched(steps23(t - .6)); r.step(dt) }, draw: (g, x, y, ink, _, seen) => r.draw(g, x, y, S, ink, seen) } }, 8, 2),
    plain('wait'),
    again(() => { const m = made23('app', { side: S, share: .86 }); if (still) for (let i = 0; i < 400; i++) m.step(1, 'done', 1 / 60); return { step: (dt, t) => m.step(t > .9 ? 1 : .86, t > .9 ? 'done' : 'goes', dt), draw: (g, x, y, ink, dark, seen) => { m.draw(g, x, y, S, ink, seen); thing23(g, m, x, y, S, 'T', dark, seen) } } }, 7.6),
    again(() => { const m = made23('app', { side: S, share: .62 }); if (still) for (let i = 0; i < 120; i++) m.step(.62, 'failed', 1 / 60); return { step: (dt, t) => m.step(.62, t > 1.1 ? 'failed' : 'goes', dt), draw: (g, x, y, ink, _, seen) => m.draw(g, x, y, S, ink, seen) } }, 6.4, .5),
  ]
  over23(root.firstChild, W, 2 * H, (g, t, dt) => all.forEach((q, i) => { if (dt) q.step(dt, t); q.draw(g, (i + .5) * cell, H / 2, '#fff', true, 1); q.draw(g, (i + .5) * cell, H * 1.5, '#1c1c1c', false, 1) }))
}

/* ================================================================== 804: HOW HARD SHE THINKS. A finger pulls her level, and the lights in her ring follow each other as it says */
const LEVELS23 = ['Low', 'Medium', 'High']
const thinks23 = (root) => {
  const p = phone23(root, { page: '<div class="pg23r"><div class="lv23" role="slider" tabindex="0" aria-label="How hard Violet thinks" aria-valuemin="0" aria-valuemax="2"><i class="on"></i><b></b><u></u><u></u><u></u></div></div>', dark: true }), { $ } = p, line = $('.lv23'), on = $('.lv23 .on'), word = $('.lv23 b'), dots = [...p.s.querySelectorAll('.lv23 u')]
  const r = ring23({ t: 6 }), X = 24, W = 312, LEAST = 104, at = (v) => LEAST + (W - LEAST) * v; let is = 1; r.set('think'); r.hard(.5); r.settle('think', 7)
  over23($('.pg23r'), 360, 640, (g, t, dt) => { if (dt) r.step(dt); r.draw(g, 180, 300, 236, '#fff') })
  dots.forEach((d, i) => (d.style.left = at(i / 2) - 22 + 'px'))
  const says = (i) => { if (word.textContent === LEVELS23[i]) return; word.textContent = LEVELS23[i]; line.setAttribute('aria-valuenow', i); line.setAttribute('aria-valuetext', LEVELS23[i]); if (!still) word.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 160, easing: 'ease-out' }) }
  /* v: how far, 0 to 1; past its ends it gives */
  const m = moves22({ v: .5, big: 0 }, ({ v, big }) => { const over = v < 0 ? v : v > 1 ? v - 1 : 0; on.style.width = at(cl23(v)) + (over > 0 ? over * 40 : 0) + 'px'; line.style.transform = `translateX(${(over * 30).toFixed(2)}px) scaleY(${(1 + .05 * big).toFixed(4)})`; dots.forEach((d, i) => (d.style.opacity = v > i / 2 - .06 ? 0 : 1)); r.hard(cl23(v)); says(Math.round(cl23(v) * 2)) }).fine('v', 'big')
  let from = 0; finger19(p, line, {
    down: () => { from = m.v; m.set({ v: from }); m.to({ big: 1 }, [.25, 1]) },
    move: (_, [dx]) => { const v = from + dx / (W - LEAST), near = Math.round(cl23(v) * 2) / 2, d = v - near, held = Math.abs(d) < .07 && v > 0 && v < 1 ? near + d * .35 : v; m.set({ v: v < 0 ? -rubber22(-v, .4) : v > 1 ? 1 + rubber22(v - 1, .4) : held }) },
    up: ([x], { tap, v: [vx] }) => { m.to({ big: 0 }, [.3, 1]); const to = tap ? (x - X - LEAST) / (W - LEAST) + .05 : m.v + lands22(vx, .99) / (W - LEAST); is = Math.round(cl23(to) * 2); m.to({ v: is / 2 }, [.38, .72], tap ? undefined : { v: vx / (W - LEAST) }) },
  })
  line.addEventListener('keydown', (e) => { const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key]; if (!d) return; e.preventDefault(); is = cl23(is + d, 0, 2); m.to({ v: is / 2 }, [.38, .72]) })
  const px = (v) => X + at(v) - 24; if (still) return
  return loop22(root, async (t) => { is = 1; m.to({ v: .5 }, [.4, 1]); await t.wait(.6); await t.drag(p, [[px(.5), 590], [px(0), 591]], .8, .1); await t.wait(3); await t.drag(p, [[px(0), 590], [px(1), 589]], 1.6, .1); await t.wait(3.6); await t.drag(p, [[px(1), 590], [px(.5), 591]], .7, .1); await t.wait(1.6) }, { first: .8, again: .2 })
}

/* ================================================================== 801: THE SAME SMALL, WHERE IT LIVES: at the top edge (22), at the thumb (32), where a sign will be on Home (56), in a row (30), in a key (28) */
/** Home. She is asked at the thumb, she listens, thinks, and makes a tea timer; the word at the camera and the tile say how far it is, and then it is there */
const home23 = (r0) => {
  const p = phone23(r0, { page: home12(HOME12.slice(0, 7)) }), { L } = p, [tx, ty] = spot12(7), CAM = 14.2, tile = document.createElement('button'), word = word19(p, '', 'bw23'), top = ring23({ t: 5, points: 90 }), thumb = ring23({ t: 6, points: 90 })
  tile.className = 'zt tl23'; tile.style.cssText = `left:${tx}px;top:${ty}px`; tile.innerHTML = '<span class="nm">Tea timer</span><span class="pc23"></span>'; p.$('.zgrid').append(tile); const per = tile.querySelector('.pc23'), band = [...p.s.querySelectorAll(':scope > .band > span')]
  let half = 60, share = 0, seen = 0, small = 'ring', over = 0, last = -1, done = -1, run = 0, state = 'rest', T = 0
  const m = moves22({ b: 0, t: 0, p: 0 }, ({ b, t, p: pr }) => { const q = clamp(b, 0, 1.03), wide = mix(CAM, half, q); L.draw([...crown19(q, half), disc19(180, 762, 24 - 1.5 * pr)]); lies19(word, 180 - wide + 20, 21.85, smooth19(.55, 1, q), 'left'); band.forEach((e) => (e.style.opacity = (1 - (half > 74 ? smooth19(.2, .7, q) : 0)).toFixed(3))); tile.style.opacity = clamp(t * 1.3, 0, 1).toFixed(3); tile.style.transform = `scale(${mix(.94, 1, clamp(t, 0, 1)).toFixed(4)})`; tile.style.visibility = t < .01 ? 'hidden' : '' }).fine('b', 't', 'p')
  const say = (t, kind) => { word.textContent = t; half = CAM + 18 + Math.max(wide12(t, [15, 20, 400, -.008]) + 20, 22 + 16) - 1; small = kind }
  over23(p.L.inn, 360, 800, (g, t, dt) => {
    T = t; if (dt) { if (state === 'listen') { const l = loud23('you', t); top.push(l); thumb.push(l) } top.step(dt); thumb.step(dt); seen += (share - seen) * (1 - Math.exp(-dt * 2.2)); if (state !== 'rest') over = Math.min(1, over + dt / .9); if (done >= 0) done += dt }
    thumb.draw(g, 180, 762, 32, '#fff'); const b = smooth19(.55, 1, clamp(m.b, 0, 1)), cx = 180 + mix(CAM, half, clamp(m.b, 0, 1)) - 14 - 11, last = done < 0 ? -1 : done / .72 * 1.1
    if (b > .01) { if (small === 'ring') top.draw(g, cx, 21.85, 26, '#fff', b); else if (small === 'made') small23(g, cx, 21.85, 26, { what: 'app', share: done >= 0 ? 1 : seen, t, last, seen: b }, '#fff'); else { g.globalAlpha = b; letter23(g, 'T', cx - 11, 21.85 - 11, 22, done - .9, '#fff'); g.globalAlpha = 1 } }
  })
  over23(tile, 166, 166, (g, t) => { if (m.t < .02) return; const last = done < 0 ? -1 : done / .72 * 1.1, goes = done < .8 ? 1 : 1 - sm23(.8, 1, done); if (goes > .01) small23(g, 24 + 19.4, 166 - 24 - 19.4, 56, { what: 'app', share: done >= 0 ? 1 : seen, t, last, over: sm23(0, 1, over), seen: goes }, '#1c1c1c'); if (done > .85) letter23(g, 'T', ...onTile23('T'), 48, done - .87, '#1c1c1c'); const s = done >= 0 ? '' : Math.round(seen * 100) + '%'; if (per.textContent !== s) per.textContent = s })
  const reset = () => { state = 'rest'; share = seen = over = 0; done = -1; thumb.set('rest'); top.set('rest'); m.to({ b: 0, t: 0 }, [.4, 1]) }
  const go = async () => {
    const me = ++run, w = async (s) => { await new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))); return me === run }
    reset(); if (!await w(.7)) return; state = 'listen'; thumb.set('listen'); top.set('listen'); say('Listening', 'ring'); m.to({ b: 1 }, [.42, .9]); if (!await w(3)) return
    state = 'think'; thumb.set('think'); top.set('think'); say('Thinking', 'ring'); m.to({ b: 1.0001 }, [.3, 1]); if (!await w(2.6)) return
    state = 'make'; thumb.set('rest'); m.to({ t: 1 }, [.5, 1]); say('Tea timer', 'made'); m.to({ b: 1 }, [.34, .95]); for (const s of [.08, .24, .4, .62, .8]) { share = s; if (!await w(1.15)) return } share = 1; if (!await w(1)) return
    done = 0; if (!await w(.95)) return; small = 'sign'; if (!await w(3.4)) return; m.to({ b: 0 }, [.36, 1])
  }
  if (still) { share = seen = .62; over = 1; m.set({ b: 1, t: 1 }); say('Tea timer', 'made'); m.draw(); return p }
  finger19(p, p.$('.tl23'), {}); const key = document.createElement('button'); key.className = 'th23'; key.setAttribute('aria-label', 'Violet'); p.L.inn.append(key); finger19(p, key, { down: () => m.to({ p: 1 }, [.12, 1]), up: () => { m.to({ p: 0 }, [.3, .7]); go() } }); say('Listening', 'ring'); m.draw(); return Object.assign(p, { go })
}
/** Her chats: what goes on has her ring in its row */
const chats23 = (r0) => {
  const rows = [['Tea timer', 'Violet makes it', 'make'], ['Night', 'Your Mac builds it', 'phone'], ['Rounds', 'Ready. Install it?', 'wait'], ['Bigger drops', 'It took too long', 'fail'], ['When is low water tomorrow', 'Yesterday', '']]
  const p = phone23(r0, { page: `<div class="ch23"><button class="rd23" style="left:12px">${sg12('left', 20)}</button><h1>Chats</h1><button class="rd23" style="right:12px">${sg12('write', 20)}</button><h2>Now</h2>${rows.map(([a, b, k], i) => `<div class="rw23" style="top:${140 + i * 84 + (i > 3 ? 48 : 0)}px"><p style="left:${k ? 70 : 24}px"><b>${a}</b><span>${b}</span></p></div>`).join('')}<h2 style="top:${496 + 0}px">Before</h2></div>`, dark: true })
  let made = .12, sys = .3; over23(p.$('.ch23'), 360, 800, (g, t, dt) => { if (dt) { made = md23(made + dt / 26, 1.06); sys = md23(sys + dt / 60, 1.03) } const y = (i) => 140 + i * 84 + 40, x = 8 + 24 + 14; small23(g, x, y(0), 30, { what: 'app', share: Math.min(.98, still ? .48 : made), t: still ? 3 : t }, '#ececec'); small23(g, x, y(1), 30, { what: 'phone', share: Math.min(.98, sys), t: still ? 2.4 : t + 1.1 }, '#ececec'); small23(g, x, y(2), 30, { what: 'app', share: .88, t: still ? 1.4 : t, waits: 1 }, '#ececec'); small23(g, x, y(3), 30, { what: 'app', share: .6, t: 2, waits: 1, fell: 1, seen: .8 }, '#ececec') }); return p
}
/** An application one made: it is changed with her, and her ring is in the key */
const key23 = (r0) => {
  const p = phone23(r0, { page: `<div class="ap23"><button class="rd23" style="left:12px">${sg12('left', 20)}</button><h1>Tea timer</h1><p>Made with Violet, yesterday</p><div class="ls23"><div><span>Version</span><em>1.2</em></div><div><span>Data</span><em>412 KB</em></div><div><span>Opened</span><em>Today, 11:40</em></div></div><button class="mk23"><i></i>Mod with Violet</button></div>` }), r = ring23({ t: 5, points: 90 }), key = p.$('.mk23'); r.set('key')
  over23(p.$('.ap23'), 360, 800, (g, t, dt) => { letter23(g, 'T', 132, 136, 96, Infinity, '#1c1c1c'); if (dt) r.step(dt) }); over23(key.querySelector('i'), 28, 28, (g) => r.draw(g, 14, 14, 28, '#fff'))
  let on = 0; press12(key, { tap: () => { const me = ++on; r.set('think'); r.hard(0); setTimeout(() => me === on && r.set('key'), 2600) } }); return p
}
const small23s = (root) => {
  const [a, b, c] = beside22(root, 3), h = home23(a); chats23(b); key23(c); if (still) return
  return loop22(a, async (t) => { await t.tap(h, 180, 762, .12); await t.wait(20) }, { first: .6, again: .4 })
}

/* ================================================================== 802, 803: WHAT SHE MAKES, from her ring to the thing itself */
/** Words that change where they stand: the old ones go, then the new ones come. → say(text) */
const says23 = (e) => { let is = '', run = 0; return (t, more) => { if (t === is) return; is = t; const me = ++run; if (still || !e.textContent) { e.textContent = t; return more?.() } e.style.opacity = 0; setTimeout(() => { if (me !== run) return; e.textContent = t; more?.(); e.style.opacity = 1 }, 120 / (window.slow12 || 1)) } }
const sleeps23 = () => { let run = 0; return { fresh: () => { const me = ++run; return async (s) => { await new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))); return me === run } }, stop: () => run++ } }

/** 802. A build's own page (agent, pages/grows.rs: where its middle is, how large it is and where its words begin, at rest and with keys under it) */
const app23 = (root) => {
  const p = phone23(root, { page: `<div class="bp23"><button class="rd23" style="left:12px" aria-label="Back">${sg12('left', 20)}</button><h1></h1><button class="rd23" style="right:12px" aria-label="New chat">${sg12('write', 20)}</button><div class="wo23"><b></b><span></span></div><div class="ky23"><button class="a">Open</button><button>Change something</button></div><div class="fl23"><span>Ask Violet</span><i>${sg12('mic', 20)}</i></div></div>`, dark: true }), { $ } = p
  const REST = [292, 268, 182], KEYS = [236, 220, 146], line = $('.wo23'), keys = $('.ky23'), title = $('.bp23 h1'), say = says23($('.wo23 b')), step = says23($('.wo23 span')), name = says23(title), S = sleeps23()
  let ring = ring23({ t: 5 }), made = null, share = 0, how = 'goes'
  const m = moves22({ k: 0, a: 0 }, ({ k, a }) => { const y = mix(REST[0], KEYS[0], k) + mix(REST[2], KEYS[2], k); line.style.transform = `translateY(${y.toFixed(2)}px)`; keys.style.opacity = clamp(a, 0, 1).toFixed(3); keys.style.pointerEvents = a > .5 ? '' : 'none' }).fine('k', 'a')
  over23($('.bp23'), 360, 800, (g, t, dt) => { const y = mix(REST[0], KEYS[0], m.k), size = mix(REST[1], KEYS[1], m.k); if (made) { if (dt) made.step(share = Math.min(.86, share + dt * .165), how, dt); made.draw(g, 180, y, size, '#fff'); thing23(g, made, 180, y, size, 'T', true) } else { if (dt) ring.step(dt); ring.draw(g, 180, y, size, '#fff') } })
  const begin = () => { made = null; ring = ring23({ t: 5 + 3 * Math.random() }); ring.set('think'); share = 0; how = 'goes'; m.set({ k: 0, a: 0 }); say('Thinking'); step(''); name('') }
  const go = async () => {
    const w = S.fresh(); begin(); if (!await w(1.5)) return
    made = made23('app', { side: 268, from: ring }); share = .06; say('Writing the code'); step('Step 1'); if (!await w(1.1)) return
    name('Tea timer'); if (!await w(1.2)) return; say('Testing it'); step('Step 2'); if (!await w(1.7)) return
    say('Putting it on your phone'); step('Step 3'); if (!await w(1.2)) return; how = 'done'; while (made && !made.whole) if (!await w(.03)) return
    say('Tea timer is on Home'); step('Worked for 4 minutes'); m.to({ k: 1 }, [.5, 1]); if (!await w(.2)) return; m.to({ a: 1 }, [.36, 1])
  }
  if (still) { made = made23('app', { side: 268, share: .6 }); say('Testing it'); step('Step 2'); name('Tea timer'); m.draw(); return }
  keys.querySelectorAll('button').forEach((b) => press12(b, { tap: () => go() })); begin(); m.draw(); p.dev.go12 = { go }
  return loop22(root, async (t) => { go(); await t.wait(13.2) }, { first: .4, again: .3 })
}
/** 803. Software update in Settings, as in 692: the phone is put together as far as the version is in its place */
const version23 = (root) => {
  const p = phone23(root, { page: `<div class="up23"><button class="rd23" style="left:12px" aria-label="Back">${sg12('left', 20)}</button><h1>Software update</h1><b>Installing Violet 23</b><em>0%</em><span>You can use the phone meanwhile</span><button class="rs23">Restart</button></div>` }), { $ } = p
  const S = sleeps23(), title = says23($('.up23 b')), per = $('.up23 em'), line = says23($('.up23 span')), key = $('.rs23'); let made = made23('phone', { side: 190 }), share = 0, on = false, how = 'goes', done = false
  const m = moves22({ a: 0 }, ({ a }) => { key.style.opacity = clamp(a, 0, 1).toFixed(3); per.style.opacity = clamp(1 - 3 * a, 0, 1).toFixed(3); $('.up23 span').style.transform = `translateY(${(-20 * clamp(a, 0, 1)).toFixed(2)}px)`; key.style.pointerEvents = a > .5 ? '' : 'none' }).fine('a')
  over23($('.up23'), 360, 800, (g, t, dt) => { if (dt) { if (on) share = Math.min(.97, share + dt * .108); made.step(share, how, dt); const s = Math.round(100 * made.sits) + '%'; if (!done && per.textContent !== s) per.textContent = s } made.draw(g, 180, 284, 190, '#1c1c1c'); thing23(g, made, 180, 284, 190, '', false) })
  const begin = () => { made = made23('phone', { side: 190 }); share = 0; on = false; how = 'goes'; done = false; m.set({ a: 0 }); title('Installing Violet 23'); line('You can use the phone meanwhile') }
  const go = async () => {
    const w = S.fresh(); begin(); if (!await w(.8)) return; on = true; share = .02; if (!await w(8.6)) return; how = 'done'; while (!made.whole) if (!await w(.03)) return
    done = true;     title('Violet 23'); line('It is in place, and begins with a restart'); m.to({ a: 1 }, [.4, 1])
  }
  if (still) { made = made23('phone', { side: 190, share: .42 }); share = .42; per.textContent = '42%'; m.draw(); return }
  press12(key, { tap: () => go() }); m.draw(); p.dev.go12 = { go }
  return loop22(root, async (t) => { go(); await t.wait(15.4) }, { first: .4, again: .3 })
}

/* ================================================================== 805: THE LETTERS OF THE MARKER, all of them, and Home with two apps that have only theirs. A touch writes one again */
const letters23 = (root) => {
  const COLS = 8, CELL = 96, SIDE = 64, all = [...ROW23], rows = Math.ceil(all.length / COLS), W = COLS * CELL + 48, H = rows * CELL + 48, [a, b] = [document.createElement('div'), document.createElement('div')]
  root.innerHTML = '<div class="lt23"></div>'; const box = root.firstChild; a.className = 'al23'; a.style.cssText = `width:${W}px;height:${H}px`; b.className = 'hm23'; box.append(a, b)
  const since = all.map(() => -Infinity), at = (i) => [24 + (i % COLS + .5) * CELL, 24 + (Math.floor(i / COLS) + .5) * CELL]; let now = 0, first = true
  over23(a, W, H, (g, t) => { now = t; if (first && LETTERS23.complete && LETTERS23.naturalWidth && !still) { first = false; all.forEach((_, i) => (since[i] = t + .25 + i * .045)) } all.forEach((c, i) => { const [x, y] = at(i); letter23(g, c, x - SIDE / 2, y - SIDE / 2, SIDE, still ? Infinity : first ? -1 : t - since[i], '#1c1c1c') }) })
  a.addEventListener('pointerdown', (e) => { e.stopPropagation(); const r = a.getBoundingClientRect(), k = r.width / W, i = Math.floor(((e.clientX - r.left) / k - 24) / CELL) + COLS * Math.floor(((e.clientY - r.top) / k - 24) / CELL); if (all[i] && !still) since[i] = now })
  const host = document.createElement('div'); host.style.cssText = 'position:relative;width:384px;height:824px'; b.append(host); const q = host.attachShadow({ mode: 'open' }); q.adoptedStyleSheets = root.adoptedStyleSheets
  const mine = [['Tea timer', 'T'], ['Kettle', 'K']], p = phone23(q, { page: home12(HOME12.slice(0, 6)) }); mine.forEach(([name, c], i) => { const [x, y] = spot12(6 + i), e = document.createElement('button'); let from = Infinity, t0 = 0; e.className = 'zt tl23'; e.style.cssText = `left:${x}px;top:${y}px`; e.innerHTML = `<span class="nm">${name}</span>`; p.$('.zgrid').append(e); over23(e, 166, 166, (g, t) => { t0 = t; letter23(g, c, ...onTile23(c), 48, from === Infinity ? Infinity : t - from, '#1c1c1c') }); press12(e, { tap: () => (from = t0) }) })
}
