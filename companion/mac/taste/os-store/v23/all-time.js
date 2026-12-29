// Made by make.py from v19/liquid19.js, v19/scene19.js, v23/edges23.js, v22/kit22.js, v23/kit23.js, v23/time23.js
'use strict'
{ const group23 = (title, list) => GROUP23('time', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/time/', HERE22 = 'v22/built/'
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

// The soft edges once more: half as far as they reached, and a third as strong before what stands there. And what a page looks like behind a box.
const EDGE23 = {
  half: { RUN: 20, SHARE: [[0, 0], [4, .004], [8, .018], [12, .04], [16, .07], [20, .11], [24, .165], [28, .24], [33, .355], [38, .48], [44, .62], [50, .735], [58, .835], [68, .9], [82, .94], [108, .965]], FOCUS: [[.354, 0, 9], [1.11, 9, 25], [2.23, 25, 38], [3.87, 38, 74]] },
  under: { RUN: 6, SHARE: [[0, 0], [6, .02], [14, .11], [22, .22], [32, .38], [44, .56], [56, .72], [68, .84], [80, .91], [94, .955]], FOCUS: [[.354, 0, 6], [1.11, 6, 18], [2.23, 18, 34], [3.87, 34, 66]] },
  paler: { RUN: 20, SHARE: [[0, 0], [6, .012], [12, .05], [20, .13], [30, .27], [40, .44], [52, .62], [64, .77], [78, .88], [92, .94], [108, .97]], FOCUS: [] },
}
const edge23 = (kind, host, side, bar, ground, page) => {
  const { RUN, SHARE, FOCUS } = EDGE23[kind], high = side === 'head' ? bar + RUN : 800 - bar + RUN, top = side === 'head' ? 0 : 800 - high, e = document.createElement('div'), dir = side === 'head' ? 'to top' : 'to bottom', pc = (u) => (100 * Math.min(1, u / high)).toFixed(2) + '%', again = []
  e.className = 'ed22'; e.style.cssText = `top:${top}px;height:${high}px`
  for (const [r, a, b] of FOCUS) {
    const i = document.createElement('i'), m = `linear-gradient(${dir}, transparent ${pc(a)}, #000 ${pc(b)})`, c = page.cloneNode(true); c.inert = true; again.push(c)
    i.style.cssText = `overflow:hidden;background:rgb(${ground});mask-image:${m};-webkit-mask-image:${m}`; i.innerHTML = `<i style="position:absolute;left:0;top:${-top}px;width:360px;height:800px;filter:blur(${r}px)"></i>`; i.firstChild.append(c); e.append(i)
  }
  const g = document.createElement('i'); g.style.background = `linear-gradient(${dir}, ${SHARE.map(([u, s]) => `rgb(${ground} / ${s}) ${pc(u)}`).join(', ')})`; e.append(g); host.append(e)
  return (gone) => { const v = smooth19(0, 16, gone); for (const i of e.children) i.style.opacity = v.toFixed(3); for (const c of again) c.style.transform = page.style.transform }
}
const soft23 = (kind) => (root) => {
  const [a, b] = beside22(root, 2), ends = []
  const make = (r, dark) => {
    const page = document.createElement('div'); page.className = 'pg22e'
    const p = phone23(r, { page: '<i hidden></i>', dark }); p.dev.classList.toggle('dk22', dark); p.s.insertBefore(page, p.s.firstChild); p.s.style.background = dark ? '#000' : '#fff'
    const under = dark ? 88 : 148, first = dark ? 112 : 168; let high = 0
    if (dark) { let y = first; page.innerHTML = TALK22.map(([w, t]) => `<div class="tk22 ${w}">${t}</div>`).join(''); setTimeout(() => { for (const e of page.children) { e.style.top = y + 'px'; y += e.offsetHeight + (e.classList.contains('me') ? 20 : 24) } high = y; edges() }, 30) } else { page.innerHTML = light22(); [...page.children].forEach((e) => (e.style.top = parseFloat(e.style.top) + first - 112 + 'px')); high = first + 4 * 417; setTimeout(() => edges(), 30) }
    const edges = () => { const g = dark ? '0 0 0' : '255 255 255'; head = edge23(kind, layer, 'head', under, g, page); foot = edge23(kind, layer, 'foot', bar, g, page); s.set(s.off) }
    page.style.height = '2400px'; const bar = dark ? 680 : 732, layer = document.createElement('div'); layer.style.cssText = 'position:absolute;inset:0;pointer-events:none'; p.s.insertBefore(layer, page.nextSibling)
    let head = () => 0, foot = () => 0; const most = () => Math.max(0, high - bar + 24)
    const top = document.createElement('div'); top.style.cssText = 'position:absolute;inset:0;pointer-events:none;color:' + (dark ? '#fff' : '#000')
    top.innerHTML = `<span class="kd22" style="left:12px;top:44px">${dark ? sg12('left', 20) : '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="6.5" y="3" width="11" height="18" rx="3"/><path d="M10.800 6h2.400"/></svg>'}</span><span class="kd22" style="left:304px;top:44px">${sg12('plus', 20)}</span><div class="tl22" style="top:55px">${dark ? 'Tide Table' : 'App Store'}</div>` + (dark ? `<div class="fd22e">Ask Violet<div class="r"><span>${sg12('plus', 20)}</span><em>6.2 Sol</em><em>Medium</em><span class="go">${sg12('up', 20)}</span></div></div>` : `<div class="hd23r"><span>${sg12('search', 20)}</span><b class="on">Games</b><b>Tools</b><b>Media</b><b>Other</b></div><div class="ft22" style="background:#000;color:#fff;justify-content:center">Make an app</div>`)
    p.s.insertBefore(top, layer.nextSibling); const s = scroll22(p, page, { max: most, move: (o) => { head(o); foot(most() - o) } })
    ends.push(loop22(r, async (t) => { await s.to(dark ? 210 : 260, 2.2); await t.wait(1); await s.to(dark ? 430 : 720, 2.4); await t.wait(1.2); await s.to(0, 1.6) }, { first: 1.6, again: 1.2 })); return p
  }
  make(a, false); make(b, true); return () => ends.forEach((f) => f())
}
/* a box that asks, over a page with a picture and a black key: the page goes out of focus as far as the box has come (its blur gets wider, it is never a sharp page with a soft one over it), and black on it gets calm */
const box23 = (how) => (root) => {
  const p = phone23(root, { page: `<div class="un23"><img src="${HERE23}page.webp" alt=""><i class="cv23"></i></div><div class="sd23"></div>` }), un = p.s.querySelector('.un23'), sd = p.s.querySelector('.sd23'), cover = p.s.querySelector('.cv23'); lines23(p.s)
  const ask = document.createElement('div'); ask.className = 'ak23'; ask.innerHTML = `<h3>Delete Arrakis?</h3><p>What you saved in it goes with it.</p><div class="k"><button>Keep</button><button>Delete</button></div>`; p.s.append(ask)
  const open = document.createElement('button'); open.className = 'op23'; open.setAttribute('aria-label', 'Delete it'); open.style.cssText = 'left:12px;top:600px;width:72px'; p.s.append(open)
  const m = moves22({ k: 0 }, (m) => { const k = clamp(m.k, 0, 1); ask.style.transform = `translateY(${((1 - m.k) * 232).toFixed(2)}px)`; cover.style.top = (576 + 24 + (1 - m.k) * 232).toFixed(1) + 'px'; ask.style.visibility = m.k > .002 ? 'visible' : 'hidden'; un.style.filter = how === 'soft' && k > .002 ? `blur(${(12 * k).toFixed(2)}px)` : 'none'; sd.style.background = how === 'soft' ? '#c0c0c0' : '#000'; sd.style.opacity = (how === 'soft' ? .406 * k : .2 * k).toFixed(3) }).fine('k')
  const up = () => m.to({ k: 1 }, [.36, 1]), down = () => m.to({ k: 0 }, [.3, 1]); open.addEventListener('click', up); ask.querySelectorAll('button').forEach((b) => b.addEventListener('click', down)); sd.style.pointerEvents = 'none'
  p.s.addEventListener('pointerdown', (e) => { if (m.at.k && !e.composedPath().includes(ask)) down() })
  if (still) up(); return loop22(root, async (t) => { await t.tap(p, 40, 630); up(); await t.wait(2.2); await t.tap(p, 98, 760); down() }, { first: 1, again: 1.4 })
}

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

// Version 23: the OS Store with its head that stands, Time Machine at its foot, and Smoke, a change one can put on. The phone has the same numbers: apps/open/osstore (app.rs, time/view.rs, ships.rs, seam.rs), apps/lib/violet/src/shop
// (depth.rs, page.rs). Its pictures (time/*.webp) are the phone's own drawings.
//   840  Time Machine: whole phones close behind each other, one value for them and for the wheel under them
//   841  its key at the foot of the store, whose page scrolls under a head that stands
//   842  the sign of that key, by itself
//   843  Smoke's page: a line that one pushes between the black menu and the smoky one
//   844  Time Machine once more, with nothing but the phones: the one in front is larger, and only its own name and time stand under it (not built)
'use strict'
signs22({
  ranks23: '<path d="M3.900 19.500h16.200M5.400 19.300v-4.600c0-.6.400-1 1-1h2.800M14.900 10.900h2.700c.6 0 1 .4 1 1v7.400M9.200 19.300V8.100c0-.6.400-1 1-1h3.700c.6 0 1 .4 1 1v11.200"/>',
  undo23: '<path d="M4.500 5v5h5M4.900 9.990A8 8 0 1 1 4.300 15.500"/>',
  get23: '<path d="M12 4.500v11M7 11l5 5 5-5M5 20h14"/>',
  check23: '<path d="M5 12.500l4.700 4.700L19 7.500"/>',
})
const shot23 = (n) => `${HERE23}${n}.webp`, img23 = (n) => `<img src="${shot23(n)}" alt="" draggable="false">`
const disc23 = (sign, x, more, name) => `<button class="rk23" style="left:${x}px" ${more} aria-label="${name}">${sg12(sign, 20, false, 1.8)}</button>`

/* ================================================================== THE SIGN: a clock that is turned back. The marker's line, and a thin one that does not quite lie on it (scribbles.js `time`, tools/render_signs.mjs) */
const PAST23 = [[6.6, 'M18.8 67.7L20.0 72.3L23.2 75.9L27.0 77.8L30.2 80.3L34.3 82.6L38.4 85.0L41.7 86.8L45.7 86.9L50.3 88.1L54.3 87.6L60.1 86.2L65.0 85.2L69.7 82.5L72.3 81.2L76.5 78.2L78.5 75.5L80.9 71.6L82.9 68.0L85.7 63.9L86.8 59.4L86.7 53.7L86.6 49.4L86.4 45.2L85.5 40.9L84.3 37.3L81.8 32.8L79.1 29.8L77.5 25.5L73.6 21.9L70.5 20.2L65.9 17.8L62.1 16.0L58.5 14.1L53.9 13.9L48.5 14.3L44.0 14.9L39.3 16.8L35.4 17.8L31.8 19.5L28.3 22.4L24.5 24.6L20.8 28.0M14.7 11.7L15.4 15.0L16.1 19.3L17.2 24.7L16.7 27.9L18.3 33.3L22.0 33.7L25.6 32.9L29.4 33.0L35.0 33.1L39.5 32.3M54.9 35.3L54.2 40.8L55.0 44.9L53.8 50.4L53.7 55.1L54.9 59.2L60.0 60.2L64.2 63.0L68.0 65.0'], [2.2, 'M17.6 66.9L21.6 69.6L25.6 73.5L29.4 76.2L34.1 79.2L38.0 80.7L41.4 84.0L45.8 86.6L49.4 88.9L53.9 88.5L58.5 89.4L62.0 87.7L65.7 86.0L69.9 84.4L73.0 80.8L76.0 78.4L79.8 75.5L83.4 71.3L86.4 68.0L88.2 63.2L90.2 58.7L90.1 53.9L89.6 50.9L88.1 46.1L86.1 42.6L83.4 39.2L80.0 36.0L76.8 32.2L73.8 29.7L72.0 25.6L69.7 21.5L66.6 18.7L62.6 15.5L58.5 14.4L54.0 14.7L50.0 15.7L44.0 16.9L40.3 18.1L36.6 19.6L31.9 20.9L28.2 22.3L24.8 23.9L20.4 25.8M17.6 10.5L17.4 14.7L16.8 18.8L16.7 24.6L15.6 28.6L19.0 30.9L22.5 34.0L27.1 33.7L31.7 34.2L35.2 33.6L40.0 32.5M51.4 35.7L52.4 39.6L53.7 43.6L54.6 47.8L54.7 52.5L57.5 55.5L60.9 58.6L63.9 60.5L67.5 62.8']]
const runs23 = (d) => d.split('M').slice(1).map((r) => r.split('L').map((q) => q.split(' ').map(Number))), path23 = (runs) => runs.filter((r) => r.length).map((r) => 'M' + r.map((q) => q.map((v) => v.toFixed(2)).join(' ')).join('L')).join('')
const hash23 = (x, y, s) => { let h = (Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(s, 1274126177)) | 0; h = Math.imul(h ^ (h >>> 13), 1103515245); return ((h ^ (h >>> 16)) >>> 0) / 4294967296 }
const noise23 = (x, y, s) => { const X = Math.floor(x), Y = Math.floor(y), u = ez(x - X), v = ez(y - Y); return 2 * mix(mix(hash23(X, Y, s), hash23(X + 1, Y, s), u), mix(hash23(X, Y + 1, s), hash23(X + 1, Y + 1, s), u), v) - 1 }
/** All its pictures at that size: seven as it is drawn, then the whole one, and two in which every point has gone a little from its place, never as far as half a point */
const films23 = (size) => {
  const far = 31.5 / size, part = (share) => PAST23.map(([w, d]) => { const runs = runs23(d); let left = Math.ceil(runs.reduce((a, r) => a + r.length, 0) * share); return [w, path23(runs.map((r) => { const p = r.slice(0, Math.max(0, left)); left -= r.length; return p }))] })
  const moved = (k) => PAST23.map(([w, d]) => [w, path23(runs23(d).map((r) => r.map(([a, b]) => [a + far * noise23(a / 24 + 40, b / 24 + 40, 20 + 2 * k), b + far * noise23(a / 24 + 40, b / 24 + 40, 21 + 2 * k)])))])
  return [...[.12, .28, .44, .6, .76, .9, 1].map(part), PAST23, moved(1), moved(2)]
}
const clock23 = (size) => `<svg class="mk ck23" data-size="${size}" width="${size}" height="${size}" viewBox="0 0 100 100" aria-hidden="true"></svg>`
/** The clocks in `host` draw themselves, ten pictures a second, move a little for two seconds, and rest. → { play, stop } */
const draws23 = (host) => {
  const all = [...host.querySelectorAll('.ck23')].map((e) => ({ e, f: films23(+e.dataset.size) })), put = (i) => all.forEach((c) => { if (c.i !== i) { c.i = i; ink7(c.e, c.f[i]) } }); let t = 0
  const step = (n) => { if (n < 7) put(n); else if (n < 19) put(7 + (n - 7) % 3); else return put(7); t = setTimeout(() => step(n + 1), (n < 7 ? 100 : 1000 / 6) / (window.slow12 || 1)) }
  put(7); return { play: () => { clearTimeout(t); still ? put(7) : step(0) }, stop: () => clearTimeout(t) }
}

/* ================================================================== THE STORE'S PAGE */
const NEW23 = [['smoke', 'Smoke', '@Leanderlorenzo'], ['hill', 'Hill', '@Leanderlorenzo'], ['slim', 'Slim', 'On your phone'], ['thumb', 'At your thumb', 'On your phone']]
const KINDS23 = [['Looks', 'look'], ['Animations', 'motion'], ['Gestures', 'gesture'], ['Fun', 'smile'], ['Other', 'dots']]
/* the head ends at LOW; what scrolls begins 20 under it; the key at the foot begins at KEY */
/* what scrolls under the line of the time alone is out of sight from here on */
const TIME23 = 36
const PG23 = { LOW: 148, FIRST: 168, W: 154, UNDER: 358, NEXT: 434, KEY: 725 }
const front23 = () => {
  const P = PG23, kinds = P.FIRST + 56 + P.NEXT + 398 + 32
  return { high: kinds + 52 + 2 * 136 + 132 + 99, html: `<b class="pt23" style="top:${P.FIRST}px">New${sg12('right', 18, false, 1.8)}</b>
    ${NEW23.map(([p, n, by], i) => `<button class="ce23" data-ph="${p}" style="left:${i % 2 ? 190 : 16}px;top:${P.FIRST + 56 + Math.floor(i / 2) * P.NEXT}px"><span class="ph" style="--w:${P.W}px">${img23(p)}</span><span>${n}</span><span>${by}</span></button>`).join('')}
    <b class="pt23" style="top:${kinds}px">Categories</b>${KINDS23.map(([n, m], i) => `<div class="ct23" style="left:${i && !(i % 2) ? 182 : 8}px;top:${kinds + 52 + 136 * Math.ceil(i / 2)}px;width:${i ? 170 : 344}px"><span>${n}</span>${M7(m, 52)}</div>`).join('')}` }
}
const mark23 = ([set, name], size) => (set ? set12(set, name, size) : M7(name, size).replace('data-mk', 'data-still data-mk'))

/* ================================================================== WHAT THIS PHONE WAS, the newest first. p: its picture, m: the sign of what came with it, has: all that was on, home: Home as it was then, where p shows something else of that day */
const WAS23 = [
  { n: 'Without Thread', t: 'Now', p: 'home', m: ['', 'thumb'], has: ['Slim', 'At your thumb'] },
  { n: 'Thread', t: '13:41', p: 'thread', m: ['thread', 'home'], has: ['Slim', 'At your thumb', 'Thread'] },
  { n: 'At your thumb', t: 'Yesterday 21:07', p: 'thumb', home: 'pebble', m: ['', 'thumb'], has: ['Pebble', 'Slim', 'At your thumb'] },
  { n: 'Slim', t: 'Yesterday 15:33', p: 'slim', home: 'pebble', m: ['', 'pill'], has: ['Pebble', 'Slim'] },
  { n: 'Pebble', t: 'Yesterday 15:12', p: 'pebble', m: ['pebble', 'home'], has: ['Pebble'] },
  { n: 'Crayon', t: '24 Dec', p: 'crayon', m: ['crayon', 'home'], has: ['Crayon'] },
  { n: 'Loop', t: '23 Dec', p: 'loop', m: ['loop', 'home'], has: ['Loop'] },
  { n: 'Violet as it came', t: '21 Dec', p: 'home', m: ['', 'system'], has: [] },
]
/** What the question says of one: its day in a sentence; what goes, and what comes back */
const day23 = (t) => (/^\d/.test(t) && t.includes(':') ? 'today, ' + t : t.replace('Yesterday ', 'yesterday, ').replace('Dec', 'December'))
const means23 = (i) => {
  const [now, then] = [WAS23[0].has, WAS23[i].has], lost = (a, b) => a.filter((n) => !b.includes(n)).reverse(), list = (l) => (l.length < 3 ? l.join(' and ') : l.slice(0, -1).join(', ') + ' and ' + l.at(-1)), gone = lost(now, then), back = lost(then, now)
  return [gone.length ? `${list(gone)} ${gone.length > 1 ? 'go' : 'goes'}` : '', back.length ? `${list(back)} ${back.length > 1 ? 'come' : 'comes'} back` : ''].filter(Boolean).join(', ') + '. Photos, notes and apps stay.'
}

/* ================================================================== TIME MACHINE. W: how wide the screen of the phone in front is, TOP: where it begins; between FIELD the phones are seen; MID: the middle of the wheel. A state is PULL points of a finger on the phones, and STOP on the wheel;
   past the newest and the oldest it gives, never by more than GIVES. RISE: so far the phones come up out of the black; before TURNS of that way one sees the page that goes */
const TM23 = { W: 156, TOP: 160, FIELD: [98, 542], MID: 608, PULL: 388, STOP: 48, GIVES: 36, RISE: 14, TURNS: .42, RUNS: .26, FLICK: 300, LEVEL: 1.6 }
/* the phone d places behind the first: so far over it it begins, so large it is, so much light it has; under 0 it is on its way down */
const over23 = (d) => 21 * d - d * d, size23 = (d) => 1 - (38 * d - 2 * d * d) / 312, light23 = (d) => (d <= 0 ? 1 - smooth19(.74, .94, -d) : .62 ** d * (1 - smooth19(3, 4, d)))
/* the line d places from the middle of the wheel: how far under it, how large, how much of it is there */
const lies23 = (d) => { const far = Math.abs(d); return [Math.sin(d * .42) * TM23.STOP / .42, 1 - .06 * smooth19(0, 1, far), far < 1 ? 1 - .42 * smooth19(0, 1, far) : .58 * (1 - smooth19(1, 1.7, far))] }
/* let go of it runs on as a list does and rests on one; thrown it only gets slower, and it never goes past its place */
const rests23 = (at, v, flick) => { const to = Math.round(at + v * TM23.RUNS); return v > flick ? Math.max(to, Math.floor(at) + 1) : v < -flick ? Math.min(to, Math.ceil(at) - 1) : to }
const ride23 = (far, v) => { const late = Math.min(1, .5 + .12 * far); return [Math.max(.12, v > 0 ? Math.min(clamp(Math.PI * far / v, .44, late), 2 * Math.PI * far / v) : Math.min(.36 + .1 * far, late)), 1] }
/* a word that comes, or goes, in its place */
const there23 = (e, v) => { e.style.opacity = v.toFixed(3); e.style.visibility = v < .004 ? 'hidden' : ''; e.style.filter = v > .99 || v < .004 ? '' : `blur(${(5 * (1 - v)).toFixed(2)}px)`; e.style.scale = v > .99 ? '' : mix(.92, 1, v).toFixed(4) }

/** The OS Store, and Time Machine behind its key. begin: 'front' the store, 'time' Time Machine; only: no wheel, one name under a larger phone; play(t, p, G): what it shows by itself */
const os23 = ({ begin = 'front', only = false, play }) => (root) => {
  const T = only ? { ...TM23, W: 204, FIELD: [98, 632], PULL: 478 } : TM23, N = WAS23.length - 1, F = front23(), p = phone23(root, { page: '<i hidden></i>' }), os = document.createElement('div'); os.className = 'os23' + (only ? ' only23' : ''); p.s.insertBefore(os, p.s.firstChild)
  os.innerHTML = `<div class="of23"><div class="pp23" style="height:${F.high}px">${F.html}</div><div class="eg23"></div>${disc23('ranks23', 12, '', 'Leaderboard')}<span class="nm23">OS Store</span>${disc23('plus', 304, '', 'Add yours')}<div class="fd23">${sg12('search', 20, false, 1.8)}<span>Search</span></div>
      <button class="ky23" data-tm><span class="tk23">${clock23(28)}Time Machine</span></button></div>
    <div class="tm23"><div class="un23t"><div class="st23" aria-hidden="true">${WAS23.map((m) => `<div class="ph23"><span>${img23(m.p)}${m.home ? img23(m.home) : ''}</span><i></i></div>`).join('')}</div><span class="nm23">Time Machine</span>${disc23('left', 12, 'data-back', 'Back')}${disc23('screen', 304, 'data-had', 'On your phone')}
        <div class="wl23" tabindex="0" role="slider" aria-label="Time Machine"><i></i>${WAS23.map((m) => `<div><b>${m.n}</b><em>${m.t}</em></div>`).join('')}</div><button class="ky23 nt23" data-go><span>This is now</span><span>${sg12('undo23', 22, false, 1.8)}Go back to this</span></button><i class="hl23"></i></div>
      <div class="qu23"><div data-sign></div><h3></h3><p></p><button data-no>Not now</button><button data-yes>Go back</button></div></div>
    <div class="ah23"><span class="nm23">On your phone</span>${disc23('left', 12, 'data-out', 'Back')}<div data-rows></div></div>`
  marks7(root)
  const $ = (q) => os.querySelector(q), $$ = (q) => [...os.querySelectorAll(q)], [store, tm, had] = os.children, under = $('.un23t'), stage = $('.st23'), phones = $$('.ph23'), rows = $$('.wl23 > div'), wheel = $('.wl23'), go_ = $('[data-go]'), [off, on] = go_.children, ask = $('.qu23'), page = $('.pp23'), clock = draws23(store), floats = [...store.querySelectorAll('.rk23, .fd23')]
  const parts = [...under.querySelectorAll('.nm23, .rk23'), wheel, go_]
  let S = null, felt = 0, black = null, held = false
  /* y: which state is in front, in points of a finger on the phones (past the ends: points it gives); in hundredths: e Time Machine is there, w the key says "Go back to this", q the question, c the phone in front is the glass, g everything but that phone has gone, h the list of what is on; x: a finger that takes the page back has it so far across */
  S = moves22({ y: 0, e: begin === 'time' ? 100 : 0, w: 0, q: 0, c: 0, g: 0, h: 0, x: 0 }, () => draw())
  const place = () => { const m = clamp(S.y, 0, N * T.PULL); return [m / T.PULL, S.y - m] }
  function draw() {
    if (!S) return
    const [at, past] = place(), [e, w, q, c, g, h] = [S.e, S.w, S.q, S.c, S.g, S.h].map((v) => v / 100), seen = smooth19(T.TURNS, 1, e), rise = T.RISE * (1 - seen), rest = 1 - smooth19(0, 1, g)
    if (Math.abs(at - felt) > .53) { felt = Math.round(at); wheel.setAttribute('aria-valuetext', WAS23[felt].n) }
    /* the page goes into the black, and Time Machine comes out of it; a finger that goes across takes it off the page, as a card */
    store.style.opacity = S.x > 0 ? 1 : (1 - smooth19(0, T.TURNS, e)).toFixed(3); store.style.visibility = e >= T.TURNS && !(S.x > 0) ? 'hidden' : ''; store.style.filter = S.x > 0 ? `brightness(${(1 - .085 * (1 - S.x / 360)).toFixed(3)})` : ''; store.inert = e > .3
    tm.style.opacity = seen.toFixed(3); tm.style.visibility = seen <= 0 ? 'hidden' : ''; tm.style.transform = S.x > 0 ? `translateX(${S.x.toFixed(2)}px)` : ''; tm.classList.toggle('on23', S.x > 0)
    phones.forEach((el, i) => {
      const d = i - at, front = i === felt && g > 0, light = light23(d) * (front ? 1 : rest); if (d <= -1 || light <= .003) { el.style.visibility = 'hidden'; return }
      let k = d < 0 ? 1 : size23(d), y = T.TOP + rise + past + (d < 0 ? -d * T.PULL : -over23(d)), x = 180 - T.W * k / 2; if (front) { x *= 1 - c; y *= 1 - c; k = mix(k, 360 / T.W, c) }
      el.style.visibility = ''; el.style.zIndex = front ? 99 : 60 - i; el.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${k.toFixed(5)})`; el.style.filter = light > .997 ? '' : `brightness(${light.toFixed(3)})`; el.style.willChange = c > 0 ? 'auto' : ''; const home = el.firstChild.children[1]; if (home) home.style.opacity = front ? smooth19(0, .5, c).toFixed(3) : 0
      /* one that goes down goes into the dark at the foot of the field */
      const a = T.FIELD[1] - 26 - 32 * smooth19(0, .14, -d) - y, b = T.FIELD[1] - y; el.lastChild.style.background = d < 0 && !front ? `linear-gradient(transparent ${a.toFixed(1)}px, rgb(0 0 0 / .156) ${mix(a, b, .25).toFixed(1)}px, rgb(0 0 0 / .5) ${mix(a, b, .5).toFixed(1)}px, rgb(0 0 0 / .844) ${mix(a, b, .75).toFixed(1)}px, #000 ${b.toFixed(1)}px)` : 'none'
    })
    stage.style.clipPath = c > 0 ? 'none' : ''; stage.style.zIndex = c > 0 ? 9 : ''
    if (only) rows.forEach((r, i) => there23(r, 1 - smooth19(.1, .5, Math.abs(i - at)))); else rows.forEach((r, i) => { const [y, k, o] = lies23(i - at - past / T.STOP); r.style.visibility = o < .004 ? 'hidden' : ''; r.style.transform = `translateY(${y.toFixed(2)}px) scale(${k.toFixed(4)})`; r.style.opacity = o.toFixed(3) })
    there23(off, 1 - clamp(w / .4, 0, 1)); there23(on, clamp((w - .4) / .6, 0, 1)); const tone = Math.round(mix(35, 255, w)); go_.style.background = `rgb(${tone} ${tone} ${tone})`; go_.disabled = w < .5
    /* (what the box covers is not seen round it, out of focus) */
    for (const x of parts) { const o = rest * (x === wheel || x === go_ ? 1 - smooth19(.1, .7, q) : 1); x.style.opacity = o > .997 ? '' : o.toFixed(3) }
    under.style.filter = q > .002 ? `blur(${(12 * q).toFixed(2)}px) brightness(${(1 - .4 * q).toFixed(3)})` : ''; ask.style.transform = `translateY(${(296 * (1 - q)).toFixed(2)}px)`; ask.style.visibility = q < .002 ? 'hidden' : ''
    had.style.transform = `translateX(${(360 * (1 - h)).toFixed(2)}px)`; had.style.visibility = h < .002 ? 'hidden' : ''
    /* the line at the top: white over the black; the picture that fills the glass has its own */
    const dark = e > T.TURNS && !(S.x > 180); if (dark !== black) { black = dark; p.s.classList.toggle('dk', dark); lines23(p.s) } p.s.querySelectorAll('.b10').forEach((b) => (b.style.opacity = c > 0 ? (1 - smooth19(0, .35, c)).toFixed(3) : ''))
  }
  /* ------------------------------------------------ what it does */
  const says = () => S.to({ w: felt ? 100 : 0 }, [.3, 1]), rides = (to, v = 0) => { const at = S.y / T.PULL; to = clamp(to, 0, N); S.to({ y: to * T.PULL }, ride23(Math.abs(to - at), v * Math.sign(to - at)), { y: v * T.PULL }); S.to({ w: to ? 100 : 0 }, [.3, 1]) }
  const enters = () => { S.set({ y: 0, w: 0, c: 0, g: 0, q: 0, x: 0 }); return S.to({ e: 100 }, [.4, 1]).rests() }, leaves = () => S.to({ e: 0, q: 0 }, [.4, 1]).rests()
  const asks = () => { const m = WAS23[felt]; if (!felt) return; $('[data-sign]').innerHTML = mark23(m.m, 72); marks7(root); ask.querySelector('h3').textContent = `Go back to ${day23(m.t)}?`; ask.querySelector('p').textContent = means23(felt); S.to({ q: 100 }, [.32, 1]) }, not = () => S.to({ q: 0 }, [.26, 1])
  /* after its yes only the phone one goes back to comes out from behind the box, and grows to the glass */
  const back = async () => { not(); S.to({ g: 100 }, [.26, 1]); await rest19(.28); S.to({ c: 100 }, [.62, 1]) }
  /** Home stands there as it was; from it one comes to the store again */
  const home = () => { if (S.at.c !== 100 || S.c < 99) return; store.style.visibility = ''; const a = store.animate([{ opacity: 0 }, { opacity: 1 }], { duration: still ? 0 : 260, easing: 'ease-out' }); store.style.zIndex = 5; a.onfinish = () => { store.style.zIndex = ''; S.set({ e: 0, c: 0, g: 0, y: 0, w: 0 }) } }
  /* ------------------------------------------------ a finger. One to one from where it began to turn; caught on its way it stands */
  const turns = (el, unit, tap) => {
    let raw = 0, from = 0, way = ''
    finger19(p, el, {
      down: () => { if (S.at.c || S.at.g || S.at.q) return false; const [at, past] = place(); raw = at + past / Math.abs(unit); way = ''; held = true; S.set({ y: S.y }) },
      move: (_, [dx, dy]) => {
        if (!way) { way = Math.abs(dx) > T.LEVEL * Math.abs(dy) ? (dx > 0 ? 'back' : 'none') : 'turn'; from = way === 'back' ? dx : dy }
        if (way === 'back') return S.set({ x: Math.max(.01, dx - from) }); if (way === 'none') return
        const at = raw + (dy - from) / unit, m = clamp(at, 0, N), past = (at - m) * Math.abs(unit); S.set({ y: m * T.PULL + rubber22(past, T.GIVES) }); if (S.at.w !== (felt ? 100 : 0)) says()
      },
      up: (xy, { tap: t, v: [vx, vy] }) => {
        held = false; const at = Math.round(S.y / T.PULL)
        if (way === 'back') { if (S.x > 118 || vx > 420) return S.to({ x: 372 }, [.28, 1], { x: vx }).rests().then(() => { if (S.x > 360) S.set({ x: 0, e: 0 }) }); return S.to({ x: 0 }, [.3, 1], { x: vx }) }
        if (t || way === 'none') return rides(at + (t ? tap(xy) : 0)); const v = place()[1] ? 0 : clamp(vy / unit, -40, 40); rides(rests23(S.y / T.PULL, v, T.FLICK / Math.abs(unit)), v)
      },
    })
  }
  turns(stage, T.PULL, ([, y]) => (y < T.TOP - 6 ? 1 : 0)); if (!only) turns(wheel, -T.STOP, ([, y]) => Math.round((y - T.MID) / 46.6))
  wheel.addEventListener('keydown', (e) => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); rides(felt + d) } })
  const key = (q, f) => finger19(p, $(q), { up: (_, { tap }) => { if (tap) f() } })
  key('[data-tm]', enters); key('[data-back]', leaves); key('[data-go]', asks); key('[data-no]', not); key('[data-yes]', back)
  tm.addEventListener('click', home); key('[data-out]', () => S.to({ h: 0 }, [.36, 1]))
  key('[data-had]', () => {
    const list = $('[data-rows]'); list.innerHTML = [...WAS23[0].has].reverse().map((n) => { const m = WAS23.find((x) => x.n === n); return `<div class="rw23"><i>${mark23(m.m, 34)}</i><span>${n}</span><span>${m.t.includes('Yesterday') ? 'Yesterday' : 'Today'}</span><button>Remove</button></div>` }).join(''); marks7(root); S.to({ h: 100 }, [.4, 1])
    list.querySelectorAll('button').forEach((b) => finger19(p, b, { up: (_, { tap }) => { if (!tap) return; const r = b.parentNode, a = r.animate([{ height: '80px', marginBottom: '4px', opacity: 1 }, { opacity: 0, offset: .5 }, { height: '0px', marginBottom: '0px', opacity: 0 }], { duration: still ? 0 : 340, easing: 'cubic-bezier(.3,.1,.2,1)', fill: 'forwards' }); a.onfinish = () => r.remove() } }))
  })
  /* ------------------------------------------------ the store's page, under a head that stands */
  let eHead = () => 0, eFoot = () => 0; const most = F.high - 800, shade = (o) => { const g = Math.round(240 * (1 - .071 * clamp((o - 2) / 8, 0, 1))); floats.forEach((f) => (f.style.background = `rgb(${g} ${g} ${g})`)) }
  const list = scroll22(p, page, { max: most, move: (o) => { eHead(o); eFoot(most - o); shade(o) } })
  setTimeout(() => { const g = $('.eg23'); eHead = edge23('half', g, 'head', PG23.LOW, '255 255 255', page); eFoot = edge23('half', g, 'foot', PG23.KEY, '255 255 255', page); list.set(list.off) }, 60)
  draw(); if (begin === 'front') clock.play()
  const G = { S, list, clock, enters, leaves, rides, reset: () => { S.set({ y: 0, e: begin === 'time' ? 100 : 0, w: 0, q: 0, c: 0, g: 0, h: 0, x: 0 }) } }
  const end = loop22(root, (t) => play(t, p, G), { first: 1.2, again: 1.4 }); return () => { end(); clock.stop(); S.stop() }
}
/* three states back: one with a finger on the phones, two on the wheel; out through the black, and in again */
const plays840 = async (t, p, G) => { G.reset(); await t.drag(p, [[180, 262], [184, 506]], 1.5); await t.wait(1.5); await t.drag(p, [[150, 646], [153, 548]], .55); await t.wait(1.8); await t.tap(p, 34, 66); await t.wait(1.5); await t.tap(p, 180, 756); await t.wait(1.2) }
/* the same with the phones alone: one slowly, one thrown, and back up by one */
const plays844 = async (t, p, G) => { G.reset(); await t.drag(p, [[180, 262], [184, 566]], 1.6); await t.wait(1.5); await t.drag(p, [[180, 300], [183, 470]], .2); await t.wait(1.7); await t.drag(p, [[180, 540], [178, 360]], .2); await t.wait(1.8) }
const plays841 = async (t, p, G) => { G.reset(); G.clock.play(); await t.wait(1.6); await G.list.to(430, 1.9); await t.wait(1); await G.list.to(0, 1.6); await t.wait(.8); await t.tap(p, 180, 756); await t.wait(1.8); await t.drag(p, [[180, 270], [183, 430]], .2); await t.wait(1.6); await t.tap(p, 34, 66); await t.wait(1.2) }

/* ================================================================== 842: THE SIGN BY ITSELF, large and at 48, 28 and 24; and where it stands: in its key, and in My Violet's row */
const clocks23 = (root) => {
  root.innerHTML = `<div class="cl23" tabindex="0" role="img" aria-label="A clock that is turned back">${clock23(176)}<div>${[48, 28, 24].map(clock23).join('')}</div><div class="ky23"><span class="tk23">${clock23(28)}Time Machine</span></div><div class="mr23">${clock23(28)}<span>Time Machine</span><span>Today, 13:41</span></div></div>`
  const box = root.firstChild, all = draws23(box); let t = 0, seen = false; const again = () => { clearTimeout(t); if (!seen) return all.stop(); all.play(); if (!still) t = setTimeout(again, 5600 / (window.slow12 || 1)) }
  const io = new IntersectionObserver(([e]) => { if (e.isIntersecting !== seen) { seen = e.isIntersecting; again() } }); io.observe(root.host); box.addEventListener('click', again); return () => { io.disconnect(); clearTimeout(t); all.stop() }
}

/* ================================================================== 843: SMOKE'S PAGE. The phone as it is and with the change, two pictures of a note with a word chosen, and between them one straight line with a drop in it that one pushes. Its field is the phone's (seam.rs) */
const SEAM23 = { W: 234, H: 520, X: 63, Y: 128, DROP: 22, LINE: 2.6, NECK: 26, ROOT: 30, NEAR: 28, OUT: 4, REST: 30, GONE: 54 }
/** How far a point of the screen is from the outline of the line, its drop and the phone's body, which are one shape: with a soft root at the head and the foot; near a side the line goes ahead of its drop, into the body */
const seam23 = (at) => {
  const { W, H, DROP, LINE, NECK, ROOT } = SEAM23, ahead = (x) => 34 * smooth19(14, -4, x), line = at - ahead(at) + ahead(W - at), bend = .145 * W, n = 2.64
  const wall = (x, y) => { const a = Math.min(x, W - x), b = Math.min(y, H - y), qx = bend - a, qy = bend - b; return qx > 0 && qy > 0 ? bend - (qx ** n + qy ** n) ** (1 / n) : Math.min(a, b) }
  return (x, y) => { const l = Math.abs(x - line) - LINE, own = Math.abs(y - H / 2) > DROP + NECK + 1 ? l : smin19(l, Math.hypot(x - at, y - H / 2) - DROP, NECK); return smin19(own, Math.max(wall(x, y), 0) + 1.2, ROOT) }
}
const smoke23 = ({ play }) => (root) => {
  const M = SEAM23, p = phone23(root, { page: '<i hidden></i>' }), os = document.createElement('div'); os.className = 'os23 lf23'; p.s.insertBefore(os, p.s.firstChild)
  const key = (a, b, more) => `<button class="k23" ${more}><span>${a}</span><span>${b}</span></button>`, row = (a, b) => `<p><span>${a}</span><span>${b}</span></p>`
  os.innerHTML = `<div class="in23">${disc23('left', 12, '', 'Back')}<span class="nm23">Smoke</span><span class="sb23">The text menu, see-through</span>
      <div class="pc23" style="left:${M.X}px;top:${M.Y}px"><span class="ph" style="--w:${M.W}px">${img23('black')}${img23('smoke')}<svg viewBox="0 0 ${M.W} ${M.H}"><path/></svg></span><i class="dr23">${sg12('left', 17, false, 2)}${sg12('right', 17, false, 2)}</i><div class="gr23" role="slider" tabindex="0" aria-label="Black or smoke"></div></div>
      ${key('Try', 'Remove', 'data-try style="left:8px;width:116px"')}${key(sg12('get23', 22, false, 1.8) + 'Install', sg12('check23', 22, false, 1.8) + 'On your phone', 'data-do style="left:132px;width:220px"')}<div class="un23s"><span>No restart needed</span><span>Since today</span></div>
      <p class="tx23">The menu over a word is like dark glass:<br>what lies under it shows through. Touch<br>a word twice to see it.</p>
      <div class="mk23">${face11('Leanderlorenzo', 44)}<span>@Leanderlorenzo</span><span>Maker</span>${sg12('right', 18, false, 1.7)}</div>
      <div class="vi23">${ring16('idle')(22)}Mod with Violet</div><b class="gp23">Information</b><div class="ft23">${row('Category', 'Looks')}${row('Made', 'Today')}</div></div><div class="eg23"></div>
    <div class="fl23">${img23('smoke')}</div>`
  const $ = (q) => os.querySelector(q), page = $('.in23'), grip = $('.gr23'), [try_, do_] = os.querySelectorAll('.k23'), under_ = $('.un23s'), full = $('.fl23'), each = (q, f) => os.querySelectorAll(q).forEach(f); rings16(root) // (each: the page, and what is seen of it out of focus at its head)
  let S = null; S = moves22({ x: M.W / 2, on: 0, f: 0 }, () => draw())
  function draw() {
    if (!S) return; const { x } = S, on = S.on / 100, f = S.f / 100, there = x > -M.GONE + .5
    const line = there ? trace19(seam23(x), [-16, -16, M.W + 16, M.H + 16]) : '', near = smooth19(4 - M.DROP, -M.OUT - 2, x) * smooth19(4 - M.DROP, -M.OUT - 2, M.W - x)
    each('.pc23 .ph path', (e) => e.setAttribute('d', line)); each('.pc23 img + img', (e) => (e.style.clipPath = there ? `inset(0 0 0 ${clamp(x, 0, M.W).toFixed(2)}px)` : 'none'))
    each('.dr23', (e) => { e.style.transform = `translate(${(clamp(x, 2, M.W - 2) - 17).toFixed(2)}px, ${M.H / 2 - 8.5}px)`; e.children[0].style.opacity = (near * smooth19(6, 26, x)).toFixed(3); e.children[1].style.opacity = (near * smooth19(6, 26, M.W - x)).toFixed(3) }); grip.style.transform = `translateX(${(x - M.NEAR).toFixed(2)}px)`; grip.style.visibility = S.at.on ? 'hidden' : ''
    for (const e of [try_, do_, under_]) { there23(e.children[0], 1 - clamp(on / .4, 0, 1)); there23(e.children[1], clamp((on - .4) / .6, 0, 1)) } const g = Math.round(240 * on); do_.style.background = `rgb(${g} ${g} ${g})`; do_.children[1].style.color = '#8f8f8f'
    /* tried, it is there in Notes: the page goes, and that comes */
    $('.eg23').style.visibility = f > 0 ? 'hidden' : ''; const there_ = smooth19(.42, 1, f); page.style.opacity = f > 0 ? (1 - smooth19(0, .42, f)).toFixed(3) : ''; full.style.opacity = there_.toFixed(3); full.style.visibility = there_ <= 0 ? 'hidden' : ''
  }
  let head = () => 0; const list = scroll22(p, page, { max: 462, move: (o) => head(o) }), puts = (on) => { S.to({ on: on ? 100 : 0 }, [.3, 1]); S.to({ x: on ? -M.GONE : M.W / 2 }, on ? [.42, 1] : [.46, 1]) }, shut = () => S.to({ f: 0 }, [.4, 1])
  let by = 0; finger19(p, grip, { down: ([x]) => { by = S.x - x; S.set({ x: S.x }) }, move: ([x]) => S.set({ x: clamp(x + by, -M.OUT, M.W + M.OUT) }), up: (_, { tap, v: [v] }) => { if (tap) return; const to = S.x + v * .16, end = to < M.W * .16 ? -M.OUT : to > M.W * .84 ? M.W + M.OUT : 0; S.to({ x: end || clamp(to, M.REST, M.W - M.REST) }, end ? [.42, 1] : [.4, 1], { x: clamp(v, -3000, 3000) }) } })
  grip.addEventListener('keydown', (e) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); S.to({ x: clamp(S.at.x + d * M.W / 4, -M.OUT, M.W + M.OUT) }, [.4, 1]) } })
  finger19(p, try_, { up: (_, { tap }) => { if (tap) S.at.on ? puts(false) : S.to({ f: 100 }, [.4, 1]) } }); finger19(p, do_, { up: (_, { tap }) => { if (tap && !S.at.on) puts(true) } }); full.addEventListener('click', shut); draw(); setTimeout(() => { head = edge23('half', $('.eg23'), 'head', TIME23, '255 255 255', page); list.set(list.off) }, 60)
  const end = loop22(root, (t) => play(t, p, { S, list, puts, shut }), { first: 1.2, again: 1.4 }); return () => { end(); S.stop() }
}
const plays843 = async (t, p, G) => {
  const X = SEAM23.X, y = 388; G.puts(false); G.S.set({ x: 117, on: 0, f: 0 }); G.list.set(0)
  await t.drag(p, [[X + 117, y], [X + 190, y + 3]], 1.2); await t.wait(1); await t.drag(p, [[X + 190, y], [X + 42, y + 4]], 1.6); await t.wait(1.1); await t.drag(p, [[X + 42, y], [X + 117, y + 2]], .9); await t.wait(.9); await t.tap(p, 240, 711); await t.wait(2.6); await t.tap(p, 66, 711); await t.wait(1.2)
}

// from: v23/edges23.js
;(window.ROWS23 ||= []).push(() => {
  group23('Time Machine', [
    [840, 'tm23-in', 'Phones and a wheel', os23({ begin: 'time', play: plays840 })],
    [841, 'tm23-key', 'Its key in the OS Store', os23({ begin: 'front', play: plays841 })],
    [842, 'tm23-sign', 'A clock turned back', clocks23],
  ])
  group23('OS Store', [
    [843, 'tm23-smoke', 'Smoke, for the text menu', smoke23({ play: plays843 })],
  ])
  group23('Time Machine', [
    [844, 'tm23-only', 'Only the phones', os23({ begin: 'time', only: true, play: plays844 })],
  ])
})

}
