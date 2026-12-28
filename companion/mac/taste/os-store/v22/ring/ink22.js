// Version 22, a third way (616, 617, 618): a drop of ink that writes.
//
//   const i = ink22({ …INKSIZE22[28] })      i.set('think')   i.push(loudness)   i.load(.4)   i.step(dt)   i.draw(g, x, y, size, colour)   i.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, and hand (in a key)
//
// WHAT IT IS. Its movement is the scribble's: one pen that never leaves the glass, with a tail that follows (scribble22.js). Its body is the liquid's: discs in a field, one outline, a skin drawn tight
// (field22.js). And there is always the same amount of it. So a long line is thin and a short one full; where the pen rests it runs together to a drop; where it crosses itself it flows into one.
// It has the wit of the one and the weight of the other, and it is what she does: she writes, with the black that everything here is changed with.
//
// HOW THICK IT IS. mean = ink / (2 × length), never more than MOST; what does not go into the line stays at the pen as a drop. Along the line: 1.55 times that at the pen, half where it ends; a ring that is
// closed has no end, only a ridge where the pen is, that goes round with it. A voice presses the pen (listen), her words push the ring from inside (speak).
//
// All lengths on a ring of 100.
'use strict'
const INK22 = {
  R: 45, INK: 1690, //                            the ring's middle line; how much ink there is (square points)
  MOST: 6.6, LEAST: .9, //                        half as thick is a line at most, and at least
  HEAD: [1.55, 26], TAIL: [.5, 70], //            so many times as thick at the pen, over that length; so much thinner where it ends, over that length
  RIDGE: [.46, 34], //                            the closed ring: so much thicker where the pen is, and how far to both sides
  PRESS: 3.4, //                                  the loudest voice makes the line that much thicker
  LOBES: { OUT: 2.6, HIGH: [3.4, 3, 1.8], K: [[.34, .42], [.30, .42], [.26, .42]] }, // speaking, as in liquid22.js
  LINE: { done: 6.6, sign: 3.1 }, DROP: { done: 12 }, // what it draws has to be read: so thick is a line there at most (sign: on a tile), and so large the drop at the pen
  TURNS: 1.9, HANG: 7.4, EAR: true, //            thinking: so many times round until it is one drop (and up to a quarter more); how large the drop is that hangs at its foot; an ear first
  FINE: 1, SKIN: [1.9, 10], //                    the field and the skin (field22.js)
  STILL: { idle: 1, listen: 2.6, think: .8, speak: 1.3, build: 3.6, load: 2.5, done: .8, fail: 1.5, ask: 3.2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same for its smaller places: more of it, so it is thicker, and less of everything else */
const INKSIZE22 = {
  20: { R: 41.5, INK: 3300, MOST: 11, LEAST: 3.2, FINE: 1.9, SKIN: [2.8, 6], TURNS: 1.2, LINE: { done: 6.2 }, DROP: { done: 8 }, HANG: 11.1, EAR: false },
  24: { R: 42.5, INK: 3000, MOST: 10, LEAST: 2.8, FINE: 1.7, SKIN: [2.6, 7], TURNS: 1.35, LINE: { done: 5.8 }, DROP: { done: 7.8 }, HANG: 10.5, EAR: false },
  28: { R: 43, INK: 2750, MOST: 9, LEAST: 2.4, FINE: 1.5, SKIN: [2.4, 8], TURNS: 1.5, LINE: { done: 5.5 }, DROP: { done: 7.8 }, HANG: 10, EAR: false },
  48: { R: 44, INK: 2200, MOST: 7.6, LEAST: 1.5, FINE: 1.2, SKIN: [2.1, 9], TURNS: 1.75, LINE: { sign: 3.1, done: 5.4 }, DROP: { done: 8.4 }, HANG: 8.9, EAR: false },
}
/** The boat it writes, in one go from the top of its mast: down, along the sail's foot, up its edge, down the mast again, and the hull (scribble22.js has the same boat, begun at the deck) */
const BOAT22 = [[[-1.2, -32], [-1.4, -14], [-1.6, 1.5]], [[-1.6, 1.5], [8, 1.9], [18, 1]], [[18, 1], [10, -15], [-1.2, -32]], ...DRAWN22.boat.slice(2)]
const ink22 = (o = {}) => {
  const C = { ...INK22, ...o }, R = C.R, ONE = 1.03 * TAU22 * R // one round, and its end lies on its beginning
  let mode = 'idle', at = 0, gone = 1 / 60, was = 0, said = 0, written = 0, seed = 3; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const sign = { from: -1, till: 0 } // on a tile: from where to where on its way it writes the sign
  let air = 0, drop = 0, more = 1, closed = 1, most = C.MOST, whole = false, lines = null // the drop at the pen; how much more ink the line gets because some of it lies on itself; how much it is a closed ring; half as thick as it may be; all of it is one drop

  /* ---------------------------------------------------------------- what it writes in each state, where that is not what the scribble does */
  const own = (p) => {
    const as = (a) => turn22(a - p.angle(.75)) / TAU22 // so much of a round until it is at that angle
    /** it rolls itself up until all of it is one drop */
    const rolls = () => {
      const a = p.angle(), q = p.last(), far = Math.hypot(q.x, q.y), N = C.TURNS + .25 * rnd(), n = Math.ceil(N * 24), out = []
      for (let i = 1; i <= n; i++) { const b = a + i / n * N * TAU22, r = far * (1 - (i / n) ** 1.15); out.push([r * Math.sin(b), -r * Math.cos(b)]) }
      p.want(ONE); p.go(out, 175, p.SIGN); p.want(3)
    }
    return {
      draws: {
        idle() { p.tidy(); p.want(ONE); p.rounds(.5, p.stage ? 15 : 24) },
        hand() { p.tidy(); p.want(ONE); p.rounds(.5, 31) },
        /* an ear for a second. Then it presses with your voice: what was loud stays behind the pen as a swelling, and evens out */
        listen() {
          if (!p.stage && C.EAR) { p.want(222); p.reach(DRAWN22.ear[0], [.8, -.6], 280); p.draws(DRAWN22.ear, 200, p.SIGN, { rest: .4 }) }
          else if (!p.stage) { p.tidy(); p.want(ONE); p.rounds(.5, 70) }
          else { p.want(ONE); p.rounds(p.stage === 1 ? 1.1 : .5, p.stage === 1 ? 190 : 62) }
        },
        /* all of it is one drop; it holds its breath, and writes itself out again */
        think() {
          p.tidy(); rolls(); p.stay(.62 + .2 * rnd(), p.SIGN); p.want(ONE); p.rounds(1.12, 150, { rest: .02 }); p.rounds(.2 + .3 * rnd(), 45)
        },
        speak() { p.tidy(); p.want(ONE); p.rounds(.4, 18) },
        /* the ring stays, and the pen goes on from it into the middle and writes what it makes, in one go: a boat, and the water from rim to rim. So the ring gets thinner by as much. Then the ring is written anew, and what
           was made goes into it. (Nothing is crossed out: that is a felt pen's joke. Ink runs together there, and a blot with holes in it looks at one) */
        build() {
          if (p.made) {
            /* on a tile: the drop writes the sign that will stand there. From the end of one stroke it falls onto the next one, which it writes from there; it gets smaller by what it writes, and at the end there is nothing left of it */
            if (p.stage) return p.stay(.1, p.SIGN)
            p.tidy(); p.want(ONE); p.rounds(2.2, 95); rolls(); p.stay(.4, p.SIGN)
            p.made.map(strokes22).forEach((l, i) => {
              const q = p.last(), far = ([x, y]) => Math.hypot(x - q.x, y - q.y)
              if (!i) { p.reach(l[0], to22(l[0], l[3]), 120, p.SIGN, .5); const from = p.last().s; p.want(999); p.here(() => { p.keep = p.head; sign.from = from }) }
              else { if (far(l[l.length - 1]) < far(l[0])) l.reverse(); const [x, y] = l[0], n = Math.ceil(far(l[0]) / 1.7); p.go(Array.from({ length: n }, (_, k) => [mix(q.x, x, (k + 1) / n), mix(q.y, y, (k + 1) / n)]), 90, p.UP) }
              p.go(l.slice(1), 62, p.SIGN)
            })
            sign.till = p.last().s; return
          }
          p.tidy(); p.want(ONE); const a = as(-.42); p.rounds(a + (a < .25 || p.head - p.tail < .95 * ONE ? 1 : 0), 170); p.here(() => (p.keep = p.head - ONE)); p.want(780) // (there has to be a whole ring first)
          p.reach(BOAT22[0][0], [0, 1], 150, p.SIGN, .62); for (const l of BOAT22) p.draws(l, 135, p.SIGN)
          p.reach([-36, 27], [.8, .5], 210, p.SIGN, .9); p.draws([[-36, 27], [-22, 28], [-9, 25.4], [4, 27.6], [17, 25.4], [36.5, 26.4]], 230, p.SIGN, { rest: 2.1 })
          p.rounds(1.1, 150, { ahead: 0 }); p.want(ONE, -1, 1); p.rounds(.6, 40)
        },
        /* as far as it is, so far the ring is written: it begins at the top, with all of the ink in the pen */
        load() {
          if (!p.stage) { const a = as(0); p.rounds(a + (a < .12 ? 1 : 0), 250); p.want(3); p.stay(.34); p.here(() => (p.keep = p.head - 2)); written = 0; return }
          const by = Math.min(1.02, p.share * 1.02) - written; if (by > .006) { p.rounds(by, 60 + 200 * by); written += by } else p.stay(.05)
        },
        /* a blot: all of it runs together at the foot and lies there; then the pen takes it up again and writes the ring anew */
        fail() {
          if (p.stage) { p.want(ONE); return p.rounds(.5, 20) }
          p.tidy(); const a = as(Math.PI); p.rounds(a + (a < .2 ? 1 : 0), 230); p.want(2); p.stay(1.75); p.want(ONE); p.rounds(.16, 30); p.stay(.12); p.rounds(.95, 125)
        },
        ask() { if (!p.stage) { p.tidy(); p.want(ONE); const a = as(Math.PI); p.rounds(a + (a < .3 ? 1 : 0), 120) } p.stay(.1) },
      },
      moves: { speak() {}, ask() {}, fail() {} },
    }
  }
  const pen = scribble22({ ROUNDS: 1.03, LOOSE: C.EAR ? .5 : 0, BOIL: [.001, 0, 6], THIN: 0, SHAKE: [0, 0, 0], R, EAR: C.EAR, own, ...o.pen })

  /* ---------------------------------------------------------------- what moves by itself: how flat the blot lies, how long the drop at its foot is, her words */
  const P = { flat: sp22(0, [.36, .5]), drip: sp22(0, [.3, 1]), push: sp22(0, [.26, .6]) }, LOBE = [2, 3, 4].map((n, i) => ({ n, a: .4 * n, k: .6, high: C.LOBES.HIGH[i], x: sp22(0, C.LOBES.K[i]), y: sp22(0, C.LOBES.K[i]) }))
  const set = (m) => { if (m === mode) return; mode = m; at = said = 0; sign.from = -1; pen.set(m) }
  const step = (dt) => {
    dt = Math.min(.05, dt); if (!dt) return
    gone = dt; at += dt; pen.step(dt); const loud = pen.loud, speaks = mode === 'speak'
    if (speaks) { said += dt; if (loud - was > .02 && said > .15) { said = 0; for (const q of LOBE) { q.a += (.5 + rnd()) * 2 / q.n; q.k = [.55, .5, .3][q.n - 2] + .5 * rnd() } } } was = loud
    P.push.to = speaks ? loud : 0; for (const q of LOBE) { q.x.to = speaks ? loud * q.k * Math.cos(q.n * q.a) : 0; q.y.to = speaks ? loud * q.k * Math.sin(q.n * q.a) : 0; run22(q.x, dt); run22(q.y, dt) }
    P.flat.to = mode === 'fail' && pen.head - pen.tail < 24 && drop > 12 ? 1 : 0
    /* what hangs gets longer (2.5 s), trembles, does not fall, and is taken up again */
    if (mode === 'ask' && at > 1) { const u = (at - 1) / 3.4 % 1; P.drip.k = u < .8 ? [.3, 1] : [.42, .5]; P.drip.to = u < .8 ? .22 + .78 * smooth19(0, .72, u) + (u > .62 ? .03 * Math.sin(at * 46) : 0) : .22 } else P.drip.to = 0
    for (const k in P) run22(P[k], dt)
    lines = null
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW */
  const shape = () => {
    const F = FIELD22, parts = pen.line().filter((p) => p.length > 1), end = parts.length - 1, { push, flat, drip } = P, writes = sign.from >= 0, left = writes ? 1 - clamp((pen.head - sign.from) / (sign.till - sign.from), 0, 1) : 1; let all = 0 // left: how much of it is not written yet
    /* her voice pushes it from inside, wherever it is a ring; and how far along each point is */
    const gives = push.v > .003 || LOBE.some((q) => Math.abs(q.x.v) + Math.abs(q.y.v) > .003)
    for (const p of parts) p.forEach((q, i) => {
      if (gives && q.kind === 'ring') { q.out = 0; for (const l of LOBE) q.out += l.high * (l.x.v * Math.cos(l.n * q.a) + l.y.v * Math.sin(l.n * q.a)); const by = q.out + push.v * C.LOBES.OUT; q.x += Math.sin(q.a) * by; q.y -= Math.cos(q.a) * by }
      q.s = i ? p[i - 1].s + Math.hypot(q.x - p[i - 1].x, q.y - p[i - 1].y) : 0; if (i === p.length - 1) all = q.s
    })
    const ring = !end && parts[0][0].kind === 'ring' ? smooth19(.93, 1, all / (TAU22 * R)) : 0; closed += (ring - closed) * part22(ring > closed ? 9 : 30, gone); most += (Math.min(C.MOST, C.LINE[writes ? 'sign' : mode] || 99) - most) * part22(writes ? 14 : 6, gone); air += ((pen.now.kind === 'up' ? 1 : 0) - air) * part22(24, gone)
    /* how thick it is along the way (1: as thick as it is on the whole) */
    const over = all - TAU22 * R, [H, HL] = C.HEAD, [E, EL] = C.TAIL, ridge = (d) => 1 + C.RIDGE[0] * Math.exp(-((d / C.RIDGE[1]) ** 2)); let sum = 0
    parts.forEach((p, k) => p.forEach((q, i) => {
      const a = 1 - Math.min(1, q.s / EL), b = Math.max(0, 1 - (all - q.s) / HL), open = (1 - E * a * a) * (1 + (k === end ? (H - 1) * bend22(b) * (1 - air) * Math.min(1, left * 4) : 0))
      q.r = (closed > .001 ? mix(open, ridge(Math.min(all - q.s, Math.max(0, q.s - over))), closed) : open) * (1 + C.PRESS * q.z) * Math.exp(.1 * (q.out || 0)); if (i) sum += q.r * (q.s - p[i - 1].s)
    }))
    const ink = C.INK * more, mean = clamp(ink / 2 / Math.max(10, sum), C.LEAST, most), pool = Math.min(writes ? Math.max(mean, Math.sqrt(C.INK * left / Math.PI)) : C.DROP[mode] || 99, Math.sqrt(Math.max(0, ink - 2 * mean * sum) / Math.PI)), one = all < 14; drop += (pool - drop) * part22(one ? 22 : 11, gone)

    F.open(-76, -74, 76, 86, C.FINE)
    for (const p of parts) for (let i = 1; i < p.length; i++) F.cone(p[i - 1].x, p[i - 1].y, mean * p[i - 1].r, p[i].x, p[i].y, mean * p[i].r)
    const q = pen.now.kind === 'up' ? pen.now : parts[end]?.[parts[end].length - 1]
    /* the drop at the pen; when it is a blot it lies there as a drop lies on a table, flat below and one long bend above */
    if (q && drop > mean * 1.05) {
      const f = clamp(flat.v, 0, 1.2), floor = R + mean * .6 + 2
      if (f < .02) F.join((x, y) => Math.hypot(x - q.x, y - q.y) - drop, q.x - drop, q.y - drop, q.x + drop, q.y + drop, 7)
      else {
        const w = drop * 1.5 * f, r0 = Math.sqrt(drop * drop / (1 + 1.13 * w / drop)), D = []
        for (let i = -5; i <= 5; i++) { const v = i / 5, r = r0 * mix(1, .45 + .65 * Math.sqrt(1 - .7 * v * v), f); D.push([q.x * (1 - f) + w * v, mix(q.y, floor - r, Math.min(1, f)), r]) }
        for (let i = 1; i < D.length; i++) F.cone(...D[i - 1], ...D[i])
      }
    }
    /* what hangs at its foot */
    if (drip.v > .002 && q) {
      const there = Math.min(1, drip.v * 5), h = (3 + 14.5 * drip.v) * there, r = C.HANG * Math.sqrt(there), y0 = R + 6.4 * there - 3, y1 = y0 + h, neck = mix(5.6, 1.5, clamp(drip.v, 0, 1)) * there - 3 * (1 - there) // (there: it comes out of the line, and goes back into it)
      F.join((x, y) => { const u = clamp((y - y0) / h, 0, 1); return melt22(Math.hypot(x, y - y1) - r, Math.hypot(x, y - y0 - h * u) - neck - (r * .8 - neck) * u ** 3, 3) + 2.4 * Math.max(0, R + 1.5 - Math.hypot(x, y)) }, -r - 3, y0 - 5, r + 3, y1 + r, 11 * Math.min(1, drip.v * 4))
    }
    lines = F.line(0); lines.loops = lines.loops.filter((l) => l.length > 14).map((l) => skin22(l, ...C.SKIN)); lines.area = Math.abs(lines.loops.reduce((a, l) => a + l.area, 0))
    /* where it lies on itself less of it is to be seen than there is: the rest gets that */
    const off = C.INK / Math.max(200, lines.area) - 1; more = one ? more + (1 - more) * Math.min(1, gone * 20) : clamp(more * (1 + off * Math.min(1, gone * (off > 0 ? 7 : 26))), .85, 1.7)
    if (one && drop > 14 && !whole) pen.gives.squash.s += 1.1 // it has run together: it gives, once
    whole = one && drop > 14; return lines
  }
  const draw = (g, x, y, size, colour) => {
    const l = lines || shape(), k = size / 100, M = pen.gives, q = M.squash.v * .1
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(M.ox.v, 45 + M.dy.v * .1 + M.oy.v); g.scale(1 + q, 1 - q); g.translate(0, -45); g.fillStyle = colour; pour22(g, l.loops); g.restore()
  }
  return { set, step, draw, still: C.STILL, push: pen.push, load: pen.load, poke: pen.poke, get mode() { return mode }, get lines() { return lines } }
}
