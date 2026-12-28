// Version 12, laws L3 and L4: shapes, and what stands in them. First the numbers, then the maths without a page in it, then the drawing.
// Lengths are points on the 360 × 800 glass, times seconds unless it says ms. A spring is [response, damping]: Apple's two; damping 1 does not swing.
'use strict'

/* ================================================================== THE NUMBERS */
const SHAPE12 = {
  // L3. What opens, closes or comes out of something: its place goes first, its size follows. Neither passes its end
  PLACE: [.18, 1],
  SIZE: [.30, 1],
  ROUNDER: .55, //        half way there the corner is this share of the way to a full round (1 = a capsule); at both ends it is the shape's own
  // L4. What stands in it comes by itself, part by part, once the shape is this far; it leaves first
  INSIDE: { AT: .6, BLUR: 6, FROM: .92, IN: 260, OUT: 120, EACH: 34, EASE: 'cubic-bezier(.2,.8,.2,1)' }, // (ms; EACH: from one part to the next)
  // one thing in the place of another (a sign, a word on a key): both on the same spot, at the same time
  SWAP: { FROM: .6, BLUR: 6, MS: 200, EASE: 'cubic-bezier(.3,.6,.2,1)' },
  LINE: { WIDE: .5, WHITE: .09, FROM: 17, TO: 26 }, // the edge of black on a dark page: half a point, white at 9 %; from this half width on, all there at that
}
// L5. One scale of dark for everything: the agent, the liquid, Home, Settings, pop-ups, the keyboard
const DARK12 = { BLACK: '#000000', BOX: '#171717', KEY: '#232323', DOWN: '#303030', WORDS: '#ececec', SECOND: '#9a9a9a', HINT: '#737373' }

/** The typeface is there: nothing is measured before */
let face12 = false; const fonts12 = Promise.all([document.fonts.load('300 28px Inter'), document.fonts.load('400 16px Inter')]).then(() => (face12 = true))
/* ================================================================== THE MATHS */
/** One value on a spring, solved exactly: v where it is, to where it goes, s its speed */
const solve12 = (p, dt, near = .004) => { const [resp, damp] = p.k, w = (2 * Math.PI) / resp, a = w * damp, d = p.v - p.to, e = Math.exp(-a * dt); let x, v
  if (damp < 1) { const b = w * Math.sqrt(1 - damp * damp), c = (p.s + a * d) / b, S = Math.sin(b * dt), C = Math.cos(b * dt); x = d * C + c * S; v = (c * b - a * d) * C - (a * c + d * b) * S } else { const c = p.s + w * d; x = d + c * dt; v = c - w * x }
  p.v = p.to + x * e; p.s = v * e; if (Math.abs(p.v - p.to) < near && Math.abs(p.s) < near * 14) { p.v = p.to; p.s = 0 } }
/** Values that live on springs. m.to({ x: 40 }, [response, damping], { x: speed }), m.set({ x: 4 }), m.x, m.speed('x'), m.goal('x'), m.rest(fn) once all is still.
 *  Always from where they are, with the speed they have: nothing starts anew when it is caught on its way. It draws only while something moves */
const live12 = (from, draw) => { const P = {}, m = {}; let raf = 0, last = 0, ends = []; for (const k in from) { P[k] = { v: from[k], to: from[k], s: 0, k: [.3, 1] }; Object.defineProperty(m, k, { get: () => P[k].v, enumerable: true }) }
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1); last = now; let busy = false; for (const k in P) { const p = P[k]; if (p.v === p.to && !p.s) continue; solve12(p, dt, Math.abs(p.to - p.f || 1) > 4 ? .02 : .0008); if (p.v !== p.to || p.s) busy = true } draw(m); if (busy) wake(); else if (ends.length) { const e = ends; ends = []; e.forEach((f) => f()) } }
  const wake = () => { if (!raf) raf = requestAnimationFrame(frame) }
  m.set = (t) => { for (const k in t) { const p = P[k]; p.v = p.to = t[k]; p.s = 0 } draw(m); return m }
  m.to = (t, spring = [.3, 1], speed) => { if (still) { m.set(t); ends.splice(0).forEach((f) => f()); return m } for (const k in t) { const p = P[k]; p.f = p.v; p.to = t[k]; p.k = spring; if (speed && speed[k] !== undefined) p.s = speed[k] } if (!raf) { last = performance.now(); wake() } return m }
  m.hold = (t) => { for (const k in t) { const p = P[k]; p.v = p.to = t[k]; p.s = 0 } if (!raf) { last = performance.now(); wake() } return m } // under a finger: there at once, drawn with the next frame
  m.stop = (...ks) => { for (const k of ks.length ? ks : Object.keys(P)) { P[k].to = P[k].v; P[k].s = 0 } return m }
  m.speed = (k) => P[k].s; m.goal = (k) => P[k].to; m.busy = () => Object.values(P).some((p) => p.v !== p.to || p.s); m.rest = (f) => { m.busy() ? ends.push(f) : f(); return m }; m.draw = () => draw(m); return m }
/** L3's corner: r0 at the beginning, r1 at the end, rounder between them. w, h: the shape as it is now; q: how far it is, 0 to 1 */
const corner12 = (r0, r1, q, w, h) => { q = clamp(q, 0, 1); const r = mix(r0, r1, q); return r + (Math.min(w, h) / 2 - r) * SHAPE12.ROUNDER * 4 * q * (1 - q) * (Math.min(w, h) / 2 > r ? 1 : 0) }
/** A box with Apple's corners, as an svg path */
const boxPath12 = (x, y, w, h, r) => path11(outline11(x, y, w, h, r))
/** The same, n: 2.64 Apple's curve, 2 a circle; R: how long the bend is */
const bendPath12 = (x, y, w, h, R, n) => { R = Math.min(R, w / 2, h / 2); const p = [], q = (t) => Math.sign(t) * Math.abs(t) ** (2 / n); for (const [cx, cy, a] of [[x + R, y + R, 2], [x + w - R, y + R, 3], [x + w - R, y + h - R, 0], [x + R, y + h - R, 1]]) for (let i = 0; i <= 10; i++) { const t = (a + i / 10) * Math.PI / 2; p.push([cx + R * q(Math.cos(t)), cy + R * q(Math.sin(t))]) } return path11(p) }
/** 0 before a, 1 after b, softly between */
const ramp12 = (v, a, b) => { const u = clamp((v - a) / (b - a), 0, 1); return u * u * (3 - 2 * u) }
/** fn(0 … 1) over ms; for what no finger touches */
const tween12 = (ms, fn) => new Promise((ok) => { if (still) { fn(1); return ok() } const t0 = performance.now(), f = (n) => { const t = clamp((n - t0) / ms * (window.slow12 || 1), 0, 1); fn(t); t < 1 ? requestAnimationFrame(f) : ok() }; fn(0); requestAnimationFrame(f) })
/** past an end: x points pulled become this many, never more than room */
const give12 = (x, room) => (x * room * .55) / (room + .55 * Math.abs(x))

/* ================================================================== THE DRAWING */
/** L4: parts come into a shape one after the other, and leave together */
const come12 = (els, { wait = 0, each = SHAPE12.INSIDE.EACH, from = SHAPE12.INSIDE.FROM } = {}) => { const I = SHAPE12.INSIDE; [...els].forEach((e, i) => { e.getAnimations().forEach((a) => a.id === 'in12' && a.cancel()); e.style.opacity = ''; e.style.visibility = ''; if (still) return; e.animate([{ opacity: 0, filter: `blur(${I.BLUR}px)`, scale: from }, { opacity: 1, filter: 'blur(0px)', scale: 1 }], { duration: I.IN, delay: wait + i * each, easing: I.EASE, fill: 'backwards', id: 'in12' }) }) }
const go12 = (els, ms = SHAPE12.INSIDE.OUT) => Promise.all([...els].map((e) => { const o = +getComputedStyle(e).opacity; e.getAnimations().forEach((a) => a.id === 'in12' && a.cancel()); if (still) { e.style.opacity = 0; return } const a = e.animate([{ opacity: o, filter: 'blur(0px)' }, { opacity: 0, filter: `blur(${SHAPE12.INSIDE.BLUR}px)` }], { duration: ms, easing: 'ease-in', fill: 'forwards', id: 'in12' }); return a.finished.catch(() => {}) }))
/** One thing in the place of another, on the ground that stays. host is a grid; what stands in it lies on one spot */
const swap12 = (host, html, { from = SHAPE12.SWAP.FROM, ms = SHAPE12.SWAP.MS } = {}) => { const W = SHAPE12.SWAP, old = [...host.children].filter((e) => !e._going), e = document.createElement('span'); e.className = 'zin'; e.innerHTML = html; if (old.length === 1 && old[0]._html === html) return old[0]; e._html = html; host.append(e)
  for (const o of old) { o._going = 1; if (still) { o.remove(); continue } o.animate([{ opacity: 1, filter: 'blur(0px)', scale: 1 }, { opacity: 0, filter: `blur(${W.BLUR}px)`, scale: from }], { duration: ms, easing: W.EASE, fill: 'forwards' }).finished.then(() => o.remove(), () => o.remove()) } if (!still && old.length) e.animate([{ opacity: 0, filter: `blur(${W.BLUR}px)`, scale: from }, { opacity: 1, filter: 'blur(0px)', scale: 1 }], { duration: ms, easing: W.EASE }); return e }
