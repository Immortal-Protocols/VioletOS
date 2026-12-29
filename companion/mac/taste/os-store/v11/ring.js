// Version 11: Violet's ring. The numbers, then the maths without a page in it (dots with a place, a size and a light), then the drawing.
// All lengths are shares of the ring's size (the side of its box), times seconds, light 0 to 1.
'use strict'

/* ================================================================== THE NUMBERS */
const RG11 = {
  R: .33, //               the circle the dots stand on
  // small (up to 40 points) it is twelve even round dots; from 90 on it is ninety-six with dust round them; between the two the others come up
  FEW: 12, MANY: 96, DUST: 90, SMALL: 40, LARGE: 90,
  DOT: [.088, .0138], //   how wide a dot is, small and large
  BLEND: 5, //             one state goes over into the next: this fast (1 / s), no state ever starts anew
  idle: { BREATH: .032, EVERY: 5.2, TURN: 1 / 26 }, //                    it breathes, once in 5.2 s, and turns once in 26 s
  think: { ROUND: 1.7, TAIL: 1.9, LOW: .22, OUT: .05, TURN: 1 / 14 }, //  a wave of light goes round it in 1.7 s: its tail 1.9 rad long, the rest at .22; where it is, the dots stand .05 further out
  listen: { OUT: .30, TRAVEL: .7, TURN: 1 / 20 }, //                      the voice comes in at the foot and runs up both sides in .7 s: loud, the dots stand .3 of the radius further out
  speak: { SWELL: .13, WAVE: .045, LOBES: 3, TURN: 1 / 12 }, //           every word swells all of it by up to .13; a wave of three goes round
  work: { TURN: 1 / 3.6, FROM: 1.75, IN: 1.9, STREAM: 26, SWIRL: 1.15 }, // it turns once in 3.6 s, and 26 dots stream in from 1.75 radii, each for 1.9 s, on a bow
  load: { ROUND: 1.15, LONG: 2.5, LOW: .16 }, //                          an arc runs round: something is being fetched
  hand: { EVERY: 2.6, KNOCK: .07 }, //                                    it waits for you: two small knocks, then still
  LEVEL: [14, 4.5], //     how fast it follows a voice up and down (1 / s)
}

/* ================================================================== THE MATHS */
const TAU11 = Math.PI * 2, mix11r = (a, b, k) => a + (b - a) * k, cl11 = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v)), sm11 = (v) => { v = cl11(v); return v * v * (3 - 2 * v) }
/** A ring. set(mode), push(level 0..1) while something is heard or said, step(dt), dots(size) → [x, y, radius, light, …] from its middle, in points. */
const ringOf11 = (seed = 7) => { let q = seed * 7919 + 13; const rnd = () => (q = (q * 16807) % 2147483647) / 2147483647, N = RG11.MANY, modes = ['idle', 'think', 'listen', 'speak', 'work', 'load', 'hand'], w = Object.fromEntries(modes.map((m) => [m, m === 'idle' ? 1 : 0]))
  const main = Array.from({ length: N }, (_, i) => ({ a: i / N * TAU11, few: i % (N / RG11.FEW) === 0, o: (rnd() - .5) * .07, s: .8 + rnd() * .55, p: rnd() * TAU11, v: .7 + rnd() * .6 })), dust = Array.from({ length: RG11.DUST }, () => ({ a: rnd() * TAU11, o: (rnd() + rnd() - 1) * .17, s: .4 + rnd() * .4, p: rnd() * TAU11, v: .5 + rnd() })), stream = Array.from({ length: RG11.work.STREAM }, (_, i) => ({ at: i / RG11.work.STREAM, a: rnd() * TAU11, s: .8 + rnd() * .5 }))
  let mode = 'idle', level = 0, heard = 0, spin = 0, t = 0, acc = 0, head = 0; const past = new Float32Array(64), out = []
  const at = (u) => { const f = cl11(u) * 62, i = Math.floor(f), k = f - i, g = (n) => past[(head - 1 - n + 128) % 64]; return mix11r(g(i), g(i + 1), k) }
  const o = { get mode() { return mode }, set(m) { mode = { build: 'work' }[m] || (modes.includes(m) ? m : 'idle') }, push(l) { level = Math.max(level, cl11(l)) }, get level() { return heard }, get weights() { return w },
    step(dt) { dt = cl11(dt, 0, .05); t += dt; const [up, down] = RG11.LEVEL; heard += (level - heard) * (1 - Math.exp(-dt * (level > heard ? up : down))); level *= Math.exp(-dt * 5); const b = 1 - Math.exp(-dt * RG11.BLEND); let turn = 0; for (const m of modes) { w[m] += ((m === mode ? 1 : 0) - w[m]) * b; turn += w[m] * (RG11[m].TURN || 0) } spin += dt * turn * TAU11; acc += dt; const every = RG11.listen.TRAVEL / 62; while (acc > every) { past[head] = heard; head = (head + 1) % 64; acc -= every } },
    /** few: 1 all twelve, 0 all of them */
    dots(size) { const few = 1 - sm11((size - RG11.SMALL) / (RG11.LARGE - RG11.SMALL)), R0 = size * RG11.R, r0 = size * mix11r(RG11.DOT[1], RG11.DOT[0], few) / 2, W = w; let n = 0; const add = (x, y, r, l) => { if (l < .012 || r < .05) return; out[n++] = x; out[n++] = y; out[n++] = r; out[n++] = cl11(l) }
      const breath = 1 + RG11.idle.BREATH * Math.sin(t / RG11.idle.EVERY * TAU11) * (1 - .6 * (W.work + W.listen)), k = (t % RG11.hand.EVERY), knock = W.hand * RG11.hand.KNOCK * (Math.exp(-((k - .18) ** 2) / .006) + .7 * Math.exp(-((k - .46) ** 2) / .008)), R = R0 * breath * (1 + knock + W.speak * RG11.speak.SWELL * heard)
      const h1 = t / RG11.think.ROUND * TAU11, h2 = t / RG11.load.ROUND * TAU11, one = (a, off, s, l, grain) => { const c = Math.cos(a), si = Math.sin(a), up = Math.abs(Math.atan2(c, si)) / Math.PI // 0 at the foot, 1 at the top
        const back = (((h1 - a) % TAU11) + TAU11) % TAU11, wave = Math.max(Math.exp(-back / (RG11.think.TAIL * .5)), Math.exp(-((TAU11 - back) ** 2) * 9)), bl = (((h2 - a) % TAU11) + TAU11) % TAU11, arc = bl < RG11.load.LONG ? Math.min(1, bl / .12) * (1 - bl / RG11.load.LONG) ** .7 : 0
        const voice = at(up), lob = Math.sin(RG11.speak.LOBES * a - t * 3.1), light = l * (W.idle * .86 + W.hand * .92 + W.listen * (.74 + .26 * voice) + W.speak * (.8 + .2 * heard) + W.work * .92 + W.think * (RG11.think.LOW + (1 - RG11.think.LOW) * wave) + W.load * (RG11.load.LOW + (1 - RG11.load.LOW) * arc))
        const r = R * (1 + off * (1 + W.listen * voice * 1.6) + W.think * RG11.think.OUT * wave + W.listen * RG11.listen.OUT * voice * (grain ? .7 + .6 * Math.abs(off) * 6 : 1) + W.speak * RG11.speak.WAVE * lob * (.35 + heard)); add(c * r, si * r, s * (1 + W.think * .35 * wave + W.load * .2 * arc + W.listen * .3 * voice + W.speak * .22 * heard), light) }
      for (const d of main) { const extra = d.few ? 1 : 1 - few; if (extra < .02) continue; const live = 1 - few; one(d.a + spin * mix11r(1, .9 + .2 * d.v, live * .4), live * (d.o + .012 * Math.sin(t * 1.3 * d.v + d.p)), r0 * mix11r(d.s, 1, few), extra * (1 - live * .25 * (1 + Math.sin(t * .9 * d.v + d.p * 3)) / 2), 1) }
      if (few < .6) for (const d of dust) one(d.a - spin * .5 * d.v + .1 * Math.sin(t * .3 * d.v + d.p), d.o * (1 + .2 * Math.sin(t * .7 * d.v + d.p)), r0 * d.s, (1 - few / .6) * .5 * (.6 + .4 * Math.sin(t * d.v + d.p)), 1)
      if (W.work > .02) { const S = RG11.work, step = few > .5 ? 4 : 1; for (let i = 0; i < stream.length; i += step) { const d = stream[i], way = t / S.IN + d.at + d.a * .02, u = way % 1, e = 1 - (1 - u) ** 1.7, r = R * mix11r(S.FROM, 1, e), a = d.a + Math.floor(way) * 2.4 + spin + S.SWIRL * (e - 1); add(Math.cos(a) * r, Math.sin(a) * r, r0 * d.s * mix11r(.7, 1.1, e), W.work * Math.min(1, u * 3.2) * (1 - sm11((u - .86) / .14)) * .95) } }
      out.length = n; return out } }
  return o }

/* ================================================================== THE DRAWING */
const paint11r = (g, e, x, y, size, colour) => { const d = e.dots(size); g.fillStyle = colour; for (let i = 0; i < d.length; i += 4) { g.globalAlpha = d[i + 3]; g.beginPath(); g.arc(x + d[i], y + d[i + 1], d[i + 2], 0, TAU11); g.fill() } g.globalAlpha = 1 }
// every ring on this page is this one: the mark <os-ring> asks createRing for what it draws, and its light may stand over its box
createRing = (canvas) => { const e = ringOf11(1 + Math.floor(Math.random() * 40)), g = canvas.getContext('2d'), calm = matchMedia('(prefers-reduced-motion: reduce)').matches; let raf = 0, last = 0, shown = 0, set = 0
  const frame = (now) => { raf = 0; const box = canvas.parentElement; if (box && !set) { set = 1; canvas.style.cssText += ';position:absolute;left:-50%;top:-50%;width:200%;height:200%;max-width:none;pointer-events:none'; if (getComputedStyle(box).position === 'static') box.style.position = 'relative' } const w = canvas.clientWidth / 2, dpr = Math.min(3, devicePixelRatio || 1); if (!w) { raf = requestAnimationFrame(frame); return } const px = Math.round(w * 2 * dpr); if (canvas.width !== px) canvas.width = canvas.height = px
    e.step(last ? (now - last) / 1000 : 1 / 60); last = now; g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, w * 2, w * 2); paint11r(g, e, w, w, w, getComputedStyle(canvas).color); if (!calm || shown++ < 3) raf = requestAnimationFrame(frame) }
  return { engine: e, set(m) { e.set(m); shown = 0; if (!raf) { last = 0; raf = requestAnimationFrame(frame) } }, push(l) { e.push(l) }, start() { if (!raf) { last = 0; raf = requestAnimationFrame(frame) } }, stop() { cancelAnimationFrame(raf); raf = 0 }, form() {}, resize() {} } }
