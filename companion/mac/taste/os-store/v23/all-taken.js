// Made by make.py from v19/liquid19.js, v19/scene19.js, v22/edges22.js, v23/edges23.js, v22/kit22.js, v23/kit23.js, v23/taken23.js
'use strict'
{ const group23 = (title, list) => GROUP23('taken', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/taken/', HERE22 = 'v22/built/'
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

// The soft edges: what scrolls goes out of sight under what stands at the head and at the foot. Three ways, each over a light page and over hers.
const EDGE22 = {
  RUN: 40, //                                                             so far before a bar it begins
  SOFT: [[0, 0], [6, .005], [12, .02], [18, .055], [24, .11], [30, .175], [36, .25], [44, .36], [52, .47], [60, .57], [68, .66], [76, .74], [84, .81], [92, .86], [104, .92], [116, .96], [128, .98]],
  IOS: [[0, 0], [6, .005], [12, .02], [18, .05], [24, .1], [30, .15], [36, .22], [44, .31], [52, .4], [60, .46], [68, .51], [76, .56], [84, .6], [92, .64], [116, .7]], // as measured on iOS 27
  ONLY: [[0, 0], [12, .04], [24, .15], [36, .31], [48, .5], [60, .68], [72, .82], [84, .92], [96, .97], [108, 1]],
  /* four pictures of the page, each further out of focus than the last, each coming in over the one before it */
  FOCUS: [[.354, 0, 10.6], [1.11, 10.6, 27.3], [2.23, 27.3, 47.8], [3.87, 47.8, 80]],
}
/** side: 'head' (what stands there ends at bar) or 'foot' (it begins there); page: the element that scrolls. → lay(gone): so much of the page has gone under it */
const edge22 = (kind, host, side, bar, ground, page) => {
  const E = EDGE22, high = side === 'head' ? bar + E.RUN : 800 - bar + E.RUN, top = side === 'head' ? 0 : 800 - high, e = document.createElement('div'), dir = side === 'head' ? 'to top' : 'to bottom', pc = (u) => (100 * Math.min(1, u / high)).toFixed(2) + '%', again = []
  e.className = 'ed22'; e.style.cssText = `top:${top}px;height:${high}px`
  for (const [r, a, b] of kind === 'only' ? [] : E.FOCUS) {
    const i = document.createElement('i'), m = `linear-gradient(${dir}, transparent ${pc(a)}, #000 ${pc(b)})`, c = page.cloneNode(true); c.inert = true; again.push(c)
    i.style.cssText = `overflow:hidden;background:rgb(${ground});mask-image:${m};-webkit-mask-image:${m}`; i.innerHTML = `<i style="position:absolute;left:0;top:${-top}px;width:360px;height:800px;filter:blur(${r}px)"></i>`; i.firstChild.append(c); e.append(i)
  }
  const g = document.createElement('i'); g.style.background = `linear-gradient(${dir}, ${(kind === 'ios' ? E.IOS : kind === 'only' ? E.ONLY : E.SOFT).map(([u, s]) => `rgb(${ground} / ${s}) ${pc(u)}`).join(', ')})`; e.append(g); host.append(e)
  return (gone) => { const v = smooth19(0, 16, gone); for (const i of e.children) i.style.opacity = v.toFixed(3); for (const c of again) c.style.transform = page.style.transform }
}
const APPS22 = [['Moon Lander', 'moonlander'], ['Hypernova', 'hypernova'], ['Meld', 'meld'], ['Pixels', 'pixels'], ['Recorder', 'recorder'], ['Chess', 'chess'], ['Compass', 'compass'], ['Arcade', 'arcade']]
const light22 = () => APPS22.map(([n, f], i) => { const x = i % 2 ? 191 : 19, y = 112 + Math.floor(i / 2) * 417; return `<div class="ph22e" style="left:${x}px;top:${y}px"><img src="v7/looks/${f}.png" alt="" draggable="false" onerror="this.src='v7/looks/os-home.png'"></div><div class="nm22e" style="left:${x - 11}px;top:${y + 345}px">${n}<i>Installed</i></div>` }).join('')
const TALK22 = [['me', 'What is the best time to walk to the lighthouse tomorrow?'], ['her', 'Low water is at 11:42, so the sand is dry from about 10:15 to 13:10. Go at half past ten and you have the whole way out and back without getting wet.<br><br>Wind comes from the west, 14 km/h. Take something for the last part, it is open there.'], ['me', 'Make me an app that tells me that every morning'], ['her', 'I made Tide Table. It shows the next low water for your beach, how long the sand stays dry, and the wind. It is on your Home screen.<br><br>It asks for your place once, and it works without a connection for a week.'], ['me', 'Put the wind first'], ['her', 'Done. The wind stands at the top now, with an arrow that turns with it. The tide is right under it.'], ['me', 'And a bit larger'], ['her', 'Both are larger now. If it is still too small in the sun, I can make the page black at noon.']]
const soft22 = (kind) => (root) => {
  const [a, b] = beside22(root, 2), ends = []
  const make = (r, dark) => {
    const page = document.createElement('div'); page.className = 'pg22e'
    const p = phone22(r, { page: '<i hidden></i>', dark }); p.dev.classList.toggle('dk22', dark); p.s.insertBefore(page, p.s.firstChild); p.s.style.background = dark ? '#000' : '#fff'
    let high = 0
    if (dark) { let y = 112; page.innerHTML = TALK22.map(([w, t]) => `<div class="tk22 ${w}">${t}</div>`).join(''); setTimeout(() => { for (const e of page.children) { e.style.top = y + 'px'; y += e.offsetHeight + (e.classList.contains('me') ? 20 : 24) } high = y; edges() }, 30) } else { page.innerHTML = light22(); high = 112 + 4 * 417; setTimeout(() => edges(), 30) }
    const edges = () => { const g = dark ? '0 0 0' : '255 255 255'; head = edge22(kind, layer, 'head', 88, g, page); foot = edge22(kind, layer, 'foot', bar, g, page); s.set(s.off) }
    page.style.height = '2400px'; const bar = dark ? 680 : 732, layer = document.createElement('div'); layer.style.cssText = 'position:absolute;inset:0;pointer-events:none'; p.s.insertBefore(layer, page.nextSibling)
    let head = () => 0, foot = () => 0; const most = () => Math.max(0, high - bar + 24)
    const top = document.createElement('div'); top.style.cssText = 'position:absolute;inset:0;pointer-events:none;color:' + (dark ? '#fff' : '#000')
    top.innerHTML = `<span class="kd22" style="left:12px;top:44px">${sg12('left', 20)}</span><span class="kd22" style="left:304px;top:44px">${sg12('plus', 20)}</span>` + (dark ? `<div class="tl22" style="top:55px">Tide Table</div><div class="fd22e">Ask Violet<div class="r"><span>${sg12('plus', 20)}</span><em>6.2 Sol</em><em>Medium</em><span class="go">${sg12('up', 20)}</span></div></div>` : '<div class="ft22"><b class="on">Games</b><b>Tools</b><b>Media</b><b>Other</b></div>')
    p.s.insertBefore(top, layer.nextSibling); const s = scroll22(p, page, { max: most, move: (o) => { head(o); foot(most() - o) } })
    ends.push(loop22(r, async (t) => { await s.to(dark ? 210 : 300, 2.2); await t.wait(1); await s.to(dark ? 430 : 760, 2.4); await t.wait(1.2); await s.to(0, 1.6) }, { first: 1.6, again: 1.2 })); return p
  }
  make(a, false); make(b, true); return () => ends.forEach((f) => f())
}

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

// Version 23: what is thrown away goes under the edge of the glass, and for seven seconds the edge keeps it (820 to 823). The owner, 27 December: "when you throw something away, it gets saved on the liquid edge, and then to
// undo that you can click on that and pull it back". The row never changes its colour: it goes under a soft hill of the edge and comes back out of it. The same rules and the same numbers as on the phone
// (apps/lib/violet/src/faceplate/taken.rs): how deep the hill is and how long is said by where the row is, and by nothing else, so nothing can jump, however fast it goes and wherever it is caught.
'use strict'
signs22({ new23: '<path d="M19.300 12.700V17a2.500 2.500 0 0 1-2.500 2.500H7A2.500 2.500 0 0 1 4.500 17V7.200A2.500 2.500 0 0 1 7 4.700h4.300"/><path d="M10 14l.6-2.600L17.900 4.100a1.450 1.450 0 0 1 2.100 2.100l-7.400 7.300z"/>' })
const TAKE23 = {
  TAKES: 104, FLICK: 620, BACK: 200, GIVES: 44, STAYS: 7, //          pushed so far, or thrown so fast (points a second), letting go sends it on; a hand that goes back this fast does not
  MEETS: 26, BEYOND: 20, KEEPS: [22, 84], //                          the hill under a row: so deep, so much longer at both ends; what the edge keeps: so deep, so long
  DEEPER: [3, 170, -10], GONE: 20, WHOLE: 16, SIGNED: 10, //          it gives once by 3 as the row goes in; it is small once the row's end is 20 past the edge
  RISES: 4, ROOM: 6, OUT: 90, WAITS: 56, GRIP: [52, 36], //           touched it rises; pulled out so far the others make room; let go from 90 on it goes to its place
  GOES: .44, CLOSES: .42, LETGO: .38, COMES: .46, MAKES: .28, MEET: .16, SINKS: .5, SIGN: .12, AFTER: .1, THEN: .05, // seconds; none of them swings
}
/** the hill's line, 1 high, from -1 to 1: round and full at its head, and it runs out flat into the edge */
const rise23 = (u) => { u = Math.min(1, Math.abs(u)); const g = u * (.62 + u * (.96 - .58 * u)); return Math.sin((1 - g) * Math.PI / 2) ** 2 }
/** how far in the edge is at y: two hills that meet are one, without a crease */
const deep23 = (hills, y) => hills.reduce((a, h) => { const b = h.deep * rise23(2 * (y - h.y) / h.long), n = Math.min(6, a, b), k = n > 0 ? Math.max(0, 1 - Math.abs(a - b) / n) : 0; return Math.max(a, b) + k * k * k * n / 6 }, 0)
/** a value on a spring that never passes its place */
const go23 = (v) => ({ v, to: v, s: 0, r: .4, aim(to, r) { if (still) { this.v = this.to = to; this.s = 0 } else if (this.to !== to) { this.to = to; this.r = r } }, set(v) { this.v = this.to = v; this.s = 0 },
  /* let go of by a hand at s points a second: as quick as that would have it */
  thrown(to, r, s) { const way = to - this.v, d = Math.sign(way) || 1, a = s * d; this.r = a * r > 2 * Math.PI * Math.abs(way) ? Math.max(.16, 2 * Math.PI * Math.abs(way) / a) : r; this.to = to; this.s = Math.min(a, 2 * Math.PI / this.r * Math.abs(way)) * d; if (still) this.set(to) },
  step(dt) { if (!this.moves) return; const w = 2 * Math.PI / this.r, d = this.v - this.to, c = this.s + w * d, e = Math.exp(-w * dt); this.v = this.to + (d + c * dt) * e; this.s = (c - w * (d + c * dt)) * e; if (Math.abs(this.v - this.to) < .002 && Math.abs(this.s) < .02) this.set(this.to) },
  /* for what goes by whole pixels: once it slows down it is never slower than `least` a second, and then it is there (it does not creep over its last pixels one by one) */
  even(dt, least) { if (!this.moves) return; const was = this.v, had = this.to - was, way = Math.sign(had); this.step(dt); const w = 2 * Math.PI / this.r, left = this.to - this.v
    if (!this.moves || (w * w * left - 2 * w * this.s) * had > 0 || this.s * had <= 0 || Math.abs(this.s) > least) return; if (Math.abs(had) <= least * dt || left * had <= 0) return this.set(this.to)
    this.v = was + way * Math.max(least * dt, (this.v - was) * way); this.s = way * least },
  get moves() { return this.v !== this.to || this.s !== 0 } })

/** A list whose rows can be thrown away. `page`: what scrolls with it, `stands`: what stands over it; rows: [name, line, day], the first at `top`; what stands at the head ends at `head`, what stands at the foot begins at
 *  `foot`; keeps: what the edge keeps ([deep, long]), sign: with the arrow or not */
const list23 = (root, { page, stands: stay, rows, top, head, foot, dark = false, keeps = TAKE23.KEEPS, sign = true, play }) => {
  const T = TAKE23, p = phone23(root, { page: `<div class="pg23t"><div class="hd23t">${page}</div><div class="ls23"></div></div><div class="sf23"></div><div class="fx23">${stay}</div>`, dark }), H = 80, PITCH = 84
  const over = document.createElement('div'); over.className = 'eg23'; over.innerHTML = `<svg viewBox="0 0 360 800"><path class="h"/><path class="l"/></svg><i class="un23t">${'<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 5V10H9.5"/><path d="M4.900 9.990A8 8 0 1 1 4.300 15.500"/></svg>'}</i>`; over.classList.toggle('dk', dark); p.dev.append(over)
  const hill = over.querySelector('.h'), line = over.querySelector('.l'), mark = over.querySelector('.un23t')
  const pg = p.s.querySelector('.pg23t'), soft = p.s.querySelector('.sf23'), g = dark ? '0 0 0' : '255 255 255'
  pg.lastChild.innerHTML = rows.map(([a, b, c]) => `<div class="rw23t"><b>${a}</b>${b ? `<i>${b}</i>` : ''}${c ? `<em>${c}</em>` : ''}</div>`).join('')
  /* what goes softly out of sight at the head and at the foot is made of copies of what scrolls: each row moves in all of them */
  const ends = [edge23('half', soft, 'head', head, g, pg), edge23('half', soft, 'foot', foot, g, pg)], all = [pg, ...soft.querySelectorAll('.pg23t')], boxes = all.map((e) => e.lastChild)
  const els = rows.map((_, i) => { const l = boxes.map((b) => b.children[i]); return { set: (k, v) => l.forEach((e) => (e.style[k] = v)) } })
  /* what is on its way or kept: which row, where it stood, how far it is pushed (x), how much of its room the others have (c), how far its end has come to meet a finger (l), how much there is of its hill (m) and of the sign (g) */
  let order = rows.map((_, i) => i), things = [], hand = null, off = 0, v = 0, raf = 0, last = 0, turn = 0
  const at = (i) => { let y = top; for (const n of order) { if (n === i) return y; const t = things.find((t) => t.i === n); y += PITCH - (t ? clamp(t.c.v, 0, 1) * PITCH : 0) } return null }
  const most = () => Math.max(0, top + order.length * PITCH - things.filter((t) => order.includes(t.i)).reduce((s, t) => s + clamp(t.c.v, 0, 1) * PITCH, 0) - 4 + 24 - foot), seen = (t) => 352 - t.x.v
  const stands = (y, long) => { const a = clamp(y, 40 + long / 2, foot - long / 2); return [a, 1 - smooth19(56, 100, Math.abs(y - a))] }
  const draw = () => {
    const o = Math.round(off * 2) / 2, hills = []; let there = 0, sy = 0
    all.forEach((e) => (e.firstChild.style.transform = `translateY(${-o}px)`)); ends[0](o); ends[1](most() - o)
    els.forEach((e, i) => {
      const t = things.find((t) => t.i === i), y = at(i); if (t && y !== null) t.y = y; const gone = !t && y === null; if (gone || (t && (t.st === 'kept' || t.st === 'sinks'))) { e.set('visibility', 'hidden'); return }
      const c = t ? clamp(t.c.v, 0, 1) : 0, x = t ? -(t.x.v + T.WAITS * c) : 0, h = Math.max(0, H - c * PITCH); e.set('visibility', h < 1 || x < -372 ? 'hidden' : ''); e.set('transform', `translate(${t && hand?.t === t ? Math.round(x * 2) / 2 : x.toFixed(2)}px, ${(Math.round((t ? t.y : y) * 2) / 2 - o).toFixed(1)}px)`); e.set('height', h === H ? '' : h.toFixed(1) + 'px'); e.set('zIndex', t ? 2 : '')
    })
    for (const t of things) {
      const s = seen(t), u = 1 - smooth19(-T.GONE, T.WHOLE, s), [more, a, b] = T.DEEPER, long = mix(H + 2 * T.BEYOND, keeps[1], u), up = order.includes(t.i) ? things.filter((q) => q !== t && order.includes(q.i) && q.y < t.y).reduce((n, q) => n + (q.c.to - clamp(q.c.v, 0, 1)) * PITCH, 0) : 0
      const [y, k] = stands(t.y - o + H / 2 - up * u, long), deep = (mix(T.MEETS, keeps[0], u) + more * Math.sin(Math.PI * clamp((a - s) / (a - b), 0, 1)) ** 2) * smooth19(0, T.TAKES, t.x.v) * t.m.v * k; if (deep > .02) hills.push({ y, deep, long })
      if (sign && t.st !== 'held' && t.st !== 'back0') { const q = (1 - smooth19(-T.GONE, T.SIGNED - T.GONE, s)) * t.g.v * smooth19(.6, 1, k); if (q > there) { there = q; sy = y } }
    }
    if (!hills.length) { hill.setAttribute('d', ''); line.setAttribute('d', '') } else {
      const a = Math.min(...hills.map((h) => h.y - h.long / 2)), b = Math.max(...hills.map((h) => h.y + h.long / 2)); let d = ''; for (let y = a; y < b + 1.5; y += 1.5) d += `L${deep23(hills, Math.min(y, b)).toFixed(2)} ${Math.min(y, b).toFixed(2)}`
      hill.setAttribute('d', `M${dark ? 0 : -13} ${a.toFixed(2)}${d}L${dark ? 0 : -13} ${b.toFixed(2)}Z`); line.setAttribute('d', dark ? 'M' + d.slice(1) : '')
    }
    mark.style.visibility = there > .01 ? 'visible' : 'hidden'; mark.style.opacity = there.toFixed(3); mark.style.filter = there > .98 ? '' : `blur(${(2.6 * (1 - there)).toFixed(2)}px)`; mark.style.transform = `translate(${12 + keeps[0] / 2 - 8}px, ${(12 + sy - 8).toFixed(1)}px)`
  }
  const out = (t) => (t.x.aim(352 + T.GONE, T.GOES), t), slow = () => window.slow12 || 1
  const step = (dt) => {
    for (const t of [...things]) {
      for (const g of [t.x, t.l, t.m, t.g]) g.step(dt); t.c.even(dt, 30 / PITCH); t.on += dt
      if (t.st === 'back0' && !t.x.moves) things = things.filter((q) => q !== t)
      if (t.st === 'goes') { if (t.on >= T.AFTER || still) t.c.aim(1, T.CLOSES); if (t.c.v === 1 && seen(t) < 1 - T.GONE) { t.x.set(352 + T.GONE); t.l.set(-T.GONE); order = order.filter((i) => i !== t.i); t.st = 'kept'; if (!t.last) sinks(t) } }
      if (t.st === 'kept' && t.on >= T.STAYS) sinks(t)
      if (t.st === 'sinks' && !t.m.moves) things = things.filter((q) => q !== t)
      if (t.st === 'pulled') { const e = Math.max(-T.GONE, t.l.v + hand.x - hand.x0), x = 352 - e; t.x.set(x < 0 ? -rubber22(-x, T.GIVES) : x); if (e > T.ROOM) room(t) }
      if (t.st === 'back') { if (t.on < t.wait) t.x.set(352 - t.l.v); else t.x.aim(0, T.COMES); if (t.on >= t.wait && !t.x.moves && !t.c.moves) things = things.filter((q) => q !== t) }
    }
    if (hand?.rolls === undefined && !hand && (v || off < 0 || off > most())) { const M = most(), o = off < 0 ? off : off > M ? off - M : 0; if (o) { const w = 2 * Math.PI / .42; v += (-w * w * o - 2 * w * v) * dt; off += v * dt; if (Math.abs(o) < .3 && Math.abs(v) < 8) { off = off < M / 2 ? 0 : M; v = 0 } } else { off += v * dt; v *= .998 ** (dt * 1000); if (Math.abs(v) < 6) v = 0 } }
  }
  const moves = () => things.some((t) => ['goes', 'back', 'back0', 'sinks'].includes(t.st) || [t.x, t.c, t.l, t.m, t.g].some((g) => g.moves)) || v !== 0 || (!hand && (off < 0 || off > most() + .01))
  const frame = (now) => { raf = 0; let left = clamp((now - last) / 1000, .001, .05) * slow(); last = now; while (left > 0) { const dt = Math.min(left, .004); left -= dt; step(dt) } draw(); if (moves()) raf = requestAnimationFrame(frame); else wakes() }
  const wake = () => { if (still) { for (let i = 0; i < 4; i++) step(.004); draw(); return } if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  /* while it only waits for its seven seconds to be over nothing is drawn */
  let timer = 0; const wakes = () => { clearTimeout(timer); const t = things.find((t) => t.st === 'kept'); if (t && !still) { const since = performance.now(); timer = setTimeout(() => { if (things.includes(t) && t.st === 'kept') { t.on += (performance.now() - since) / 1000 * slow(); wake() } }, Math.max(0, T.STAYS - t.on) * 1000 / slow() + 20) } }
  const sinks = (t) => { t.st = 'sinks'; t.g.aim(0, T.SIGN); t.m.aim(0, T.SINKS) }
  const room = (t) => { if (!order.includes(t.i)) order.splice(Math.min(t.n, order.length), 0, t.i); t.c.aim(0, T.MAKES) }
  const goes = (t, r, s) => { for (const q of things) if (q !== t) { q.last = false; if (q.st === 'kept') sinks(q); if (q.st === 'goes') q.g.set(0) } Object.assign(t, { st: 'goes', on: 0, last: true, n: order.indexOf(t.i) < 0 ? t.n : order.indexOf(t.i) }); t.x.thrown(352 + T.GONE, r, s) }
  const thing = (i) => ({ i, st: 'held', on: 0, wait: 0, last: false, n: order.indexOf(i), y: at(i), x: go23(0), c: go23(0), l: go23(0), m: go23(1), g: go23(1) })
  /* a finger: on what the edge keeps, on a row, or on the page, which scrolls */
  finger19(p, p.s, { slop: 0,
    down: ([x, y], e) => {
      if (e?.composedPath?.().some((n) => n.parentNode?.classList?.contains('fx23'))) return false; v = 0; clearTimeout(timer)
      const k = things.find((t) => t.last && (t.st === 'kept' || t.st === 'goes') && x < Math.max(T.GRIP[0], seen(t)) && Math.abs(y - stands(t.y - off + H / 2, keeps[1])[0]) < T.GRIP[1] && stands(t.y - off + H / 2, keeps[1])[1] > .5)
      if (k) { if (k.st === 'kept') k.on = 0; k.st = 'pulled'; k.l.set(seen(k)); if (k.l.v < T.RISES) k.l.aim(T.RISES, T.MEET); hand = { t: k, x, x0: x, y0: y, moved: false }; wake(); return }
      const i = order.find((i) => { const t = things.find((t) => t.i === i), q = at(i) - off; return y >= q && y < q + H && y < foot && (!t || t.st === 'back0') }); let t = i === undefined ? null : things.find((t) => t.i === i)
      if (t) { t.st = 'held'; t.x.set(t.x.v) } hand = { t: null, i, was: t, x, x0: x, y0: y, off0: off, start: t && t.x.v > 8 ? t.x.v : 0, on: false }; wake() },
    move: ([x, y], [dx, dy]) => {
      if (!hand) return; hand.x = x; if (hand.t?.st === 'pulled') { hand.moved ||= Math.hypot(dx, dy) > 4; return wake() }
      if (!hand.on && Math.hypot(dx, dy) < 8) return
      if (!hand.on) { hand.on = true; hand.push = hand.i !== undefined && (hand.start ? Math.abs(dx) : -dx) > 1.2 * Math.abs(dy); if (hand.push) { hand.t = hand.was || thing(hand.i); if (!things.includes(hand.t)) things.push(hand.t); hand.lag = -dx; hand.since = performance.now() } else if (hand.was) { hand.was.st = 'back0'; hand.was.x.aim(0, T.LETGO) } }
      if (hand.push) { const q = hand.start - dx - hand.lag * Math.exp(-(performance.now() - hand.since) / 40); hand.t.x.set(q < 0 ? -rubber22(-q, T.GIVES) : q) } else { const M = most(), o = hand.off0 - dy; off = o < 0 ? -rubber22(-o, 800) : o > M ? M + rubber22(o - M, 800) : o } wake() },
    up: ([x], { v: [vx, vy] }) => {
      const h = hand; hand = null; if (!h) return; if (h.was && !h.on) { h.was.st = 'back0'; h.was.x.aim(0, T.LETGO) }
      if (h.t?.st === 'pulled') { const t = h.t, s = seen(t); if (!h.moved) { room(t); Object.assign(t, { st: 'back', on: 0, wait: still ? 0 : T.THEN }) } else if (s > T.OUT || (vx > T.FLICK && s > 20)) { room(t); Object.assign(t, { st: 'back', on: 0, wait: 0 }); t.x.thrown(0, T.COMES, -vx) } else goes(t, T.MAKES, -vx) }
      else if (h.push) { const t = h.t, far = h.start - (x - h.x0); if (vx < T.BACK && (far > T.TAKES || (vx < -T.FLICK && far > 20))) goes(t, T.GOES, -vx); else { t.st = 'back0'; t.x.thrown(0, T.LETGO, -vx) } } else if (h.on) v = -vy; wake() } })
  p.s.addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey || hand) return; const o = clamp(off + e.deltaY / (p.s.getBoundingClientRect().width / 360), 0, most()); if (o === off) return; e.preventDefault(); e.stopPropagation(); v = 0; off = o; draw() }, { passive: false })
  const own = { p, y: (i) => at(i) - off + H / 2, kept: () => things.find((t) => t.st === 'kept'), hill: () => { const t = own.kept(); return t ? stands(t.y - off + H / 2, keeps[1])[0] : 0 }, order: () => order,
    /* all of them are there again: the page as it was, softly */
    again: async (t) => { if (order.length === rows.length && !off) return; boxes.forEach((b) => (b.style.opacity = 0)); await t.wait(.3); things = []; hand = null; order = rows.map((_, i) => i); off = v = 0; draw(); boxes.forEach((b) => (b.style.opacity = 1)); await t.wait(.3) } }
  draw(); if (still) { const t = thing(1); things.push(t); goes(t, T.GOES, 0); for (let i = 0; i < 400; i++) step(.004); draw() }
  p.dev.go23 = { own, things: () => things, step, draw }
  return play ? loop22(root, (t) => play(t, own), { first: 1, again: 1.6 }) : undefined
}

/* ================================================================== the pages: Notes, and the chats with Violet, as they are on the phone */
const NOTES23 = [['Water', 'Pump behind the school works again', 'Today'], ['Tape for Sunday', 'Side A, Grey room, Line out', '21 December'], ['Shopping', 'Milk, bread, two lemons', '20 December'], ['Ideas', 'A clock that shows the tide', '18 December'], ['Letter', 'Dear all, it was a long summer', '11 December'], ['Packing', 'Boots, rope, the small stove', '3 December'], ['Songs', 'Two for the road', '1 December'], ['Radio', 'News on 102.4 at seven', '28 November']]
const CHATS23 = [['A map without streets', '22 Dec'], ['What is a tide?', '22 Dec'], ['Sunslip, but slower', '21 Dec'], ['Darker at night', '21 Dec'], ['A tea timer', '21 Dec'], ['Why is my battery low?', '20 Dec'], ['Larger words in Notes', '20 Dec'], ['The wind tomorrow', '19 Dec']]
const notes23 = (o = {}) => (root) => list23(root, { rows: NOTES23, top: 180, head: 36, foot: 725, ...o,
  page: `<h1>Notes</h1><div class="se23t">${sg12('search', 20)}<span>Search notes</span></div>`, stands: `<div class="nw23">${sg12('plus', 20)}New note</div>` })
const chats23 = (o = {}) => (root) => list23(root, { rows: CHATS23, top: 140, head: 88, foot: 732, dark: true, ...o,
  page: '<h1>Chats</h1><p>Earlier</p>', stands: `<div class="dc23" style="left:12px">${sg12('left', 20)}</div><div class="dc23" style="left:304px">${sg12('new23', 20)}</div><div class="se23t at">${sg12('search', 20)}<span>Search</span></div>` })

/* what they show by themselves */
const push23 = async (t, l, i, by, s) => { const y = l.y(i); await t.drag(l.p, [[300, y], [300 - by, y + 2]], s) }
const plays820 = async (t, l) => { await push23(t, l, 1, 150, .85); await t.wait(2.1); const y = l.hill(); await t.drag(l.p, [[14, y], [214, y - 2]], .9, .12); await t.wait(1.4) }
const plays821 = async (t, l) => { await push23(t, l, 3, 120, .3); await t.wait(2.2); await t.tap(l.p, 14, l.hill()); await t.wait(1.6) }
const plays823 = async (t, l) => { for (const i of [2, 3, 1]) { await push23(t, l, i, 130, .3); await t.wait(i === 1 ? 2 : .42) } await t.tap(l.p, 14, l.hill()); await t.wait(1.8); await l.again(t) }

// from: v22/edges22.js v23/edges23.js
;(window.ROWS23 ||= []).push(() => {
  group23('Thrown away, into the edge', [
    [820, 'tk23-notes', 'A note goes, and is pulled back', notes23({ play: plays820 })],
    [821, 'tk23-chat', 'A chat goes, a touch brings it back', chats23({ play: plays821 })],
    [822, 'tk23-low', 'Only a low hill, no arrow', notes23({ keeps: [7, 84], sign: false, play: plays820 })],
    [823, 'tk23-more', 'Several, one after the other', notes23({ play: plays823 })],
  ])
})

}
