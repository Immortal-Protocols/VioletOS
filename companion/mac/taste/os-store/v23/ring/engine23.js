// Violet's ring as the phone draws it, sum for sum (apps/lib/violet/src/faceplate: ring.rs, made.rs, made/outline.rs, made/small.rs): so what stands on the canvas is what one gets.
//
//   const r = ring23()                  her ring at rest: r.set('rest' | 'listen' | 'think' | 'speak' | 'make' | 'fetch' | 'load' | 'wait' | 'stop'), r.hard(0..1), r.fetched(0..1), r.push(loudness), r.step(s), r.draw(g, x, y, size, ink)
//   const m = made23('app' | 'phone')   what she makes, large: m.step(share, 'goes' | 'waits' | 'failed' | 'done', s), m.draw(g, x, y, size, ink), m.is: seconds since it is the thing itself (null: not yet)
//   small23(g, x, y, size, { what: 'app' | 'phone' | 'copy', share, t, over, last }, ink)       the small one, which is the outline itself
const TAU23 = Math.PI * 2, cl23 = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v)), mx23 = (a, b, k) => a + (b - a) * k, md23 = (v, m) => ((v % m) + m) % m
const sm23 = (a, b, x) => { const t = cl23((x - a) / (b - a)); return t * t * (3 - 2 * t) }
/* a spring by its response and damping, stepped by the closed form */
const sp23 = (value, target = value) => ({ value, target, velocity: 0 })
const go23 = (m, dt, response, damping, near) => {
  const w = TAU23 / response, d = m.value - m.target, a = w * damping, e = Math.exp(-a * dt); let x, v
  if (damping < 1) { const b = w * Math.sqrt(1 - damping * damping), c = (m.velocity + a * d) / b, s = Math.sin(b * dt), o = Math.cos(b * dt); x = d * o + c * s; v = (c * b - a * d) * o - (a * c + d * b) * s } else { const c = m.velocity + w * d; x = d + c * dt; v = c - w * x }
  m.value = m.target + x * e; m.velocity = v * e; if (Math.abs(m.value - m.target) < near && Math.abs(m.velocity) < near * 10) { m.value = m.target; m.velocity = 0 }
}

/* ---------------------------------------------------------------- the lines round things: each from the middle of its top, clockwise, 1 high */
const LINE23 = (() => {
  const CURVE = 2.639, stretch = (1 - Math.SQRT1_2) / (1 - .5 ** (1 / CURVE)), N = 720
  const table = (w, corner) => {
    const r = Math.min(corner * stretch, w / 2, .5), bend = Array.from({ length: 61 }, (_, i) => { const a = i / 60 * Math.PI / 2; return [w / 2 - r + r * Math.sin(a) ** (2 / CURVE), -.5 + r - r * Math.max(0, Math.cos(a)) ** (2 / CURVE)] })
    const on = (x, y) => bend.map((p) => [p[0] * x, p[1] * y]), back = (x, y) => on(x, y).reverse(), l = [[0, -.5], ...on(1, 1), ...back(1, -1), ...on(-1, -1), ...back(-1, 1), [0, -.5]]
    let long = 0; for (let i = 1; i < l.length; i++) long += Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1])
    const at = []; let left = 0, i = 0; while (at.length < N) { const a = l[i], b = l[Math.min(i + 1, l.length - 1)], d = Math.hypot(b[0] - a[0], b[1] - a[1]); if (left <= d && d > 0) { at.push([a[0] + (b[0] - a[0]) * left / d, a[1] + (b[1] - a[1]) * left / d]); left += long / N } else if (i + 2 < l.length) { left -= d; i++ } else at.push(l[0]) }
    return { w, corner, long, at: at.map((p, k) => { const a = at[(k + N - 2) % N], b = at[(k + 2) % N], dx = b[0] - a[0], dy = b[1] - a[1], n = Math.hypot(dx, dy) || 1; return [p[0], p[1], dy / n, -dx / n] }) }
  }
  return { tile: table(1, 23 / 166), sign: table(1, .25), phone: table(.472, .082), circle: { w: 1, corner: .5, long: Math.PI, at: null } }
})()
const on23 = (line, round) => { if (!line.at) { const a = round * TAU23, s = Math.sin(a), c = Math.cos(a); return [s / 2, -c / 2, s, -c] } const u = md23(round, 1) * 720, i = Math.floor(u) % 720, a = line.at[i], b = line.at[(i + 1) % 720], k = u % 1; return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k, a[3] + (b[3] - a[3]) * k] }

/* ---------------------------------------------------------------- her dust */
const grains23 = (() => { const kept = {}; return (points) => kept[points] ||= (() => {
  let s = (points * 7 + 3) >>> 0; const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let x = Math.imul(s ^ (s >>> 15), 1 | s); x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x; return ((x ^ (x >>> 14)) >>> 0) / 4294967296 }, out = []
  for (let i = 0; i < Math.floor(points * 3.4); i++) { const stray = rnd() < .2, o = stray ? (rnd() < .72 ? 1 : -.7) * (.07 + rnd() ** 2 * .3) : (rnd() + rnd() + rnd() - 1.5) * .085, a = rnd() * TAU23, z = .55 + rnd() ** 2 * 1.3, v0 = .35 + rnd() * .9, v = v0 * (rnd() < .85 ? 1 : -.5), ph = rnd() * TAU23, k = .35 + rnd() * .9; out.push({ a, o, s: z, v, ph, k, faint: stray ? .55 : 1, rate: .7 + .9 * Math.abs(ph % 1), extra: false }) }
  for (let i = 0; i < Math.floor(points * 2.4); i++) { const o = (rnd() + rnd() + rnd() - 1.5) * .06, ph = rnd() * TAU23, a = rnd() * TAU23, z = .4 + rnd() ** 2 * .9, v = .3 + rnd() * .8, k = .4 + rnd() * .9, rate = .7 + .9 * rnd(); out.push({ a, o, s: z, v, ph, k, faint: 1, rate, extra: true }) }
  return out })() })()
const own23 = (i, what) => { let z = Math.imul(i, 0x9e3779b9) ^ Math.imul(what, 0x85ebca6b) ^ 0x5bd1e995; z = Math.imul(z ^ (z >>> 15), 0x2c1b3c6d); z = Math.imul(z ^ (z >>> 12), 0x297a2d39); return ((z ^ (z >>> 15)) >>> 0) / 4294967296 }
const fallen23 = (i, size) => { const own = (n) => { let z = Math.imul(i ^ 0x5bd1e995, 0x9e3779b9) ^ Math.imul(n, 0x85ebca6b); z = Math.imul(z ^ (z >>> 15), 0x2c1b3c6d); return ((z ^ (z >>> 13)) >>> 0) / 4294967296 }, k = cl23(size / 130, .22, 1.15), a = own(1) * TAU23; return [Math.cos(a) * (.8 + 3.6 * own(2)) * k, (Math.sin(a) * 2.4 + 1.5 + 4.5 * own(3)) * k] }
const dot23 = (g, x, y, r) => { if (r < .55) { const h = r * .8862269; g.fillRect(x - h, y - h, 2 * h, 2 * h) } else { g.beginPath(); g.arc(x, y, r, 0, TAU23); g.fill() } }

const WAY23 = { rest: 0, key: 0, listen: 1, think: 2, load: 2, speak: 3, make: 4, fetch: 5, wait: 6, stop: 7 }, LIGHT23 = 2.6, TAIL23 = [3.2, .9]
const turns23 = (m, voice) => ({ think: 1.3, load: 1.3, make: 1.3, fetch: 1.3, rest: .25, key: .12, wait: .12, stop: 0 })[m] ?? .45 + voice * 1.2, pace23 = (m) => ({ wait: .6, stop: 0 })[m] ?? 1
const behind23 = (hard) => { const b = cl23(hard, 0, .5), c = Math.max(0, cl23(hard) - .5); return [0, TAU23 * (b + c / 3), TAU23 * c * 2 / 3] }
const lit23 = (head, a, tail) => { const b = md23(head - a, TAU23); return b < Math.PI ? Math.exp(-b * tail) : Math.exp(-((TAU23 - b) ** 2) * 14) }
const waiting23 = (t) => .5 - .5 * Math.cos(t / 2.8 * TAU23)

const ring23 = ({ points = 120, mode = 'rest', t = 7 } = {}) => {
  const G = grains23(points), main = G.filter((g) => !g.extra).length, HIST = 40, hist = new Float32Array(HIST); let head = 0, acc = 0, level = 0, eased = 0, spin, turns, lives, pace, asked = .5
  const ways = Array.from({ length: 8 }, () => sp23(0)), hard = sp23(.5), there = sp23(0), past = (u) => hist[(head + 2 * HIST - 1 - Math.round(cl23(u) * (HIST - 1))) % HIST]
  const goal = () => (mode === 'load' ? 0 : asked)
  const settle = (m, at) => { mode = m; t = at; level = eased = 0; hist.fill(0); ways.forEach((w, i) => { w.value = w.target = +(i === WAY23[m]); w.velocity = 0 }); turns = turns23(m, 0); spin = at * turns; pace = pace23(m); lives = at * pace; hard.value = hard.target = goal(); there.value = there.target }
  const tick = (dt) => {
    t += dt; eased += (level - eased) * (1 - Math.exp(-dt * (level > eased ? 14 : 4.5))); level *= Math.exp(-dt * 2.6); acc += dt; while (acc > 1 / 60) { hist[head] = eased; head = (head + 1) % HIST; acc -= 1 / 60 }
    hard.target = goal(); if (ways[2].value < .01) { hard.value = hard.target; hard.velocity = 0 } go23(there, dt, .9, 1, .0005); ways.forEach((w, i) => { w.target = +(i === WAY23[mode]); go23(w, dt, .48, 1, .001) })
    const to = (is, v) => (Math.abs(v - is) < .002 ? v : is + (v - is) * (1 - Math.exp(-dt * 5))); turns = to(turns, turns23(mode, eased)); pace = to(pace, pace23(mode)); spin += dt * turns; lives += dt * pace; go23(hard, dt, 1, 1, .002)
  }
  const each = (size, turned, put) => {
    const [rests, listens, thinks, speaks, makes, fetches, waits, fell] = ways.map((w) => cl23(w.value)), small = 1 - cl23((size - 34) / 42), P = Math.min(1, pace), breathe = 1 + P * (.028 * Math.sin(lives * .82) + .011 * Math.sin(lives * 1.93 + 1.3))
    const line = size * .33 * breathe * (1 + .2 * eased ** .7 * speaks), half = Math.max(.5, size / 2 - line - 1) / 2, fine = size <= 44 ? .8 : Math.min(1, .8 + .2 * (size - 44) / 46), px = Math.max(1, size / 170 * (2.1 - .65 * cl23((size - 48) / 42))) * fine * (1 + .2 * small)
    const heads = behind23(hard.value).map((b) => t * LIGHT23 - b), tail = mx23(TAIL23[0], TAIL23[1], cl23(hard.value)), comes = waiting23(t), voiced = listens + speaks > .001 && hist.some((h) => h > .0005), joins = listens + thinks + makes + fetches, share = there.value
    for (let i = 0; i < G.length; i++) {
      const d = G[i], few = small > 0 ? cl23((1 - small * .28 - (i % main) / main) * 12) : 1, is = few * (d.extra ? joins * .85 : 1); if (is < .01) continue
      const a = turned(i, d); if (a === null) continue; const s = Math.sin(a), c = Math.cos(a)
      let g = rests + fell, out = 0, large = .85 * (rests + fell), bright = .72 * rests + .26 * fell
      if (listens > .001) { const l = voiced ? past(Math.abs(Math.atan2(c, -s)) / Math.PI) : 0; g += listens * (.42 + 3 * l * d.k * (1 - cl23(Math.abs(d.o) - .08, 0, .2) * 3.2)); out += listens * .05 * l; large += listens * (.84 + .36 * l); bright += listens * (.78 + .22 * l) }
      if (thinks > .001) { const n = Math.max(lit23(heads[0], a, tail), lit23(heads[1], a, tail), lit23(heads[2], a, tail)); g += thinks * (1.15 - .7 * n); out += thinks * .016 * Math.sin(3 * a - t * 2.2); large += thinks * (.8 + .52 * n); bright += thinks * (.22 + .78 * n) }
      if (speaks > .001) { const l = voiced ? past(Math.min(1, Math.abs(d.o) * 1.3)) ** .7 : 0; g += speaks * (d.o > 0 ? 1 + 2.2 * l * d.k : 1 - .5 * l); large += speaks * (.85 + .3 * l); bright += speaks * (.72 + .28 * l) }
      if (makes > .001) { const n = lit23(heads[0], a, 2); g += makes * (.62 - .2 * n); large += makes * (.84 + .42 * n); bright += makes * (.42 + .58 * n) }
      if (fetches > .001) { const at = md23(a / TAU23 + .25, 1), L = share > .998 ? 1 : cl23((share - at) / .03 + .5) * Math.min(1, at / .02), n = lit23(heads[0], a, 2) * (1 - .8 * L); g += fetches * mx23(1 - .3 * n, .08, L); large += fetches * mx23(.82 + .4 * n, 1 + .2 * n, L); bright += fetches * mx23((.3 + .7 * n) * (d.extra ? .5 : 1), .95, L) }
      if (waits > .001) { const off = md23(a + Math.PI * 1.5, TAU23) - Math.PI, n = comes * Math.exp(-((off / .55) ** 2)); g += waits * (.85 - .35 * n); large += waits * (.85 + .35 * n); bright += waits * (.18 + .82 * n) }
      const own = P * (.02 * Math.sin(lives * 1.3 * d.rate + d.ph) + .008 * Math.sin(lives * .6 + d.ph * 2)); let off = line * (d.o * g + out + own); if (off > half) off = half + (off - half) / (1 + (off - half) / half)
      put(i, s, c, a, line + off, Math.min(px * 2.6, px * d.s * large * (1 + .06 * Math.sin(lives * 1.1 * d.rate + d.ph))), Math.min(1, bright * (.94 + .06 * Math.sin(lives * .9 * d.rate + d.ph * 3)) * (d.faint < 1 ? .7 : 1) * (1 - Math.min(.45, Math.abs(d.o) * 1.2))) * is)
    }
  }
  settle(mode, t)
  return {
    points, each, settle, get mode() { return mode }, get turned() { return [spin, md23(t * LIGHT23, TAU23)] }, set: (m) => { mode = m }, hard: (v) => { asked = cl23(v) }, fetched: (v) => { there.target = cl23(v) }, push: (v) => { const l = cl23(v); level = Math.max(level, l * l / (l + .1) * 1.1) },
    step: (dt) => { for (let left = Math.min(dt, 1); left > 0; left -= .05) tick(Math.min(left, .05)) },
    draw: (g, x, y, size, ink, seen = 1) => {
      const makes = ways[4].value, fell = ways[7].value, line = size * .33, w = 2 * line * .9, o = size <= 76 ? LINE23.sign : LINE23.tile; g.fillStyle = ink
      each(size, (i, d) => d.a + spin * d.v * .5, (i, s, c, a, r, large, light) => {
        light *= seen; if (light < .004) return; let px = c * r, py = s * r
        if (makes > .001) { const p = on23(o, a / TAU23 + .25), off = r - line; px += (p[0] * w + p[2] * off - px) * makes; py += (p[1] * w + p[3] * off - py) * makes }
        if (fell > .001) { const f = fallen23(i, size); px += f[0] * fell; py += f[1] * fell }
        g.globalAlpha = light; dot23(g, x + px, y + py, large / 2)
      }); g.globalAlpha = 1
    },
  }
}

/* ---------------------------------------------------------------- what she makes, large */
const RING23 = [33, 44], HIGH23 = { app: 58, phone: 64 }, NEVER23 = Infinity
const round23 = (u) => { u = cl23(u); return u * u * (10 + u * (-20 + u * (15 - 4 * u))) }, inwards23 = (u) => { u = cl23(u); return u * u * u * (20 + u * (-45 + u * (36 - 10 * u))) }, between23 = (a, b) => md23(b - a + Math.PI, TAU23) - Math.PI
const made23 = (what, { side = 190, from, share: begun = 0 } = {}) => {
  const ring = from || ring23(), G = grains23(ring.points), main = G.filter((g) => !g.extra), n = main.length, line = LINE23[what === 'app' ? 'tile' : 'phone'], high = HIGH23[what], T = 1 / 120
  const size = (k) => (.92 + .8 * own23(k, 6) ** 2) * Math.max(1, side / 132) ** .6 * 100 / side, first = what === 'phone' ? 18 : 0
  const seats = Array.from({ length: n }, (_, k) => {
    if (k < first) { const r = .03, down = .092 - r, at = (k + .5) / first * (2 * down + Math.PI * r), [x, y] = at < down ? [r, at] : at < down + Math.PI * r ? [r * Math.cos((at - down) / r), down + r * Math.sin((at - down) / r)] : [-r, 2 * down + Math.PI * r - at]; return { x: x * high, y: (y - .5) * high, ox: 0, oy: 0, size: size(k), round: 0 } }
    const j = k - first, round = (j + .5 + .5 * (own23(j, 5) - .5)) / (n - first), p = on23(line, round), off = (own23(j, 1) + own23(j, 2) + own23(j, 3) - 1.5) * 3; return { x: p[0] * high, y: p[1] * high, ox: p[2] * off, oy: p[3] * off, size: size(j), round }
  })
  const spin = ring.turned[0], D = main.map((g) => ({ a: g.a + spin * g.v * .5, had: [33, 1, 1], turn: 0, to: 0, left: NEVER23, takes: 1, seat: 0, short: null, sits: NEVER23, ox: 0, oy: 0, vx: 0, vy: 0 })), taken = new Uint8Array(n)
  let R = D.map((_, i) => i), gone = 0, lastAt = -1, light = from ? ring.turned[1] : -1.2, lapped = false, stands = 'goes', since = 0, t = 0, rest = 0, lives = 0, pace = 1, flies = 0, haste = 1, busy = false, whole = 0, comes = !from, share = 0; const far = sp23(0); far.velocity = .16; ring.set('rest')
  const empty = () => gone / n, even = () => sm23(.15, .7, empty()), radius = () => mx23(RING23[0], RING23[1], sm23(0, 1, empty())), zoom = () => radius() / RING23[1], waits = () => (stands === 'failed' ? 0 : cl23((1 - pace) / .6))
  const passed = (r) => (whole <= 0 || stands !== 'done' ? 0 : sm23(0, .16, (whole + rest) / .72 * 1.1 - r))
  const place = (k, z) => { const s = seats[k], l = mx23(1.25, .55, sm23(.1, .95, empty())) * mx23(.7, 1, Math.min(1, pace)) * (1 - .9 * passed(s.round)); return [(s.x + s.ox * l) * z, (s.y + s.oy * l) * z] }
  const way = (d, at, z) => { const u = cl23((at - d.left) / d.takes), [x, y] = place(d.seat, z); if (u >= 1) return [x, y, 1]; const v = d.short ? u / .8 : u, down = d.short ? sm23(.52, 1, u) : 0, sx = d.short ? d.short[0] : 0, sy = d.short ? d.short[1] : 0, tx = x + sx, ty = y + sy, w = Math.min(1, u * 2), r = mx23(d.had[0], Math.hypot(tx, ty), inwards23(v)) + 24 * w * w * (1 - w) * (1 - w), a = d.a + (d.turn + between23(d.to, Math.atan2(ty, tx))) * round23(v); return [Math.cos(a) * r - sx * down, Math.sin(a) * r - sy * down, u] }
  const lights = () => (stands === 'done' ? haste * TAU23 / .6 : pace * TAU23 / 2.6)
  const around = (S) => { const now = t + rest, e = empty(), w = waits(), f = stands === 'failed' ? now - since : 0; return { line: S * radius() / 100 * (comes ? mx23(.93, 1, round23(now / .8)) : 1), wide: radius() / 33, close: mx23(1, .4, e) * mx23(1, .65, w), heavy: mx23(1, 1.2, e), quiet: mx23(1, .92, e) * mx23(1, .3, w), light: light + rest * lights(), lamp: (1 - w) * (1 - sm23(0, .32, f)) * sm23(0, .6, now) * mx23(1, .7, e), waits: w * waiting23(now) * mx23(1.3, .8, e) } }
  const mark = (h, a, s, c, r0, z, q) => { const r = h.line + (r0 * h.wide - h.line) * h.close, b = md23(h.light - a, TAU23), l = h.lamp * Math.min(1, b / .12) * sm23(1.9, 0, b) + h.waits * sm23(.9, 0, Math.abs(between23(-Math.PI / 2, a))); return [c * r, s * r, z * h.heavy * (1 + .4 * l), Math.min(1, q * h.quiet + .42 * l)] }
  const sort = () => { D.forEach((d) => { d.a = md23(d.a, TAU23) }); R.sort((a, b) => D[a].a - D[b].a) }
  const closes = (by, most, dt) => { const m = R.length; if (m < 2) return; const e = even(); let before = D[R[m - 1]].a - TAU23; const f = D[R[0]].a; for (let k = 0; k < m; k++) { const d = D[R[k]], is = d.a, after = k + 1 < m ? D[R[k + 1]].a : f + TAU23; d.a += dt * .125 * mx23(.35 + .9 * own23(R[k], 11), .8, e) + cl23(by * ((before + after) / 2 - is), -most, most); before = is } sort() }
  const leaves = (i) => { const h = around(side), d = D[i]; let had = null; ring.each(side, (j) => (j === i ? d.a : null), (_, s, c, a, r, z, q) => { had = mark(h, d.a, s, c, r, z, q) }); const [x, y] = place(d.seat, zoom()); if (had) d.had = [Math.hypot(had[0], had[1]) * 100 / side, had[2], had[3]]; d.to = Math.atan2(y, x); d.turn += between23(d.a + d.turn, d.to) }
  const letsGo = (k, due) => {
    const i = R[k], m = R.length, at = (q) => D[R[q % m]].a; if (m > 3 && md23(at(k + 1) - at(k + m - 1), TAU23) / 2 > TAU23 / m * (1.5 + .03 * due)) return false
    const d = D[i], z = zoom(); let best = [NEVER23, 0, 0], c = 0; for (let s = 0; s < n && c < 8; s++) { if (taken[s]) continue; const [x, y] = place(s, z), turn = md23(Math.atan2(y, x) - d.a, TAU23), off = Math.abs(turn - mx23(1.4, 2.4, own23(i, 21))) / 1.4 + .03 * c++; if (off < best[0]) best = [off, s, turn] }
    if (best[0] > 1 + due * .03) return false; taken[best[1]] = 1; d.seat = best[1]; d.turn = best[2]; d.takes = 1.2 + .3 * own23(i, 22) + .24 * d.turn; d.short = null
    if (own23(i, 23) < .34) { const s = seats[d.seat], a = Math.atan2(s.y, s.x) + mx23(-.9, .2, own23(i, 24)), f = mx23(4, 7.5, own23(i, 25)); d.short = [Math.cos(a) * f, Math.sin(a) * f]; d.takes *= 1.18 }
    d.left = flies; leaves(i); R.splice(k, 1); gone++; lastAt = t; return true
  }
  const givesAll = () => { lapped = true; const z = zoom(), free = []; for (let s = 0; s < n; s++) if (!taken[s]) free.push(s); if (!free.length) return; const [x, y] = place(free[0], z), to = Math.atan2(y, x) - .5, left = R.slice().sort((a, b) => md23(to - D[a].a, TAU23) - md23(to - D[b].a, TAU23)); left.forEach((i, k) => { const s = free[k], d = D[i]; if (s === undefined) return; taken[s] = 1; const [px, py] = place(s, z), w = md23(to - d.a, TAU23); d.seat = s; d.turn = w + md23(between23(to, Math.atan2(py, px)), TAU23); d.left = flies + .6 * md23(d.a - light, TAU23) / TAU23; d.takes = 1 + .26 * d.turn + .1 * own23(i, 22); d.short = null }) }
  const gives = () => {
    if (stands === 'done') { if (!lapped) givesAll(); const now = R.filter((i) => D[i].left <= flies); now.forEach(leaves); R = R.filter((i) => D[i].left > flies); gone = n - R.length; light = md23(light + T * lights(), TAU23); return }
    const want = Math.round(cl23(far.value) * n), due = stands === 'goes' ? Math.max(0, want - gone) : 0, goes = T * lights() * (1 + 1.2 * due / Math.max(1, R.length)), was = light; light = md23(was + goes, TAU23); if (!due) return
    const apart = cl23(.9 / due, .004, .12), wide = goes + TAU23 * .6 * Math.max(0, due / n - .02); let k = 0; while (k < R.length && gone < want && t - lastAt >= apart) { const touched = md23(was + goes - D[R[k]].a, TAU23) <= wide; if (!(touched && letsGo(k, due))) k++ }
  }
  const arrives = () => {
    const z = zoom(); busy = false
    D.forEach((d, i) => { if (d.left <= flies && flies < d.left + d.takes) busy = true; if (d.sits !== NEVER23 || flies < d.left + d.takes * .8) return; const at = place(d.seat, z), b = way(d, flies - .05, z); d.sits = t; d.vx = (at[0] - b[0]) * 9; d.vy = (at[1] - b[1]) * 9; D.forEach((e, j) => { if (j === i || e.sits === NEVER23) return; const p = place(e.seat, z), dx = p[0] - at[0], dy = p[1] - at[1], f = Math.hypot(dx, dy); if (f < 7) { const q = (1 - f / 7) ** 2 * 14 / Math.max(f, .6); e.vx += dx * q; e.vy += dy * q } }) })
    const W = TAU23 / .5; D.forEach((d) => { if (!d.ox && !d.oy && !d.vx && !d.vy) return; d.vx += T * (-W * W * d.ox - .84 * W * d.vx); d.ox = cl23(d.ox + T * d.vx, -1.4, 1.4); d.vy += T * (-W * W * d.oy - .84 * W * d.vy); d.oy = cl23(d.oy + T * d.vy, -1.4, 1.4); if (Math.abs(d.ox) < .003 && Math.abs(d.oy) < .003 && Math.abs(d.vx) < .03 && Math.abs(d.vy) < .03) d.ox = d.oy = d.vx = d.vy = 0; busy = true })
  }
  const tick = () => {
    t += T; const [p, h] = { goes: [1, 1], waits: [.4, 1], done: [1, 1.75], failed: [0, 0] }[stands]; pace += (p - pace) * (1 - Math.exp(-T * 3.2)); haste += (h - haste) * (1 - Math.exp(-T * 9)); lives += T * pace; flies += T * haste; ring.step(T * pace)
    if (stands === 'failed') return; if (stands === 'done') { far.value = far.target = 1; far.velocity = 0 } else if (!(comes && t < .45) && stands !== 'waits') { far.target = Math.max(cl23(share), far.target, far.value); go23(far, T, 2.6, 1, 1e-4) }
    closes(lapped ? 0 : T * pace * mx23(.25, 2.45, even()), T * pace * .3, T * pace); gives(); arrives(); whole = far.value >= 1 && D.every((d) => d.sits !== NEVER23) ? whole + T : 0
  }
  const stand = (s) => { far.value = far.target = s; far.velocity = 0; comes = false; const k = Math.round(s * n); for (let q = 0; q < k; q++) { const i = R.splice(Math.floor(((q * .618034) % 1) * R.length), 1)[0]; taken[q] = 1; Object.assign(D[i], { seat: q, left: -99, sits: -99 }) } gone = k; for (let i = 0; i < 40; i++) closes(.5, Math.PI, 0); lapped = k === n; whole = lapped ? 99 : 0 }
  sort(); if (begun) stand(begun)
  return {
    what, get far() { return cl23(far.value) }, /** so much of it has settled */ get sits() { let k = 0; for (const d of D) k += d.sits !== NEVER23; return k / n }, get whole() { return whole }, get is() { const q = whole + rest - .66; return stands === 'done' && lapped && q >= 0 ? q : null },
    /** how wide and how high what it becomes is in a picture so large */
    stands: (S) => [high * line.w * S / 100, high * S / 100], corner: (S) => high * line.corner * S / 100,
    step: (s, how, dt) => { if (how !== stands) { stands = how; since = t } share = s; rest += Math.min(dt, .1); while (rest >= T) { rest -= T; tick() } },
    draw: (g, x, y, S, ink, seen = 1) => {
      const k = S / 100, z = zoom(), now = t + rest, F = flies + rest * haste, L = lives + rest * pace, falls = stands === 'failed' ? round23(Math.min(1, (now - since) / 1.3)) : 0, is = stands === 'done' && lapped ? cl23((whole + rest - .66) / .34) : 0
      seen *= (comes ? sm23(0, .45, now) : 1) * (stands === 'failed' ? mx23(1, .35, sm23(0, .75, now - since)) : 1) * (1 - is * is * (3 - 2 * is)); if (seen < .004) return; g.fillStyle = ink; g.strokeStyle = ink; g.lineCap = 'round'
      const h = around(S), sp = ring.turned[0], fall = (i) => { if (!falls) return [0, 0]; const f = fallen23(i, S); return [f[0] * falls, f[1] * falls] }
      ring.each(S, (i, d) => (i < n ? (D[i].left > flies ? D[i].a : null) : d.extra ? d.a + sp * d.v * .5 : null), (i, s, c, a, r, q, l) => { const m = i < n ? mark(h, a, s, c, r, q, l) : [c * r, s * r, q, l], f = fall(i); g.globalAlpha = m[3] * seen; dot23(g, x + m[0] + f[0], y + m[1] + f[1], m[2] / 2) })
      const w = waits(), calm = mx23(1, .55, w), lap = stands === 'done' && whole > 0 ? (whole + rest) / .72 * 1.1 : NEVER23
      D.forEach((d, i) => {
        if (d.left > flies) return; const [px, py, u] = way(d, F, z), s = seats[d.seat], b = md23(L / 3.8 - s.round, 1), lit = .82 + .18 * Math.min(1, b / .04) * sm23(.42, 0, b); let q = lap - s.round; q = q > 0 && q < 1 ? Math.min(1, q / .05) * sm23(.36, 0, q) : 0
        const e = md23(s.round + .5, 1) - .5, top = w * waiting23(now) * sm23(.16, 0, Math.abs(e)), ph = own23(i, 31) * TAU23, beat = (.7 + .6 * own23(i, 32)) * L, stirs = .4 * sm23(.5, 1, u) * (1 - passed(s.round)), fresh = d.sits === NEVER23 ? 0 : Math.exp(-(now - d.sits) / .35), f = fall(i)
        const X = x + (px + d.ox) * k + stirs * Math.sin(1.1 * beat + ph) + f[0], Y = y + (py + d.oy) * k + stirs * Math.cos(.8 * beat + 2 * ph) + f[1], z2 = mx23(d.had[1], s.size * k, sm23(0, .6, u)) * (1 + .45 * sm23(0, .2, u) * sm23(.75, .4, u) + .3 * fresh + .5 * q + .3 * top)
        let l = Math.min(1, Math.max(Math.max(mx23(mx23(d.had[2], .95, sm23(0, .15, u)), lit, sm23(.55, 1, u)), .98 * fresh) * calm + .45 * top, q)) * seen
        if (u < .8 && !falls) { const [bx, by] = way(d, Math.max(d.left, F - .013 * haste), z), dx = (bx - px) * k, dy = (by - py) * k, long = Math.hypot(dx, dy); if (long > z2 / 4) { g.globalAlpha = l * Math.sqrt(z2 / 2 / (z2 / 2 + long * .45)) * .8; g.lineWidth = z2; g.beginPath(); g.moveTo(X, Y); g.lineTo(X + dx, Y + dy); g.stroke(); return } }
        g.globalAlpha = l; dot23(g, X, Y, z2 / 2)
      }); g.globalAlpha = 1
    },
  }
}

/* ---------------------------------------------------------------- the small one */
const small23 = (g, x, y, side, { what = 'app', share = 0, t = 0, over = 1, last = share >= 1 ? 9 : -1, waits = 0, fell = 0, seen = 1 }, ink) => {
  const N = 150, large = sm23(20, 46, side), circle = side * .36, line = LINE23[{ app: 'sign', phone: 'phone', copy: 'circle' }[what]], high = side * .72 * { app: .9, phone: 1.16, copy: 1 }[what], wide = mx23(1.7, 2.6, large), few = mx23(.42, .75, large), end = wide / 2 / (high * line.long) * sm23(1, .97, share), light = t / 2.6, top0 = waits * waiting23(t)
  const where = (at) => { const p = on23(line, at), a = at * TAU23, s = Math.sin(a), c = Math.cos(a); return [mx23(s * circle, p[0] * high, over), mx23(-c * circle, p[1] * high, over), mx23(s, p[2], over), mx23(-c, p[3], over)] }
  g.fillStyle = ink; g.strokeStyle = ink; g.lineCap = 'round'; g.lineJoin = 'round'
  /* what is dust still */
  for (let i = 0; i < N; i++) {
    const at = (i + .8 * (own23(i, 61) - .5)) / N, full = sm23(-.004, .004, share - end - at) * sm23(-.004, .004, at - end + (end > 0 ? 0 : 1)); if (full > .5 || (i * .618034) % 1 >= few) continue
    const b = md23(light - at, 1), lit = Math.min(1, b / .02) * sm23(.32, 0, b) * (1 - waits), top = top0 * sm23(.15, 0, .5 - Math.abs(at - .5)), beside = ((own23(i, 62) + own23(i, 63) + own23(i, 64) - 1.5) * mx23(.1, .13, large) + .02 * Math.sin(t * 1.3 + own23(i, 65) * TAU23)) * circle * (1 - .4 * waits), p = where(at), f = fell ? fallen23(i, side) : [0, 0]
    g.globalAlpha = Math.min(1, mx23(.42 + .5 * lit, .2, waits) + .7 * top) * seen; dot23(g, x + p[0] + p[2] * beside + f[0] * fell, y + p[1] + p[3] * beside + f[1] * fell, (.75 + .95 * own23(i, 66) ** 2) * mx23(1, 1.25, large) * (1 + .3 * lit + .3 * top) / 2)
  }
  /* what is a line */
  if (share > 2 * end || share >= 1) { const a = share >= 1 ? 0 : end, b = share >= 1 ? 1 : share - end, m = Math.max(4, Math.ceil(140 * (b - a))), run = (from, to, w, alpha) => { const q = Math.max(2, Math.ceil(m * (to - from) / (b - a))); g.globalAlpha = alpha * seen; g.lineWidth = w; g.beginPath(); for (let i = 0; i <= q; i++) { const p = where(mx23(from, to, i / q)); i ? g.lineTo(x + p[0], y + p[1]) : g.moveTo(x + p[0], y + p[1]) } if (from <= 0 && to >= 1) g.closePath(); g.stroke() }
    run(a, b, wide, (last > 1 ? 1 : .84) * mx23(1, .55, waits)); if (last > 0 && last < 1.35) { const h = Math.min(1, last), tail = Math.max(0, last - .3); if (last <= 1) run(0, h, wide, 1); if (h > tail) run(tail, h, wide * 1.24, 1) } if (top0 > .02) run(0, Math.min(b, .1), wide, .45 * top0) }
  g.globalAlpha = 1
}
