// Version 22, the ring as a scribble (611, 613, 615): one line, drawn by one pen that never leaves the glass.
//
//   const s = scribble22({ …PENSIZE22[28] })      s.set('think')   s.push(loudness)   s.load(.4)   s.step(dt)   s.draw(g, x, y, size, colour)   s.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, and hand (in a key)
//
// WHAT IT IS. The line has a head (the pen) and a tail that follows; everything it is at any moment is what lies between the two. So nothing ever changes over into something else: the pen goes on from
// where it is and draws the next thing, and the tail takes the old one away. A state is a list of things to draw (DRAWS), each with how fast the hand is, and how long the line shall be meanwhile (want).
//
// THE HAND. It is slower in a tight bend and faster on a long one (its speed goes with the cube root of the bend's radius, as measured on people), sets off slowly, and stops for a moment where one would.
// THE LINE is the marker of Home's signs: a thick one, and a thin one that wanders over its edge, drawn anew 9 times a second by a hand that is never quite sure (UNREST22). What it does runs at 60.
//
// All lengths on a ring of 100. (sp22, run22, part22, strokes22: field22.js)
'use strict'
const PEN22 = {
  R: 45, WIDE: 3.5, THIN: .36, STEP: 1.7, //      the ring's middle line; how thick the pen is, and its second line (of that); a point every 1.7
  ROUNDS: 2.62, LOOSE: 3.4, //                    so many rounds lie on each other, and so far they are from each other at most
  BOIL: [9, .42, 6], //                           drawn anew so many times a second, so far off, over that length
  SHAKE: [31, 21.7, 11], //                       a voice shakes the pen: two trembles, so often on a round (they never fall together), and so far
  HATCH: 7.3, BOW: 1, EAR: true, //               from one stroke to the next when it fills itself; how much of a bow the upper lip has; an ear first
  SNAIL: 0, //                                    small there is no tangle: the line winds itself up like a snail, so many times round
  ROLL: [1.3, 1.75, .62], //                      failed: how far the piece that rolls away goes (rad), when it comes back (s), and how fast (its spring). On a page it leaves the glass: [3, 1.95, .9]
  MADE: null, //                                  what it makes: null a boat, or the strokes of the sign that will stand there (paths on 100)
  STILL: { idle: 1, listen: 2.6, think: 1.3, speak: 1.3, build: 3.6, load: 3, done: .8, fail: 1.2, ask: 2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same line for its smaller places: thicker, hardly more than one round, fewer strokes, and nothing that would only be noise there */
const PENSIZE22 = {
  20: { WIDE: 9.6, THIN: 0, ROUNDS: 1.13, LOOSE: 3, BOIL: [6, .9, 6], SHAKE: [8, 5.3, 12], HATCH: 17, BOW: 0, EAR: false, SNAIL: 1.75 },
  24: { WIDE: 8.2, THIN: 0, ROUNDS: 1.18, LOOSE: 3.4, BOIL: [6, .8, 6], SHAKE: [9, 6.1, 12], HATCH: 14.5, BOW: 0, EAR: false, SNAIL: 2 },
  28: { WIDE: 7.2, THIN: 0, ROUNDS: 1.3, LOOSE: 4, BOIL: [7, .75, 6], SHAKE: [11, 7.3, 11], HATCH: 13, BOW: .3, EAR: false, SNAIL: 2.3 },
  48: { WIDE: 5.4, ROUNDS: 2.1, LOOSE: 4, BOIL: [8, .6, 6], SHAKE: [19, 13.7, 11], HATCH: 9.4, BOW: .6 },
}
/** What it draws: an ear, in one go from its inside; the two halves of a check; two strokes that cross something out; a boat in five, and the water under it */
const DRAWN22 = {
  ear: [[-9, 14], [-3, 9], [3, 1], [3, -9], [-5, -15], [-15, -10], [-20, -2], [-22, -18], [-13, -34], [4, -41], [22, -34], [29, -16], [25, 1], [15, 13], [11, 25], [4, 37], [-8, 40], [-15, 32], [-14, 24]],
  check: [[[-21, 3], [-14, 10.5], [-6.5, 18.5]], [[-6.5, 18.5], [8, -2], [25, -21]]],
  cross: [[[-25, -22], [0, 0], [24, 24]], [[25, -20], [1, 1], [-24, 24]]], small: [[[-24, -20], [0, 2], [23, 21]], [[23, -17], [0, 3], [-22, 20]]],
  boat: [[[-1, 1.5], [9, 1.8], [18, 1]], [[18, 1], [10, -15], [-1.2, -32]], [[-1.2, -32], [-1.6, -12], [-2, 7.5]], [[-2, 7.5], [10, 7.7], [23, 7]], [[23, 7], [18, 14], [11, 18.6], [-1, 19.4], [-13, 18], [-20, 13], [-24.5, 6]]],
  water: [[-30, 26], [-20, 27.6], [-8, 25], [4, 27.2], [16, 25], [29, 26.6]],
}

/** The hand's unrest: twelve drawings of it, each a row of steps that hang together a little (as in the film of Home's marker signs): how far off x and y are, how thick, and where the second line lies */
const UNREST22 = (() => {
  let s = 11; const r = () => (s = (s * 16807) % 2147483647) / 2147483647 - .5
  return Array.from({ length: 12 }, () => { const a = new Float32Array(1024 * 4); let x = 0, y = 0, u = 0, v = 0; for (let i = 0; i < 1024; i++) { x = x * .55 + r() * 1.9; y = y * .55 + r() * 1.9; u = u * .7 + r() * 1.5; v = v * .7 + r() * 1.5; a.set([x, y, u, v], i * 4) } return a })
})()
/** A smooth line through some points, a point every `step` */
const through22 = (Q, step = PEN22.STEP) => {
  const out = [], n = Q.length
  for (let i = 0; i < n - 1; i++) {
    const a = Q[Math.max(0, i - 1)], b = Q[i], c = Q[i + 1], d = Q[Math.min(n - 1, i + 2)], m = Math.max(1, Math.round(Math.hypot(c[0] - b[0], c[1] - b[1]) / step))
    for (let j = 0; j < m; j++) { const t = j / m, f = (k) => .5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t * t * t); out.push([f(0), f(1)]) }
  }
  out.push(Q[n - 1].slice()); return out
}
const long22 = (l) => { let s = 0; for (let i = 1; i < l.length; i++) s += Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1]); return s }
const to22 = (a, b) => { const x = b[0] - a[0], y = b[1] - a[1], l = Math.hypot(x, y) || 1; return [x / l, y / l] }
const turn22 = (a) => ((a % TAU22) + TAU22) % TAU22 // from 0 to a whole turn

const scribble22 = (o = {}) => {
  const C = { ...PEN22, ...o }, ROUND = TAU22 * C.R, ALL = C.ROUNDS * ROUND
  let mode = 'idle', at = 0, stage = 0, level = 0, loud = 0, share = 0, seed = 5; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647

  /* ---------------------------------------------------------------- THE WAY OF THE PEN. Points { x, y, s: how far along, t: when the pen is there, kind, a: its angle on the ring, z: how much a voice shook it there } */
  const WAY = [], RING = 'ring', KNOT = 'knot', FOOT = 'foot', SIGN = 'sign', UP = 'up' // up: the pen is off the glass there
  let pen = 0, head = 0, tail = 0, round = -.6 // the time of the pen; how far along the line begins and ends; the angle of the ring's last point
  const last = () => WAY[WAY.length - 1]
  /** more way: pts [x, y, angle?], fast: how fast the hand is (the speed is that times the cube root of the bend's radius), rest: so long it stays at the end */
  const go = (pts, fast, kind = '', { rest = 0 } = {}) => {
    const n0 = WAY.length, v = []
    for (const [x, y, a = 0] of pts) { const q = last(), d = q ? Math.hypot(x - q.x, y - q.y) : 0; if (q && d < .25) continue; WAY.push({ x, y, s: q ? q.s + d : 0, t: 0, kind, a, z: 0 }) }
    /* when it is where: as fast as the bend allows, and no hand changes its speed at once (a fifth from point to point) */
    for (let i = Math.max(1, n0); i < WAY.length; i++) {
      const a = WAY[Math.max(0, i - 3)], b = WAY[i], c = WAY[Math.min(WAY.length - 1, i + 3)], ax = b.x - a.x, ay = b.y - a.y, bx = c.x - b.x, by = c.y - b.y, la = Math.hypot(ax, ay), lb = Math.hypot(bx, by)
      const bends = Math.abs(Math.asin(clamp((ax * by - ay * bx) / (la * lb || 1), -1, 1))) + (ax * bx + ay * by < 0 ? 1.5 : 0)
      v.push(fast * Math.cbrt(clamp((la + lb) / 2 / Math.max(bends, .02), 1.2, 90)))
    }
    if (v.length && n0 > 1) { const a = WAY[n0 - 2], b = WAY[n0 - 1]; v[0] = Math.min(v[0], Math.max(90, (b.s - a.s) / Math.max(1e-4, b.t - a.t) * 1.22)) } // it sets off with the speed it has, or slowly from rest
    for (let i = 1; i < v.length; i++) v[i] = Math.min(v[i], v[i - 1] * 1.22)
    for (let i = v.length - 2; i >= 0; i--) v[i] = Math.min(v[i], v[i + 1] * 1.22)
    for (let i = Math.max(1, n0), j = 0; i < WAY.length; i++, j++) WAY[i].t = WAY[i - 1].t + (WAY[i].s - WAY[i - 1].s) / v[j]
    if (rest) { const q = last(); WAY.push({ ...q, x: q.x + .3, s: q.s + .3, t: q.t + rest, kind, z: 0 }) }
  }
  /** it stays there for so long (or as long as it is asked again) */
  const stay = (s, kind, by = .01, x = 0, y = 0) => { const q = last(); WAY.push({ ...q, x: q.x + x, y: q.y + y, s: q.s + by, t: q.t + s, kind: kind ?? q.kind, z: 0 }) }
  /** from where the pen is, in the direction it goes, softly to p, which it comes to in the direction d. hold: how long it keeps to both */
  const reach = (p, d, fast, kind = '', hold = .55) => {
    const q = last(), w = WAY[Math.max(0, WAY.length - 3)], e = to22([w.x, w.y], [q.x, q.y]), l = Math.hypot(p[0] - q.x, p[1] - q.y); if (l < 1) return
    const h = l * hold, n = Math.max(2, Math.ceil(l * 1.2 / C.STEP)), out = []
    for (let i = 1; i <= n; i++) out.push([cubic22(q.x, q.x + e[0] * h, p[0] - d[0] * h, p[0], i / n), cubic22(q.y, q.y + e[1] * h, p[1] - d[1] * h, p[1], i / n)])
    go(out, fast, kind)
  }
  const draws = (pts, fast, kind, more) => go(through22(pts).slice(1), fast, kind, more)

  /* ---------------------------------------------------------------- how long the line shall be, and where its tail has to wait: said for a place on the way, and so when the pen comes there */
  const THERE = [], here = (f) => THERE.push([last().s, f]), want = (n, k, s = 0) => here(() => { len = n; slow = s; if (k !== undefined) keep = k })
  const LONG = sp22(ALL, [.7, 1]); let len = ALL, keep = -1, slow = 0 // (slow: how long it takes to get so long, if not as usual)

  /* ---------------------------------------------------------------- figures */
  /** the circle of a hand: no round is like the one before */
  const spot = (f) => {
    const L = C.LOOSE, r = C.R + L * (.62 * Math.sin(1.13 * f + .7) + .5 * Math.sin(2.13 * f + 2.1) + .16 * Math.sin(3.21 * f))
    return [r * Math.sin(f) + L * 1.05 * Math.sin(.47 * f + .4), -r * Math.cos(f) + L * .9 * Math.sin(.39 * f + 1.9), f]
  }
  /** where on the ring it is, or would come to it so far ahead */
  const angle = (ahead = 0) => { const q = last(); return q.kind === RING ? q.a : Math.atan2(q.x, -q.y) + ahead }
  /** so many rounds; from anywhere else it comes to the ring so far ahead (rad), already going round. 0: it is on the ring where it is */
  const rounds = (n, fast, { ahead = .75, ...more } = {}) => {
    const q = last(), there = q && q.kind === RING
    if (q && !there) { const a = Math.atan2(q.x, -q.y) + ahead; round = a + TAU22 * Math.ceil((round - a) / TAU22); if (ahead) reach(spot(round), to22(spot(round), spot(round + .05)), fast) }
    const m = Math.max(2, Math.ceil(n * ROUND / C.STEP)), out = []; for (let i = there ? 1 : 0; i <= m; i++) out.push(spot(round + n * TAU22 * i / m))
    round += n * TAU22; go(out, fast, RING, more)
  }
  /** a ball of loops, never the same: a circle on a circle, and both change their minds */
  const tangle = (turns, small) => {
    const q = last(), a0 = Math.atan2(q.x, -q.y), f = 2.23 + .5 * rnd(), b = TAU22 * rnd(), c = TAU22 * rnd(), out = [], n = Math.ceil(turns * 15), cx = 4 * (rnd() - .5), cy = 4 * (rnd() - .5)
    for (let i = 2; i <= n; i++) {
      const u = i / 15, a = a0 + .5 + u * TAU22 * .62, w = f * a + b + .7 * Math.sin(u * 1.3 + c), r = (small ? 9 : 14) + 4 * Math.sin(1.7 * u + c), e = (small ? 15 : 14) + 5 * Math.sin(2.9 * u + b)
      out.push([cx + r * Math.sin(a) + e * Math.sin(w), cy - r * Math.cos(a) - e * Math.cos(w) * .94])
    }
    reach(out[1], to22(out[0], out[2]), 200, KNOT, .7); return through22(out.slice(1)).slice(1)
  }
  /** the strokes that fill it, 62 degrees steep, from the left to the right, one down and the next one up */
  const HATCH = (() => {
    const a = -62 * Math.PI / 180, c = Math.cos(a), k = Math.sin(a), gap = C.HATCH, R = C.R - 4 - C.WIDE, n = Math.floor(2 * R / gap), out = []
    for (let i = 0; i <= n; i++) { const d = -n * gap / 2 + i * gap, h = Math.sqrt(Math.max(4, R * R - d * d)) - 1; if (h > 9) out.push([[c * h - k * d, k * h + c * d], [-c * h - k * d, -k * h + c * d]]) } // (what is too short is no stroke)
    return out.map((l, i) => (i % 2 ? l.reverse() : l))
  })()

  /* ---------------------------------------------------------------- what moves by itself, on springs */
  const M = {
    mouth: sp22(0, [.32, .8]), wide: sp22(40, [.17, .7]), open: sp22(3, [.13, .62]), //                                          how much the ring is a mouth, half as wide and how far open
    foot: sp22(0, [.1, .9]), squash: sp22(0, [.3, .38]), dy: sp22(0, [.34, .5]), ox: sp22(0, [.4, .3]), oy: sp22(0, [.4, .3]), // the loose end lifted; it gives; a finger pushed it
    broke: sp22(0, [.12, 1]), left: sp22(0, [.62, .2]), right: sp22(0, [.7, .5]), top: sp22(0, [.4, .6]), tilt: sp22(0, [.36, .25]), // whether it is broken; how far the pieces have rolled (rad), how far the one on top has fallen
  }
  const KNOTS = [] //                                                          the tangles on the way: from, till (s), and where the line leaves them
  /** something else than the ring is still there */
  const messy = () => { for (let i = WAY.length - 1; i >= 0 && WAY[i].s >= tail; i--) if (WAY[i].kind !== RING) return true; return false }
  /** what stood there before has to be gone first: a quick round, and the line only as long as that. Then it may grow again */
  const tidy = () => { if (stage || !messy()) return false; want(1.02 * ROUND); rounds(1.3, 290); return true }

  /* ---------------------------------------------------------------- THE STATES: what the pen draws next, whenever it has nothing more to do (stage: how often it was asked) */
  const DRAWS = {
    /* lazily round once in a while, and in between it rests */
    idle() { tidy(); want(ALL); rounds(1 + .12 * (rnd() - .3), 58, { rest: stage ? 2.8 + 1.6 * rnd() : 1.2 }) },
    hand() { tidy(); want(ALL); rounds(1, 62, { rest: .3 }) },
    /* an ear, and then the needle of a recorder: it writes your voice on the ring, and what it wrote calms down behind it */
    listen() {
      if (!stage && C.EAR) { want(222); reach(DRAWN22.ear[0], [.8, -.6], 280); draws(DRAWN22.ear, 200, SIGN, { rest: .42 }) }
      else if (!stage) { tidy(); want(ALL * .95); rounds(.3, 120) }
      else if (stage === 1) { want(1.12 * ROUND); rounds(1.3, 200) }
      else { want(Math.min(2.1, C.ROUNDS) * ROUND); rounds(.5, 44) }
    },
    /* it scribbles itself into a tangle, stops, pulls, is stuck with the last knot, and pulls once more */
    think() {
      if (C.SNAIL) {
        tidy(); const a = angle(), q = last(), far = Math.hypot(q.x, q.y), out = []
        for (let i = 1; i <= C.SNAIL * 22; i++) { const u = i / (C.SNAIL * 22), b = a + u * C.SNAIL * TAU22, r = mix(far, 5, u ** .92); out.push([r * Math.sin(b), -r * Math.cos(b)]) }
        want(1.05 * ROUND); go(out, 165, SIGN, { rest: .16 }); rounds(1.12, 190, { rest: .22 }); return
      }
      const from = last().s; want(ALL * .96); const big = 3.4 + rnd(); go(tangle(big), 200, KNOT, { rest: .1 + .12 * rnd() }); go(tangle(5.2 + 1.4 * rnd(), true), 285, KNOT, { rest: .3 })
      KNOTS.push({ from, till: last().s, x: last().x, y: last().y }); rounds(1.95, 215, { rest: .24 }); rounds(.72, 440, { rest: .45 + .4 * rnd() })
    },
    speak() { if (!tidy()) rounds(.3, stage ? 26 : 90); want(Math.min(2.1, C.ROUNDS) * ROUND); rounds(.3, 26) },
    build() { return C.MADE ? makesSign() : makesBoat() },
    /* its ring once, then it is filled, stroke after stroke, never further than it is */
    load() {
      if (!stage) { here(() => (keep = head)); const n = turn22(-.55 - angle(.75)) / TAU22; return rounds(1.02 + (n > .8 ? 0 : n), 290) }
      const n = HATCH.length, i = stage - 1; if (i >= n || (i && share < (i + .4) / n)) { stay(.06, SIGN, .1, .15 * (rnd() - .5), .15 * (rnd() - .5)); return false }
      const [a, b] = HATCH[i]; reach(a, to22(a, b), 340, SIGN, i ? 1.1 : .5); draws([a, [(a[0] + b[0]) / 2 + 1.2 * (rnd() - .5), (a[1] + b[1]) / 2 + 1.2 * (rnd() - .5)], b], 360, SIGN)
    },
    /* a check, and its long stroke runs on into the ring */
    done() {
      if (!stage) { want(86); reach(DRAWN22.check[0][0], [.66, .75], 330); draws(DRAWN22.check[0], 210, SIGN); draws(DRAWN22.check[1], 340, SIGN, { rest: .62 }) }
      else { want(ALL); rounds(stage === 1 ? C.ROUNDS : 1, stage === 1 ? 175 : 58, { rest: stage === 1 ? 1.2 : 3 }) }
    },
    fail() { if (stage || !(messy() || LONG.v < Math.min(1.5, C.ROUNDS * .9) * ROUND)) return stay(.2, RING); if (messy()) { want(1.02 * ROUND); rounds(1.3, 330) } want(ALL); rounds(1.25, 330) },
    /* the loose end of its line lies on the floor */
    ask() {
      if (!stage) { tidy(); want(Math.min(1.75, C.ROUNDS + .1) * ROUND); const a = turn22(Math.PI - round - .12), y = C.R + .5; rounds((a + (a < 2 ? TAU22 : 0)) / TAU22, 130); reach([-14, y], [-1, 0], 110, FOOT, .4); draws([[-14, y], [-28, y], [-42, y - .1], [-49, y - 1.7]], 110, FOOT) }
      stay(.1, FOOT)
    },
  }
  /** A boat. The first one goes under and is crossed out; the second one is right; it is underlined (that is the water), and ringed */
  const makesBoat = () => {
    const wrong = ([x, y]) => { const c = Math.cos(.3), k = Math.sin(.3); return [x * c * .96 - y * k * .9 - 1, x * k * .9 + y * c * .9 + 3] }, [one, two] = DRAWN22.cross, first = DRAWN22.boat[0][0]
    want(235); reach(wrong(first), [.96, .25], 220, SIGN, .6); for (const l of DRAWN22.boat) draws(l.map(wrong), 130, SIGN); go([[last().x - .3, last().y - .5]], 100, SIGN, { rest: .3 })
    want(330); reach(one[0], [.72, .7], 330, SIGN, .8); draws(one, 380, SIGN); reach(two[0], [-.7, .7], 380, SIGN, .85); draws(two, 380, SIGN, { rest: .24 })
    want(262); reach(first, [.98, .1], 330, SIGN, .55); here(() => (keep = head)); for (const l of DRAWN22.boat) draws(l, 150, SIGN)
    reach(DRAWN22.water[0], [.9, .3], 230, SIGN, 1.05); draws(DRAWN22.water, 270, SIGN, { rest: .12 }); rounds(1.3, 150, { rest: 1.9 }); want(180, -1)
  }
  /** On a tile: it goes round, tries, crosses that out, goes round again, and then puts down the sign that stays */
  const makesSign = () => {
    if (stage) return stay(.1, SIGN)
    const L = C.MADE.map(strokes22), lift = (l, fast) => reach(l[0], to22(l[0], l[2]), fast, UP, .4), [one, two] = DRAWN22.small, tries = L[0].map(([x, y], i) => [x * .72 + 2 * Math.sin(i * .5), y * .8 + 6 + 5 * Math.sin(i * .31)])
    tidy(); want(ALL * .8); rounds(1.5, 150); want(long22(tries) + 12); lift(tries, 330); go(tries.slice(1), 120, SIGN, { rest: .28 })
    want(180); lift([[-24, -20], [-20, -16], [-16, -12]], 360); draws(one, 380, SIGN); lift([[23, -17], [19, -14], [15, -11]], 400); draws(two, 380, SIGN, { rest: .22 })
    want(1.02 * ROUND); rounds(1.3, 260); want(ALL * .8); rounds(1.6, 170); want(L.reduce((a, l) => a + long22(l) + 30, 0))
    L.forEach((l, i) => { lift(l, 330); if (!i) here(() => (keep = head)); go(l.slice(1), 130, SIGN) })
  }

  /* ---------------------------------------------------------------- and what goes on by itself beside the pen */
  let was = 0, vowel = 1, since = 0, bounces = 0
  const MOVES = {
    /* the ring is a mouth: loud is open, and one vowel is wide, the next one round */
    speak() {
      M.mouth.to = at > .1 && !messy() ? 1 : 0; if (loud - was > .03 && at - since > .13) { since = at; vowel = rnd() } was = loud
      M.open.to = Math.min(33, 1.6 + loud * mix(22, 50, vowel)); M.wide.to = mix(42, 31, vowel * Math.min(1, loud * 1.3))
    },
    /* four taps, a pause, two more */
    ask() { const u = at - .55; if (u < 0) return; const v = u % 2.9, up = [0, .24, .48, .72, 1.75, 1.99].some((a) => v - a > 0 && v - a < .15) ? 1 : 0; if (M.foot.to && !up) { M.squash.s += .5; M.dy.s -= 9 } M.foot.to = up },
    /* it cracks (0.12 s); the piece on top falls and bounces, the left one lies down and rocks, the right one rolls away. Then it comes back, the others get up 0.67 s after that, and it closes the ring after 1.1 */
    fail(dt) {
      if (!since) { if (messy() || head - tail < ROUND * Math.min(1.4, C.ROUNDS * .85)) { at = 0; return } since = 1 }
      const [far, back, k] = C.ROLL, by = (n, to, s) => { M[n].to = to; if (s) M[n].k = s }
      if (at < .12) return by('broke', 1)
      if (at < back + .6) {
        if (!bounces) { bounces = 1; M.left.s = -1.6; M.right.s = 1.4; M.top.s = 0 }
        by('left', -.3, [.72, .13]); by('right', at < back ? far : 0, at < back ? [1.15, .5] : [k, .72])
        if (bounces < 9) { const down = C.R * 1.5; M.top.k = [9, 1]; M.top.to = M.top.v; M.top.s += 620 * dt; if (M.top.v > down) { M.top.v = down; M.top.s *= -.34; M.tilt.s += bounces === 1 ? 2.6 : -1; bounces++; if (Math.abs(M.top.s) < 30) { bounces = 9; M.top.s = 0 } } }
        return by('tilt', 0, [.3, .22])
      }
      by('right', 0, [Math.max(.42, k * .7), .8]); by('left', 0, [.4, .62]); if (at > back + .67) { by('top', 0, [.42, .56]); by('tilt', 0, [.3, .5]) }
      if (at > back + 1.1) { if (bounces < 20) { bounces = 20; M.squash.s += 1.3 } by('broke', 0) }
    },
  }
  /* whoever writes with this pen may have ways of its own (ink22.js) */
  if (o.own) { const w = o.own({ made: C.MADE, scribbles: { ...DRAWS }, last, go, reach, draws, rounds, stay, want, here, tidy, angle, SIGN, UP, get stage() { return stage }, set keep(v) { keep = v }, get head() { return head }, get tail() { return tail }, get share() { return share } }); Object.assign(DRAWS, w.draws); Object.assign(MOVES, w.moves) }

  /** a place between two of the way */
  const between = (a, b, u) => { u = clamp(u, 0, 1); return { x: mix(a.x, b.x, u), y: mix(a.y, b.y, u), s: mix(a.s, b.s, u), t: mix(a.t, b.t, u), kind: b.kind, a: mix(a.a, b.a, u), z: mix(a.z, b.z, u) } }
  const set = (m) => {
    if (m === mode) return
    mode = m; at = stage = since = bounces = slow = 0; keep = -1; THERE.length = 0
    /* what it has not drawn yet it will not draw */
    const i = WAY.findIndex((q) => q.t > pen)
    if (i > 0) { const a = WAY[i - 1], b = WAY[i], u = (pen - a.t) / (b.t - a.t || 1); WAY.length = i; if (u > .02) WAY.push(between(a, b, u)); if (last().kind === RING) round = last().a }
    while (KNOTS.length && KNOTS[KNOTS.length - 1].till > last().s) { const k = KNOTS[KNOTS.length - 1]; k.till = last().s; if (k.till <= k.from) KNOTS.pop(); else { k.x = last().x; k.y = last().y; break } }
    if (m !== 'fail') { M.broke.to = 0; for (const k of ['left', 'right', 'top', 'tilt']) { M[k].to = 0; M[k].k = [.3, .8] } }
    if (m !== 'speak') M.mouth.to = 0
    M.foot.to = 0
  }

  let film = 0, shown = 0, calm = 0, heard = 0, now = null // now: where the pen is
  const step = (dt) => {
    dt = Math.min(.05, Math.max(0, dt)); if (!dt) return
    at += dt; loud += (level - loud) * part22(level > loud ? 34 : 12, dt); level *= Math.exp(-dt * 8)
    for (let n = 0; last().t < pen + dt + .05 && n < 6; n++) if ((DRAWS[mode] || DRAWS.idle)() !== false) stage++
    MOVES[mode]?.(dt); for (const k in M) run22(M[k], dt)
    /* the pen */
    pen += dt; let i = WAY.findIndex((q) => q.t > pen); if (i < 1) i = WAY.length - 1
    const a = WAY[i - 1], b = WAY[i], from = head; now = between(a, b, (pen - a.t) / (b.t - a.t || 1)); head = now.s
    /* while it listens a voice shakes it; what it wrote stays, and slowly calms down */
    for (let j = 0; j < i; j++) if (WAY[j].z) WAY[j].z *= Math.exp(-dt * .62)
    heard = mode === 'listen' ? heard + (loud - heard) * part22(30, dt) : 0; if (heard) for (let j = i; j >= 0 && WAY[j].s > from; j--) WAY[j].z = heard
    while (THERE.length && THERE[0][0] <= head) THERE.shift()[1]()
    /* the tail: as far behind as the line shall be long, and no further than where it has to wait */
    LONG.to = len; LONG.k[0] = slow || (len < LONG.v ? .32 : .7); run22(LONG, dt)
    const goes = Math.max(tail, Math.min(head - 2, head - LONG.v)); tail = keep >= 0 && goes > keep ? Math.max(tail, keep) : goes; if (keep >= 0 && tail >= keep - .01) { LONG.v = head - tail; LONG.s = 0 }
    while (KNOTS.length && KNOTS[0].till < tail) KNOTS.shift()
    let k = 0; while (k < WAY.length - 2 && WAY[k + 1].s < tail) k++; if (k > 40) WAY.splice(0, k - 1)
    /* drawn anew: only while it does something, and half a second longer */
    calm = head - from > .02 || mode !== 'idle' ? 0 : calm + dt; shown += dt; if (calm < .5 && shown > 1 / C.BOIL[0]) { shown = 0; film = (film + 1 + Math.floor(rnd() * 10)) % 12 }
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW */
  /** on which of the three pieces of the ring something is that lies at that angle, and how far from its end (rad) */
  const pieceOf = (a) => { const v = turn22(a + TAU22 / 6), third = TAU22 / 3, n = Math.floor(v / third); return [n, Math.min(v - n * third, (n + 1) * third - v)] }
  /** a point of the ring as it is now: shaken by a voice, as a mouth, or on a piece that has broken off */
  const ringAt = (q, now) => {
    const s = Math.sin(q.a), c = -Math.cos(q.a), z = Math.max(q.z, now); let { x, y } = q
    if (q.z > .01 || now > .01) { const [f, g, by] = C.SHAKE, w = (Math.sin(q.a * f) * .62 + Math.sin(q.a * g + 1) * .5) * by * z ** 1.3; x += s * w; y += c * w }
    if (M.mouth.v > .002) {
      /* the upper lip hardly moves and has its bow, the lower one goes with the jaw */
      const off = (Math.hypot(x, y) - C.R) * .55, up = c < 0, h = M.open.v, bow = up ? C.BOW * (2.6 * Math.exp(-((s / .17) ** 2)) - 1.5 * Math.exp(-(((Math.abs(s) - .36) / .17) ** 2))) : 0
      const lip = c * Math.abs(c) ** (up ? .3 : .42) * (h * (up ? .42 : 1.35) + (up ? 2.4 : 1.2) + off * .7); x = mix(x, s * (M.wide.v + off), M.mouth.v); y = mix(y, lip + bow + off * .2 - h * .3, M.mouth.v)
    }
    if (M.broke.v > .01) {
      /* a piece of a circle that rolls on the floor turns, and its middle goes along at the same height; the one on top falls */
      const [n] = pieceOf(q.a), r = [M.tilt.v * .12, M.right.v, M.left.v][n], k = Math.cos(r), l = Math.sin(r), nx = x * k - y * l; y = x * l + y * k + (n ? 0 : M.top.v); x = nx + (n ? C.R * r : 0)
    }
    return [x, y]
  }
  /** the line as it lies there now, in pieces: points { x, y, w: how thick, u, v: where the second line is, a, z, kind } */
  const line = () => {
    const N = UNREST22[film], [, by, over] = C.BOIL, parts = [[]], now = mode === 'listen' && (at > .8 || !C.EAR) && loud > .02 ? .5 * loud : 0; let piece = -1
    const cut = () => { if (parts[parts.length - 1].length) parts.push([]) }
    const put = (q) => {
      if (q.kind === UP) return cut()
      let { x, y } = q
      if (q.kind === RING) { [x, y] = ringAt(q, now); if (M.broke.v > .01) { const [n, end] = pieceOf(q.a); if (n !== piece) { cut(); piece = n } if (end < .05 * Math.min(1, M.broke.v)) return } }
      else if (q.kind === KNOT) { const n = KNOTS.find((n) => q.s >= n.from - .5 && q.s <= n.till + .5); if (n && head > n.till) { const z = mix(.2, 1, clamp((n.till - Math.max(tail, n.from)) / (n.till - n.from), 0, 1) ** .8); x = n.x + (x - n.x) * z; y = n.y + (y - n.y) * z } } // pulled at, a tangle gets tight
      else if (q.kind === FOOT) { const d = Math.max(0, -x - 9) / 40; y -= M.foot.v * 15 * d ** 1.2; x += M.foot.v * 3.5 * d * d }
      const f = q.s / over, i = Math.floor(f), t = f - i, a = (((i % 1024) + 1024) % 1024) * 4, b = (a + 4) % 4096, m = (k) => N[a + k] * (1 - t) + N[b + k] * t
      parts[parts.length - 1].push({ x: x + m(0) * by, y: y + m(1) * by, w: C.WIDE * (1 + .05 * m(2)), u: m(2), v: m(3), a: q.a, z: q.z, kind: q.kind })
    }
    const at1 = (s, k) => between(WAY[k - 1], WAY[k], (s - WAY[k - 1].s) / (WAY[k].s - WAY[k - 1].s || 1))
    let i = 1; while (i < WAY.length - 1 && WAY[i].s <= tail) i++
    put(at1(tail, i)); for (; i < WAY.length && WAY[i].s < head; i++) put(WAY[i]); if (i < WAY.length) put(at1(head, i)); return parts
  }
  const draw = (g, x, y, size, colour) => {
    const k = size / 100, q = M.squash.v * .1, EACH = 10
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(M.ox.v, C.R + M.dy.v * .1 + M.oy.v); g.scale(1 + q, 1 - q); g.translate(0, -C.R); g.lineJoin = g.lineCap = 'round'; g.strokeStyle = colour
    for (const D of line()) {
      const n = D.length; if (n < 2) continue
      for (let a = 0; a < n; a += EACH) { // ten points at a time, each stretch as thick as the pen was there
        const b = Math.min(n, a + EACH), w = D[Math.min(n - 1, a + (EACH >> 1))].w, a0 = Math.max(0, a - 1); g.beginPath(); if (a) g.moveTo((D[a - 1].x + D[a].x) / 2, (D[a - 1].y + D[a].y) / 2); else g.moveTo(D[0].x, D[0].y)
        for (let j = a; j < b; j++) { const p = D[j], e = D[j + 1] || p; g.quadraticCurveTo(p.x, p.y, (p.x + e.x) / 2, (p.y + e.y) / 2) }
        g.lineWidth = w; g.stroke(); if (!C.THIN) continue
        g.beginPath(); for (let j = a0; j < Math.min(n, b + 1); j++) { const p = D[j], f = w * .288; g[j === a0 ? 'moveTo' : 'lineTo'](p.x + p.u * f, p.y + p.v * f) } g.lineWidth = w * C.THIN; g.stroke()
      }
    }
    g.restore()
  }
  rounds(C.ROUNDS, 60); now = last(); pen = now.t; head = now.s; tail = head - ALL
  return {
    set, step, draw, line, gives: M, still: C.STILL, get mode() { return mode }, get head() { return head }, get tail() { return tail }, get now() { return now }, get loud() { return loud },
    /** how loud it is, 0 to 1 (yours while it listens, hers while she speaks) */ push(l) { level = Math.max(level, clamp(l, 0, 1)) },
    /** how much is there, 0 to 1 */ load(v) { share = v },
    /** a finger touches it at x, y (1: its rim): it gives way */ poke(x, y) { const l = Math.hypot(x, y) || 1; M.ox.s -= x / l * 60; M.oy.s -= y / l * 60; calm = 0 },
  }
}
