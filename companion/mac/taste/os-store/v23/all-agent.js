// Made by make.py from v19/liquid19.js, v19/scene19.js, v22/kit22.js, v23/kit23.js, v23/agent23.js
'use strict'
{ const group23 = (title, list) => GROUP23('agent', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/agent/', HERE22 = 'v22/built/'
// Version 19: a liquid that branches. Shapes on the glass whose outlines flow into each other: a body, branches that grow out of it with a wide root, a neck and a full head, heads that
// reach for each other, join, and part again. The outline is one curve, traced from the distance to all of them, and drawn as a path: sharp at every size.
// Measured on iOS 27 (a study, nothing is copied): two drops of 70 lean towards each other from a gap of 26 on, touch at 16, and are one body with a waist from 13 on; a branch grows in 0.27 s
// and flows back in 0.2 s. Ours: the root is wider, the neck may stay, and it bends like something that has grown.
'use strict'
const LQ19 = {
  FINE: 3, EACH: 4, //                the outline is looked for in steps of 3, near it only (coarse cells of 12)
  ROOT: 36, HEAD: 18, FAR: 5, //      how softly a branch leaves its body, its neck runs into its head, and two heads run into each other when they only stand side by side
  REACH: 40, //                       heads that belong together lean towards each other from this gap on
  NECK: 3.2, FOOT: 13, //             half the width of a neck where it is thinnest; how thick it leaves its body
  GROW: [.42, 1], SIZE: [.40, 1], BACK: [.27, 1], EACH_IN: [0, .045, .08, .108, .13], // a branch grows, flows back; the next one sets off so much later (s)
  SNAP: 150, JOIN: 104, CUT: [.17, 1], KNIT: [.26, 1], // pulled further than SNAP from its root a neck parts; nearer than JOIN it knits again
}

/* ================================================================== THE DISTANCE */
/** The smaller of two, with a soft bend where they meet (k wide, the curve's bend is steady too) */
const smin19 = (a, b, k) => { const h = k - Math.abs(a - b); return h <= 0 ? (a < b ? a : b) : (a < b ? a : b) - (h * h * h) / (6 * k * k) }
const smooth19 = (a, b, x) => { x = clamp((x - a) / (b - a), 0, 1); return x * x * (3 - 2 * x) }
const boxOf19 = (l) => l.reduce((a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])])
const disc19 = (x, y, r) => ({ f: (px, py) => Math.hypot(px - x, py - y) - r, box: [x - r, y - r, x + r, y + r] })
/** A box with round corners, its middle at x, y; n: how its corners bend, 2 a circle, 2.64 the phone's own */
const pill19 = (x, y, w, h, r = h / 2, n = 2) => { const a = w / 2 - r, b = h / 2 - r; return { f: (px, py) => { const qx = Math.abs(px - x) - a, qy = Math.abs(py - y) - b; if (qx <= 0 || qy <= 0) return Math.max(qx, qy) - r; return (n === 2 ? Math.sqrt(qx * qx + qy * qy) : (qx ** n + qy ** n) ** (1 / n)) - r }, box: [x - w / 2, y - h / 2, x + w / 2, y + h / 2] } }
/** Everything beyond an edge of the glass, as far in as at(s) says, s along the edge: 'top', 'foot', 'left', 'right' */
const edge19 = (side, at, far = 200) => { const v = side === 'top' || side === 'foot', g = (s) => { const y = at(s), m = (at(s + 1.5) - at(s - 1.5)) / 3; return [y, Math.sqrt(1 + m * m)] }
  return { f: (x, y) => { const [e, q] = g(v ? x : y), d = side === 'top' ? y : side === 'foot' ? 800 - y : side === 'left' ? x : 360 - x; return (d - e) / q }, box: side === 'top' ? [-24, -24, 384, far] : side === 'foot' ? [-24, 800 - far, 384, 824] : side === 'left' ? [-24, -24, far, 824] : [360 - far, -24, 384, 824] } }
/** A limb along a cubic way, from u0 to u1 of it, r(u) thick there: the nearest point is looked for on eleven pieces, then on the curve itself, so nothing has corners */
const limb19 = ([a, b, c, d], r, u0 = 0, u1 = 1, n = 11) => { const cx = 3 * (b[0] - a[0]), bx = 3 * (c[0] - b[0]) - cx, ax = d[0] - a[0] - cx - bx, cy = 3 * (b[1] - a[1]), by = 3 * (c[1] - b[1]) - cy, ay = d[1] - a[1] - cy - by, D = [], w = (u1 - u0) / n; let m = 0, X0 = 1e9, Y0 = 1e9, X1 = -1e9, Y1 = -1e9, px, py, pr
  for (let i = 0; i <= n; i++) { const u = u0 + w * i, x = ((ax * u + bx) * u + cx) * u + a[0], y = ((ay * u + by) * u + cy) * u + a[1], R = r(u); if (i) { const dx = x - px, dy = y - py; D.push([px, py, dx, dy, 1 / (dx * dx + dy * dy || 1e-6), pr, R - pr]) } px = x; py = y; pr = R; m = Math.max(m, R); X0 = Math.min(X0, x); Y0 = Math.min(Y0, y); X1 = Math.max(X1, x); Y1 = Math.max(Y1, y) }
  /* from the nearest piece onto the curve itself (two steps), then a little along it to where the limb is thicker; at both ends it is round */
  return { f: (x, y) => { let best = 1e9, at = 0; for (let i = 0; i < n; i++) { const q = D[i], ox = x - q[0], oy = y - q[1]; let t = (ox * q[2] + oy * q[3]) * q[4]; t = t < 0 ? 0 : t > 1 ? 1 : t; const ex = ox - q[2] * t, ey = oy - q[3] * t, v = Math.sqrt(ex * ex + ey * ey) - q[5] - q[6] * t; if (v < best) { best = v; at = i + t } } if (best > 60) return best
    let u = u0 + w * at, ex, ey, vx, vy, s2; const hx = x - (((ax * u + bx) * u + cx) * u + a[0]), hy = y - (((ay * u + by) * u + cy) * u + a[1]), p0 = D[0], p1 = D[n - 1], q0 = x - p0[0], q1 = y - p0[1], q2 = x - p1[0] - p1[2], q3 = y - p1[1] - p1[3], found = Math.min(Math.sqrt(hx * hx + hy * hy) - r(u), Math.sqrt(q0 * q0 + q1 * q1) - p0[5], Math.sqrt(q2 * q2 + q3 * q3) - p1[5] - p1[6]); for (let i = 0; i < 2; i++) { ex = x - (((ax * u + bx) * u + cx) * u + a[0]); ey = y - (((ay * u + by) * u + cy) * u + a[1]); vx = (3 * ax * u + 2 * bx) * u + cx; vy = (3 * ay * u + 2 * by) * u + cy; s2 = vx * vx + vy * vy || 1e-6; u = clamp(u + (ex * vx + ey * vy) / s2, u0, u1) }
    ex = x - (((ax * u + bx) * u + cx) * u + a[0]); ey = y - (((ay * u + by) * u + cy) * u + a[1]); const far = Math.sqrt(ex * ex + ey * ey), l = Math.sqrt(s2), m = (r(Math.min(1, u + .006)) - r(Math.max(0, u - .006))) / (.012 * l), o = far - r(u); if (Math.abs(m) < .02 || Math.abs(m) > .92) return Math.min(o, found)
    const v = clamp(u + m * far / Math.sqrt(1 - m * m) / l, u0, u1), gx = x - (((ax * v + bx) * v + cx) * v + a[0]), gy = y - (((ay * v + by) * v + cy) * v + a[1]); return Math.min(o, found, Math.sqrt(gx * gx + gy * gy) - r(v)) }, box: [X0 - m, Y0 - m, X1 + m, Y1 + m] } }
/** Several shapes as one, k soft */
const join19 = (k, ...l) => { l = l.filter(Boolean); const fs = l.map((e) => e.f); return { f: (x, y) => { let d = fs[0](x, y); for (let i = 1; i < fs.length; i++) d = smin19(d, fs[i](x, y), k); return d }, box: boxOf19(l.map((e) => e.box)) } }

/* ================================================================== A BRANCH */
const cubic19 = (a, b, c, d, u) => { const v = 1 - u, p = v * v * v, q = 3 * v * v * u, r = 3 * v * u * u, s = u * u * u; return [p * a[0] + q * b[0] + r * c[0] + s * d[0], p * a[1] + q * b[1] + r * c[1] + s * d[1]] }
/** The way of a branch: from a body at `from`, first in the direction `dir`, to `to`, which it comes to in the direction `lean` (if not said, straight). bend: how long both hold on */
const way19 = (from, dir, to, lean, bend = .46) => { const dx = to[0] - from[0], dy = to[1] - from[1], L = Math.hypot(dx, dy) || .001, n = (v) => (v ? [v[0] / (Math.hypot(...v) || 1), v[1] / (Math.hypot(...v) || 1)] : [dx / L, dy / L]), D = n(dir), A = n(lean); return [from, [from[0] + D[0] * L * bend, from[1] + D[1] * L * bend], [to[0] - A[0] * L * bend * .87, to[1] - A[1] * L * bend * .87], to] }
/** The first part of a way, up to g (0 to 1; a little past its end, too): what has grown of it */
const part19 = ([a, b, c, d], g) => { const l = (p, q) => [mix(p[0], q[0], g), mix(p[1], q[1], g)], ab = l(a, b), bc = l(b, c), cd = l(c, d), abc = l(ab, bc), bcd = l(bc, cd); return [a, ab, abc, l(abc, bcd)] }
const angle19 = (a) => [Math.sin(a), -Math.cos(a)] // 0 up, positive to the right
/** A branch along `way`, of which g has grown, with its head at the end of it. head: [w, h, r, how its corners bend]; port: where in the head the way ends, from the head's middle; neck: half its width where it is thinnest; foot: how
 *  thick it leaves its body; cut: 0 grown together, up to .35 the neck gets thin, up to 1 its two ends flow away from each other; k: how softly its root runs out over the body; soft: the same at the head;
 *  size: how large the head is, 0 to 1. It says where its head is: .x, .y */
const branch19 = ({ way, g = 1, at, head: [w, h, r, bends], neck = LQ19.NECK, foot = LQ19.FOOT, cut = 0, k = LQ19.ROOT, far = LQ19.FAR, soft = LQ19.HEAD, port = [0, 0], size = 1, root = 2.6, tail = 3.2, full = .86 }) => { const [from, a, b, q] = part19(way, g), x = at ? at[0] : q[0] - port[0] * size, y = at ? at[1] : q[1] - port[1] * size, H = pill19(x, y, w * size, h * size, Math.min(r ?? h / 2, h / 2, w / 2) * size, bends); if (cut >= .999) return { f: H.f, box: H.box, k: 0, far, x, y, size }
  const thin = Math.min(1, cut / .35), gap = smooth19(.35, 1, cut), cup = Math.min(w, h) / 2 * size * full, n = neck * Math.min(1, .25 + size)
  /* wide at both ends and thinnest between them, in one long bend, as liquid that is pulled; parting, it gets thin in its middle first. Thinner than 1.3 it is not there */
  const W = [from, a, b, q], thick = (u) => { const r = n + (foot - n) * (1 - u) ** root + (cup - n) * u ** tail, v = (u - .5) / .3, t = thin ? r * (1 - thin * Math.exp(-(v * v * v * v))) : r; return t < 1.3 ? 6 * t - 6.5 : t }, say = (own, left) => ({ f: own.f, box: left ? boxOf19([own.box, left.box]) : own.box, k: left || gap ? 0 : k * Math.min(1, size * 1.4), far, root: left && left.f, rk: k, x, y, size })
  if (!gap) return say(join19(soft, H, limb19(W, thick)))
  const lo = .5 * (1 - gap), hi = .5 + .5 * gap, end = (u) => Math.max(thick(u), 1.4 + 2 * gap); return say(hi < .97 ? join19(soft, H, limb19(W, end, hi, 1, 6)) : H, lo > .03 ? limb19(W, end, 0, lo, 6) : null) }

/* ================================================================== THE OUTLINE */
const buf19 = { v: new Float32Array(0), n: new Int32Array(0) }
/** The line round everything where f < 0, inside `box`, as a path */
const trace19 = (f, [x0, y0, x1, y1]) => { const F = LQ19.FINE, N = LQ19.EACH, C = F * N, i0 = Math.floor((x0 - 8) / C), j0 = Math.floor((y0 - 8) / C), cx = Math.ceil((x1 + 8) / C) - i0, cy = Math.ceil((y1 + 8) / C) - j0, nx = cx * N + 1, ny = cy * N + 1, size = nx * ny
  if (buf19.v.length < size) { buf19.v = new Float32Array(size); buf19.n = new Int32Array(size * 2) } const V = buf19.v, X = buf19.n; V.fill(NaN, 0, size); X.fill(-1, 0, size * 2); const ox = i0 * C, oy = j0 * C, starts = []
  const at = (i, j) => { const q = j * nx + i; let v = V[q]; if (v !== v) v = V[q] = i === 0 || j === 0 || i === nx - 1 || j === ny - 1 ? Math.max(.01, f(ox + i * F, oy + j * F)) : f(ox + i * F, oy + j * F); return v }, link = (a, b) => { X[a] = b; starts.push(a) }
  for (let cj = 0; cj < cy; cj++) for (let ci = 0; ci < cx; ci++) { if (ci && cj && ci < cx - 1 && cj < cy - 1 && Math.abs(f(ox + (ci + .5) * C, oy + (cj + .5) * C)) > C * .74 + 1.5) continue
    for (let j = cj * N; j < cj * N + N; j++) for (let i = ci * N; i < ci * N + N; i++) { const a = at(i, j), b = at(i + 1, j), c = at(i + 1, j + 1), d = at(i, j + 1), m = (a < 0 ? 1 : 0) | (b < 0 ? 2 : 0) | (c < 0 ? 4 : 0) | (d < 0 ? 8 : 0); if (!m || m === 15) continue; const q = j * nx + i, T = 2 * q, L = T + 1, B = 2 * (q + nx), R = 2 * (q + 1) + 1
      switch (m) { case 1: link(L, T); break; case 2: link(T, R); break; case 3: link(L, R); break; case 4: link(R, B); break; case 6: link(T, B); break; case 7: link(L, B); break; case 8: link(B, L); break; case 9: link(B, T); break; case 11: link(B, R); break; case 12: link(R, L); break; case 13: link(R, T); break; case 14: link(T, L); break
        case 5: if (a + b + c + d < 0) { link(R, T); link(L, B) } else { link(L, T); link(R, B) } break; case 10: if (a + b + c + d < 0) { link(T, L); link(B, R) } else { link(T, R); link(B, L) } } } }
  const point = (e) => { const q = e >> 1, i = q % nx, j = (q - i) / nx, a = V[q], b = e & 1 ? V[q + nx] : V[q + 1], t = a / (a - b); let x = ox + (e & 1 ? i : i + t) * F, y = oy + (e & 1 ? j + t : j) * F; if (i < 2 || j < 2 || i > nx - 4 || j > ny - 4) return [x, y]; const v = f(x, y), gx = (f(x + .5, y) - v) * 2, gy = (f(x, y + .5) - v) * 2, g = gx * gx + gy * gy; if (g > .2) { x -= v * gx / g; y -= v * gy / g } return [x, y] }
  let d = ''; const n2 = (v) => Math.round(v * 100) / 100; for (const s of starts) { if (X[s] < 0) continue; const P = []; let e = s; while (e >= 0 && X[e] >= 0) { P.push(point(e)); const t = X[e]; X[e] = -1; e = t } if (P.length < 4) continue; const m = P.length, last = P[m - 1]; d += `M${n2((last[0] + P[0][0]) / 2)} ${n2((last[1] + P[0][1]) / 2)}`; for (let i = 0; i < m; i++) { const p = P[i], q = P[(i + 1) % m]; d += `Q${n2(p[0])} ${n2(p[1])} ${n2((p[0] + q[0]) / 2)} ${n2((p[1] + q[1]) / 2)}` } d += 'Z' } return d }

/* ================================================================== A LIQUID ON A SCREEN */
/** Black, it lies over the glass and its black frame alike, so there is no seam at the corners; inside: it stays in the glass (any other colour).
 *  l.draw([body, branch, …]): the first one is what the others grow out of. Near it their roots are wide, further away two of them only meet as softly as `far` says (or `with19` them) */
const liquid19 = (p, { ink = '#000', line = '', under = false, inside = false } = {}) => { const e = document.createElement('div'); e.className = 'lq19' + (under ? ' un' : '') + (p.dev && !inside ? ' ov' : ''); e.innerHTML = `<svg viewBox="0 0 360 800" aria-hidden="true"><path fill="${ink}"${line ? ` stroke="${line}" stroke-width="1"` : ''}/></svg><div class="in19"></div>`; (p.dev && !inside ? p.dev : p.s).append(e); const path = e.querySelector('path'), inn = e.lastChild
  return { el: e, path, inn, d: '', clip: null, tone: (c, s) => { path.setAttribute('fill', c); if (s !== undefined) path.setAttribute('stroke', s || 'none') }, draw(l) { l = l.filter(Boolean); if (!l.length) { path.setAttribute('d', ''); this.d = ''; return } const B = l[0], b0 = B.f, R = l.slice(1), K = B.span ?? 70
      const f = R.length ? (x, y) => { const b = b0(x, y); let d = b; for (const e of R) { const near = smooth19(4, K, b), k = e.k * (1 - near) + e.far * near, q = e.box, away = Math.max(q[0] - x, x - q[2], q[1] - y, y - q[3]); if (away > d + Math.max(k, e.root ? e.rk : 0) + 1) continue; let v = e.f(x, y); d = k > .01 ? smin19(d, v, k) : Math.min(d, v); if (e.root) d = smin19(d, e.root(x, y), e.rk * (1 - near) + 1) } return d } : b0
      const box = boxOf19(l.map((e) => e.box)); this.d = trace19(f, [clamp(box[0], -16, 376), clamp(box[1], -16, 816), clamp(box[2], -16, 376), clamp(box[3], -16, 816)]); path.setAttribute('d', this.d); if (this.clip) this.clip.style.clipPath = `path('${this.d || 'M0 0'}')` } } }
/** What stands in a head: put at its middle, there as soon as the head is large enough for it */
const stand19 = (el, x, y, size, o = smooth19(.5, .95, size)) => { el.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)${size < .995 || size > 1.005 ? ` scale(${Math.max(.01, size).toFixed(4)})` : ''} translate(-50%, -50%)`; el.style.opacity = o > .995 ? '' : o.toFixed(3); el.style.visibility = o < .01 ? 'hidden' : ''; el.style.filter = o > .98 || o < .01 ? '' : `blur(${(5 * (1 - o)).toFixed(1)}px)` }

// Version 19: a phone with a liquid in it, a finger on it, and her key. Used by every part of version 19.
'use strict'
// a few signs more, by the same hand
Object.assign(SG12, { cal19: { s: '<rect x="4.500" y="5.800" width="15" height="13.700" rx="3.200"/><path d="M4.500 10.300h15M8.500 3.800v3.400M15.500 3.800v3.400"/>' }, bell19: { s: '<path d="M5.300 16.600c1-1.200 1.500-2.700 1.500-4.600v-1.400a5.200 5.200 0 0 1 10.400 0V12c0 1.900.5 3.400 1.500 4.600z"/><path d="M10.300 19.800h3.400"/>' }, eye19: { s: '<path d="M3.700 12C6 8.100 8.800 6.200 12 6.200s6 1.900 8.300 5.800c-2.300 3.900-5.100 5.800-8.300 5.800S6 15.900 3.700 12z"/>', d: '<circle cx="12" cy="12" r="2.900"/>' } })
// and one in the marker's hand: a cup of tea
Object.assign(window.SCRIBBLES, { cup19: ['M19 41C38 38 60 39 79 40', 'M22 42C23 62 27 78 36 82C45 85 55 85 63 82C71 78 75 62 76 42', 'M77 49C92 45 95 63 73 69', 'M41 28C37 22 45 18 41 11', 'M57 28C53 22 61 18 57 11'] })
/** html in the glass (a light page, if not said), over it a liquid: p.L. p.away(v): what lies under the liquid goes out of focus and gets paler, 0 to 1 */
const scene19 = (root, html, o = {}) => { const p = phone12(root, html, { dark: !!o.dark, edge: o.edge === false ? false : o.edge || {}, cls: 'z19 ' + (o.cls || '') }); root._calm14 = 1; p.L = liquid19(p, o); const page = () => p.s.querySelector(o.page || ':scope > .zhome, :scope > .pg19')
  p.page = page; p.away = (v) => { const e = page(); if (!e) return; e.style.transition = 'none'; e.style.filter = v < .01 ? '' : `blur(${(9 * v).toFixed(2)}px)`; e.style.opacity = v < .01 ? '' : (1 - (o.pale ?? .62) * v).toFixed(3); e.inert = v > .3 }; return p }
/** A finger on `el`, in points of the glass: down([x, y]), move([x, y], [dx, dy]), up([x, y], { tap, v: [vx, vy] }). It keeps the finger until it is let go of */
const finger19 = (p, el, { down, move, up, slop = 5 }) => { el.style.touchAction = 'none'; el.addEventListener('pointerdown', (e) => { if (e.button || el.disabled || el.inert) return; e.stopPropagation(); const at = (q) => { const b = p.s.getBoundingClientRect(), k = b.width / 360; return [(q.clientX - b.left) / k, (q.clientY - b.top) / k] }, a = at(e); let on = false, l = [[performance.now(), ...a]]; try { el.setPointerCapture(e.pointerId) } catch {} if (down?.(a, e) === false) return
    const mv = (q) => { const b = at(q), d = [b[0] - a[0], b[1] - a[1]]; if (!on && Math.hypot(...d) < slop) return; on = true; l.push([performance.now(), ...b]); if (l.length > 6) l.shift(); move?.(b, d) }
    const fin = (q) => { for (const [n, f] of [['pointermove', mv], ['pointerup', fin], ['pointercancel', fin]]) el.removeEventListener(n, f); const b = q.type === 'pointercancel' ? l.at(-1).slice(1) : at(q), z = l[0], t = (performance.now() - z[0]) / 1000, fresh = performance.now() - l.at(-1)[0] < 90; up?.(b, { tap: !on && q.type !== 'pointercancel', v: on && fresh && t > .004 ? [(b[0] - z[1]) / t, (b[1] - z[2]) / t] : [0, 0] }) }
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', fin); el.addEventListener('pointercancel', fin) })
  el.addEventListener('keydown', (e) => { if (e.repeat || (e.key !== 'Enter' && e.key !== ' ')) return; e.preventDefault(); const c = p.L ? el.getBoundingClientRect() : 0, b = p.s.getBoundingClientRect(), k = b.width / 360, a = [(c.left + c.width / 2 - b.left) / k, (c.top + c.height / 2 - b.top) / k]; if (down?.(a, e) !== false) up?.(a, { tap: true, v: [0, 0] }) }); return el }
/** Her key: a drop with her ring in it, `s` wide the ring. Put it with stand19; .sign(html | '') shows something else in the ring's place */
const her19 = (p, s = 30, mode = 'idle', o = {}) => { const e = document.createElement(o.tag || 'button'); e.className = 'her19'; e.setAttribute('aria-label', 'Violet'); e.innerHTML = '<i class="rg"></i><i class="sg"></i>'; (o.host || p.L.inn).append(e); const ring = ringIn16(e.firstChild, 164); ring.size = s; ring.mode(mode); e.ring = ring; const g = e.lastChild
  const m = live12({ v: 0 }, ({ v }) => { g.style.opacity = v.toFixed(3); g.style.filter = v > .98 || v < .02 ? '' : `blur(${(5 * (1 - v)).toFixed(1)}px)`; e.firstChild.style.opacity = (1 - v).toFixed(3) }); m.draw(); e.sign = (html) => { if (html) g.innerHTML = html; m.to({ v: html ? 1 : 0 }, [.24, 1]) }; return e }
/** A whole phone as the head of a branch: its black frame is the liquid itself, so a branch runs into it. what: a picture of v7/looks, or html: a live page of 360 × 800, made small. w: how wide with its frame.
 *  → { el: the glass (put it with stand19 where the head is), head: for branch19 } */
const glass19 = (p, what, w, { tag = 'button', name = '', host } = {}) => { const k = w / 384, e = document.createElement(tag); e.className = 'gl19'; if (name) e.setAttribute('aria-label', name); e.style.cssText = `width:${(360 * k).toFixed(2)}px;height:${(800 * k).toFixed(2)}px;border-radius:${(48 * k).toFixed(2)}px`; e.innerHTML = what[0] === '<' ? `<span class="pg" style="transform:scale(${k})">${what}</span>` : `<img src="v7/looks/${what}.png" alt="" draggable="false">`; (host || p.L.inn).append(e); marks7(e); return { el: e, head: [w, 824 * k, 64 * k, 2.64] } }
/** Wait so many seconds (never when nothing moves) */
const rest19 = (s) => (still ? Promise.resolve() : new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))))
/** A word that stands on the page beside a head */
const word19 = (p, t, c = '') => { const e = document.createElement('span'); e.className = 'wd19 ' + c; e.textContent = t; p.L.inn.append(e); return e }
/** put a word at x, y (its middle; or 'left' / 'right': where it begins or ends), v there */
const lies19 = (e, x, y, v, side = 'mid') => { e.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) translate(${side === 'mid' ? '-50%' : side === 'right' ? '-100%' : '0'}, -50%)`; e.style.opacity = v > .995 ? '' : v.toFixed(3); e.style.visibility = v < .01 ? 'hidden' : ''; e.style.filter = v > .98 || v < .01 ? '' : `blur(${(4 * (1 - v)).toFixed(1)}px)` }
/** On the rim of a round key K, r from its middle, in the direction a (0 up) */
const rim19 = (a, r, K) => [K.x + Math.sin(a) * r, K.y - Math.cos(a) * r]
/** play12, and the phone keeps its stop: p.dev._stop() */
const play19 = (root, dev, script, o) => { const q = play12(root, dev, script, o); dev._stop = q.stop; return q }
/** How large the head of a branch is when g of it has grown */
const grown19 = (g) => mix(.3, 1, smooth19(0, .92, g))
/** The top edge with what hangs round the camera, as shapes: b 0 the drop at rest, 1 a bead `half` wide on both sides of the camera. The first one is the edge itself: what hangs from it grows out of that */
const crown19 = (b, half = 66, swell = () => 0) => { const w = mix(14.2, half, b), h = mix(36, 43.7, b), r = mix(14.2, 21.8, b); return [Object.assign(edge19('top', swell, 80), { span: 80 }), { ...pill19(180, h / 2 - 8, 2 * w, h + 16, r), k: mix(19, 24, b), far: mix(19, 24, b) }] }

// Version 22: the tools every set of it has in its scope. Read this once; everything else of the versions before may be used as well, but nothing has to.
//
//   THE GLASS is 360 x 800 points, drawn at 384 x 824 with its black frame (12 on every side). A piece is a function (root) => cleanup or nothing; root is a shadow root.
//
//   lines22(p.s, 62)                                                      the line at the top (phone22 has it already)
//   const p = phone22(root, { page: 'home' | '<div …>', dark })          a phone with the liquid over it: p.s the glass (put things in there), p.L.draw([shapes]) the black liquid,
//                                                                         p.L.inn what stands on the liquid and is cut by its outline, p.away(v) what lies under it goes out of focus, 0 to 1
//   disc19(x, y, r)  pill19(x, y, w, h, r, n)  edge19('foot', (x) => high, far)  limb19(way, thick)  join19(soft, …)     shapes for p.L.draw; k: how softly one runs into the next, far: the same
//                                                                         where they only stand side by side: { ...disc19(…), k: 40, far: 40 }. The first of the list is the body. (v19/liquid19.js)
//   const m = moves22({ x: 0, open: 0 }, (m) => draw(m))                  values on springs: m.to({ x: 40 }, [response s, damping], { x: speed }) goes on from where it is at the speed it has;
//                                                                         m.set({ x: 3 }) at once (a finger has it); m.x now; m.at.x where it goes; await m.rests()
//   finger19(p, el, { down([x, y]), move([x, y], [dx, dy]), up([x, y], { tap, v: [vx, vy] }) })      a finger on something, in points of the glass; it keeps it until it is let go of
//   loop22(root, async (t) => { await t.wait(.6); await t.drag(p, [[x, y], …], seconds); await t.tap(p, x, y); … })     shows by itself what can be done, over and over with a pause, as a finger would (a pale dot is
//                                                                         seen); a real finger or key stops it for 12 s. It never runs for somebody who wants nothing to move
//   her19(p, size, mode)                                                  her ring as a key; e.ring.mode('idle' | 'listen' | 'think' | 'speak' | 'build' | 'load' | 'hand')
//   sg12(name, size)                                                      a sign (24 box, line 1.8, round ends); signs22({ name: '<path …>' }) adds some
//   stand19(el, x, y, size, there)                                        puts an element with its middle there
//   const [a, b] = beside22(root, 2)                                      several phones in one piece (384 each, 24 between them): roots of their own for phone22. Give the piece its width (792 for two)
//   scroll22(p, el, { max, move(off) })                                   el scrolls under a finger (or a wheel over it), thrown and with rubber at its ends; → { off, to(off), set(off) }
//   film22(HERE22 + 'name.webp', { n, across, fps, w, h, hold })          a piece that plays pictures made by the phone's own code (film22.py makes the sheet); a finger from side to side goes through it
//   clamp mix smooth19 still (somebody wants nothing to move)
'use strict'
const rubber22 = (over, room, c = .55) => (over * room * c) / (room + c * Math.abs(over)) // pulled past its end a thing gives less and less
const lands22 = (v, rate = .998) => (v / 1000) * rate / (1 - rate) // so far a throw at v points a second would go on
const signs22 = (more) => { for (const k in more) SG12[k] = { s: more[k] } }
const phone22 = (root, { page = 'home', dark = false, ...o } = {}) => { const p = scene19(root, page === 'home' ? home12() : page, { dark, ...o }); p.dev.tabIndex = -1; lines22(p.s); return p }
/* the line at the top as it is now (603), in the ink the band has there: the time, Wi-Fi, the charge as a line of the control center and its figure */
const lines22 = (s, charge = 62) => s.querySelectorAll('.b10').forEach((b) => {
  const bow = (r, a) => `M${(8.5 - r * Math.sin(a)).toFixed(2)} ${(11.4 - r * Math.cos(a)).toFixed(2)}A${r} ${r} 0 0 1 ${(8.5 + r * Math.sin(a)).toFixed(2)} ${(11.4 - r * Math.cos(a)).toFixed(2)}`, [t, r] = b.children
  b.style.padding = '0 24px'; t.style.cssText = 'font:400 14px/20px var(--taste-sans);letter-spacing:-.0095em;font-feature-settings:"tnum"'
  r.innerHTML = `<svg width="78" height="20" viewBox="0 0 78 20" fill="currentColor" style="display:block;overflow:visible"><g transform="translate(0 4)"><circle cx="8.5" cy="11" r="1.5"/><path d="${bow(5.5, .78)}${bow(10.2, .8)}" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"/></g><rect x="27" y="7" width="26" height="6" rx="3" opacity=".24"/><rect x="27" y="7" width="${Math.max(6, .26 * charge)}" height="6" rx="3"/><text x="78" y="15" text-anchor="end" style="font:400 14px var(--taste-sans);letter-spacing:-.0095em;font-feature-settings:'tnum'">${charge}</text></svg>` })

const beside22 = (root, n) => {
  root.innerHTML = `<div style="display:flex;gap:24px">${'<div style="position:relative;flex:none;width:384px;height:824px"></div>'.repeat(n)}</div>`
  return [...root.firstChild.children].map((e) => { const r = e.attachShadow({ mode: 'open' }); setTimeout(() => { r.adoptedStyleSheets = [...new Set([...r.adoptedStyleSheets, ...root.adoptedStyleSheets])] }, 0); return r })
}

/** Values on springs. One frame loop, which sleeps when all of them rest */
const moves22 = (from, draw) => {
  const P = {}, m = { at: {} }; let raf = 0, last = 0, ends = []
  for (const k in from) { P[k] = { v: from[k], to: from[k], s: 0, k: [.35, 1] }; Object.defineProperty(m, k, { get: () => P[k].v, enumerable: true }); Object.defineProperty(m.at, k, { get: () => P[k].to, enumerable: true }) }
  const done = () => { const l = ends; ends = []; l.forEach((r) => r()) }
  const frame = (now) => {
    raf = 0; let left = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), moving = false; last = now
    while (left > 0) { const dt = Math.min(left, .004); left -= dt; for (const k in P) { const p = P[k]; if (p.v === p.to && !p.s) continue; const w = 2 * Math.PI / p.k[0]; p.s += (-w * w * (p.v - p.to) - 2 * p.k[1] * w * p.s) * dt; p.v += p.s * dt } }
    for (const k in P) { const p = P[k], e = p.e ?? 1; if (Math.abs(p.v - p.to) < .02 * e && Math.abs(p.s) < .6 * e) { p.v = p.to; p.s = 0 } else moving = true }
    draw(m); if (moving) raf = requestAnimationFrame(frame); else done()
  }
  const wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  /* how small a step is that nobody sees: for values from 0 to 1 a hundredth of what it is for points */
  m.fine = (...l) => { l.forEach((k) => (P[k].e = .05)); return m }
  m.to = (t, k = [.35, 1], v) => { for (const n in t) { const p = P[n]; p.to = t[n]; p.k = k; if (v && v[n] !== undefined) p.s = v[n]; if (still) { p.v = p.to; p.s = 0 } } wake(); return m }
  m.set = (t) => { for (const n in t) { const p = P[n]; p.v = p.to = t[n]; p.s = 0 } if (!raf) draw(m); return m }
  m.rests = () => (raf ? new Promise((r) => ends.push(r)) : Promise.resolve()); m.draw = () => draw(m); m.stop = () => cancelAnimationFrame(raf)
  draw(m); return m
}

/** el scrolls: under the finger 1 : 1, let go it goes on and slows down as a page of a phone does, beyond its ends it gives and comes back */
const scroll22 = (p, el, { max, move } = {}) => {
  let off = 0, v = 0, raf = 0, last = 0, from = 0, held = false; const most = () => (typeof max === 'function' ? max() : max)
  const lay = () => { el.style.transform = `translateY(${(-Math.round(off * 2) / 2).toFixed(1)}px)`; move?.(off) }
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1), M = most(), over = off < 0 ? off : off > M ? off - M : 0; last = now
    if (over) { const w = 2 * Math.PI / .42; for (let i = 0; i < 8; i++) { const o = off < 0 ? off : Math.max(0, off - M); v += (-w * w * o - 2 * w * v) * dt / 8; off += v * dt / 8 } if (Math.abs(over) < .3 && Math.abs(v) < 8) { off = off < M / 2 ? 0 : M; v = 0 } } else { off += v * dt; v *= .998 ** (dt * 1000); if (Math.abs(v) < 6) v = 0 }
    lay(); if (v || off < 0 || off > M) raf = requestAnimationFrame(frame) }
  const go = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  finger19(p, el, { down: () => { held = true; from = off; v = 0; cancelAnimationFrame(raf); raf = 0 }, move: (_, [, dy]) => { const M = most(), o = from - dy; off = o < 0 ? -rubber22(-o, 800) : o > M ? M + rubber22(o - M, 800) : o; lay() }, up: (_, { v: [, vy] }) => { held = false; v = -vy; go() } })
  el.addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey) return; const M = most(), o = clamp(off + e.deltaY / (p.s.getBoundingClientRect().width / 360), 0, M); if (o === off) return; e.preventDefault(); e.stopPropagation(); v = 0; off = o; lay() }, { passive: false })
  lay(); return { get off() { return off }, set: (o) => { off = o; v = 0; lay() }, to: (o, s = .7) => new Promise((r) => { if (still) { off = o; lay(); return r() } const a = off, t0 = performance.now(); const f = (n) => { if (held) return r(); const u = clamp((n - t0) / 1000 / s * (window.slow12 || 1), 0, 1); off = mix(a, o, u * u * (3 - 2 * u)); lay(); u < 1 ? requestAnimationFrame(f) : r() }; requestAnimationFrame(f) }) }
}

/** Shows by itself what can be done with a piece; see above */
const loop22 = (root, script, { first = 1.2, again = 2.4, quiet = 12 } = {}) => {
  if (still) return () => {}
  let run = 0, off = -1e9, ended = false, seen = true
  const HALT = {}, sleep = (s, me) => new Promise((y, no) => setTimeout(() => (me === run && !ended ? y() : no(HALT)), s * 1000 / (window.slow12 || 1)))
  const dot = document.createElement('i'); dot.style.cssText = 'position:absolute;left:0;top:0;width:44px;height:44px;margin:-22px;border-radius:50%;background:rgb(127 127 127 / .28);box-shadow:0 0 0 1px rgb(255 255 255 / .35);opacity:0;pointer-events:none;z-index:99;transition:opacity .18s, scale .18s;scale:1.3'
  const send = (p, type, x, y) => { const b = p.s.getBoundingClientRect(), k = b.width / 360, X = b.left + x * k, Y = b.top + y * k; if (!dot.isConnected || dot.parentNode !== p.dev) p.dev.append(dot); dot.style.translate = `${x + 12}px ${y + 12}px`
    const el = type === 'pointerdown' ? (t.el = [...elements(root, X, Y)].find((e) => getComputedStyle(e).pointerEvents !== 'none') || p.s) : t.el; el?.dispatchEvent(new PointerEvent(type, { bubbles: true, composed: true, pointerId: 77, isPrimary: true, clientX: X, clientY: Y, button: 0, buttons: type === 'pointerup' ? 0 : 1 })) }
  const elements = (r, X, Y) => (r.elementsFromPoint ? r.elementsFromPoint(X, Y) : document.elementsFromPoint(X, Y))
  const t = { el: null, wait: (s) => sleep(s, t.me),
    drag: async (p, way, seconds = .6, hold = 0) => { const D = way.map((q, i) => (i ? Math.hypot(q[0] - way[i - 1][0], q[1] - way[i - 1][1]) : 0)), all = D.reduce((a, b) => a + b, 0) || 1, n = Math.max(3, Math.round(seconds * 60)), at = (u) => { let d = u * all; for (let i = 1; i < way.length; i++) { if (d <= D[i] || i === way.length - 1) { const k = D[i] ? Math.min(1, d / D[i]) : 1; return [mix(way[i - 1][0], way[i][0], k), mix(way[i - 1][1], way[i][1], k)] } d -= D[i] } return way.at(-1) }
      dot.style.opacity = 1; dot.style.scale = 1; send(p, 'pointerdown', ...way[0]); try { await sleep(Math.max(.05, hold), t.me); for (let i = 1; i <= n; i++) { const u = i / n; send(p, 'pointermove', ...at(u * u * (3 - 2 * u))); await sleep(seconds / n, t.me) } } finally { send(p, 'pointerup', ...way.at(-1)); dot.style.opacity = 0; dot.style.scale = 1.3 } },
    tap: async (p, x, y, s = .09) => { dot.style.opacity = 1; dot.style.scale = 1; send(p, 'pointerdown', x, y); try { await sleep(s, t.me) } finally { send(p, 'pointerup', x, y); dot.style.opacity = 0; dot.style.scale = 1.3 } } }
  const go = async () => { while (!ended) { const me = ++run; t.me = me; try { await sleep(first, me); await script(t); await sleep(again, me) } catch (e) { if (e !== HALT) throw e } while (!ended && (performance.now() - off < quiet * 1000 || !seen)) await new Promise((r) => setTimeout(r, 300)) } }
  const real = (e) => { if (e.pointerId === 77) return; off = performance.now(); run++ }
  root.addEventListener('pointerdown', real, true); root.addEventListener('keydown', real, true); const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (!seen) run++ }); io.observe(root.host); go(); return () => { ended = true; run++; io.disconnect() }
}

/** Pictures made by the phone's own code, on one sheet, played. hold: seconds it stays at its end; still: which picture is shown to somebody who wants nothing to move */
const film22 = (src, { n, across, fps = 30, w = 384, h = 824, hold = 1.4, name = 'Film', rest = n - 1, round = 0 }) => (root) => {
  root.innerHTML = `<div class="fm22" tabindex="0" role="img" aria-label="${name}" style="width:${w}px;height:${h}px"><canvas></canvas><div class="bar22"><i></i></div></div>`
  const box = root.querySelector('.fm22'), c = root.querySelector('canvas'), bar = root.querySelector('.bar22 i'), g = c.getContext('2d'), img = new Image(); let at = still ? rest : 0, raf = 0, last = 0, held = 0, seen = false, wait = 0, end = false
  const draw = () => { const i = clamp(Math.floor(at), 0, n - 1), iw = img.naturalWidth / across, ih = img.naturalHeight / Math.ceil(n / across); g.drawImage(img, (i % across) * iw, Math.floor(i / across) * ih, iw, ih, 0, 0, c.width, c.height); bar.style.width = (100 * i / (n - 1)).toFixed(1) + '%' }
  const frame = (now) => { raf = 0; if (end) return; const dt = Math.min(.1, (now - last) / 1000) * (window.slow12 || 1); last = now; if (!held && seen) { if (wait > 0) wait -= dt; else { at += dt * fps; if (at >= n) { at = 0 } else if (at >= n - 1) { at = n - 1; wait = hold; draw(); at = n } } if (at < n) draw() } if (seen && !still) raf = requestAnimationFrame(frame) }
  img.onload = () => { const iw = img.naturalWidth / across, ih = img.naturalHeight / Math.ceil(n / across); c.width = iw; c.height = ih; if (round) c.style.borderRadius = round + 'px'; draw(); go() }; img.src = src
  const go = () => { if (!raf && seen && img.complete && !still) { last = performance.now(); raf = requestAnimationFrame(frame) } }, io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; go() }); io.observe(box)
  box.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); const x0 = e.clientX, a0 = Math.min(at, n - 1), k = box.getBoundingClientRect().width; held = 1; try { box.setPointerCapture(e.pointerId) } catch {} const mv = (q) => { at = clamp(a0 + (q.clientX - x0) / k * n * .8, 0, n - 1); draw() }, up = () => { held = 0; wait = .6; for (const [t, f] of [['pointermove', mv], ['pointerup', up], ['pointercancel', up]]) box.removeEventListener(t, f) }; box.addEventListener('pointermove', mv); box.addEventListener('pointerup', up); box.addEventListener('pointercancel', up) })
  box.addEventListener('keydown', (e) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d) { e.preventDefault(); at = clamp(Math.min(at, n - 1) + d, 0, n - 1); wait = 4; draw() } }); return () => { end = true; io.disconnect(); cancelAnimationFrame(raf) }
}

// Version 23: what is new for every set of it. (Everything of v22/kit22.js is there as well: read its head first.)
//
//   const p = phone23(root, { page, dark })      as phone22, with the line at the top as it is now: the charge with its figure in it, the time without a typewriter's 1. In dark pages it is white by itself
//   lines23(p.s, 62, { how, bars, busy })        that line alone. how: 'in' the figure in the charge (what is built), 'none' no figure, 'line' as a thin line. bars: 0 to 4 of the signal, or null; busy: it charges
//   time23('18:02')                              a time in large type, as html: its colon stands in the middle of the figures (class fig23 on what holds it)
//   ink23(el)                                    'dark' or 'light': what el's ground is
'use strict'
const time23 = (t) => t.replace(':', '<i>:</i>')
const sign23 = (charge, { how = 'in', bars = null, busy = false } = {}) => {
  // one height for all of it (12), one weight (1.7), round ends; what is there but not lit has a quarter of the ink
  const Y = 14, bow = (r, a) => `M${(8.6 - r * Math.sin(a)).toFixed(2)} ${(Y - 1.6 - r * Math.cos(a)).toFixed(2)}A${r} ${r} 0 0 1 ${(8.6 + r * Math.sin(a)).toFixed(2)} ${(Y - 1.6 - r * Math.cos(a)).toFixed(2)}`
  const wifi = `<circle cx="8.6" cy="${Y - 1.7}" r="1.45"/><path d="${bow(5.2, .78)}${bow(9.55, .79)}" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/>`
  const signal = bars === null ? '' : `<g transform="translate(-22 0)">${[4.4, 6.9, 9.4, 11.9].map((h, i) => `<rect x="${i * 4}" y="${(Y - h).toFixed(1)}" width="2.4" height="${h}" rx="1.2" opacity="${i < bars ? 1 : .24}"/>`).join('')}</g>`
  const w = 27, h = 13, low = charge <= 15 && !busy, ink = low ? '#c0402f' : 'currentColor', id = 'c' + Math.random().toString(36).slice(2, 8), figure = `<text x="${w / 2}" y="${h / 2 + 3.85}" text-anchor="middle" style="font:500 10.8px/1 var(--taste-sans);letter-spacing:-.015em;font-variant-numeric:proportional-nums"`
  const bolt = `<path d="M14.9 1.5 9.3 7.35h3.2L11.6 11.6l5.9-6h-3.4z" fill="var(--ground23)" stroke="${ink}" stroke-width="2" paint-order="stroke" stroke-linejoin="round"/>`
  const all = (o) => `<clipPath id="${id}"><rect width="${w}" height="${h}" rx="4.7"/></clipPath><g clip-path="url(#${id})"><rect width="${w}" height="${h}" fill="currentColor" opacity="${o}"/><rect width="${(w * Math.max(charge, 4) / 100).toFixed(1)}" height="${h}" fill="${ink}"/></g>`
  const body = how === 'out'
    ? `<rect x=".75" y=".75" width="${w - 1.5}" height="${h - 1.5}" rx="4" fill="none" stroke="${ink}" stroke-width="1.5"/>${busy ? bolt.replace('var(--ground23)', ink).replace(/stroke="[^"]*"/, 'stroke="var(--ground23)"') : figure + ` fill="${ink}">${charge}</text>`}`
    : all(how === 'none' ? .24 : .40) + (busy ? bolt : how === 'in' ? figure + ` fill="var(--ground23)">${charge}</text>` : '')
  return `<svg class="ln23" width="53" height="16" viewBox="0 0 53 16" fill="currentColor">${signal}${wifi}<g transform="translate(26 1.5)">${body}</g></svg>`
}
const lines23 = (s, charge = 62, o) => s.querySelectorAll('.b10').forEach((b) => {
  const [t, r] = b.children; b.style.padding = '0 24px'
  t.style.cssText = 'font:400 14px/20px var(--taste-sans);letter-spacing:-.0095em;font-variant-numeric:proportional-nums'
  r.innerHTML = sign23(charge, o); r.style.cssText += ';display:flex;align-items:center'
  const c = getComputedStyle(b).color.match(/\d+/g) || [0, 0, 0]; b.style.setProperty('--ground23', +c[0] > 128 ? '#000' : '#fff')
})
const phone23 = (root, o = {}) => { const p = phone22(root, o); lines23(p.s); setTimeout(() => lines23(p.s), 0); return p }

/* Her field (version 23): how hard she thinks is a slider, and the key at the right turns its lines. All numbers are those of the phone: apps/open/agent/src/pages/hard.rs and lines.rs */
'use strict'

/* ================================================================== THE SIGN AS LINES THAT TURN
   Every sign is the same few lines and a body: left, middle, right (where the middle of each is, how it leans, half of its length), a short one on the foot of the left and of the right one (how far from it, half
   of its length), the square in the middle. What is aimed at less than nothing is gone before the rest is in its place */
const EIGHTH23 = Math.PI / 4, HALF23 = 3 * Math.SQRT2, NONE23 = [-3.2, -.6], KEYS23 = ['a0', 'a1', 'a2', 'a3', 'b0', 'b1', 'b2', 'b3', 'c0', 'c1', 'c2', 'c3', 'f', 's', 'q']
const LINES23 = {
  voice: [8.3, 12, 0, 4, 12, 12, 0, 7, 15.7, 12, 0, 4, Math.hypot(3.7, 4), 1.3, -1.8],
  up: [9, 8.2, EIGHTH23, HALF23, 12, 12.15, 0, 6.85, 15, 8.2, -EIGHTH23, HALF23, ...NONE23, -1.8],
  x: [12, 12, -EIGHTH23, 5.5 * Math.SQRT2, 12, 12, 0, -7, 12, 12, EIGHTH23, 5.5 * Math.SQRT2, ...NONE23, -1.8],
  stop: [12, 12, 0, -2.8, 12, 12, 0, -2.8, 12, 12, 0, -2.8, ...NONE23, 4.4],
}
const bare23 = (v) => v[3] <= -1 && v[7] <= -1 && v[11] <= -1
const leans23 = (v, of) => v.map((x, i) => (i === 2 || i === 6 || i === 10 ? of[i] : x))
/** The sign on a canvas `size` across, its box `box` of that, in `ink`: → { to(name), is } */
const turns23 = (host, { size, box = 22, width = 1.8, ink = '#000', name = 'voice' }) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.max(2, Math.min(3, window.devicePixelRatio || 1)) * (size > 100 ? 1 : 1.5); c.width = c.height = Math.round(size * D); c.style.cssText = `display:block;width:${size}px;height:${size}px;pointer-events:none`; host.append(c)
  const k = box / 24, r = width / 2
  const line = (x, y, lean, half) => { const w = r * clamp(1 + Math.min(half, 0), 0, 1); if (w <= 0) return; const h = Math.max(half, 0), s = Math.sin(lean) * h, t = -Math.cos(lean) * h; g.lineWidth = 2 * w / k; g.beginPath(); g.moveTo(x - s, y - t); g.lineTo(x + s + 1e-4, y + t); g.stroke() }
  const draw = (m) => { const v = KEYS23.map((n) => m[n]); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, size, size); g.translate(size / 2 - 12 * k, size / 2 - 12 * k); g.scale(k, k); g.strokeStyle = g.fillStyle = ink; g.lineCap = 'round'
    for (const [i, side] of [[0, -1], [4, 0], [8, 1]]) { const [x, y, a, h] = v.slice(i, i + 4); line(x, y, a, h); if (side && v[12] > 0) { const l = Math.max(h, 0), n = v[12] / Math.hypot(3.7, 4); line(x - Math.sin(a) * l + side * n * 3.7, y + Math.cos(a) * l - n * 4, 0, v[13]) } }
    const q = v[14] + r / k; if (q > 0) { g.beginPath(); g.roundRect(12 - q, 12 - q, 2 * q, 2 * q, Math.min(q, 2 + r / k)); g.fill() } }
  let is = name, aim = LINES23[name]; const of = (v) => Object.fromEntries(KEYS23.map((n, i) => [n, v[i]])), m = moves22(of(aim), draw).fine(...KEYS23)
  return { el: c, get is() { return is }, to(n) { if (n === is) return; let v = LINES23[n]; const now = KEYS23.map((q) => m[q]); if (bare23(now)) m.set(of(leans23(now, v))); if (bare23(v)) v = leans23(v, aim); is = n; aim = v; m.to(of(v), [.30, .86]) }, set(n) { is = n; aim = LINES23[n]; m.set(of(aim)) } }
}

/* ================================================================== HER RING, THAT SHOWS HOW HARD SHE THINKS
   One light with a short tail when she thinks a little, then two, then three that follow each other: violet::faceplate::ring `hard` */
const RING23 = (() => {
  let s = ringEngine.toString()
  for (const [a, b] of [['handMix = 0, head = 0;', 'handMix = 0, head = 0, hard = .5, hardTo = .5;'], ['get mode() { return mode; },', 'get mode() { return mode; }, hard(h) { hardTo = h; },'], ['t += dt;', 't += dt; hard += (hardTo - hard) * (1 - Math.exp(-dt * 6));'],
    ['heads = [0, 1, 2].map((k) => t * 2.6 + (k * TAU) / 3)', 'two = Math.min(hard, .5), three = Math.max(0, hard - .5), tail = 3.2 - 2.3 * hard, heads = [0, TAU * (two + three / 3), TAU * three * 2 / 3].map((b) => t * 2.6 - b)'], ['Math.exp(-behind * 1.25)', 'Math.exp(-behind * tail)']]) { if (!s.includes(a)) throw Error('ring.js is another one: ' + a); s = s.replace(a, b) }
  return (0, eval)('(' + s + ')')
})()
const her23 = (p, [x, y, s], ink = '#fff') => { const cv = document.createElement('canvas'), g = cv.getContext('2d'), e = RING23(120), B = Math.round(s * 1.5), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); cv.width = cv.height = B * D; cv.style.cssText = `position:absolute;left:${x - B / 2}px;top:${y - B / 2}px;width:${B}px;height:${B}px;pointer-events:none`; p.s.append(cv)
  loop7(cv, (t, dt) => { e.step(dt); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, B, B); drawn16(e, g, B / 2, B / 2, s, ink) }); e.el = cv; return e }

/* ================================================================== HOW HARD SHE THINKS: THE KEY IS A SLIDER */
const HARD23 = { FROM: 62, WIDE: 180, HIGH: 36, IN: 16, DOT: 4, DOT_IN: 18, ROUND: 6, OPENS: [.30, 1], SETTLES: [.34, .72], HELD: [.30, .80], GIVES: 5, GROWS: 1, HOLDS: .5, RUNS_ON: .08, STAYS: 1200, FILLS: .15, KEY: '#232323', INK: '#ececec', HINT: '#737373' }
const part23 = (k, a, b) => clamp((k - a) / (b - a), 0, 1)
/** o: { y, key: () => [x, w] where its key stands, or null for one that is always open; levels, at, from, wide, onhow(0..1), onopen(k), onset(n) } */
const hard23 = (p, o) => {
  const H = HARD23, X = o.from ?? H.FROM, W = o.wide ?? H.WIDE, L = o.levels, c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.max(2, Math.min(3, window.devicePixelRatio || 1)) * 1.5, PX = 14, w = W + 2 * PX, h = H.HIGH + 16
  c.width = w * D; c.height = h * D; c.style.cssText = `position:absolute;left:${X - PX}px;top:${o.y - 8}px;width:${w}px;height:${h}px;pointer-events:none`; (o.host || p.s).append(c)
  let font = ''; const wide = (t) => { g.font = font; if ('letterSpacing' in g) g.letterSpacing = '-0.084px'; return g.measureText(t).width }
  let least = 58, way = 1, gap = 1; const sized = () => { font = `400 14px ${getComputedStyle(p.s).fontFamily}`; least = 2 * H.IN + Math.round(2 * wide(L[0])) / 2; way = W - least; gap = way / Math.max(1, L.length - 1) }; sized()
  let at = o.at, finger = null, timer = 0, opened = !o.key
  const line = (m) => { const grow = H.GROWS * m.h, l = Math.max(0, -m.e), r = Math.max(0, m.e - way), own = W + 2 * grow, all = own + l + r, high = (H.HIGH + 2 * grow) * own / all, x = -grow - l; return { x0: x, x1: W + grow + r, high, end: m.e < way - .01 ? x + (grow + least + Math.max(0, m.e)) * all / own : null, word: H.IN + grow + l / 2 } }
  const draw = (m) => {
    const k = clamp(m.o, 0, 1), b = line(m); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, w, h); o.onopen?.(k); o.onhow?.(clamp(m.e / way, 0, 1), opened); if (k <= 0 && o.key) return
    const [kx, kw] = o.key ? o.key() : [X, W], x0 = mix(kx - X, b.x0, k), x1 = mix(kx - X + kw, b.x1, k), high = mix(H.HIGH, b.high, k), y = 8 + H.HIGH / 2, full = b.end === null && k >= 1, end = full ? 1e4 : x0 + ((b.end ?? b.x1) - b.x0) * part23(k, H.FILLS, 1), word = x0 + mix(H.IN, b.word, k)
    g.translate(PX, 0); g.save(); g.beginPath(); g.roundRect(x0, y - high / 2, x1 - x0, high, high / 2); g.clip(); g.fillStyle = H.KEY; g.fillRect(-PX, 0, w, h)
    g.globalAlpha = part23(k, .5, 1); g.fillStyle = H.HINT; for (let n = 1; n < L.length; n++) { g.beginPath(); g.arc(least + gap * n - H.DOT_IN, y, H.DOT / 2, 0, 7); g.fill() } g.globalAlpha = 1
    const words = (ink) => { g.font = font; if ('letterSpacing' in g) g.letterSpacing = '-0.084px'; g.textBaseline = 'alphabetic'; g.fillStyle = ink; L.forEach((t, n) => { const v = smooth19(0, 1, m['w' + n]); if (v < .01) return; g.save(); g.globalAlpha = v; if (v < .99) g.filter = `blur(${(3 * D * (1 - v)).toFixed(1)}px)`; g.fillText(t, word, y + 4.95); g.restore() }) }
    words(H.INK)
    if (end > x0) { const t = y - high / 2, r = Math.min(H.ROUND, high / 2); g.beginPath(); if (full) g.rect(x0 - 9, t, 1e4, high); else { g.moveTo(x0 - 9, t); g.lineTo(end - r, t); g.arcTo(end, t, end, t + r, r); g.lineTo(end, t + high - r); g.arcTo(end, t + high, end - r, t + high, r); g.lineTo(x0 - 9, t + high); g.closePath() } g.clip(); g.fillStyle = '#fff'; g.fillRect(-PX, 0, w, h); words('#000') }
    g.restore()
  }
  const m = moves22({ o: o.key ? 0 : 1, e: gap * at, h: 0, ...Object.fromEntries(L.map((_, n) => ['w' + n, n === at ? 1 : 0])) }, draw).fine('o', 'h', ...L.map((_, n) => 'w' + n))
  const says = (n) => { if (n === at) return false; m.to({ ['w' + at]: 0 }, [.12, 1]); at = n; m.to({ ['w' + n]: 1 }, [.24, 1]); return true }
  const held = (raw) => (raw < 0 ? -rubber22(-raw, H.GIVES) : raw > way ? way + rubber22(raw - way, H.GIVES) : raw - H.HOLDS * gap / 6.28319 * Math.sin(raw / gap * 6.28319))
  const free = (e) => { let a = 0, b = way; for (let i = 0; i < 24; i++) { const q = (a + b) / 2; if (held(q) < e) a = q; else b = q } return (a + b) / 2 }, near = (raw) => clamp(Math.round(raw / gap), 0, L.length - 1)
  const f = { m, el: c, get at() { return at }, get open() { return opened }, lay() { sized(); m.set({ e: gap * at }) },
    opens() { clearTimeout(timer); opened = true; m.to({ o: 1 }, H.OPENS) },
    shuts() { clearTimeout(timer); if (!o.key || !opened) return; opened = false; finger = null; m.to({ o: 0, h: 0 }, H.OPENS); m.draw() },
    leaves() { clearTimeout(timer); timer = setTimeout(() => f.shuts(), H.STAYS / (window.slow12 || 1)) },
    goes(n, v = 0) { says(n); m.to({ e: gap * n }, H.SETTLES, { e: clamp(v, -260, 260) }); o.onset?.(n) },
    down([x]) { const first = !opened; f.opens(); m.set({ e: m.e }); finger = { x0: x, from: free(clamp(m.e, 0, way)), first }; m.to({ h: 1 }, H.HELD) },
    move([x]) { if (!finger) return; const raw = finger.from + x - finger.x0; m.set({ e: held(raw) }); says(near(raw)) },
    up([x], { tap, v }) { if (!finger) return; const q = finger; finger = null; m.to({ h: 0 }, H.HELD); f.leaves(); const raw = q.from + x - q.x0; if (tap) { if (q.first) return m.to({ e: gap * at }, H.SETTLES); return f.goes(near(x - X - least + H.DOT_IN)) } f.goes(near(raw + clamp(v[0] * H.RUNS_ON, -gap / 2, gap / 2)), v[0] * .6) } }
  return f
}

/* ================================================================== HER PAGE WITH THE FIELD */
/** The field: its words, the plus, who answers, how hard, the microphone, the white key. o: { foot, levels, at, model, hint, one: only the first key } */
const field23 = (p, { foot = 788, levels = ['Low', 'Medium', 'High'], at = 1, model = '6.2 Sol', hint = 'Ask Violet', one = false, onhow, onset } = {}) => {
  const e = document.createElement('div'), y = foot - 46; e.className = 'fd23'; e.style.top = foot - 100 + 'px'
  e.innerHTML = `<div class="wr23"><em>${hint}</em><span></span><i></i></div><button class="pl23" aria-label="Add">${sg12('plus', 24, false, 1.75)}</button><button class="k23 who23" style="left:50px"><span>${model}</span><svg width="8" height="5" viewBox="0 0 8 5" fill="none" stroke="#9a9a9a" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M.8.900L4 4.100 7.200.900"/></svg></button><button class="k23 hw23"></button><button class="mi23" aria-label="Dictate">${sg12('mic', 22, false, 1.8)}</button><button class="go23" aria-label="Talk"></button>`
  p.s.append(e); const $ = (q) => e.querySelector(q), who = $('.who23'), how = $('.hw23'), f = { el: e, who, how, go: turns23($('.go23'), { size: 44 }), words: $('.wr23 span'), hint: $('.wr23 em'), caret: $('.wr23 i') }
  if (one) { how.remove(); return f }
  const says = (n) => { how.textContent = levels[n]; how.setAttribute('aria-label', 'How hard: ' + levels[n]) }; says(at); const X = () => 62 + who.offsetWidth + 4
  const s = f.slider = hard23(p, { y, levels, at, key: () => [X(), how.offsetWidth], onset: (n) => { says(n); onset?.(n) }, onhow, onopen: (k) => { who.style.opacity = (1 - part23(k, 0, .5)).toFixed(3); who.style.pointerEvents = k > .02 ? 'none' : ''; how.style.opacity = k > 0 ? 0 : 1 } })
  // (one place takes the finger for both: the key as long as it is one, all of the row while it is open)
  const hit = document.createElement('i'); hit.className = 'ht23'; p.s.append(hit); const lies = () => { hit.style.cssText = s.open ? `left:60px;width:188px;top:${y - 10}px` : `left:${X() - 2}px;width:${how.offsetWidth + 4}px;top:${y - 10}px` }; lies()
  finger19(p, hit, { slop: 4, down: (a) => { s.down(a); lies() }, move: (b) => s.move(b), up: (b, u) => s.up(b, u) })
  how.tabIndex = 0; how.addEventListener('keydown', (q) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[q.key]; if (!d) return; q.preventDefault(); s.opens(); s.goes(clamp(s.at + d, 0, levels.length - 1)); s.leaves(); lies() })
  p.s.addEventListener('pointerdown', (q) => { if (q.composedPath()[0] !== hit && s.open) s.shuts() }, true)
  const was = s.shuts; s.shuts = () => { was(); lies() }
  // (its sheet and its letters come a moment after it)
  const lay = () => { s.lay(); how.style.left = X() - 12 + 'px'; lies() }; setTimeout(lay, 0); document.fonts.ready.then(() => setTimeout(lay, 0))
  return f
}
/** Her first page, as the phone draws it: the round keys, the question, what one can begin with; her ring and the field are alive */
const page23 = (root, src = 'home') => { const p = phone23(root, { page: `<div class="pg23"><img src="${HERE23}${src}.webp" alt="" draggable="false"></div>`, dark: true }); p.s.style.background = '#000'; return p }

/* 810 */
const slider23 = ({ levels, at = 1 } = {}) => (root) => {
  const p = page23(root), ring = her23(p, [180, 254, 180]); ring.set('idle')
  const f = field23(p, { levels, at, onhow: (h, open) => { ring.hard(h); ring.set(open ? 'think' : 'idle') } })
  return loop22(root, async (t) => { await t.drag(p, [[196, 762], [262, 763]], .62, .34); await t.wait(2.6); await t.tap(p, 200, 761); await t.wait(.8); await t.tap(p, 92, 761); await t.wait(2.6) }, { first: 1.4, again: 1.4 })
}

/* ================================================================== 812: THE KEY AT THE RIGHT, LARGE BESIDE ITS REAL SIZE
   One writes, sends, she thinks, she answers: the voice's bars, the arrow, the square, the bars. Both keys do the same thing */
const ROWS23 = [['qwertyuiop', 21, 35.33, 609], ['asdfghjkl', 38.500, 35.370, 657.500], ['zxcvbnm', 74, 35.330, 706]], BOARD23 = Object.fromEntries(ROWS23.flatMap(([l, x, d, y]) => [...l].map((c, i) => [c, [x + i * d, y, 30, 38]])))
Object.assign(BOARD23, { ' ': [180, 755, 171, 38], back: [333.500, 705, 40, 38], send: [312.500, 755, 83, 38] })
const key23 = (root) => {
  root.innerHTML = '<div class="two23"><div class="ph23"></div><div class="bg23"><button class="lg23" aria-label="The same key, large"></button></div></div>'
  const r = root.querySelector('.ph23').attachShadow({ mode: 'open' }), dress = () => { r.adoptedStyleSheets = [...new Set([...r.adoptedStyleSheets, ...root.adoptedStyleSheets])] }; setTimeout(dress, 0)
  const p = page23(r, 'type'), ring = her23(p, [180, 222, 116]), big = turns23(root.querySelector('.lg23'), { size: 220, box: 110, width: 9 }), f = field23(p, { foot: 578, hint: 'Ask Violet' }), q = p.$('.pg23'); ring.set('idle')
  const said = document.createElement('div'); said.className = 'tk23'; said.innerHTML = '<div class="me23"></div><div class="an23"></div>'; p.s.append(said); const me = said.firstChild, an = said.lastChild, small = her23(p, [48, 184, 52]); small.set('think')
  const cv = [...p.s.querySelectorAll('canvas')], large = cv.find((c) => c.style.width === '174px'), little = cv.find((c) => c.style.width === '78px'); for (const c of [large, little]) c.style.transition = 'opacity .16s'; little.style.opacity = 0
  let text = '', busy = 0, run = 0; const sign = () => (busy ? 'stop' : text ? 'up' : 'voice'), shows = () => { f.words.textContent = text; f.hint.style.opacity = text ? 0 : 1; f.caret.style.opacity = busy ? 0 : 1; const s = sign(); f.go.to(s); big.to(s); root.querySelector('.lg23').ariaLabel = { voice: 'Talk', up: 'Send', stop: 'Stop' }[s] }
  const fresh = () => { run++; busy = 0; text = ''; said.classList.remove('on', 'told'); q.classList.remove('gone'); large.style.opacity = 1; little.style.opacity = 0; f.hint.textContent = 'Ask Violet'; shows() }
  const types = (c) => { if (said.classList.contains('on') && !busy && !text) { said.classList.remove('on', 'told'); little.style.opacity = 0; q.classList.remove('gone'); large.style.opacity = 1 } if (c === 'back') text = text.slice(0, -1); else if (text.length < 34) text += text ? c : c.toUpperCase(); shows() }
  const sends = async () => { const n = ++run; me.textContent = text.trim(); an.textContent = 'It is dimmer now, and stays so until the morning.'; text = ''; busy = 1; q.classList.add('gone'); large.style.opacity = 0; said.classList.remove('told'); said.classList.add('on'); little.style.opacity = 1; small.set('think'); f.hint.textContent = 'Add something'; shows(); await rest19(2.4); if (n !== run) return; busy = 0; said.classList.add('told'); small.set('idle'); f.hint.textContent = 'Ask Violet'; shows() }
  const next = () => { if (busy) { run++; busy = 0; an.textContent = 'Stopped.'; said.classList.add('told'); small.set('idle'); f.hint.textContent = 'Ask Violet'; shows() } else if (text.trim()) sends(); else { text = 'Dim it'; shows() } }
  for (const [c, [x, y, w, h]] of Object.entries(BOARD23)) { const b = document.createElement('button'); b.className = 'kb23'; b.style.cssText = `left:${x - w / 2 - 2}px;top:${y - h / 2 - 4}px;width:${w + 4}px;height:${h + 8}px`; b.setAttribute('aria-label', c === ' ' ? 'space' : c); b.innerHTML = '<i></i>'; b.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); b.classList.add('dn'); setTimeout(() => b.classList.remove('dn'), 110); if (c === 'send') { if (text.trim()) sends() } else types(c) }); if (c.length > 1 || c === ' ') b.tabIndex = -1; else b.tabIndex = -1; p.s.append(b) }
  for (const b of [f.el.querySelector('.go23'), root.querySelector('.lg23')]) b.addEventListener('click', next)
  root.addEventListener('keydown', (e) => { if (e.metaKey || e.ctrlKey || e.altKey) return; if (/^[a-z ]$/i.test(e.key) && !(e.key === ' ' && e.target?.tagName === 'BUTTON')) { e.preventDefault(); types(e.key.toLowerCase()) } else if (e.key === 'Backspace') { e.preventDefault(); types('back') } }); shows()
  const at = (c) => BOARD23[c].slice(0, 2)
  if (still) { text = 'Dim it'; shows() }
  return loop22(r, async (t) => { fresh(); await t.wait(.7); await t.tap(p, ...at('d')); await t.wait(.9); await t.tap(p, ...at('back')); await t.wait(.9); for (const c of 'dim it') { await t.tap(p, ...at(c), .07); await t.wait(.1) } await t.wait(.8); await t.tap(p, 320, 550); sends(); await t.wait(5) }, { first: .8, again: 1 })
}

/* ================================================================== 811: ONE KEY SAYS BOTH; HOW HARD BELONGS TO THE MODEL, IN ITS LIST */
const LIST23 = [{ n: 'Violet', of: 'On your Mac', s: 'Violet' }, { n: 'GPT-6.2 Sol', of: 'ChatGPT', s: '6.2 Sol', levels: ['Low', 'Medium', 'High'], at: 1 }, { n: 'GPT-6.1 Terra', of: 'ChatGPT', s: '6.1 Terra', levels: ['Low', 'Medium', 'High'], at: 0 }, { n: 'Opus 5.6', of: 'Claude', s: 'Opus 5.6', levels: ['Low', 'Medium', 'High', 'Higher', 'Max'], at: 2 }]
const list23 = (root) => {
  const p = page23(root), ring = her23(p, [180, 254, 180]), f = field23(p, { one: true }), all = LIST23.map((x) => ({ ...x })), W = 250, ROW = 56, MORE = 48, X = 62, FOOT = 778, H = 16 + ROW * all.length + MORE; let is = 1
  const veil = document.createElement('i'), box = document.createElement('div'), lab = document.createElement('span'), behind = [p.$('.pg23'), f.el, [...p.s.querySelectorAll('canvas')].find((c) => c.style.width === '270px')]
  veil.className = 'vl23'; box.className = 'ls23'; box.style.cssText = `left:${X}px;top:${FOOT - H}px;width:${W}px;height:${H}px`; lab.className = 'lb23'; p.s.append(veil, box); box.append(lab)
  const says = () => { const x = all[is], t = x.s + (x.levels ? ` <em>${x.levels[x.at]}</em>` : ''); f.who.firstChild.innerHTML = t; lab.innerHTML = f.who.innerHTML }
  const lay = (m) => {
    const o = clamp(m.o, 0, 1), now = 16 + ROW * all.length + MORE * all.reduce((s, _, i) => s + m['h' + i], 0), kw = f.who.offsetWidth || 130, top = H - mix(36, now, o)
    box.style.clipPath = `inset(${top.toFixed(2)}px ${(W - mix(kw, W, o)).toFixed(2)}px 0 0 round ${mix(18, 28, o).toFixed(2)}px)`; box.style.backgroundColor = `color-mix(in srgb, #171717 ${(100 * part23(o, 0, .5)).toFixed(1)}%, #232323)`; box.style.visibility = o > .002 ? '' : 'hidden'; f.who.style.opacity = o > .002 ? 0 : 1; lab.style.opacity = (1 - part23(o, .1, .6)).toFixed(3)
    let y = H - now + 8; all.forEach((x, i) => { const q = m['h' + i]; x.row.style.transform = `translateY(${y.toFixed(2)}px)`; x.row.style.opacity = part23(o, .38, .92).toFixed(3); if (x.host) { x.host.style.opacity = part23(q, .4, 1).toFixed(3); x.host.style.visibility = q > .02 ? '' : 'hidden' } y += ROW + MORE * q })
    for (const e of behind) e.style.filter = o > .01 ? `blur(${(12 * o).toFixed(1)}px) brightness(${(1 - .35 * o).toFixed(3)})` : ''
  }
  all.forEach((x, i) => { const r = x.row = document.createElement('div'); r.className = 'rw23'; r.innerHTML = `<button><span>${x.n}</span><small>${x.of}</small><i>${sg12('check', 20)}</i></button>`; box.append(r); finger19(p, r.firstChild, { up: (_, { tap }) => tap && picks(i) }); if (!x.levels) return
    const host = x.host = document.createElement('div'); host.className = 'hs23'; r.append(host); const s = x.slider = hard23(p, { host, y: 8, from: 12, wide: W - 24, levels: x.levels, at: x.at, onset: (n) => { x.at = n; says() }, onhow: (h) => { if (i === is) ring.hard(h) } }), hit = document.createElement('i'), mine = (a) => [a[0] - X, a[1]]; hit.className = 'hi23'; host.append(hit)
    finger19(p, hit, { slop: 4, down: (a) => s.down(mine(a)), move: (b) => s.move(mine(b)), up: (b, u) => s.up(mine(b), u) }); setTimeout(() => s.lay(), 0); document.fonts.ready.then(() => setTimeout(() => s.lay(), 0)) })
  const m = moves22({ o: 0, ...Object.fromEntries(all.map((_, i) => ['h' + i, i === is ? 1 : 0])) }, lay).fine('o', ...all.map((_, i) => 'h' + i)); setTimeout(() => m.draw(), 0); document.fonts.ready.then(() => setTimeout(() => m.draw(), 0))
  const picks = (i) => { is = i; all.forEach((x, n) => { x.row.classList.toggle('on', n === i); m.to({ ['h' + n]: n === i && x.levels ? 1 : 0 }, [.34, 1]) }); says(); if (all[i].levels) ring.hard(all[i].at / (all[i].levels.length - 1)) }
  const shows = (on) => { veil.style.pointerEvents = on ? 'auto' : 'none'; box.style.pointerEvents = on ? '' : 'none'; ring.set(on ? 'think' : 'idle'); says(); m.to({ o: on ? 1 : 0 }, [on ? .32 : .28, 1]) }
  finger19(p, f.who, { up: (_, { tap }) => tap && shows(true) }); veil.addEventListener('pointerdown', () => shows(false)); picks(is); shows(false); ring.set('idle')
  const y = (e, by) => { const b = e.getBoundingClientRect(), s = p.s.getBoundingClientRect(); return (b.top - s.top) / (s.width / 360) + by }
  return loop22(root, async (t) => { if (is !== 1) picks(1); await t.tap(p, 110, 760); await t.wait(1); await t.drag(p, [[190, y(all[1].host, 26)], [258, y(all[1].host, 26)]], .6, .2); await t.wait(1.1); await t.tap(p, 180, 190); await t.wait(1.6); await t.tap(p, 110, 760); await t.wait(.9); await t.tap(p, 140, y(all[2].row, 28)); await t.wait(1.4); await t.tap(p, 180, 190); await t.wait(.8) }, { first: 1.2, again: 1.6 })
}

/* ================================================================== 813: THE CODE FOR A MAC, THERE WITH ITS PAGE
   Both pages as the phone draws them; her ring in the middle of the code is alive. One goes into the black (0.11 s), and then the other one is there with everything on it (0.25 s) */
const code23 = (root) => {
  const p = page23(root, 'first'), a = p.$('.pg23'), b = document.createElement('div'); b.className = 'pg23 co23'; b.innerHTML = `<img src="${HERE23}code.webp" alt="" draggable="false">`; p.s.insertBefore(b, a.nextSibling)
  const ring = her23(p, [180, 276, 40], '#000'); ring.set('idle'); b.append(ring.el); let there = false, run = 0
  const to = async (on) => { if (on === there) return; there = on; const n = ++run, [goes, comes] = on ? [a, b] : [b, a]; goes.style.transition = 'opacity .11s cubic-bezier(.3, 0, .7, 1)'; goes.style.opacity = 0; lay(); await rest19(.11); if (n !== run) return; comes.style.transition = still ? 'none' : 'opacity .25s cubic-bezier(.3, .1, .3, 1)'; comes.style.opacity = 1 }
  const key = (name, x, y, w, h, on, r) => { const e = document.createElement('button'); e.className = 'ky23'; e.setAttribute('aria-label', name); e.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px;border-radius:${r}px`; p.s.append(e); finger19(p, e, { down: () => { e.classList.add('dn') }, up: (_, { tap }) => { e.classList.remove('dn'); if (tap) to(on) } }); return e }
  const show = key('Show a code to your Mac', 12, 725, 336, 63, true, 27), back = key('Back', 12, 44, 44, 44, false, 22), lay = () => { show.style.display = there ? 'none' : ''; back.style.display = there ? '' : 'none' }; lay(); if (still) to(true)
  return loop22(root, async (t) => { await to(false); await t.wait(.5); await t.tap(p, 180, 757); await t.wait(3.4); await t.tap(p, 34, 66); await t.wait(1) }, { first: 1, again: .8 })
}

;(window.ROWS23 ||= []).push(() => {
  group23('How hard she thinks', [
    [810, 'ag23-hard', 'The key is a slider', slider23()],
    [811, 'ag23-list', 'In the list, under its model', list23],
  ])
  group23('The key at the right', [
    [812, 'ag23-turn', 'Its lines turn', key23, 792],
  ])
  group23('The code for a Mac', [
    [813, 'ag23-code', 'There with its page', code23],
  ])
})

}
