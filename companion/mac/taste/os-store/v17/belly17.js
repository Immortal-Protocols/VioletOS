// Version 17: the liquid is something one takes hold of. Out of an edge of the glass comes a tongue with a full round head, wide shoulders that run off to both ends,
// and the page under it keeps its round corners (437, pulled long). It forms as it is pulled, and settles, calm and wide, when the hand holds still.
// The same numbers as the phone's (system/compositor/belly.rs). How it goes by itself is version 16's (glide16).
'use strict'
/* calm, pulled: how long the tongue is and half its width; first, full: how wide it begins, and from which depth on it has all its width; skew, tilt: beside the middle one flank is steeper and one
   shoulder lower; belly: how full its head is; bows: how much the shoulders fall off to the ends; round: the page's corners, from the glass's own on; leans: so far aside with a finger, at the most (points) */
const TOP17 = { half: 180, depth: 800, first: .62, full: 170, skew: 2, tilt: 110, belly: .16, bows: 10, round: [49.5, 54], leans: [24, 90], calm: [54, 176], pulled: [140, 200] }
const SIDE17 = { half: 400, depth: 360, first: .5, full: 200, skew: .6, tilt: 60, belly: .16, bows: 34, round: [49.5, 54], leans: [3000, 6000], calm: [70, 330], pulled: [124, 340] }
const PULL17 = { CALM: [2.8, 5], HALF: 2.2, FORMS: .11, SETTLES: .17, LETS: .08, RISES: 13, PAST: 40 } // the keys come as it is this calm (of `more`); at so much of it half of the tongue is there; over so many seconds it forms, settles in a hand that holds still, and settles once it is let go; how quick her ring rises to its place (1 / s); so far past all of the glass it is aimed, so that its shoulders do not linger
/** How much of a tongue it is, 0 to 1. more: how fast it goes, as one small number (behind16) */
const pull17 = (more) => { const q = (more / PULL17.HALF) ** 2; return q / (1 + q) }
const smin16 = (a, b, k) => -smax16(-a, -b, k), hill17 = (u, full) => { u = Math.abs(u); if (u >= 1) return 0; return (1 + Math.cos(u * (1 - full * (1 - u * u)) * Math.PI)) / 2 }
const round17 = (d, R) => { d = Math.min(R, d); return d > 0 ? R - (R ** 2.4 - d ** 2.4) ** (1 / 2.4) : 0 }
const ALL17 = (E) => E.depth + E.calm[0] + E.bows + 6
/** Near the other side of the glass it gets calm again: the shoulders catch up */
const own17 = (E, b) => b.pull * (1 - smooth16(.6 * E.depth, ALL17(E), b.tip))
const long17 = (E, b) => smin16(b.tip, mix(E.calm[0], E.pulled[0], own17(E, b)), 60)
/** How far in it is at `s`, from the edge's beginning. b: { tip: its furthest point, off: how far beside the middle that is, pull: how much of a tongue it is, 0 to 1 } */
const at17 = (E, b, s) => { if (b.tip <= 0) return 0; const long = long17(E, b), base = b.tip - long, runs = Math.min(26, b.tip * .8), dry = runs * (1 - smooth16(0, 40, base)), there = smooth16(0, 90, base), w = mix(E.calm[1], E.pulled[1], own17(E, b)) * mix(E.first, 1, smooth16(0, E.full, b.tip))
  const v = s - E.half - b.off, k = b.off / E.half, wide = Math.max(40, w * (v > 0 ? 1 - E.skew * k : 1 + E.skew * k)), h = hill17(v / wide, E.belly), u = v / E.half, R = mix(...E.round, smooth16(0, 60, base))
  return Math.max(0, smax16(base - (1 - h) * (dry + there * (E.bows * u * u - E.tilt * k * Math.sin(clamp(u * 1.2, -1.4, 1.4)))) + long * h, 0, runs)) + round17(Math.abs(s - E.half) - (E.half - R), R) * smooth16(0, 14, base) }
/** From the side its head stands where the finger is, all but, and leans to the middle the further in it is drawn */
const stands17 = (E, aside, line) => lean16(E, aside) * (E.half === 400 ? mix(1, .7, smooth16(60, 360, line)) : 1)
/** All of the glass is under it */
const whole17 = (E, b) => b.tip - long17(E, b) - E.bows >= E.depth

/** The body, and what lies in it. draw(b): b = { tip, off, pull, more, ring: how far her ring is on its way to her page, on } */
const body17 = (E, draw, { ringTo = () => 0, out = BELLY16.UP } = {}) => { const B = BELLY16, P = PULL17, b = { tip: 0, off: 0, pull: 0, more: 0, ring: 0, on: false }; const side = E.half === 400; let raf = 0, last = 0, way = null, held = false, was = 0, off = 0, ov = 0, rv = 0, ends = [], from = [0, 0]
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1); last = now
    if (way) { b.tip = way.step(b.tip, dt); if (way.over(b.tip)) { b.tip = way.to; way = null } }
    const n = Math.ceil(dt / .004), h = dt / n; for (let i = 0; i < n; i++) { ov += (584 * (off - b.off) - 48.3 * ov) * h; b.off += ov * h }
    /* from the side: on its way over the glass it goes to the middle, on its way back into the edge it stays where the hand had it */
    if (side && !held) { b.off = off = from[1] * (1 - smooth16(from[0], ALL17(E), b.tip)); ov = 0 }
    /* the tongue forms with its speed, and settles */
    const g = behind16((b.tip - was) / dt); was = b.tip; b.more += (g - b.more) * (1 - Math.exp(-dt / (g > b.more ? P.FORMS : held ? P.SETTLES : P.LETS))); if (!g && b.more < .03) b.more = 0; b.pull = pull17(b.more)
    const to = ringTo(b); for (let i = 0; i < n; i++) { rv += (P.RISES * P.RISES * (to - b.ring) - 2 * P.RISES * rv) * h; b.ring += rv * h } if (Math.abs(to - b.ring) < .0008 && Math.abs(rv) < .01) { b.ring = to; rv = 0 }
    if (!held && way && way.to > E.depth && whole17(E, b)) { b.tip = was = ALL17(E); b.more = b.pull = 0; way = null }
    if (!held && way && way.to < 0 && b.tip <= .3) { Object.assign(b, { tip: 0, off: 0, pull: 0, more: 0, ring: 0, on: false }); ov = rv = 0; way = null }
    draw(b); if (way || held || b.more || b.pull || Math.abs(off - b.off) > .02 || Math.abs(ov) > .5 || to !== b.ring) wake(); else { const e = ends; ends = []; e.forEach((f) => f()) } }
  const wake = () => { if (!raf) raf = requestAnimationFrame(frame) }, start = () => { if (!raf) { last = performance.now(); wake() } }
  const api = { b, get held() { return held }, get speed() { return way ? way.speed : 0 },
    hold(tip, aside = 0) { if (side && !b.on) b.off = stands17(E, aside, tip); held = true; way = null; b.on = true; b.tip = Math.max(0, tip); off = stands17(E, aside, tip); start() },
    go(to, quick, speed = 0) { const v = way && !held ? way.speed : speed, a = way && !held ? way.push : 0; held = false; b.on = true; off = 0; from = [Math.min(b.tip, ALL17(E) - 60), side ? b.off : 0]; if (still) { b.tip = clamp(to, 0, ALL17(E)); b.on = to > 0; b.pull = 0; b.ring = ringTo(b); draw(b); return api } way = glide16(b.tip, to, v, quick, a); start(); return api },
    all: (v = 0) => api.go(ALL17(E) + PULL17.PAST, E === SIDE17 || E.half === 400 ? B.IN : B.HERS, v), away: (v = 0) => api.go(-B.PAST, out, v),
    set(tip) { held = false; way = null; from = [0, 0]; was = b.tip = tip; Object.assign(b, { off: 0, pull: 0, more: 0, on: tip > 0 }); off = ov = rv = 0; b.ring = ringTo(b); draw(b); return api }, rest: (f) => (way || held ? ends.push(f) : f()), busy: () => !!(way || held), draw: () => draw(b) }
  return api }
/** The line of what is pulled down from the top, as a path; what hangs there by itself (the drop round the camera, a word) flows into it */
const topPath17 = (E, b, small) => { const m = small && small.w < 40 ? smooth16(4, 30, b.tip) : 0; let d = 'M-10 -10'; for (let x = -10; x <= 370; x += b.tip < 90 ? .75 : 1.5) { const y = at17(E, b, clamp(x, 0, 360)), s = small ? hangs16(small, x - small.x, m) : 0; d += `L${x} ${(s <= 0 || y > small.h + 20 ? Math.max(y, s) : smax16(y, s, Math.max(.01, Math.min(y, s, 14)))).toFixed(2)}` } return d + 'L370 -10Z' }
const sidePath17 = (E, b) => { let d = 'M372 -10'; for (let y = -10; y <= 810; y += 2.5) d += `L${(360 - at17(E, b, clamp(y, 0, 800))).toFixed(2)} ${y}`; return d + 'L372 810Z' }
