// Version 15's liquid: version 14's (liquid14.js, how it works is said there and in liquid.js) with an outline of true curves: no corner in it anywhere, at rest or under
// a finger. The owner had found one on the shoulder of the bead: the outline had been looked at every 4 points and joined by short straight pieces.
;(() => {
  'use strict'
  const smin = (a, b, k) => { if (k <= 0) return a < b ? a : b; const d = a > b ? a - b : b - a; if (d >= k) return a < b ? a : b; const h = (k - d) / k; return (a < b ? a : b) - (h * h * h * k) / 6 }
  // the corner: not a circle, a curve whose bend begins at nothing (2.7; 2 would be a circle). What is small is a round drop
  const bend = (hw) => 2.05 + .65 * Math.max(0, Math.min(1, (hw - 18) / 70))
  const box = (x, y, cx, cy, hw, hh, r, n = 2.7) => { const qx = Math.abs(x - cx) - hw + r, qy = Math.abs(y - cy) - hh + r; return qx > 0 && qy > 0 ? (qx ** n + qy ** n) ** (1 / n) - r : (qx > qy ? qx : qy) - r }
  const ball = (x, y, cx, cy, r) => Math.hypot(x - cx, y - cy) - r
  // what a finger pulls out of the edge: the edge itself bends, a bell with the finger in its tip that runs out to nothing on both sides
  const bell = (x, y, cx, h, half) => { const u = Math.abs(x - cx) / half; if (u >= 1) return y; const q = (u * Math.PI) / 2, s = Math.sin(q), c = Math.cos(q), g = (h / half) * 2.6 * Math.pow(s, 1.6) * c * (Math.PI / 2); return (y - h * (1 - Math.pow(s, 2.6))) / Math.sqrt(1 + g * g) }

  // The outline as true curves. The field is walked over on a grid of 4; where the edge crosses a line of it, the place is found exactly (to .002) and with it the
  // direction the edge has there (the slope of the field). Between two places runs one cubic that has both directions, as long as an arc of that turn is. So no
  // corner can be anywhere, however near one looks: 4 points of an arc of 10 are off by less than a thousandth.
  function trace(f, top, bottom, S = 4) {
    const x0 = -20, y0 = top, nx = Math.ceil((400) / S) + 1, ny = Math.max(4, Math.ceil((bottom - top) / S) + 1), v = new Float32Array(nx * ny)
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) v[j * nx + i] = i === 0 || j === 0 || i === nx - 1 || j === ny - 1 ? 9 : f(x0 + i * S, y0 + j * S)
    const pts = new Map(), link = new Map(), H = nx * ny, E = .06
    const cross = (id, xa, ya, a, xb, yb, b) => { if (pts.has(id)) return id; let t = a / (a - b), lo = 0, hi = 1, fa = a, fb = b; for (let n = 0; n < 6; n++) { const m = f(xa + (xb - xa) * t, ya + (yb - ya) * t); if (Math.abs(m) < .002) break; if ((m < 0) === (fa < 0)) { lo = t; fa = m } else { hi = t; fb = m } t = lo + ((hi - lo) * fa) / (fa - fb || 1e-9); if (n > 2) t = (lo + hi) / 2 } const x = xa + (xb - xa) * t, y = ya + (yb - ya) * t, gx = f(x + E, y) - f(x - E, y), gy = f(x, y + E) - f(x, y - E), g = Math.hypot(gx, gy) || 1; pts.set(id, [x, y, -gy / g, gx / g]); return id }
    const join = (a, b) => { (link.get(a) || link.set(a, []).get(a)).push(b); (link.get(b) || link.set(b, []).get(b)).push(a) }
    for (let j = 0; j < ny - 1; j++) for (let i = 0; i < nx - 1; i++) {
      const n = j * nx + i, a = v[n], b = v[n + 1], c = v[n + nx + 1], d = v[n + nx], k = (a < 0) | ((b < 0) << 1) | ((c < 0) << 2) | ((d < 0) << 3); if (!k || k === 15) continue
      const x = x0 + i * S, y = y0 + j * S, T = () => cross(n, x, y, a, x + S, y, b), B = () => cross(n + nx, x, y + S, d, x + S, y + S, c), L = () => cross(H + n, x, y, a, x, y + S, d), R = () => cross(H + n + 1, x + S, y, b, x + S, y + S, c)
      if (k === 5 || k === 10) { const mid = f(x + S / 2, y + S / 2) < 0; if ((k === 5) === mid) { join(T(), R()); join(L(), B()) } else { join(T(), L()); join(R(), B()) } continue }
      const e = { 1: [T, L], 2: [T, R], 3: [L, R], 4: [R, B], 6: [T, B], 7: [L, B], 8: [L, B], 9: [T, B], 11: [R, B], 12: [L, R], 13: [T, R], 14: [T, L] }[k]; join(e[0](), e[1]())
    }
    let out = ''; const seen = new Set(), q = (n) => n.toFixed(3)
    for (const start of pts.keys()) { if (seen.has(start)) continue; let loop = [], at = start, from = -1; while (!seen.has(at)) { seen.add(at); loop.push(pts.get(at)); const nx2 = (link.get(at) || []).find((e) => e !== from && !seen.has(e)); if (nx2 === undefined) break; from = at; at = nx2 }
      if (loop.length < 4) continue; loop = loop.filter((p, i) => { const o = loop[(i + loop.length - 1) % loop.length]; return Math.hypot(p[0] - o[0], p[1] - o[1]) > .4 || i === 0 }) // (two places at one corner of the grid are one)
      const n = loop.length, far = (p) => p[0] < -8 || p[0] > 368 || p[1] < -8; out += `M${q(loop[0][0])} ${q(loop[0][1])}`
      for (let i = 0; i < n; i++) { const p = loop[i], e = loop[(i + 1) % n], dx = e[0] - p[0], dy = e[1] - p[1], c = Math.hypot(dx, dy) || 1e-6; if (far(p) || far(e)) { out += `L${q(e[0])} ${q(e[1])}`; continue } // (outside the glass)
        const s1 = p[2] * dx + p[3] * dy < 0 ? -1 : 1, s2 = e[2] * dx + e[3] * dy < 0 ? -1 : 1, ax = p[2] * s1, ay = p[3] * s1, bx = e[2] * s2, by = e[3] * s2, half = Math.sqrt(Math.max(0, (1 + ax * bx + ay * by) / 2)), h = c / 3 / ((1 + half) / 2); out += `C${q(p[0] + ax * h)} ${q(p[1] + ay * h)} ${q(e[0] - bx * h)} ${q(e[1] - by * h)} ${q(e[0])} ${q(e[1])}` }
      out += 'Z' }
    return out
  }

  // the values of a body and how each moves: the depth first, the width a little later, the shoulders last
  const REST = { x: 180, w: 15, h: 26, r: 15, k: 22, bow: 0, film: 0 }
  const SPR = { x: [.4, .85], w: [.46, .8], h: [.42, .7], r: [.4, 1], k: [.6, 1], bow: [.34, .42], film: [.4, .6] }
  const seen = new IntersectionObserver((es) => { for (const e of es) e.target._lq?.see(e.isIntersecting) })
  const calm = matchMedia('(prefers-reduced-motion: reduce)').matches

  window.liquid15 = (host, { ink = '#000', rest = REST, z = 20, soft = true, corner = 48, sides = false } = {}) => {
    const id = 'lq' + Math.random().toString(36).slice(2, 8), svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
    svg.setAttribute('viewBox', '0 0 360 800'); svg.setAttribute('aria-hidden', 'true'); svg.style.cssText = `position:absolute;left:0;top:0;width:360px;height:800px;overflow:visible;pointer-events:none;z-index:${z}`
    svg.innerHTML = ink === 'dark' ? `<defs><linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="4" y2="34"><stop offset="0" stop-color="#000"/><stop offset="1" stop-color="#2b2b2b"/></linearGradient></defs><path fill="url(#${id})"/>` : `<path fill="${ink}"/>`
    const path = svg.lastElementChild; host.append(svg)
    const base = { ...REST, ...rest }, P = {}, drops = [], cbs = []
    for (const n in SPR) P[n] = { v: base[n], to: base[n], s: 0, k: SPR[n] }
    const pull = { on: 0, x: 180, y: 0, half: 90 }, wv = { a: 0, to: 0, t: 0 }
    let raf = 0, last = 0, shown = true, d = '', slow = 1
    // the black it hangs from is not a line but the phone itself: top, both sides and the round corners between them. So what
    // is left open beside a wide body ends in an arch, never in a tip. (On a black page the sides are not to be seen: only the top)
    const walls = sides
    const field = () => {
      const x = P.x.v, w = Math.max(2, P.w.v), h = P.h.v, r = Math.min(Math.max(2, P.r.v), w), k = Math.max(1, P.k.v), bow = Math.max(-3, P.bow.v), film = P.film.v, cy = (h - 120) / 2, hh = (h + 120) / 2, a = wv.a, t = wv.t, bn = bend(w), dn = drops.map((o) => (o.on ? bend(o.w.v) : 2))
      return (px, py) => {
        const edge = walls ? -box(px, py - film, 180, 400, 180, 400, corner, 2.64) : py - film; let u = (px - x) / w, sag = u * u < 1 ? 1 - u * u : 0; if (a > .05) sag = sag * 1 // (a voice runs along the underside)
        const run = a > .05 ? a * (Math.sin(px * .052 - t * 5.2) * .6 + Math.sin(px * .031 + t * 3.7) * .5) * (u * u < 1 ? (1 - u * u) : 0) : 0
        let f = smin(edge, box(px, py - bow * sag - run - foot(px), x, cy, w, hh, r, bn), k)
        if (pull.on > .01) f = smin(f, bell(px, py, pull.x, pull.y * pull.on, pull.half), 44)
        for (let i = 0; i < drops.length; i++) { const o = drops[i]; if (o.on) f = smin(f, box(px, py, o.x.v, o.y.v, Math.max(1, o.w.v), Math.max(1, o.h.v), Math.max(1, Math.min(o.r.v, o.h.v, o.w.v)), dn[i]), o.k.v) }
        return f
      }
    }
    const ft = { d: 0, w: 90, x: 180, e: 2.6 }, foot = (px) => { if (!ft.d) return 0; const u = Math.abs(px - ft.x) / ft.w; return u >= 1 ? 0 : ft.d * hill14(u) } // the bell at the foot of the body
    const draw = () => { if (api.line) { d = api.line(); path.setAttribute('d', d); for (const c of cbs) c(d, P, drops); return } let low = Math.max(P.h.v + ft.d + Math.max(0, P.bow.v) + wv.a * 1.3, pull.on > .01 ? pull.y * pull.on + 20 : 0); for (const o of drops) if (o.on) low = Math.max(low, o.y.v + o.h.v); d = trace(field(), -16, Math.min(860, low + 30)); path.setAttribute('d', d); for (const c of cbs) c(d, P, drops) }
    const spring = (p, dt) => { const [resp, damp] = p.k, w0 = (2 * Math.PI) / resp, f = -w0 * w0 * (p.v - p.to) - 2 * damp * w0 * p.s; p.s += f * dt; p.v += p.s * dt; return Math.abs(p.v - p.to) > .02 || Math.abs(p.s) > .3 }
    const frame = (now) => {
      raf = 0; let dt = Math.max(.001, Math.min(.034, (now - last) / 1000 || .016)) * slow; last = now; let busy = false; const n = Math.max(1, Math.ceil(dt / .004))
      const v0 = P.h.v
      for (let i = 0; i < n; i++) { busy = false; for (const k in P) busy = spring(P[k], dt / n) || busy; for (const o of drops) if (o.on) for (const k of ['x', 'y', 'w', 'h', 'r', 'k']) busy = spring(o[k], dt / n) || busy }
      if (soft) P.bow.s += Math.abs(P.h.v - v0) * 4.6 // the underside is heavy: it runs ahead when the body falls and stays behind when it rises, so it is always round
      if (pull.to === 0 && (pull.on || pull.s)) { for (let i = 0; i < n; i++) { const w0 = 21; pull.s += (-w0 * w0 * pull.on - 2 * .62 * w0 * pull.s) * (dt / n); pull.on += pull.s * (dt / n) } if (Math.abs(pull.on) > .003 || Math.abs(pull.s) > .05) busy = true; else pull.on = pull.s = 0 }
      wv.t += dt; wv.a += (wv.to - wv.a) * (1 - Math.exp(-dt * 9)); if (wv.to > .02 || wv.a > .05) busy = true
      draw(); if (busy) wake()
    }
    const wake = () => { if (!raf && shown) { raf = requestAnimationFrame(frame) } }
    const start = () => { if (!raf) last = performance.now(); wake() }
    const api = {
      svg, P, drops, foot: ft, line: null, get path() { return d }, slow: (s) => (slow = s),
      to(t, spr) { for (const n in t) { P[n].to = t[n]; if (spr) P[n].k = Array.isArray(spr) ? spr : [spr.response ?? SPR[n][0], spr.damping ?? SPR[n][1]]; else P[n].k = SPR[n] } if (calm) { for (const n in t) P[n].v = t[n]; draw(); return api } start(); return api },
      set(t) { for (const n in t) { P[n].v = P[n].to = t[n]; P[n].s = 0 } draw(); return api },
      kick(n, s) { P[n].s += s; start(); return api },
      drop(i, t, spr = [.5, .72], now = false) { const o = (drops[i] ||= { on: true, x: { v: 180, to: 180, s: 0, k: spr }, y: { v: 0, to: 0, s: 0, k: spr }, w: { v: 20, to: 20, s: 0, k: spr }, h: { v: 14, to: 14, s: 0, k: spr }, r: { v: 14, to: 14, s: 0, k: spr }, k: { v: 40, to: 40, s: 0, k: [.4, 1] } }); o.on = t.on ?? true; for (const n of ['x', 'y', 'w', 'h', 'r', 'k']) if (t[n] !== undefined) { o[n].to = t[n]; o[n].k = (t.spr && t.spr[n]) || spr; if (now || calm) { o[n].v = t[n]; o[n].s = 0 } } now || calm ? draw() : start(); return o },
      pull(x, y, half = 90) { pull.x = x; pull.y = y; pull.half = half; pull.on = pull.to = 1; pull.s = 0; calm ? draw() : start(); return api },
      letGo(now) { pull.to = 0; if (now || calm) { pull.on = pull.s = 0; draw() } else start() }, get pulled() { return pull },
      wave(l) { wv.to = l; start() },
      onframe(fn) { cbs.push(fn); fn(d, P, drops); return api },
      home(spr) { return api.to({ ...base }, spr) },
      see(on) { shown = on; if (on) start() },
      draw,
    }
    svg._lq = api; draw(); if (!calm) seen.observe(svg)
    return api
  }
})()
