// Version 25: how everything moves (the owner, 28 December: "often the settling on them is too harsh and not really smooth. smooth doesn't mean longer or less easing it means more precise and adjusted easing curves").
// moves22 has the same words as before (v22/kit22.js; here moves22old). Only its law is another:
//   - It sets off from nothing. A spring pushes hardest in its first picture (34 % of its top speed at once). Here the push itself needs a moment to build up: a third pole beside the spring's two.
//   - It is as long as it was: the spring is stiffer by so much that nine tenths of the way are done at the same moment.
//   - It comes to rest. From where a steady braking is there sooner than the law's own tail, it brakes steadily, and stands with no speed left: it neither creeps nor stops dead.
'use strict'
const LAW25 = 5.322 / 3.890
const step25 = (p, dt, near) => {
  if (p.br) { const s = Math.abs(p.s), t = s / p.br; if (t <= dt || (p.v - p.to) * p.s >= 0) { p.v = p.to; p.s = p.a = p.br = 0 } else { const d = Math.sign(p.s); p.v += d * (s * dt - p.br * dt * dt / 2); p.s = d * (s - p.br * dt) } return }
  const z = p.k[1], w = 2 * Math.PI / p.k[0] * (z >= 1 ? LAW25 : 1.28), q = w, x = p.v - p.to
  p.a += (-(q + 2 * z * w) * p.a - (w * w + 2 * z * w * q) * p.s - q * w * w * x) * dt; p.s += p.a * dt; p.v += p.s * dt
  const r = p.v - p.to; if (z >= 1 && Math.abs(r) <= near && r * p.s < 0 && Math.abs(p.s) > near) p.br = p.s * p.s / (2 * Math.abs(r))
}
const moves22 = (from, draw) => {
  const P = {}, m = { at: {} }; let raf = 0, last = 0, ends = []
  for (const k in from) { P[k] = { v: from[k], to: from[k], s: 0, a: 0, br: 0, k: [.35, 1] }; Object.defineProperty(m, k, { get: () => P[k].v, enumerable: true }); Object.defineProperty(m.at, k, { get: () => P[k].to, enumerable: true }) }
  const done = () => { const l = ends; ends = []; l.forEach((r) => r()) }
  const frame = (now) => {
    raf = 0; let left = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), moving = false; last = now
    while (left > 0) { const dt = Math.min(left, .001); left -= dt; for (const k in P) { const p = P[k]; if (p.v === p.to && !p.s && !p.a) continue; step25(p, dt, 2.5 * (p.e ? .008 : 1)) } }
    for (const k in P) { const p = P[k], e = p.e ?? 1; if (Math.abs(p.v - p.to) < .02 * e && Math.abs(p.s) < .6 * e) { p.v = p.to; p.s = p.a = p.br = 0 } else moving = true }
    draw(m); if (moving) raf = requestAnimationFrame(frame); else done()
  }
  const wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  m.fine = (...l) => { l.forEach((k) => (P[k].e = .05)); return m }
  m.to = (t, k = [.35, 1], v) => { for (const n in t) { const p = P[n]; p.to = t[n]; p.k = k; p.br = 0; if (v && v[n] !== undefined) { p.s = v[n]; p.a = 0 } if (still) { p.v = p.to; p.s = p.a = 0 } } wake(); return m }
  m.set = (t) => { for (const n in t) { const p = P[n]; p.v = p.to = t[n]; p.s = p.a = p.br = 0 } if (!raf) draw(m); return m }
  m.rests = () => (raf ? new Promise((r) => ends.push(r)) : Promise.resolve()); m.draw = () => draw(m); m.stop = () => cancelAnimationFrame(raf)
  draw(m); return m
}
