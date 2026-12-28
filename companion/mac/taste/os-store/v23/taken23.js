// Version 23: what is thrown away goes under the edge of the glass, and for seven seconds the edge keeps it (820 to 823). The owner, 27 December: "when you throw something away, it gets saved on the liquid edge, and then to
// undo that you can click on that and pull it back". The row never changes its colour: it goes under a soft hill of the edge and comes back out of it. The same rules and the same numbers as on the phone
// (apps/lib/violet/src/faceplate/taken.rs): how deep the hill is and how long is said by where the row is, and by nothing else, so nothing can jump, however fast it goes and wherever it is caught.
'use strict'
signs22({ new23: '<path d="M19.300 12.700V17a2.500 2.500 0 0 1-2.500 2.500H7A2.500 2.500 0 0 1 4.500 17V7.200A2.500 2.500 0 0 1 7 4.700h4.300"/><path d="M10 14l.6-2.600L17.900 4.100a1.450 1.450 0 0 1 2.100 2.100l-7.400 7.300z"/>' })
const TAKE23 = {
  TAKES: 104, FLICK: 620, BACK: 200, GIVES: 44, STAYS: 7, //          pushed so far, or thrown so fast (points a second), letting go sends it on; a hand that goes back this fast does not
  MEETS: 26, BEYOND: 20, KEEPS: [22, 84], //                          the hill under a row: so deep, so much longer at both ends; what the edge keeps: so deep, so long
  DEEPER: [3, 170, -10], GONE: 20, WHOLE: 16, SIGNED: 10, //          it gives once by 3 as the row goes in; it is small once the row's end is 20 past the edge
  RISES: 4, ROOM: 6, OUT: 90, WAITS: 56, GRIP: [52, 36], //           touched it rises; pulled out so far the others make room; let go from 90 on it goes to its place
  GOES: .44, CLOSES: .42, LETGO: .38, COMES: .46, MAKES: .28, MEET: .16, SINKS: .5, SIGN: .12, AFTER: .1, THEN: .05, // seconds; none of them swings
}
/** the hill's line, 1 high, from -1 to 1: round and full at its head, and it runs out flat into the edge */
const rise23 = (u) => { u = Math.min(1, Math.abs(u)); const g = u * (.62 + u * (.96 - .58 * u)); return Math.sin((1 - g) * Math.PI / 2) ** 2 }
/** how far in the edge is at y: two hills that meet are one, without a crease */
const deep23 = (hills, y) => hills.reduce((a, h) => { const b = h.deep * rise23(2 * (y - h.y) / h.long), n = Math.min(6, a, b), k = n > 0 ? Math.max(0, 1 - Math.abs(a - b) / n) : 0; return Math.max(a, b) + k * k * k * n / 6 }, 0)
/** a value on a spring that never passes its place */
const go23 = (v) => ({ v, to: v, s: 0, r: .4, aim(to, r) { if (still) { this.v = this.to = to; this.s = 0 } else if (this.to !== to) { this.to = to; this.r = r } }, set(v) { this.v = this.to = v; this.s = 0 },
  /* let go of by a hand at s points a second: as quick as that would have it */
  thrown(to, r, s) { const way = to - this.v, d = Math.sign(way) || 1, a = s * d; this.r = a * r > 2 * Math.PI * Math.abs(way) ? Math.max(.16, 2 * Math.PI * Math.abs(way) / a) : r; this.to = to; this.s = Math.min(a, 2 * Math.PI / this.r * Math.abs(way)) * d; if (still) this.set(to) },
  step(dt) { if (!this.moves) return; const w = 2 * Math.PI / this.r, d = this.v - this.to, c = this.s + w * d, e = Math.exp(-w * dt); this.v = this.to + (d + c * dt) * e; this.s = (c - w * (d + c * dt)) * e; if (Math.abs(this.v - this.to) < .002 && Math.abs(this.s) < .02) this.set(this.to) },
  /* for what goes by whole pixels: once it slows down it is never slower than `least` a second, and then it is there (it does not creep over its last pixels one by one) */
  even(dt, least) { if (!this.moves) return; const was = this.v, had = this.to - was, way = Math.sign(had); this.step(dt); const w = 2 * Math.PI / this.r, left = this.to - this.v
    if (!this.moves || (w * w * left - 2 * w * this.s) * had > 0 || this.s * had <= 0 || Math.abs(this.s) > least) return; if (Math.abs(had) <= least * dt || left * had <= 0) return this.set(this.to)
    this.v = was + way * Math.max(least * dt, (this.v - was) * way); this.s = way * least },
  get moves() { return this.v !== this.to || this.s !== 0 } })

/** A list whose rows can be thrown away. `page`: what scrolls with it, `stands`: what stands over it; rows: [name, line, day], the first at `top`; what stands at the head ends at `head`, what stands at the foot begins at
 *  `foot`; keeps: what the edge keeps ([deep, long]), sign: with the arrow or not */
const list23 = (root, { page, stands: stay, rows, top, head, foot, dark = false, keeps = TAKE23.KEEPS, sign = true, play }) => {
  const T = TAKE23, p = phone23(root, { page: `<div class="pg23t"><div class="hd23t">${page}</div><div class="ls23"></div></div><div class="sf23"></div><div class="fx23">${stay}</div>`, dark }), H = 80, PITCH = 84
  const over = document.createElement('div'); over.className = 'eg23'; over.innerHTML = `<svg viewBox="0 0 360 800"><path class="h"/><path class="l"/></svg><i class="un23t">${'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 5V10H9.5"/><path d="M4.900 9.990A8 8 0 1 1 4.300 15.500"/></svg>'}</i>`; over.classList.toggle('dk', dark); p.dev.append(over)
  const hill = over.querySelector('.h'), line = over.querySelector('.l'), mark = over.querySelector('.un23t')
  const pg = p.s.querySelector('.pg23t'), soft = p.s.querySelector('.sf23'), g = dark ? '0 0 0' : '255 255 255'
  pg.lastChild.innerHTML = rows.map(([a, b, c]) => `<div class="rw23t"><b>${a}</b>${b ? `<i>${b}</i>` : ''}${c ? `<em>${c}</em>` : ''}</div>`).join('')
  /* what goes softly out of sight at the head and at the foot is made of copies of what scrolls: each row moves in all of them */
  const ends = [edge23('half', soft, 'head', head, g, pg), edge23('half', soft, 'foot', foot, g, pg)], all = [pg, ...soft.querySelectorAll('.pg23t')], boxes = all.map((e) => e.lastChild)
  const els = rows.map((_, i) => { const l = boxes.map((b) => b.children[i]); return { set: (k, v) => l.forEach((e) => (e.style[k] = v)) } })
  /* what is on its way or kept: which row, where it stood, how far it is pushed (x), how much of its room the others have (c), how far its end has come to meet a finger (l), how much there is of its hill (m) and of the sign (g) */
  let order = rows.map((_, i) => i), things = [], hand = null, off = 0, v = 0, raf = 0, last = 0, turn = 0
  const at = (i) => { let y = top; for (const n of order) { if (n === i) return y; const t = things.find((t) => t.i === n); y += PITCH - (t ? clamp(t.c.v, 0, 1) * PITCH : 0) } return null }
  const most = () => Math.max(0, top + order.length * PITCH - things.filter((t) => order.includes(t.i)).reduce((s, t) => s + clamp(t.c.v, 0, 1) * PITCH, 0) - 4 + 24 - foot), seen = (t) => 352 - t.x.v
  const stands = (y, long) => { const a = clamp(y, 40 + long / 2, foot - long / 2); return [a, 1 - smooth19(56, 100, Math.abs(y - a))] }
  const draw = () => {
    const o = Math.round(off * 2) / 2, hills = []; let there = 0, sy = 0
    all.forEach((e) => (e.firstChild.style.transform = `translateY(${-o}px)`)); ends[0](o); ends[1](most() - o)
    els.forEach((e, i) => {
      const t = things.find((t) => t.i === i), y = at(i); if (t && y !== null) t.y = y; const gone = !t && y === null; if (gone || (t && (t.st === 'kept' || t.st === 'sinks'))) { e.set('visibility', 'hidden'); return }
      const c = t ? clamp(t.c.v, 0, 1) : 0, x = t ? -(t.x.v + T.WAITS * c) : 0, h = Math.max(0, H - c * PITCH); e.set('visibility', h < 1 || x < -372 ? 'hidden' : ''); e.set('transform', `translate(${t && hand?.t === t ? Math.round(x * 2) / 2 : x.toFixed(2)}px, ${(Math.round((t ? t.y : y) * 2) / 2 - o).toFixed(1)}px)`); e.set('height', h === H ? '' : h.toFixed(1) + 'px'); e.set('zIndex', t ? 2 : '')
    })
    for (const t of things) {
      const s = seen(t), u = 1 - smooth19(-T.GONE, T.WHOLE, s), [more, a, b] = T.DEEPER, long = mix(H + 2 * T.BEYOND, keeps[1], u), up = order.includes(t.i) ? things.filter((q) => q !== t && order.includes(q.i) && q.y < t.y).reduce((n, q) => n + (q.c.to - clamp(q.c.v, 0, 1)) * PITCH, 0) : 0
      const [y, k] = stands(t.y - o + H / 2 - up * u, long), deep = (mix(T.MEETS, keeps[0], u) + more * Math.sin(Math.PI * clamp((a - s) / (a - b), 0, 1)) ** 2) * smooth19(0, T.TAKES, t.x.v) * t.m.v * k; if (deep > .02) hills.push({ y, deep, long })
      if (sign && t.st !== 'held' && t.st !== 'back0') { const q = (1 - smooth19(-T.GONE, T.SIGNED - T.GONE, s)) * t.g.v * smooth19(.6, 1, k); if (q > there) { there = q; sy = y } }
    }
    if (!hills.length) { hill.setAttribute('d', ''); line.setAttribute('d', '') } else {
      const a = Math.min(...hills.map((h) => h.y - h.long / 2)), b = Math.max(...hills.map((h) => h.y + h.long / 2)); let d = ''; for (let y = a; y < b + 1.5; y += 1.5) d += `L${deep23(hills, Math.min(y, b)).toFixed(2)} ${Math.min(y, b).toFixed(2)}`
      hill.setAttribute('d', `M${dark ? 0 : -13} ${a.toFixed(2)}${d}L${dark ? 0 : -13} ${b.toFixed(2)}Z`); line.setAttribute('d', dark ? 'M' + d.slice(1) : '')
    }
    mark.style.visibility = there > .01 ? 'visible' : 'hidden'; mark.style.opacity = there.toFixed(3); mark.style.filter = there > .98 ? '' : `blur(${(2.6 * (1 - there)).toFixed(2)}px)`; mark.style.transform = `translate(${12 + keeps[0] / 2 - 8}px, ${(12 + sy - 8).toFixed(1)}px)`
  }
  const out = (t) => (t.x.aim(352 + T.GONE, T.GOES), t), slow = () => window.slow12 || 1
  const step = (dt) => {
    for (const t of [...things]) {
      for (const g of [t.x, t.l, t.m, t.g]) g.step(dt); t.c.even(dt, 30 / PITCH); t.on += dt
      if (t.st === 'back0' && !t.x.moves) things = things.filter((q) => q !== t)
      if (t.st === 'goes') { if (t.on >= T.AFTER || still) t.c.aim(1, T.CLOSES); if (t.c.v === 1 && seen(t) < 1 - T.GONE) { t.x.set(352 + T.GONE); t.l.set(-T.GONE); order = order.filter((i) => i !== t.i); t.st = 'kept'; if (!t.last) sinks(t) } }
      if (t.st === 'kept' && t.on >= T.STAYS) sinks(t)
      if (t.st === 'sinks' && !t.m.moves) things = things.filter((q) => q !== t)
      if (t.st === 'pulled') { const e = Math.max(-T.GONE, t.l.v + hand.x - hand.x0), x = 352 - e; t.x.set(x < 0 ? -rubber22(-x, T.GIVES) : x); if (e > T.ROOM) room(t) }
      if (t.st === 'back') { if (t.on < t.wait) t.x.set(352 - t.l.v); else t.x.aim(0, T.COMES); if (t.on >= t.wait && !t.x.moves && !t.c.moves) things = things.filter((q) => q !== t) }
    }
    if (hand?.rolls === undefined && !hand && (v || off < 0 || off > most())) { const M = most(), o = off < 0 ? off : off > M ? off - M : 0; if (o) { const w = 2 * Math.PI / .42; v += (-w * w * o - 2 * w * v) * dt; off += v * dt; if (Math.abs(o) < .3 && Math.abs(v) < 8) { off = off < M / 2 ? 0 : M; v = 0 } } else { off += v * dt; v *= .998 ** (dt * 1000); if (Math.abs(v) < 6) v = 0 } }
  }
  const moves = () => things.some((t) => ['goes', 'back', 'back0', 'sinks'].includes(t.st) || [t.x, t.c, t.l, t.m, t.g].some((g) => g.moves)) || v !== 0 || (!hand && (off < 0 || off > most() + .01))
  const frame = (now) => { raf = 0; let left = clamp((now - last) / 1000, .001, .05) * slow(); last = now; while (left > 0) { const dt = Math.min(left, .004); left -= dt; step(dt) } draw(); if (moves()) raf = requestAnimationFrame(frame); else wakes() }
  const wake = () => { if (still) { for (let i = 0; i < 4; i++) step(.004); draw(); return } if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  /* while it only waits for its seven seconds to be over nothing is drawn */
  let timer = 0; const wakes = () => { clearTimeout(timer); const t = things.find((t) => t.st === 'kept'); if (t && !still) { const since = performance.now(); timer = setTimeout(() => { if (things.includes(t) && t.st === 'kept') { t.on += (performance.now() - since) / 1000 * slow(); wake() } }, Math.max(0, T.STAYS - t.on) * 1000 / slow() + 20) } }
  const sinks = (t) => { t.st = 'sinks'; t.g.aim(0, T.SIGN); t.m.aim(0, T.SINKS) }
  const room = (t) => { if (!order.includes(t.i)) order.splice(Math.min(t.n, order.length), 0, t.i); t.c.aim(0, T.MAKES) }
  const goes = (t, r, s) => { for (const q of things) if (q !== t) { q.last = false; if (q.st === 'kept') sinks(q); if (q.st === 'goes') q.g.set(0) } Object.assign(t, { st: 'goes', on: 0, last: true, n: order.indexOf(t.i) < 0 ? t.n : order.indexOf(t.i) }); t.x.thrown(352 + T.GONE, r, s) }
  const thing = (i) => ({ i, st: 'held', on: 0, wait: 0, last: false, n: order.indexOf(i), y: at(i), x: go23(0), c: go23(0), l: go23(0), m: go23(1), g: go23(1) })
  /* a finger: on what the edge keeps, on a row, or on the page, which scrolls */
  finger19(p, p.s, { slop: 0,
    down: ([x, y], e) => {
      if (e?.composedPath?.().some((n) => n.parentNode?.classList?.contains('fx23'))) return false; v = 0; clearTimeout(timer)
      const k = things.find((t) => t.last && (t.st === 'kept' || t.st === 'goes') && x < Math.max(T.GRIP[0], seen(t)) && Math.abs(y - stands(t.y - off + H / 2, keeps[1])[0]) < T.GRIP[1] && stands(t.y - off + H / 2, keeps[1])[1] > .5)
      if (k) { if (k.st === 'kept') k.on = 0; k.st = 'pulled'; k.l.set(seen(k)); if (k.l.v < T.RISES) k.l.aim(T.RISES, T.MEET); hand = { t: k, x, x0: x, y0: y, moved: false }; wake(); return }
      const i = order.find((i) => { const t = things.find((t) => t.i === i), q = at(i) - off; return y >= q && y < q + H && y < foot && (!t || t.st === 'back0') }); let t = i === undefined ? null : things.find((t) => t.i === i)
      if (t) { t.st = 'held'; t.x.set(t.x.v) } hand = { t: null, i, was: t, x, x0: x, y0: y, off0: off, start: t && t.x.v > 8 ? t.x.v : 0, on: false }; wake() },
    move: ([x, y], [dx, dy]) => {
      if (!hand) return; hand.x = x; if (hand.t?.st === 'pulled') { hand.moved ||= Math.hypot(dx, dy) > 4; return wake() }
      if (!hand.on && Math.hypot(dx, dy) < 8) return
      if (!hand.on) { hand.on = true; hand.push = hand.i !== undefined && (hand.start ? Math.abs(dx) : -dx) > 1.2 * Math.abs(dy); if (hand.push) { hand.t = hand.was || thing(hand.i); if (!things.includes(hand.t)) things.push(hand.t); hand.lag = -dx; hand.since = performance.now() } else if (hand.was) { hand.was.st = 'back0'; hand.was.x.aim(0, T.LETGO) } }
      if (hand.push) { const q = hand.start - dx - hand.lag * Math.exp(-(performance.now() - hand.since) / 40); hand.t.x.set(q < 0 ? -rubber22(-q, T.GIVES) : q) } else { const M = most(), o = hand.off0 - dy; off = o < 0 ? -rubber22(-o, 800) : o > M ? M + rubber22(o - M, 800) : o } wake() },
    up: ([x], { v: [vx, vy] }) => {
      const h = hand; hand = null; if (!h) return; if (h.was && !h.on) { h.was.st = 'back0'; h.was.x.aim(0, T.LETGO) }
      if (h.t?.st === 'pulled') { const t = h.t, s = seen(t); if (!h.moved) { room(t); Object.assign(t, { st: 'back', on: 0, wait: still ? 0 : T.THEN }) } else if (s > T.OUT || (vx > T.FLICK && s > 20)) { room(t); Object.assign(t, { st: 'back', on: 0, wait: 0 }); t.x.thrown(0, T.COMES, -vx) } else goes(t, T.MAKES, -vx) }
      else if (h.push) { const t = h.t, far = h.start - (x - h.x0); if (vx < T.BACK && (far > T.TAKES || (vx < -T.FLICK && far > 20))) goes(t, T.GOES, -vx); else { t.st = 'back0'; t.x.thrown(0, T.LETGO, -vx) } } else if (h.on) v = -vy; wake() } })
  p.s.addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey || hand) return; const o = clamp(off + e.deltaY / (p.s.getBoundingClientRect().width / 360), 0, most()); if (o === off) return; e.preventDefault(); e.stopPropagation(); v = 0; off = o; draw() }, { passive: false })
  const own = { p, y: (i) => at(i) - off + H / 2, kept: () => things.find((t) => t.st === 'kept'), hill: () => { const t = own.kept(); return t ? stands(t.y - off + H / 2, keeps[1])[0] : 0 }, order: () => order,
    /* all of them are there again: the page as it was, softly */
    again: async (t) => { if (order.length === rows.length && !off) return; boxes.forEach((b) => (b.style.opacity = 0)); await t.wait(.3); things = []; hand = null; order = rows.map((_, i) => i); off = v = 0; draw(); boxes.forEach((b) => (b.style.opacity = 1)); await t.wait(.3) } }
  draw(); if (still) { const t = thing(1); things.push(t); goes(t, T.GOES, 0); for (let i = 0; i < 400; i++) step(.004); draw() }
  p.dev.go23 = { own, things: () => things, step, draw }
  return play ? loop22(root, (t) => play(t, own), { first: 1, again: 1.6 }) : undefined
}

/* ================================================================== the pages: Notes, and the chats with Violet, as they are on the phone */
const NOTES23 = [['Water', 'Pump behind the school works again', 'Today'], ['Tape for Sunday', 'Side A, Grey room, Line out', '21 December'], ['Shopping', 'Milk, bread, two lemons', '20 December'], ['Ideas', 'A clock that shows the tide', '18 December'], ['Letter', 'Dear all, it was a long summer', '11 December'], ['Packing', 'Boots, rope, the small stove', '3 December'], ['Songs', 'Two for the road', '1 December'], ['Radio', 'News on 102.4 at seven', '28 November']]
const CHATS23 = [['A map without streets', '22 Dec'], ['What is a tide?', '22 Dec'], ['Sunslip, but slower', '21 Dec'], ['Darker at night', '21 Dec'], ['A tea timer', '21 Dec'], ['Why is my battery low?', '20 Dec'], ['Larger words in Notes', '20 Dec'], ['The wind tomorrow', '19 Dec']]
const notes23 = (o = {}) => (root) => list23(root, { rows: NOTES23, top: 180, head: 36, foot: 725, ...o,
  page: `<h1>Notes</h1><div class="se23t">${sg12('search', 20)}<span>Search notes</span></div>`, stands: `<div class="nw23">${sg12('plus', 20)}New note</div>` })
const chats23 = (o = {}) => (root) => list23(root, { rows: CHATS23, top: 140, head: 88, foot: 732, dark: true, ...o,
  page: '<h1>Chats</h1><p>Earlier</p>', stands: `<div class="dc23" style="left:12px">${sg12('left', 20)}</div><div class="dc23" style="left:304px">${sg12('new23', 20)}</div><div class="se23t at">${sg12('search', 20)}<span>Search</span></div>` })

/* what they show by themselves */
const push23 = async (t, l, i, by, s) => { const y = l.y(i); await t.drag(l.p, [[300, y], [300 - by, y + 2]], s) }
const plays820 = async (t, l) => { await push23(t, l, 1, 150, .85); await t.wait(2.1); const y = l.hill(); await t.drag(l.p, [[14, y], [214, y - 2]], .9, .12); await t.wait(1.4) }
const plays821 = async (t, l) => { await push23(t, l, 3, 120, .3); await t.wait(2.2); await t.tap(l.p, 14, l.hill()); await t.wait(1.6) }
const plays823 = async (t, l) => { for (const i of [2, 3, 1]) { await push23(t, l, i, 130, .3); await t.wait(i === 1 ? 2 : .42) } await t.tap(l.p, 14, l.hill()); await t.wait(1.8); await l.again(t) }
