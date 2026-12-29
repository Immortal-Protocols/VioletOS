// Version 22, the ring as a liquid (610, 612, 614): one body of it, never a drawing of one.
//
//   const l = liquid22({ …LIQSIZE22[28] })      l.set('think')   l.push(loudness)   l.load(.4)   l.step(dt)   l.draw(g, x, y, size, colour)   l.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, hand (in a key), and sign (on a tile, at last: it becomes the sign that will stand there)
//
// WHAT IT IS. Three pieces of thread lie on a circle one behind the other. Each has half a length (l) and a gap (g) to the next. No gap anywhere: a ring. That is all a state says; everything goes there on
// springs from where it is, so any state can come after any other, at any moment. From it follows by itself:
//   how thick a piece is      from its third of the liquid and its length: short is thick, long is thin (thick())
//   what parts                a gap that opens is a thread that gets thin; longer than 1.15 (ra + rb) + 9 it snaps, and both ends flow back in 0.18 s
//   what meets                two ends that touch hold on to each other and are one body 0.24 s later (GAP.fuse); then they have one shape, thick at its head and thin at its tail
//   what runs through it      a wave along the ring (the voice, a drop that left, a drop that came): one line of springs, 96 of them
// Then it is laid into the field as round discs, traced, and its skin is drawn tight (field22.js). The area is measured each time and what is missing is given back: there is never more or less of it.
//
// All lengths on a ring of 132, all angles from the top and to the right.
'use strict'
const LIQ22 = {
  R: 62, T: 3.75, //                              the middle of the thread from the ring's middle; half as thick is it
  FINE: 1.2, SKIN: [2.2, 16], //                  the field has a place every 1.2; the skin is walked in steps of 2.2 and drawn tight 16 times
  SWELL: .35, SLOW: .95, DOWN: .3, //             at rest a swell runs round: so much thicker (of T), so fast (rad/s; once in 6.6 s), so much faster downhill
  WAVE: { NODES: 96, SPEED: 5.2, GONE: 1.1, SOFT: .0026, HIGH: 1.33, OUT: 2.6 }, // how fast a wave runs (rad/s: from the top to the foot in 0.6 s), how soon it is gone (1/s), how high the loudest is (of T) and how far it goes out
  LOBES: { OUT: 3.4, HIGH: [4.2, 3.6, 2.2], K: [[.34, .42], [.30, .42], [.26, .42]] }, // speaking: all of it goes out by that, and gives in two, three and four places by these; their springs
  THINK: { ROUND: 1.9, TURN: 2.2, LONG: [.05, .47, .2], LEAN: [.42, .26], FUSE: .24 }, // it goes round (rad/s); how fast the three take turns; half as long is a drop that waits, and so much longer one that runs (rad), and one of two by that; its head thicker by, waiting and running
  FILM: 1.05, //                                  loading: half as thick is what is left of the ring where it is empty
  SIGN: ['T', 'tide'], DROP: 90, EACH: .33, //     building: what it makes, first and then; how much liquid a drop has; one falls so long after the other (s)
  STROKES: null, PEN: 6.2, //                     on a tile, at last: the strokes of the sign that will stand there, and how thick they are (paths on 100)
  HANG: 11.5, FALLS: 1500, //                     waiting: how large the drop at its foot is; how fast something falls (1/s²)
  STILL: { idle: 1, listen: .84, think: 1, speak: 1.3, build: 4.9, load: 2.5, done: .8, fail: 1.2, ask: 2.2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same ring for its smaller places: thicker, looked at less closely, its swell higher, and what is left of an empty one never thinner than the glass can show */
const LIQSIZE22 = {
  20: { R: 56, T: 8.4, FINE: 2.4, SKIN: [3.6, 7], SWELL: .5, FILM: 3.4, WAVE: { ...LIQ22.WAVE, HIGH: .9 } },
  24: { R: 57, T: 7.4, FINE: 2.2, SKIN: [3.4, 8], SWELL: .48, FILM: 2.9, WAVE: { ...LIQ22.WAVE, HIGH: .95 } },
  28: { R: 58, T: 6.6, FINE: 2, SKIN: [3.2, 9], SWELL: .45, FILM: 2.5, WAVE: { ...LIQ22.WAVE, HIGH: 1 } },
  48: { R: 60, T: 5.1, FINE: 1.6, SKIN: [2.6, 12], SWELL: .4, FILM: 1.7, WAVE: { ...LIQ22.WAVE, HIGH: 1.15 }, SIGN: ['small'], DROP: 165, EACH: .55 },
}
/** WHAT IT MAKES: the places its liquid goes to, in this order, and which of them hang together (from the one that is there to the one that comes).
 *  It drips from the top of the ring onto the letter, and the letter grows from there, where its strokes meet: down, left, down, right, in turns, so it is that letter from the fifth drop on. (First the drops came from all
 *  sides: two of them beside each other in a ring are eyes, whatever they are for.) A sign has the same places as the letter, only elsewhere: so the letter an app has at first flows into its sign.
 *  lets: this place comes off the first one then */
const MADE22 = {
  T: { drops: [[0, -22], [0, -12.5], [-10.5, -22], [0, -3.5], [10.5, -22], [0, 5.5], [-21, -22], [0, 14.5], [21, -22], [0, 23.5]], links: [[0, 1], [0, 2], [1, 3], [0, 4], [3, 5], [2, 6], [5, 7], [4, 8], [7, 9]], lets: 1 },
  tide: { drops: [[0, -9], [-25, 11], [-12.5, -18], [-12.5, 3], [12.5, -3], [0, 12], [-25, -10], [12.5, 18], [25, -12], [25, 9]] },
  small: { drops: [[0, -21], [0, -6], [-20, -21], [0, 9], [20, -21], [0, 24]], links: [[0, 1], [0, 2], [1, 3], [0, 4], [3, 5]] }, // on a tile (48): six large ones, and it stays a letter
}

const liquid22 = (o = {}) => {
  const C = { ...LIQ22, ...o }, PI = Math.PI, ALL = 4 * PI * C.R * C.T, THIRD = TAU22 / 6 // how much of it there is; half of a piece when three of them are the ring
  let mode = 'idle', at = 0, t = 0, gone = 1 / 60, level = 0, loud = 0, was = 0, said = 0, share = 0
  let turn = 0, speed = C.SLOW, phase = 0, once = 0, filmed = false, from = [THIRD, THIRD, THIRD], lift = 0, lines = null, seed = 11
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647

  /* ---------------------------------------------------------------- everything that moves, each on its spring */
  const P = {
    l0: sp22(THIRD), l1: sp22(THIRD), l2: sp22(THIRD), g0: sp22(0), g1: sp22(0), //    half the length of each piece, the gaps behind the first and the second (the third is what is left of the circle)
    off: sp22(0, [.6, 1]), //                                                          so far from where it should be is all of it when a state begins; it goes to 0
    swell: sp22(1, [.9, 1]), full: sp22(1, [.7, .8]), reach: sp22(0, [.5, 1]), //      the swell; how much of the ring is full; how far the film reaches from what is full (rad)
    fall: sp22(0), foot: sp22(0), //                                                   done: how far the top and the foot of the ring have run to its middle
    flat: sp22(0), rim: sp22(0), belly: sp22(0), //                                    failed: how flat it lies, how thick its ends are, how high its middle is
    hang: sp22(0, [.5, .8]), drip: sp22(0, [.4, 1]), //                                waiting: whether something hangs at its foot, and how long it has got
    push: sp22(0, [.26, .6]), x2: sp22(0, C.LOBES.K[0]), y2: sp22(0, C.LOBES.K[0]), x3: sp22(0, C.LOBES.K[1]), y3: sp22(0, C.LOBES.K[1]), x4: sp22(0, C.LOBES.K[2]), y4: sp22(0, C.LOBES.K[2]),
    one: sp22(0, [.44, .9]), take: sp22(0, [.3, 1]), //                                what it made runs together to one drop; the ring takes that in
    writes: sp22(0, [.56, .9]), //                                                      how far the full drop has run out into the strokes of the sign
    squash: sp22(0, [.4, .3]), dy: sp22(0, [.42, .5]), ox: sp22(0, [.44, .34]), oy: sp22(0, [.44, .34]), // it gives; it dips; a finger pushed it
  }
  const to = (l, k) => { for (const n in l) { P[n].to = l[n]; if (k) P[n].k = k } }
  const angle = [0, TAU22 / 3, 2 * TAU22 / 3], runs = [0, 0, 0], lean = [0, 0, 0], R3 = [C.T, C.T, C.T] // of each piece: where its middle is, how fast it goes, how much thicker its head is, how thick it is
  /* the gap behind each piece. held: what lies on both sides is one body however far it is pulled; torn: how long ago its thread snapped, long: how long that was; fuse: how much the two are one shape */
  const GAP = [0, 1, 2].map(() => ({ g: 0, held: true, open: false, torn: 9, long: 0, was: 0, snap: 20, fuse: sp22(1, [C.THINK.FUSE, 1]) }))
  const sum3 = () => P.l0.v + P.l1.v + P.l2.v, LOBE = [2, 3, 4].map((n) => ({ n, a: .4 * n, k: .6 }))

  /* ---------------------------------------------------------------- the wave in it */
  const N = C.WAVE.NODES, STEP = TAU22 / N, U = new Float32Array(N), V = new Float32Array(N)
  /** something happens at an angle: a wave leaves it to both sides */
  const kick = (a, by, wide = .22) => { for (let i = 0; i < N; i++) { const x = wrap22(i * STEP - a) / wide; if (x > -3 && x < 3) V[i] += by * Math.exp(-x * x) } }
  const wave = (a) => { const x = ((a / STEP) % N + N) % N, i = Math.floor(x), f = x - i; return U[i % N] * (1 - f) + U[(i + 1) % N] * f }
  const waves = (dt, hears) => {
    const { SPEED, GONE, SOFT } = C.WAVE, n = Math.max(1, Math.ceil(dt / .0066)), h = dt / n, k = (SPEED / STEP) ** 2
    for (let s = 0; s < n; s++) {
      for (let i = 0; i < N; i++) {
        const l = (i + N - 1) % N, r = (i + 1) % N
        V[i] += (k * (U[l] + U[r] - 2 * U[i]) - GONE * V[i]) * h
        V[i] += SOFT * k * (V[l] + V[r] - 2 * V[i]) * h
      }
      for (let i = 0; i < N; i++) U[i] += V[i] * h
      /* a voice holds the top of the ring where it is as loud as that (it takes hold in 0.2 s) */
      if (hears) for (let i = -4; i <= 4; i++) { const n = (i + N) % N, k = Math.min(1, h * 150 * hears * Math.exp(-(i * i) / 7)); U[n] += (loud - U[n]) * k; V[n] *= 1 - k }
    }
    /* a wave brings no liquid with it: what it is higher here it is lower elsewhere */
    let u = 0, v = 0; for (let i = 0; i < N; i++) { u += U[i]; v += V[i] }
    const k0 = part22(7, dt) / N; for (let i = 0; i < N; i++) { U[i] -= u * k0; V[i] -= v * k0 }
  }

  /* ---------------------------------------------------------------- what it makes. fly: the drops on their way, at: the places that are there already (each on springs: where it is, how much of it), y, v: when it falls */
  const B = { as: '', n: 0, wait: 0, t: 0, fly: [], at: [], cut: false, leaves: false, y: 0, v: 0, sign: false }, BUD = .36, FALL = .3 // a drop grows out of the ring so long, and falls so long
  const r0 = Math.sqrt(C.DROP / PI) // a drop's radius
  /** where a drop on its way is: [x, y, its radius, and its tail]. It hangs from the ring's inside, its neck snaps, it falls, and comes to the letter at its first place */
  const falls = (d) => {
    const s = Math.sin(d.a), c = -Math.cos(d.a), OUT = 13, R = C.R - 1; if (d.t < BUD) { const q = glide22(Math.max(0, d.t / BUD)); return [(R - OUT * q) * s, (R - OUT * q) * c, r0 * (.45 + .55 * Math.sqrt(q)), s * 5 * q, c * 5 * q] }
    const w = clamp((d.t - BUD) / FALL, 0, 1), J = B.at[0], [jx, jy] = J && d.i ? [J.x.v, J.y.v] : MADE22[C.SIGN[0]].drops[0], ax = (R - OUT) * s, ay = (R - OUT) * c, dx = jx - ax, dy = jy - ay, l = Math.hypot(dx, dy) || 1, long = 5 * (1 - smooth19(0, .6, w))
    return [ax + dx * w, ay + dy * w * w, Math.sqrt(Math.max(1, r0 * r0 - long * r0 * .5)), -dx / l * long, -dy / l * long]
  }
  const begin = () => { Object.assign(B, { as: '', n: 0, wait: .12, t: 0, fly: [], at: [], cut: false, leaves: false, y: 0, v: 0 }); for (const k of ['one', 'take']) P[k].v = P[k].to = P[k].s = 0 }
  /** what is made goes: all of it runs together to one drop, and that falls into the ring's foot (or, if the ring itself runs together, is in the middle of it) */
  const leave = () => {
    B.leaves = true; B.v = 0; P.one.to = 1
    B.fly = B.fly.filter((d) => { if (d.lands) return true; if (d.t < BUD) { d.back = true; return true } const [x, y] = falls(d); B.at[d.i] = { x: sp22(x, [.4, .9]), y: sp22(y, [.4, .9]), g: sp22(1), loose: true }; return false })
  }
  const making = (dt) => {
    for (const d of B.fly) {
      if (d.back) { d.t -= dt; continue }
      const was = d.t; d.t += dt
      if (was < BUD && d.t >= BUD) kick(d.a, -2.6, .2) // it has left: the ring swings
      if (d.lands || d.t < BUD + FALL * (d.i ? .78 : .9)) continue
      /* the first one is caught, and swings a little where it is; the others touch the letter, which gives, and flow into it */
      d.lands = true; const [x, y] = d.i ? [d.x, d.y] : falls(d), q = B.at[d.i] = { x: sp22(x, [.5, .8]), y: sp22(y, [.5, .7]), g: sp22(d.i ? 0 : 1, [.24, .75]) }; Object.assign(q.x, { to: d.x }); q.y.to = d.y; q.g.to = 1
      if (d.i) { for (const o of B.at) if (o && o !== q) o.y.s += 40 } else { q.y.s = 150; d.t = 9 }
    }
    B.fly = B.fly.filter((d) => d.t > 0 && d.t < BUD + FALL + .3)
    if (B.leaves) {
      for (const q of B.at) if (q) { q.x.k = q.y.k = [.4, .95]; q.x.to = q.y.to = 0; q.g.to = 1 }
      if (mode === 'done' || mode === 'sign') { if (!P.take.to && C.R * (1 - (P.fall.v + P.foot.v) / 2) < 11) { P.take.v = P.take.to = 1; P.take.s = 0 } }
      else if (P.one.v > .9) { B.v += C.FALLS * dt; B.y += B.v * dt; if (B.y > C.R - 14 && !P.take.to) { P.take.to = 1; kick(PI, 9, .34) } B.y = Math.min(B.y, C.R + 1) }
    }
    for (const q of B.at) if (q) { run22(q.x, dt); run22(q.y, dt); run22(q.g, dt) }
  }

  /* ---------------------------------------------------------------- THE STATES. Each says where everything shall go, and how fast it turns (rad/s) */
  const ring = (k = [.55, .9]) => to({ l0: THIRD, l1: THIRD, l2: THIRD, g0: 0, g1: 0 }, k)
  const upright = () => { to({ fall: 0, foot: 0 }, [.62, .62]); to({ flat: 0 }, [.5, .9]); to({ rim: 0, belly: 0 }) }
  /** A gap between two drops: it is decided, never hovering. Nearer than they are thick they go the rest by themselves, and they part only once they shall be far enough apart */
  const apart = (g, k) => { const q = GAP[k], r = (R3[k] + R3[(k + 1) % 3]) / C.R; if (q.open ? g < 1.05 * r : g > 1.35 * r) q.open = !q.open; return q.open ? g : 0 }
  const STATES = {
    idle() { ring(); upright(); to({ swell: 1 }); return C.SLOW },
    hand() { ring(); upright(); to({ swell: 1.4 }); return TAU22 / 2.6 },
    /* your voice comes in at the top and runs down both sides (waves) */
    listen() { ring(); upright(); to({ swell: 0 }); return C.SLOW },
    /* her words push it from inside; each word another place gives */
    speak(dt) {
      ring(); upright(); to({ swell: .25, push: loud }); const up = loud - was; was = loud; said += dt
      if (up > .02 && said > .15) { said = 0; for (const q of LOBE) { q.a += (.5 + rnd()) * 2 / q.n; q.k = [.55, .5, .3][q.n - 2] + .5 * rnd() } }
      for (const q of LOBE) { P['x' + q.n].to = loud * q.k * Math.cos(q.n * q.a); P['y' + q.n].to = loud * q.k * Math.sin(q.n * q.a) }
      return C.SLOW
    },
    /* the three part and chase each other: who runs is long, who waits is round. The gaps take turns, each closed for about a third of the time, and neither their pace nor their share is ever quite the same */
    think(dt) {
      upright(); to({ swell: 0 }); const { ROUND, TURN, LONG } = C.THINK, k0 = [0, 1, 2]
      phase += dt * (TURN + .35 * Math.sin(t * .71))
      const base = .62 + .2 * Math.sin(t * .53 + 1), wish = k0.map((k) => { const x = phase - k * TAU22 / 3; return Math.max(0, base + Math.cos(x + .35 * Math.sin(x))) ** 1.5 }), all = wish[0] + wish[1] + wish[2], free = TAU22 - 2 * sum3()
      const fused = (k) => (GAP[k].open ? 0 : GAP[k].fuse.v), long = (k) => (LONG[0] + LONG[1] * clamp((runs[k] - .8) / 3, 0, 1)) * (1 + LONG[2] * Math.max(fused(k), fused((k + 2) % 3)))
      to({ l0: long(0), l1: long(1), l2: long(2) }, [.55, .8])
      const g = wish.map((v, k) => apart(free * v / all, k)), sum = g[0] + g[1] + g[2] || 1
      to({ g0: free * g[0] / sum, g1: free * g[1] / sum }, [.3 + .3 * (1 - Math.min(1, at / .6)), 1]); return ROUND
    },
    /* as much of it is full as there is; the front leans forward (lean), the film stays where it is empty */
    load() {
      upright(); to({ swell: 0, reach: 3.3 }); const p = P.full.v, ends = 2 * R3[2] / C.R * (1 - smooth19(.93, 1, p)), half = Math.max(.02, (TAU22 * p - ends) / 2)
      to({ l0: half / 3, l1: half / 3, l2: half / 3, g0: 0, g1: 0 }, [.12, 1]); return C.SLOW
    },
    /* a drop hangs at its foot: it gets longer (2.2 s), trembles, does not fall, and is pulled up again */
    ask() {
      ring(); upright(); to({ swell: .3, hang: sum3() > 2.95 && P.foot.v < .15 ? 1 : 0 }); const ALL = 3.4, n = Math.floor(at / ALL) + 1, u = at / ALL % 1, down = u >= .14 && u < .8
      if (u >= .8 && once !== n) { once = n; P.drip.s -= 4; kick(PI, 5, .3) }
      const long = down ? glide22((u - .14) / .66) ** .8 : 0, shakes = u > .66 && u < .8 ? .03 * Math.sin(at * 46) * smooth19(.66, .74, u) : 0
      to({ drip: long + shakes }, down ? [.2, 1] : [.44, .5]); return .5
    },
    /* it breathes in, runs together to one full drop, the top a little sooner than the foot, gives once under its weight, and opens again */
    done() {
      ring([.3, 1]); to({ swell: 0, rim: 0, belly: 0 }); to({ flat: 0 }, [.34, 1])
      if (B.leaves && !P.take.to && (P.one.v < .9 || B.at.some((q) => q && Math.hypot(q.x.v, q.y.v) > 1.5))) at = Math.min(at, .13) // what it made first gets one drop itself, in the middle
      if (at < .13) to({ fall: -.05, foot: -.05 }, [.3, 1])
      else if (at < 1.2) { to({ fall: 1 }, [.46, 1]); to({ foot: 1 }, [.58, 1]); if (!once && (P.fall.v + P.foot.v) / 2 > .74) { once = 1; P.squash.s += 2.3; P.dy.s += 90 } }
      else { upright(); to({ swell: smooth19(1.6, 2.4, at) }) }
      return C.SLOW
    },
    /* all of it runs together, parts into the strokes of the sign, and runs out in them */
    sign() { ring([.3, 1]); to({ swell: 0, rim: 0, belly: 0 }); to({ flat: 0, fall: 1, foot: 1 }, [.34, 1]); if (C.R * (1 - (P.fall.v + P.foot.v) / 2) < 6 && P.take.v === P.take.to) B.sign = true; if (B.sign) to({ writes: 1 }); return C.SLOW },
    /* it lets go at the top, runs down both sides (0.62 s, ever faster), lies flat, tries once (at 1.35), and at 2.1 pulls itself up again and closes */
    fail() {
      to({ swell: 0, g0: 0, g1: 0 }, [.3, 1]); const DOWN = .62, UP = 2.1, LIES = .25, all = (v, k) => to({ l0: v, l1: v, l2: v }, k)
      if (at < DOWN) {
        const u = at / DOWN, q = u * u * (1.6 - .6 * u)
        to({ l0: mix(from[0], LIES, q), l1: mix(from[1], LIES, q), l2: mix(from[2], LIES, q) }, [.1, 1]); to({ rim: .5 }, [.3, 1]); to({ flat: smooth19(.55, 1, u) }, [.16, 1])
      } else if (at < UP) {
        if (!once) { once = 1; for (const k of ['l0', 'l1', 'l2']) P[k].s = .55 } // it lands, and runs on a little to both sides
        const tries = at > 1.35 && at < 1.62; all(tries ? .19 : LIES, tries ? [.3, .8] : [.36, .38]); to({ rim: 0, belly: tries ? 1.1 : .9 }, [.3, .8]); to({ flat: 1 }, [.2, 1])
      } else {
        all(THIRD, [.85, .82]); to({ rim: .35 * (1 - smooth19(UP + .3, UP + .7, at)), belly: 0 }, [.3, 1]); to({ flat: 0 }, [.42, .9])
        if (once === 1 && GAP[2].held && at > UP + .2) { once = 2; kick(0, 4, .3) }
      }
      return C.SLOW
    },
    /* it drips: one drop after the other falls from its top onto the letter, which grows by that, and the ring gets thinner by as much. Then the letter flows into the sign */
    build(dt) {
      ring(); upright(); to({ swell: .5 }); const S = MADE22[C.SIGN[0]].drops, next = C.SIGN[1]; B.wait -= dt; B.t += dt
      if (B.leaves) { if (P.take.v > .98 && B.wait <= 0) begin(); return C.SLOW * .7 }
      if (B.n < S.length) {
        if (B.wait <= 0) {
          const [x, y] = S[B.n]; B.fly.push({ i: B.n++, a: .16 * (rnd() - .5), x, y, t: 0 }); B.wait = C.EACH * (.88 + .24 * rnd()); B.t = 0
        }
      } else if (B.t > 1.9 && next && B.as !== next) { B.as = next; MADE22[next].drops.forEach(([x, y], i) => { const q = B.at[i]; if (q) { q.x.k = q.y.k = [.62 + .05 * Math.abs(x) / 25, .72]; q.x.to = x; q.y.to = y } }) }
      else if (B.t > 5.2) { leave(); B.wait = 1.6 }
      return C.SLOW * .7
    },
  }
  /** The strokes of the sign it becomes: each as points with how far along they are, and its middle, from where it runs out to both sides */
  const STROKES = (C.STROKES || []).map((d) => {
    const p = strokes22(d).map(([x, y]) => [x * 1.32, y * 1.32]), s = [0]; for (let i = 1; i < p.length; i++) s.push(s[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]))
    const at = (l) => { let i = 1; while (i < p.length - 1 && s[i] < l) i++; const u = clamp((l - s[i - 1]) / (s[i] - s[i - 1] || 1), 0, 1); return [mix(p[i - 1][0], p[i][0], u), mix(p[i - 1][1], p[i][1], u)] }, long = s[s.length - 1]
    return { long, mid: at(long / 2), part: (a, b) => { const n = Math.max(1, Math.ceil((b - a) / 3)); return Array.from({ length: n + 1 }, (_, i) => at(a + (b - a) * i / n)) } }
  })
  /** where the middle of the second piece shall be: all three are laid from there */
  const middle = () => {
    const { l0, l1, l2, g0, g1 } = P
    if (mode === 'load') return R3[0] / C.R * (1 - smooth19(.93, 1, P.full.v)) + 2 * l0.v + g0.v + l1.v // the tail stands at the top
    if (mode === 'fail') return PI - (l0.v - l2.v)
    return turn - ((l1.v + g1.v + l2.v) - (l0.v + g0.v + l1.v)) / 3
  }
  const set = (m) => {
    if (m === mode) return
    const was = mode, stood = angle[1], whole = TAU22 - 2 * sum3() < .02; mode = m; at = 0; once = 0; from = [P.l0.v, P.l1.v, P.l2.v]
    if (whole) P.off.v = P.off.s = 0 // a whole ring has no seam: the pieces may lie anywhere in it
    else { P.off.v = wrap22(stood - middle()); P.off.s = clamp(runs[1], -4, 4) }
    if (m === 'think') phase = 1.2
    if (m === 'load') { P.full.v = 1; P.full.s = 0; P.full.to = share } else P.full.to = 1
    if (m === 'build') begin(); else if (was === 'build') leave()
  }

  const step = (dt) => {
    dt = Math.min(.05, Math.max(0, dt)); if (!dt) return
    gone = dt; t += dt; at += dt; loud += (level - loud) * part22(level > loud ? 26 : 9, dt); level *= Math.exp(-dt * 7)
    const want = (STATES[mode] || STATES.idle)(dt)
    if (mode !== 'ask') to({ hang: 0, drip: 0 })
    if (B.sign && mode !== 'sign') {
      /* from the sign back into the full drop first, and only then into what is next */
      at = 0; to({ writes: 0 }); for (const [n, v] of [['fall', 1], ['foot', 1], ['l0', THIRD], ['l1', THIRD], ['l2', THIRD], ['g0', 0], ['g1', 0], ['hang', 0], ['drip', 0]]) Object.assign(P[n], { v, to: v, s: 0 })
      for (const q of GAP) { q.held = true; q.open = false; q.fuse.v = q.fuse.to = 1 } if (P.writes.v < .04) B.sign = false
    }
    if (mode !== 'speak') to({ push: 0, x2: 0, y2: 0, x3: 0, y3: 0, x4: 0, y4: 0 })
    /* the film stays until the ring is full again and hides it; drops draw it in */
    if (mode === 'load') filmed = true
    else if (filmed) { if (sum3() > PI - .02) { filmed = false; P.reach.v = P.reach.to = P.reach.s = 0 } else P.reach.to = ['think', 'fail', 'done'].includes(mode) ? 0 : 3.3 }
    speed += (want - speed) * part22(3, dt); turn += speed * dt
    for (const n in P) run22(P[n], dt)
    waves(dt, mode === 'listen' ? smooth19(0, .2, at) ** 2 : 0)
    const { l0, l1, l2, g0, g1 } = P, a1 = middle() + P.off.v, now = [a1 - l1.v - g0.v - l0.v, a1, a1 + l1.v + g1.v + l2.v], [L0, L1] = C.THINK.LEAN
    for (let k = 0; k < 3; k++) {
      runs[k] += (clamp(wrap22(now[k] - angle[k]) / dt, -9, 9) - runs[k]) * part22(12, dt); angle[k] = now[k]
      const head = mode === 'load' ? .22 * (1 - smooth19(.86, .97, P.full.v)) : mode === 'think' ? L0 + L1 * clamp((runs[k] - .5) / 3, 0, 1) : 0; lean[k] += (head - lean[k]) * part22(6, dt)
    }
    /* what holds, what snaps, what has met */
    const Rm = C.R * (1 - (P.fall.v + P.foot.v) / 2), left = [g0.v, g1.v, TAU22 - 2 * sum3() - g0.v - g1.v]
    GAP.forEach((q, k) => {
      q.g = Math.max(0, left[k]); const G = q.g * Rm, a = R3[k], b = R3[(k + 1) % 3], closes = G < q.was
      if (q.held) { q.snap = 1.15 * (a + b) + 9; if (G > q.snap) { q.held = false; q.torn = 0; q.long = G } }
      else { q.torn += dt; if (closes && G < a + b + .6) q.held = true }
      q.fuse.to = q.held && (closes || G < .9 * Math.min(a, b)) ? 1 : 0; q.was = G; run22(q.fuse, dt)
    })
    making(dt); weigh(); lines = null
  }

  /* ---------------------------------------------------------------- how much of it is where: what it made, the drops on their way, what hangs at its foot; the ring has the rest. So thick is each piece */
  const H = { half: [], Rm: C.R, made: 0, mine: ALL, hangs: 0, film: 0 }
  /** half as thick is `much` of it when it is `long` and has so many round ends (each half a disc) */
  const thick = (much, long, ends) => { const b = 2 * long, c = PI * ends / 2; return ends < .02 ? much / Math.max(b, .01) : (-b + Math.sqrt(b * b + 4 * c * much)) / (2 * c) }
  const weigh = () => {
    H.half = [P.l0.v, P.l1.v, P.l2.v].map((l) => Math.max(.004, l)); H.Rm = Math.max(.01, C.R * (1 - (P.fall.v + P.foot.v) / 2)); H.hangs = C.HANG * Math.sqrt(clamp(P.hang.v, 0, 1.2)); H.film = P.reach.v > .02 ? C.FILM : 0
    H.made = C.DROP * B.at.reduce((a, q) => a + (q ? clamp(q.g.v, 0, 1) : 0), 0) * (1 - clamp(P.take.v, 0, 1)); const flies = C.DROP * B.fly.reduce((a, d) => a + (d.t < BUD ? smooth19(0, BUD, d.t) : d.lands ? 1 - clamp(B.at[d.i].g.v, 0, 1) : 1), 0)
    H.mine = ALL * mix(1, .4 + .6 * P.full.v, clamp(P.reach.v / 3, 0, 1)) - H.made - flies - PI * H.hangs * H.hangs; const free = GAP.map((q) => 1 - clamp(q.fuse.v, 0, 1)); for (let k = 0; k < 3; k++) R3[k] = Math.min(31, thick(H.mine / 3, 2 * H.half[k] * H.Rm, free[(k + 2) % 3] + free[k]))
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW: discs, field, line, skin */
  const shape = () => {
    const F = FIELD22, { half, Rm, made, mine, hangs, film } = H, { flat, rim, belly, hang, drip, push, x2, y2, x3, y3, x4, y4 } = P
    const least = GAP.every((q) => q.held && q.fuse.v > .9) ? C.FILM - lift : .5 // however loud she is, a ring does not tear
    /** a disc of the thread at an angle: where it is, how thick it is there. Here comes in what the whole ring does: the swell, the wave, her words, what hangs, how it lies flat */
    const disc = (a, r) => {
      const x = wrap22(a - PI), u = wave(a), [H2, H3, H4] = C.LOBES.HIGH, out = push.v * C.LOBES.OUT, lobe = H2 * (x2.v * Math.cos(2 * a) + y2.v * Math.sin(2 * a)) + H3 * (x3.v * Math.cos(3 * a) + y3.v * Math.sin(3 * a)) + H4 * (x4.v * Math.cos(4 * a) + y4.v * Math.sin(4 * a))
      const swell = ((1 + Math.cos(wrap22(a - turn + C.DOWN * Math.cos(turn)))) / 2) ** 1.6 - .36, heavy = hang.v ? 1.5 * Math.exp(-x * x * 1.6) + 2.2 * Math.exp(-x * x * 14) : 0
      const thickness = Math.max(least, r + C.SWELL * C.T * P.swell.v * swell + C.WAVE.HIGH * C.T * (u > 0 ? u : .44 * u) + .5 * lobe + hang.v * (heavy - .6))
      const R = C.R * (1 - mix(P.foot.v, P.fall.v, (1 + Math.cos(a)) / 2)) + C.WAVE.OUT * u + out + lobe + .6 * Math.sin(t * 1.5) * (Rm / C.R) + hang.v * (.8 + heavy), X = R * Math.sin(a), Y = -R * Math.cos(a), f = clamp(flat.v, 0, 1.2)
      if (f < .001) return [X, Y, thickness]
      const along = Math.abs(x) < 2.4 ? x : Math.sign(x) * (PI - Math.abs(x)) * 3.24 // flat: the thread straightens out and stands on the table (what is over the top comes back to the middle)
      return [mix(X, -along * Math.max(Rm, C.R * .3), f), mix(Y, C.R + C.T - thickness, f), thickness]
    }
    const own = (k, u) => R3[k] * (1 + lean[k] * smooth19(.1, 1.3, half[k] * Rm / R3[k]) * (2 * bend22(u) - 1)) // a piece by itself, from its tail (0) to its head (1); a short one is only round

    /** Pieces that hang together, one behind the other, as discs [angle, half as thick, which of them, whether it lies in the thread behind it]. closed: all three, and the first is behind the last */
    const thread = (ks, closed) => {
      const D = [], last = ks.length - 1
      ks.forEach((k, n) => {
        const l = half[k], m = Math.max(1, Math.ceil(2 * l * Rm / 3.6)); let a = angle[k]; if (D.length) while (a < D[D.length - 1][0] - 1) a += TAU22
        for (let i = 0; i <= m; i++) D.push([a - l + 2 * l * i / m, own(k, i / m), n, false])
        const q = GAP[k], G = q.g * Rm; if ((n === last && !closed) || G <= .4) return
        /* the thread between two that part: wide at both ends, thinnest in the middle, thinner the longer it is */
        const x = clamp(G / q.snap, 0, 1), ra = own(k, 1), rb = own((k + 1) % 3, 0), thin = Math.min(ra, rb) * (1 - x) ** 1.15 + .4, p = 2 + 1.4 * x, c = Math.max(2, Math.ceil(G / 3))
        for (let i = 1; i < c; i++) { const u = i / c; D.push([a + l + q.g * u, thin + (ra - thin) * (1 - u) ** p + (rb - thin) * u ** p, n, true]) }
      })
      if (!last) return D
      /* Some of them are one shape already, each two as much as they have fused. So every way it can be counts, each as much as it is so */
      const fuse = (closed ? ks : ks.slice(0, -1)).map((k) => clamp(GAP[k].fuse.v, 0, 1)), sum = new Float32Array(D.length), begins = [], ends = []
      ks.forEach((k, n) => { let a = angle[k]; while (n && a - half[k] < ends[n - 1] - 1) a += TAU22; begins.push(a - half[k]); ends.push(a + half[k]) })
      for (let way = 0; way < 1 << fuse.length; way++) {
        const so = fuse.reduce((w, f, i) => w * (way >> i & 1 ? f : 1 - f), 1); if (so < .002) continue
        if (closed && way === (1 << fuse.length) - 1) {
          /* the whole ring; once the hole in it is closed (by itself, or by what it made) it is one full drop */
          const R = Rm + push.v * C.LOBES.OUT, open = mine / (4 * PI * R), inside = made > 1 && P.one.v > .8 ? Math.sqrt(made / PI) : 0, r = R - open < inside ? Math.sqrt((mine + made) / PI) - R : open
          for (let j = 0; j < D.length; j++) sum[j] += so * r; continue
        }
        for (let i = 0, j; i <= last; i = j + 1) {
          j = i; while (j < last && way >> j & 1) j++
          const r = j > i ? thick(mine * (j - i + 1) / 3, (ends[j] - begins[i]) * Rm, 2) : 0, head = lean[ks[j]]
          D.forEach(([a, mine1, n, between], q) => {
            if (n < i || n > j) return
            if (i === j || (n === j && between)) { sum[q] += so * mine1; return }
            const u = clamp((a - begins[i]) / Math.max(1e-4, ends[j] - begins[i]), 0, 1), v = Math.abs(2 * u - 1)
            sum[q] += so * r * (1 + head * (2 * bend22(u) - 1)) * (1 + rim.v * (v ** 6 - .15) + belly.v * (1.3 * Math.sqrt(1 - .7 * v * v) - 1.03))
          })
        }
      }
      /* it evens itself out along the way, as much as it is one; its two ends stay as they are */
      const most = Math.max(...sum), much = smooth19(0, .5, Math.min(...fuse)), V = Float32Array.from(sum), L = V.length
      if (much > .001) for (let i = Math.min(14, Math.ceil(most * most / 22) + 2); i > 0; i--) { let p = V[L - 1]; const first = V[0]; for (let j = 0; j < L; j++) { const o = V[j]; if (closed || (j && j < L - 1)) V[j] = .25 * p + .5 * o + .25 * (j < L - 1 ? V[j + 1] : first); p = o } }
      D.forEach((d, i) => (d[1] = mix(sum[i], V[i], much))); return D
    }
    /** the end of a thread that has snapped flows back into its drop: at the head of piece k, or at the tail of the next */
    const flowsBack = (k, head, r) => {
      const q = GAP[k], s = 1 - Math.min(1, q.torn / .18); if (s <= 0) return []
      const n = (k + 1) % 3, long = s * s * q.long * .5 / Rm, a = head ? angle[k] + half[k] : angle[n] - half[n], low = mix(r * .5, 1.2, s), D = []
      for (let i = 1; i <= 6; i++) { const u = i / 6; D.push([a + (head ? 1 : -1) * long * u, low + (r - low) * (1 - u) ** 1.8]) }
      return head ? D : D.reverse()
    }
    const lay = (D, closed) => { const Q = D.map((d) => disc(d[0], d[1])); for (let i = 1; i < Q.length; i++) F.cone(...Q[i - 1], ...Q[i]); if (closed) F.cone(...Q[Q.length - 1], ...Q[0]) }

    const E = C.R + 30; F.open(-E, -E, E, E + 24 * clamp(hang.v, 0, 1), C.FINE); if (B.sign) { strokes(F); return traced(F, false) }
    /* the film */
    if (film) {
      const far = (a) => Math.min(...half.map((h, k) => Math.abs(wrap22(a - angle[k])) - h)), M = 90; let D = []
      for (let i = 0; i < M; i++) { const a = i * TAU22 / M; if (far(a) < P.reach.v) D.push([a, film]); else { if (D.length > 1) lay(D); D = [] } }
      if (D.length > 1) { lay(D, D.length === M); if (D.length < M && far(0) < P.reach.v) lay([D[D.length - 1], [TAU22, film]]) }
    }
    /* the bodies: from one torn gap to the next. Two that come near run softly into each other, less the nearer they are (then they overlap anyway) */
    const torn = [0, 1, 2].filter((k) => !GAP[k].held), softly = (k) => { const G = GAP[k].g * Rm, r = Math.min(R3[k], R3[(k + 1) % 3]); return [G, 9 * smooth19(.25 * r, 1.1 * r, G)] }; let some = !!film
    const body = (D, closed, k) => { if (some) { F.apart(); lay(D, closed); F.meet(Math.max(.5, k)) } else lay(D, closed); some = true }
    if (!torn.length) body(thread([0, 1, 2], true), true, 5)
    torn.forEach((c, n) => {
      const ks = []; let k = (c + 1) % 3; for (;;) { ks.push(k); if (!GAP[k].held) break; k = (k + 1) % 3 }
      const D = thread(ks, false), near = (n === torn.length - 1 ? [softly(c), softly(k)] : [softly(c)]).sort((a, b) => a[0] - b[0])[0]
      body([...flowsBack(c, false, D[0][1]), ...D, ...flowsBack(k, true, D[D.length - 1][1])], false, film ? 4 : near[1])
    })
    /* what hangs at its foot: a drop on a neck that gets thinner. The ring's inside stays round */
    if (hang.v > .002) {
      const there = bend22(clamp(hang.v * 1.6, 0, 1)), y0 = C.R * (1 - Math.max(0, P.foot.v)) + 7 * there - 2, h = there + 20 * drip.v, y1 = y0 + h, neck = mix(8, 2.2, clamp(drip.v, 0, 1)) * there - 4 * (1 - there) // (there: it comes out of the thread, and goes back into it)
      F.join((x, y) => { const u = clamp((y - y0) / h, 0, 1); return melt22(Math.hypot(x, y - y1) - hangs, Math.hypot(x, y - y0 - h * u) - neck - Math.max(0, hangs * .8 - neck) * u ** 3, 4) + 2.4 * Math.max(0, C.R + 2.5 - Math.hypot(x, y)) }, -hangs - 4, y0 - 6, hangs + 4, y1 + hangs, 15 * clamp(hang.v, .1, 1))
    }
    if (made > 1) sign(F, made)
    for (const d of B.fly) drop(F, d)

    return traced(F, mode !== 'load' && P.reach.v < .05)
  }
  /** Its outline and its skin. gives: what is missing, or too much, is given to all of it, as if the water rose (but not while it is being filled) */
  const traced = (F, gives) => {
    lines = F.line(lift); lines.loops = lines.loops.map((p) => skin22(p, ...C.SKIN)); lines.area = Math.abs(lines.loops.reduce((a, p) => a + p.area, 0))
    lift = gives ? clamp(lift + clamp((ALL - lines.area) / Math.max(60, lines.round), -.4, .4) * (1 - .65 ** (gone * 60)), -1.4, 1.4) : lift * .92 ** (gone * 60); return lines
  }
  /** The full drop on its way into the strokes: first it parts (each stroke's middle goes to its place), and each part runs out to both sides. What the sign does not need goes into the tile */
  const strokes = (F) => {
    const u = clamp(P.writes.v, 0, 1), e = smooth19(0, .7, u), n = STROKES.length, half = C.PEN * .66, long = STROKES.reduce((a, q) => a + q.long, 0), much = mix(ALL, 2 * half * long + n * PI * half * half, smooth19(0, 1, u)), b = mix(1, n, smooth19(.05, .5, e)), r = (-long * u + Math.sqrt((long * u) ** 2 + b * PI * much)) / (b * PI)
    STROKES.forEach(({ long, mid, part }, i) => {
      const D = part(long * (1 - u) / 2, long * (1 + u) / 2).map(([x, y]) => [x - mid[0] * (1 - e), y - mid[1] * (1 - e), r]); if (i) F.apart()
      for (let j = 1; j < D.length; j++) F.cone(...D[j - 1], ...D[j]); if (i) F.meet(mix(14, 3, e))
    })
  }
  /** What it made: its strokes are as thick as there is liquid for them */
  const sign = (F, made) => {
    const S = MADE22[C.SIGN[0]], q = B.at, one = clamp(P.one.v, 0, 1), mid = C.R * (P.fall.v - P.foot.v) / 2, pos = q.map((v) => v && [v.x.v, v.y.v + B.y + mid]), link = []; let long = 0, bodies = 1 // (the top of the ring closes a little sooner than the foot: what is in it stays in the middle of the hole)
    for (const [i, j] of S.links) {
      const a = q[i], b = q[j]; if (!a || !b || a.loose || b.loose) continue
      const g = clamp(b.g.v, 0, 1.1), end = [mix(pos[i][0], pos[j][0], g), mix(pos[i][1], pos[j][1], g)], l = Math.hypot(end[0] - pos[i][0], end[1] - pos[i][1]), lets = j === S.lets
      if (lets) { if (l > 25) B.cut = true; else if (l < 10) B.cut = false; if (B.cut) { bodies++; continue } } // from letter to sign: the second stroke comes off the first
      link.push([pos[i], end, lets ? clamp((l - 10) / 16, 0, 1) : 0]); long += l
    }
    const full = Math.sqrt(made / PI), r = mix(long < 1 ? full : (-long + Math.sqrt(long * long + bodies * PI * made)) / (bodies * PI), full, one * one)
    F.apart()
    for (const [a, b, x] of link) if (x > .02) { const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], n = Math.max(.8, r * (1 - x) ** 1.2); F.cone(...a, r, ...m, n); F.cone(...m, n, ...b, r) } else F.cone(...a, r, ...b, r)
    q.forEach((v, i) => { if (v && (v.loose || !link.length || B.cut)) { const z = v.loose ? mix(r0 * .95, r, one) : i ? r * Math.min(1, v.g.v) : r; F.cone(...pos[i], z, ...pos[i], z) } })
    F.meet(mix(5, 14, smooth19(C.R - 40, C.R - 12, B.y)))
  }
  /** A drop on its way, laid into the field */
  const drop = (F, d) => {
    let [x, y, r, lx, ly] = falls(d)
    /* where it lands it spreads along the letter instead of standing on it */
    if (d.lands) { const g = clamp(B.at[d.i].g.v, 0, 1), flat = Math.min(1, 1.6 * g); r *= Math.sqrt(1 - g) * (1 - .3 * flat); if (r < .6) return; F.apart(); F.cone(x - 5 * flat, y, r, x + 5 * flat, y, r); F.meet(7); return }
    if (r < .6) return
    const L2 = lx * lx + ly * ly, u = d.t / BUD
    F.join((px, py) => { const ex = px - x, ey = py - y, v = L2 > .01 ? clamp((ex * lx + ey * ly) / L2, 0, 1) : 0; return Math.hypot(ex - lx * v, ey - ly * v) - r * (1 - .45 * v) }, Math.min(x, x + lx) - r, Math.min(y, y + ly) - r, Math.max(x, x + lx) + r, Math.max(y, y + ly) + r, u < 1 ? 8 : 8 - 2 * smooth19(1, 1.3, u))
  }

  weigh()
  const draw = (g, x, y, size, colour) => {
    const l = lines || shape(), k = size / 132, w = 1 + P.squash.v
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(P.ox.v, P.oy.v + P.dy.v); g.scale(w, 1 / w); g.fillStyle = colour; pour22(g, l.loops); g.restore()
  }
  return {
    set, step, draw, get mode() { return mode }, get lines() { return lines }, ALL, still: C.STILL,
    /** how loud it is, 0 to 1 (yours while it listens, hers while she speaks) */ push(l) { level = Math.max(level, clamp(l, 0, 1)) },
    /** how much is there, 0 to 1 */ load(v) { share = v; if (mode === 'load') P.full.to = v },
    /** a finger touches it at x, y (1: its rim): it gives way, and a wave leaves the place */ poke(x, y) { const l = Math.hypot(x, y) || 1; P.ox.s -= x / l * 70; P.oy.s -= y / l * 70; kick(Math.atan2(x, -y), 7, .3) },
  }
}
