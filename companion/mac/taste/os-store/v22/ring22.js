// Version 22, the ring anew, three ways: a liquid (610, 612, 614), a line a pen draws (611, 613, 615), and both at once, a drop of ink that writes (616, 617, 618).
// What each of them is, how it is made and with which numbers: ring/liquid22.js, ring/scribble22.js, ring/ink22.js (and ring/field22.js, what a liquid is drawn with). Here is where they stand:
// large on her page, all states beside each other, and small where they live on the phone.
'use strict'

/* ================================================================== WHAT THEY ARE FED */
/** What is said, as loudness: [when, how loud, how long] for each syllable, and after how long it is said again */
const VOICE22 = {
  you: { all: 3.1, of: [[.10, .82, .20], [.34, .46, .10], [.47, .34, .08], [.60, 1, .30], [.98, .42, .10], [1.12, .48, .09], [1.26, .95, .22], [1.54, .52, .16]] }, // "Show me the tide for tomorrow"
  her: { all: 3.6, of: [[.08, .78, .22], [.36, .9, .16], [.56, .6, .14], [.80, .34, .08], [.92, .4, .08], [1.06, .5, .10], [1.2, 1, .18], [1.42, .55, .14], [1.66, .86, .18], [1.88, .6, .12], [2.08, .92, .26]] }, // "Low water is at eleven forty-two"
}
const loud22 = (who, t) => {
  const v = VOICE22[who]; t %= v.all; let l = 0
  for (const [a, h, d] of v.of) { const x = t - a; if (x > 0) l = Math.max(l, h * Math.min(1, x / .045) * Math.exp(-Math.max(0, x - d) * 13) * (1 - .22 * Math.min(1, x / d))) }
  return l * (.94 + .06 * Math.sin(t * 57))
}
/** How much is there while it loads: it comes as such things come, in steps, and waits */
const comes22 = (t) => { let v = 0; for (const [a, p] of [[0, .04], [.7, .12], [1.5, .31], [2.1, .36], [2.9, .58], [3.5, .64], [4.1, .86], [4.8, 1]]) if (t >= a) v = p; return v }
/** The states in the order one meets them: [state, its word, how long it is shown] */
const STATES22 = [['idle', 'At rest', 3.4], ['listen', 'Listening', 6.4], ['think', 'Thinking', 6.4], ['speak', 'Speaking', 6.4], ['build', 'Building', 8.6], ['load', 'Loading', 6.2], ['done', 'Done', 3.4], ['fail', 'Failed', 5], ['ask', 'Waiting', 7.2]]
const feed22 = (ring, mode, at) => { if (mode === 'listen' && at > .1) ring.push(loud22('you', at - .1)); if (mode === 'speak') ring.push(loud22('her', at)); if (mode === 'load') ring.load(comes22(at)) }

/** A ring as it is in that second of a state that says most (ring.still), without showing how it came there */
const NOTHING22 = new Proxy({}, { get: () => () => {}, set: () => true })
const stands22 = (ring, mode) => { const s = ring.still[mode] || 1; for (let i = 0; i < 72; i++) ring.step(1 / 60); ring.set(mode); for (let t = 0; t < s; t += 1 / 60) { feed22(ring, mode, t); ring.step(1 / 60); if (s - t < 1.3) ring.draw(NOTHING22, 0, 0, 1, '') } return ring }
/** A ring in a canvas of its own: `size` across with `out` round it for what leaves it (or w x h, its middle at x, y). It goes on as long as it is seen. → { ring, set(mode), at: how long it is in it, size, c, show } */
const ringIn22 = (host, make, { size, out = size * .4, w = 0, h = w, x = size / 2 + out, y = x, colour, mode = 'idle' } = {}) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5), W = w || size + 2 * out, H = h || W
  c.width = Math.round(W * D); c.height = Math.round(H * D); c.setAttribute('aria-hidden', 'true'); c.style.cssText = `position:absolute;left:${w ? 0 : -out}px;top:${w ? 0 : -out}px;width:${W}px;height:${H}px;pointer-events:none`; host.append(c)
  const r = {
    ring: make(), c, size, mode, at: 0,
    show() { g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); r.ring.draw(g, x, y, r.size, colour || getComputedStyle(c).color) },
    set(m) { r.mode = m; r.at = 0; if (still) { r.ring = stands22(make(), m); r.show() } else r.ring.set(m) },
  }
  for (let i = 0; i < 72; i++) r.ring.step(1 / 60); r.set(mode)
  loop7(c, (t, dt) => { dt = still ? 0 : dt * (window.slow12 || 1); if (dt) { r.at += dt; feed22(r.ring, r.mode, r.at); r.ring.step(dt) } r.show() }); return r
}

/* ================================================================== 610, 611, 616: LARGE, ON HER PAGE. Under it its states, one line of words; the one it is in stands in the middle. long: what is shown longer or shorter than STATES22 says */
const large22 = (make, long = {}, across = 236) => (root) => {
  const p = phone22(root, { page: '<div class="pg22r"><div class="rg22"></div><div class="ws22"><div class="wl22"></div></div></div>', dark: true }), { $ } = p, line = $('.wl22'), wide = $('.ws22'), Y = 300, WORDS = 707
  const ring = ringIn22($('.rg22'), make, { w: 360, h: 520, x: 180, y: Y, size: across, colour: '#fff' })
  line.innerHTML = STATES22.map(([, t], i) => `<button data-i="${i}">${t}</button>`).join(''); const words = [...line.children]; let now = 0, mids = []
  /* the line of words: what is not in the middle is quieter the further away it is */
  const m = moves22({ x: 0 }, ({ x }) => { line.style.transform = `translateX(${(Math.round((180 - x) * 2) / 2).toFixed(1)}px)`; words.forEach((e, i) => { const d = Math.abs((mids[i] ?? 0) - x); e.style.opacity = (1 - .62 * smooth19(6, 70, d) - .2 * smooth19(70, 190, d)).toFixed(3) }) })
  const go = (i, k = [.42, 1], v) => { i = clamp(i, 0, words.length - 1); words[now].removeAttribute('aria-current'); now = i; words[i].setAttribute('aria-current', 'true'); m.to({ x: mids[i] }, k, v && { x: v }); if (ring.mode !== STATES22[i][0]) ring.set(STATES22[i][0]) }
  const place = () => { mids = words.map((e) => e.offsetLeft + e.offsetWidth / 2); m.set({ x: mids[now] || 0 }) }; setTimeout(() => { place(); go(0) }, 0); document.fonts?.ready.then(place)
  /* a finger takes the line and throws it, or touches a word; or it touches the ring, which gives way */
  let from = 0; const nearest = (x) => mids.reduce((b, v, i) => (Math.abs(v - x) < Math.abs(mids[b] - x) ? i : b), 0)
  finger19(p, wide, {
    down: () => { from = m.x; m.set({ x: from }) },
    move: (_, [dx]) => { const lo = mids[0], hi = mids.at(-1), x = from - dx; m.set({ x: x < lo ? lo - rubber22(lo - x, 120) : x > hi ? hi + rubber22(x - hi, 120) : x }) },
    up: ([x], { tap, v: [vx] }) => { const at = m.x + x - 180, i = mids.findIndex((q, k) => Math.abs(q - at) < words[k].offsetWidth / 2 + 14); if (tap) go(i >= 0 ? i : now); else go(nearest(m.x + lands22(-vx, .994)), [.42, 1], -vx) },
  })
  finger19(p, $('.rg22'), { down: ([x, y]) => { const u = (x - 180) / across * 2, v = (y - Y) / across * 2; if (Math.hypot(u, v) > 1.3) return false; ring.ring.poke(u, v) } })
  for (const e of words) {
    e.addEventListener('keydown', (q) => { const d = { ArrowRight: 1, ArrowLeft: -1 }[q.key]; if (!d && q.key !== 'Enter' && q.key !== ' ') return; q.preventDefault(); q.stopPropagation(); go(d ? now + d : +e.dataset.i); if (d) words[now].focus() })
    e.addEventListener('focus', () => m.to({ x: mids[+e.dataset.i] }))
  }
  p.dev.go22 = { ring, go }
  return loop22(root, async (t) => {
    for (let i = 1; i <= words.length; i++) {
      const [k, , s] = STATES22[i - 1]; await t.wait(long[k] || s)
      if (i < words.length) await t.tap(p, clamp(180 + mids[i] - m.x, 20, 340), WORDS); else { await t.drag(p, [[110, WORDS], [330, WORDS]], .5); go(0, [.9, 1]) }
    }
  }, { first: .2, again: .1 })
}

/* ================================================================== 612, 613, 617: EVERY STATE BESIDE THE OTHERS, all alive: white on black, and the same drawing black on white */
const sheet22 = (make, long = {}, cell = 168, across = 120) => (root) => {
  const W = STATES22.length * cell, H = 232; root.innerHTML = `<div class="sh22" style="width:${W}px"><div class="dk22r" style="height:${H}px"></div><div class="lt22r" style="height:${H + 44}px"><div class="nm22r">${STATES22.map(([, t]) => `<span style="width:${cell}px">${t}</span>`).join('')}</div></div></div>`
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); c.width = W * D; c.height = 2 * H * D; c.style.cssText = `position:absolute;left:0;top:0;width:${W}px;height:${2 * H}px;pointer-events:none`; c.setAttribute('aria-hidden', 'true'); root.firstChild.append(c)
  /* what ends by itself begins again after a while: at rest first, then anew. Each has its own time, so they never all begin at once */
  const again = { done: 3.6, fail: 5.4, load: 6.6, ...long }, all = STATES22.map(([k], i) => { const r = make(k); for (let j = 0; j < 40 + i * 9; j++) r.step(1 / 60); return { r, k, x: (i + .5) * cell, at: -.3 - (i * .37) % 1.4, on: false } })
  const goes = (dt) => { for (const q of all) { q.at += dt; if (!q.on && q.at > 0) { q.on = true; q.r.set(q.k) } else if (q.on && q.at > (again[q.k] || 1e9)) { q.on = false; q.at = -1.1; q.r.set('idle') } if (q.on) feed22(q.r, q.k, q.at); q.r.step(dt) } }
  const show = () => { g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); for (const { r, x } of all) { r.draw(g, x, H / 2 + 2, across, '#fff'); r.draw(g, x, H * 1.5 + 2, across, '#000') } }
  if (still) for (const q of all) q.r = stands22(make(), q.k)
  loop7(c, (t, dt) => { if (dt && !still) goes(dt * (window.slow12 || 1)); show() })
}

/* ================================================================== 614, 615, 618: SMALL, WHERE IT LIVES. Four sizes, each with a drawing of its own (LIQSIZE22, PENSIZE22, INKSIZE22) */
const TIDE22R = ['M8 43C18 29 30 28 40 41C50 54 61 54 71 41C77 33 85 31 92 36', 'M9 69C19 55 31 55 41 67C51 79 62 79 72 67C78 60 85 58 92 62'] // the sign the tile will have
const SMALL22 = {
  liquid: (s) => () => liquid22({ ...LIQSIZE22[s], ...(s === 48 && { STROKES: TIDE22R }) }),
  scribble: (s) => () => scribble22({ ...PENSIZE22[s], ...(s === 48 && { MADE: TIDE22R, WIDE: 6.2 }) }),
  ink: (s) => () => ink22({ ...INKSIZE22[s], ...(s === 48 && { pen: { MADE: TIDE22R } }) }),
}
/** Home asks whether it shall make it: her ring in the key (20). Then the tile is there and it is being made on it (48), and the word beside the camera says so (28) */
const makes22 = (root, kind) => {
  const ring = SMALL22[kind], liquid = kind === 'liquid', p = phone22(root, { page: home12(HOME12.slice(0, 7)) }), { $, L } = p, [tx, ty] = spot12(7), CAM = 14.2, AIR = 18, WORD = 20, SIGN = 14 // room beside the camera, before the word, after the ring
  const tile = document.createElement('button'), box = document.createElement('div'), word = word19(p, '', 'bw22'), dot = document.createElement('i')
  tile.className = 'zt tl22r'; tile.dataset.app = 'Tide Table'; tile.style.cssText = `left:${tx}px;top:${ty}px`; tile.innerHTML = '<span class="nm">Tide Table</span><span class="sg"><i class="r48"></i></span>'; $('.zgrid').append(tile)
  box.className = 'bx22'; box.innerHTML = '<h2>Tide Table</h2><p>The next low water at your beach, how long the sand stays dry, and the wind.</p><div><button class="k22r" data-no>Not now</button><button class="k22r b" data-yes><i class="r20"></i><span>Build</span></button></div>'; p.s.append(box)
  dot.className = 'r28'; L.inn.append(dot)
  const inKey = ringIn22($('.r20'), ring(20), { size: 20, mode: 'hand' }), onTile = ringIn22($('.r48'), ring(48), { size: 48, colour: '#000' }), atTop = ringIn22(dot, ring(28), { size: 28, colour: '#fff' }), sign = tile.querySelector('.sg'), band = [...p.s.querySelectorAll(':scope > .band > span')]
  let half = 60, run = 0, state = ''
  /* s: the question is there, b: the word beside the camera, t: the tile, g: the ring on it has gone and the sign is there */
  const m = moves22({ s: 1, b: 0, t: 0, g: 0 }, ({ s, b, t, g }) => {
    box.style.transform = `translateY(${((1 - s) * 250).toFixed(2)}px)`; box.style.visibility = s < .01 ? 'hidden' : ''; p.away(clamp(s, 0, 1))
    const q = clamp(b, 0, 1.03), wide = mix(CAM, half, q), there = smooth19(.55, 1, q); L.draw(crown19(q, half)); lies19(word, 180 - wide + WORD, 21.85, there, 'left'); stand19(dot, 180 + wide - SIGN - 14, 21.85, 1, there); band.forEach((e) => (e.style.opacity = (1 - (half > 74 ? smooth19(.2, .7, q) : 0)).toFixed(3)))
    const o = clamp(t, 0, 1.1), v = clamp(g, 0, 1), mk = sign.querySelector('.mk'); tile.style.transform = `scale(${mix(.86, 1, o).toFixed(4)})`; tile.style.opacity = clamp(o * 1.4, 0, 1).toFixed(3); tile.style.visibility = o < .01 ? 'hidden' : ''
    onTile.c.style.opacity = (1 - v).toFixed(3); if (mk) mk.style.opacity = clamp(g * 1.6, 0, 1).toFixed(3) // what the ring has become is the sign already, line for line: from here on it is Home's own
  }).fine('s', 'b', 't', 'g')
  const say = (t, mode) => { word.textContent = t; half = CAM + AIR + Math.max(wide12(t, [15, 20, 400, -.008]) + WORD, 28 + SIGN) - 1; atTop.set(mode) }, fresh = () => { sign.querySelector('.mk')?.remove(); m.set({ g: 0 }) }
  const ask = () => { const me = ++run; state = 'ask'; inKey.set('hand'); onTile.set('idle'); m.to({ s: 1 }, [.5, .92]); m.to({ b: 0, t: 0 }, [.3, 1]); setTimeout(() => me === run && fresh(), still ? 0 : 500) }
  const make = async () => {
    if (state !== 'ask') return; const me = ++run, wait = async (s) => { await rest19(s); return me === run }; state = 'makes'
    inKey.set('think'); if (!await wait(1.25)) return
    fresh(); onTile.set('build'); m.to({ s: 0 }, [.46, 1]); m.to({ t: 1 }, [.44, .84]); say('Building', 'load'); m.to({ b: 1 }, [.42, .9]); if (!await wait({ liquid: 6.6, scribble: 6, ink: 5.2 }[kind])) return
    say('Done', 'done'); m.to({ b: 1.0001 }, [.3, 1]); if (liquid) { onTile.set('done'); if (!await wait(.95)) return; onTile.set('sign'); if (!await wait(.8)) return }
    sign.insertAdjacentHTML('beforeend', `<svg class="mk" data-mk="tide" width="48" height="48" viewBox="0 0 100 100" aria-hidden="true"></svg>`); marks7(tile); m.to({ g: 1 }, [.3, 1]); state = 'made'
    if (await wait(2.2)) m.to({ b: 0 }, [.34, 1])
  }
  const no = async () => { if (state !== 'ask') return; const me = ++run; state = 'no'; m.to({ s: 0 }, [.4, 1]); await rest19(4); if (me === run) ask() }
  press12($('[data-yes]'), { tap: make }); press12($('[data-no]'), { tap: no }); homeOpens12(p); say('Building', 'idle'); ask(); p.dev.go22 = { ask, make }
  return loop22(root, async (t) => { if (state !== 'ask') { ask(); await t.wait(.8) } await t.wait(1.6); await t.tap(p, 270, 756); await t.wait(liquid ? 12.6 : 11) }, { first: .6, again: .2 })
}
/** The talk: her ring is the key of the field (24). Touched it listens, thinks, and answers aloud; touched again it stops */
const SAID22R = { you: 'Put the wind first', her: 'Done. The wind stands at the top now, with an arrow that turns with it. The tide is right under it.' }, each22 = (t) => t.split(' ').map((w) => `<span>${w}</span>`).join(' ')
const talks22 = (root, kind) => {
  const p = phone22(root, { dark: true, page: `<div class="pg22k"><p class="me" style="top:104px">Make me an app that tells me that every morning</p><p class="hers" style="top:192px">I made Tide Table. It shows the next low water for your beach, how long the sand stays dry, and the wind. It is on your Home screen.</p><p class="me new22" style="top:308px">${SAID22R.you}</p><p class="hers her22" style="top:372px">${each22(SAID22R.her)}</p></div>` }), { $, $$ } = p, field = document.createElement('div')
  field.className = 'fd22r'; field.innerHTML = `<span class="as22">Ask Violet</span><span class="di22">${each22(SAID22R.you)}</span><i class="pl22">${sg12('plus', 20)}</i><em>6.2 Sol</em><em>Medium</em><button aria-label="Talk to Violet"><i class="r24"></i></button>`; p.s.append(field)
  const key = field.querySelector('button'), ring = ringIn22($('.r24'), SMALL22[kind](24), { size: 24, colour: '#000', out: 10 }), yours = [...field.querySelectorAll('.di22 > span')], hers = [...$$('.her22 > span')], sent = $('.new22'), on = (l, v) => l.forEach((e) => e.classList.toggle('on', v)); let run = 0, busy = false
  const rest = () => { run++; busy = false; ring.set('idle'); on([...yours, ...hers, sent], false); field.classList.remove('has') }
  const talk = async () => {
    if (busy) return rest(); const me = ++run, wait = async (s) => { await rest19(s); return me === run }; busy = true; on([...hers, sent], false); if (!await wait(.2)) return
    ring.set('listen'); if (!await wait(.7)) return
    for (const [i, e] of yours.entries()) { field.classList.add('has'); e.classList.add('on'); if (!await wait([.34, .22, .4, .5][i])) return }
    if (!await wait(.7)) return; ring.set('think'); on(yours, false); field.classList.remove('has'); on([sent], true); if (!await wait(3.1)) return
    ring.set('speak'); if (!await wait(.25)) return
    for (const e of hers) { e.classList.add('on'); if (!await wait(.1 + e.textContent.length * .034)) return }
    if (await wait(.6)) { ring.set('idle'); busy = false }
  }
  press12(key, { tap: talk }); if (still) on([...hers, sent], true); p.dev.go22 = { talk, rest }
  return loop22(root, async (t) => { rest(); await t.wait(1.4); await t.tap(p, 320, 760); await t.wait(12.4) }, { first: .6, again: 1.6 })
}
const places22 = (kind) => (root) => { const [a, b] = beside22(root, 2), ends = [makes22(a, kind), talks22(b, kind)]; return () => ends.forEach((f) => f?.()) }
