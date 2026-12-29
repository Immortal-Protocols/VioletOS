// Version 16: the liquid's one shape and its one law of motion, number for number the phone's (system/compositor/belly.rs, apps/open/topedge/src/cloth.rs).
// A big round body slides out of an edge of the glass, as it is, and into it again: one arc from end to end at every moment, never a straight line, never a point.
// One number says where it is: how far its lowest point is from the edge. All else follows from that, so up is down backwards.
'use strict'

/* ================================================================== THE NUMBERS (points, seconds) */
const BELLY16 = {
  TOP: { half: 180, depth: 800, sag: [72, 72], grows: [322, 540], runs: 26, leans: [10, 90] }, // sag: how far its ends are over its lowest point; leans: so far aside with a finger, at the most
  SIDE: { half: 400, depth: 360, sag: [96, 118], grows: [60, 240], runs: 34, leans: [110, 220] },
  BEHIND: [.012, 20], //                    while it is fast its ends stay a little further behind
  KEYS: 15, HERS: 11.8, UP: 16, IN: 12, OUT: 15, // how quick it goes by itself (1 / s): to the keys, over all of the glass, up again; from the side in and out
  RING: 16, EVENS: 12.5, PAST: 26, //      her ring comes after it; its own speed is evened out; it is aimed so far past the edge that nothing creeps
  OVER: 22, UNDER: 18, BOX: 52, LINE: .33, HER: [278, 164], COMES: [112, 210], NOTCH: 18, SOFTER: 14, GOES: .1, CALM: [3.5, 7.5], // room over and under her ring in the belly; where it is on her page, how large; how much longer a row's way in and out is while it is fast, and how long it takes at least; none of them is there while it is faster than a calm pull
}
const smooth16 = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t) }
const smax16 = (a, b, k) => { const most = Math.max(a, b); if (k <= 0) return most; const h = Math.max(0, (k - Math.abs(a - b)) / k); return most + h * h * h * k / 6 }
const behind16 = (v) => { const [s, m] = BELLY16.BEHIND, x = Math.abs(v) * s; return m * x / (m + x) }
const lean16 = (E, aside) => E.leans[0] * aside / (E.leans[1] * .5 + Math.abs(aside))
const sags16 = (E, b) => E.sag[0] + (E.sag[1] - E.sag[0]) * smooth16(E.grows[0], E.grows[1], b.tip) + b.more
/** How far in it is at `along`, from the edge's beginning */
const at16 = (E, b, along) => { if (b.tip <= 0) return 0; const u = (along - E.half - b.off) / E.half; return smax16(b.tip - sags16(E, b) * u * u, 0, Math.min(E.runs, b.tip * .8)) }

/** How it goes by itself: it sets off as softly as it arrives. Its place, its speed and its push all go on without a break (three equal poles), and thrown it stops short */
const glide16 = (from, to, speed, quick, push = 0) => { const way = to - from, far = Math.max(1, Math.abs(way)), towards = speed * way > 0, w = Math.min(46, Math.max(quick, towards ? 2 * Math.abs(speed) / far : Math.min(650, Math.abs(speed)) / 18)), most = towards ? .5 * w * far : 650; let v = Math.max(-most, Math.min(most, speed)), a = push
  return { to, get speed() { return v }, get push() { return a }, step(at, dt) { const y = at - to, b = v + w * y, c = .5 * (a + 2 * w * v + w * w * y), e = Math.exp(-w * dt), p = y + (b + c * dt) * dt, q = b + 2 * c * dt; v = e * (q - w * p); a = e * (2 * c - 2 * w * q + w * w * p); return to + e * p }, over: (at) => Math.abs(at - to) < .03 && Math.abs(v) < 1 } }

/** The body, and what lies in it. draw(b): b = { tip, off, more, ring: [how far her ring is on its way, how far to the middle], on } */
const body16 = (E, draw, { ringTo = () => [0, 0], out = BELLY16.UP } = {}) => { const B = BELLY16, b = { tip: 0, off: 0, more: 0, ring: [0, 0], on: false }, rv = [0, 0]; let raf = 0, last = 0, way = null, held = false, was = 0, off = 0, ov = 0, ends = []
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1); last = now
    if (way) { b.tip = way.step(b.tip, dt); if (way.over(b.tip)) { b.tip = way.to; way = null } }
    const n = Math.ceil(dt / .004), h = dt / n; for (let i = 0; i < n; i++) { ov += (584 * (off - b.off) - 48.3 * ov) * h; b.off += ov * h }
    b.more += (behind16((b.tip - was) / dt) - b.more) * (1 - Math.exp(-dt * B.EVENS)); was = b.tip; if (b.more < .03) b.more = 0
    const to = ringTo(b); for (let k = 0; k < 2; k++) { for (let i = 0; i < n; i++) { rv[k] += (B.RING * B.RING * (to[k] - b.ring[k]) - 2 * B.RING * rv[k]) * h; b.ring[k] += rv[k] * h } if (Math.abs(to[k] - b.ring[k]) < .0008 && Math.abs(rv[k]) < .01) { b.ring[k] = to[k]; rv[k] = 0 } }
    if (!held && way && way.to < 0 && b.tip <= .3) { b.tip = 0; b.more = 0; b.off = 0; ov = 0; way = null; b.on = false; b.ring = [0, 0]; rv[0] = rv[1] = 0 }
    if (way && way.to > E.depth && b.tip >= E.depth + E.sag[1] + b.more) { b.tip = E.depth + E.sag[1] + b.more; way = null }
    draw(b); if (way || held || b.more || Math.abs(off - b.off) > .02 || Math.abs(ov) > .5 || to.some((t, k) => t !== b.ring[k])) wake(); else { const e = ends; ends = []; e.forEach((f) => f()) } }
  const wake = () => { if (!raf) raf = requestAnimationFrame(frame) }, start = () => { if (!raf) { last = performance.now(); wake() } }
  const api = { b, get held() { return held }, get speed() { return way ? way.speed : 0 },
    hold(tip, aside = 0) { held = true; way = null; b.on = true; b.tip = Math.max(0, tip); off = lean16(E, aside); start() },
    go(to, quick, speed = 0) { const v = way && !held ? way.speed : speed, a = way && !held ? way.push : 0; held = false; b.on = true; off = 0; if (still) { b.tip = Math.max(0, to < 0 ? 0 : to); b.on = to > 0; b.ring = ringTo(b); draw(b); return api } way = glide16(b.tip, to, v, quick, a); start(); return api },
    all: (v = 0) => api.go(E.depth + E.sag[1] + B.PAST, E === B.TOP ? B.HERS : B.IN, v), away: (v = 0) => api.go(-B.PAST, out, v),
    set(tip) { held = false; way = null; was = b.tip = tip; b.more = 0; b.off = off = ov = 0; b.on = tip > 0; b.ring = ringTo(b); rv[0] = rv[1] = 0; draw(b); return api }, rest: (f) => (way || held ? ends.push(f) : f()), busy: () => !!(way || held), draw: () => draw(b) }
  return api }

/** What hangs from the top by itself (the drop round the camera, a word), as deep as it is at dx beside its middle. `meets`: how far what is pulled has come down behind it */
const hangs16 = (s, dx, meets = 0) => { dx = Math.abs(dx); const r = Math.min(s.r, s.w, s.h), k = Math.max(.1, Math.min(s.k, s.h - r)); let y = 0; if (dx <= s.w - r) y = s.h; else if (dx < s.w) { const d = dx - (s.w - r); y = s.h - r + Math.sqrt(Math.max(0, r * r - d * d)) } else if (dx < s.w + k) { const d = s.w + k - dx; y = k - Math.sqrt(Math.max(0, k * k - d * d)) } if (!meets) return y; const wide = s.h * (1 - smooth16(s.w * .5, s.w + 64, dx)); return mix(y, Math.max(y * (1 - meets), wide), meets) }
/** The line of what is pulled down from the top, as a path; form: another line than the arc, to compare (436, 437) */
const topPath16 = (b, small, form = at16) => { const m = small && small.w < 40 ? smooth16(4, 30, b.tip) : 0; let d = 'M-10 -10'; for (let x = -10; x <= 370; x += b.tip < 90 ? .75 : 2) { const y = form(BELLY16.TOP, b, x), s = small ? hangs16(small, x - small.x, m) : 0; d += `L${x} ${(s <= 0 || y > small.h + 20 ? Math.max(y, s) : smax16(y, s, Math.max(.01, Math.min(y, s, 14)))).toFixed(2)}` } return d + 'L370 -10Z' }
/** The same from the right side */
const sidePath16 = (b) => { let d = 'M372 -10'; for (let y = -10; y <= 810; y += 3) d += `L${(360 - at16(BELLY16.SIDE, b, y)).toFixed(2)} ${y}`; return d + 'L372 810Z' }
/** 436: a wide wave; 437: the page keeps round corners under it, as before version 14 */
const wave16 = (E, b, x) => { const u = Math.min(1, Math.abs(x - 180 - b.off) / 180); return smax16(b.tip - 58 * (1 - Math.cos(Math.PI * u)) / 2 - b.more * u * u, 0, Math.min(26, b.tip * .8)) }
const corner16 = (E, b, x) => { const a = Math.abs(x - 180 - b.off), R = 46, bell = b.tip - 54 + 54 * Math.cos(Math.min(1, a / 176) * Math.PI / 2) ** 2, d = Math.min(R, Math.abs(x - 180) - (180 - R)); return smax16(bell + (d > 0 ? R - (R ** 2.4 - Math.max(0, d) ** 2.4) ** (1 / 2.4) : 0), 0, Math.min(26, b.tip * .8)) }
