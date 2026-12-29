// Made by make.py from v19/liquid19.js, v19/scene19.js, v12/home.js, v22/kit22.js, v23/kit23.js, v23/hold23.js
'use strict'
{ const group23 = (title, list) => GROUP23('hold', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/hold/', HERE22 = 'v22/built/'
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

// Version 12: Home, as the phone has it: tiles two in a row, 12 from the glass, 4 apart, the name top left, the sign bottom left.
// Every tile is a key (L1); what else it does (open, hold, close up) is decided by the piece it stands in.
'use strict'
const HOME12 = [['Missions', 'missions'], ['App Store', 'store'], ['OS Store', 'system'], ['Arcade', 'arcade'], ['Settings', 'settings'], ['Music', 'music'], ['Recorder', 'recorder'], ['Compass', 'compass'], ['Calculator', 'calculator'], ['Notes', 'notes'], ['Messages', 'messages'], ['Camera', 'camera']]
const HM12 = { SIDE: 12, TOP: 40, GAP: 4, TILE: 166, SIGN: 48, IN: 24 } // a tile is 166 square; its sign 48, 24 in from the left and the foot
const spot12 = (i) => [HM12.SIDE + (i % 2) * (HM12.TILE + HM12.GAP), HM12.TOP + Math.floor(i / 2) * (HM12.TILE + HM12.GAP)]
/** apps: [[name, sign or a function (size) → html] …] */
const tile12 = ([n, m], i, sign) => { const [x, y] = spot12(i); return `<button class="zt" data-app="${n}" data-i="${i}" style="left:${x}px;top:${y}px"><span class="nm">${n}</span><span class="sg">${sign ? sign(m, HM12.SIGN) : typeof m === 'function' ? m(HM12.SIGN) : M7(m, HM12.SIGN)}</span></button>` }
/** Home that lives: tiles are taken away and come back, and the others close up. h.remove(name), h.put(name, i), h.tile(name) */
const CLOSE12 = { GO: [.30, 1], MOVE: [.34, .9], EACH: 46 } // a tile that goes gets small in its place; the others move up one after the other, each into the hole the one before it has just left (ms from one to the next)
const homeLive12 = (p, { grid = '.zgrid' } = {}) => { const g = p.$(grid), T = new Map(); let order = [...g.children].map((e) => e.dataset.app); const bindT = (e, i, s0 = 1) => { const [x, y] = spot12(i); e.style.left = e.style.top = 0; const m = live12({ x, y, s: s0 }, ({ x, y, s }) => { e.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${s.toFixed(4)})`; const o = clamp((s - .3) / .5, 0, 1); e.style.opacity = o > .995 ? '' : o.toFixed(3); e.style.filter = o > .995 ? '' : `blur(${(6 * (1 - o)).toFixed(1)}px)` }); m.draw(); T.set(e.dataset.app, { e, m }) }; [...g.children].forEach((e, i) => bindT(e, i))
  const flow = (from = 0) => order.forEach((n, i) => { const t = T.get(n), [x, y] = spot12(i); if (!t || (t.m.goal('x') === x && t.m.goal('y') === y)) return; setTimeout(() => t.m.to({ x, y }, CLOSE12.MOVE), still ? 0 : Math.max(0, i - from) * CLOSE12.EACH) })
  const h = { tile: (n) => T.get(n)?.e, m: (n) => T.get(n)?.m, order: () => [...order], has: (n) => order.includes(n), index: (n) => order.indexOf(n), flow,
    remove(n, quick) { const t = T.get(n), i = order.indexOf(n); if (i < 0) return; order.splice(i, 1); T.delete(n); if (quick) { t.e.remove(); return flow(i) } t.m.to({ s: .2 }, CLOSE12.GO); t.m.rest(() => t.e.remove()); setTimeout(() => flow(i), still ? 0 : 90) },
    put(app, i = 0, from) { if (order.includes(app[0])) return T.get(app[0]).e; order.splice(i, 0, app[0]); flow(i); const d = document.createElement('div'); d.innerHTML = tile12(app, i); const e = d.firstElementChild; g.append(e); bindT(e, i, from ?? .2); life7(p.s); const t = T.get(app[0]); setTimeout(() => t.m.to({ s: 1 }, [.36, .86]), still ? 0 : 60); h.onput?.(e); return e } }; return h }
const home12 = (apps = HOME12, { sign, cls = '' } = {}) => `<div class="zhome ${cls}"><div class="zgrid">${apps.map((a, i) => tile12(a, i, sign)).join('')}</div></div>`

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

// Version 23: an app that is held (the owner, 27 December: "hold long should be overlaid … with our fuse-agent-like liquid smooth design … edit icon, trash icon and open source icon. Also hold long and then all widgets
// wiggling, plus maybe at the bottom a trash and an open source that you can drag it in").
//   770  the tile lets three out: its own sign gets a drop of the liquid behind it, and that opens into one body as at the thumb, over the tile and what is beside it. The finger that held slides on to one, or touches one
//   773  what its Edit opens: all tiles move a little, and at the foot of the glass wait the trash and open source. What is let go over one goes into it; the trash keeps it for seven seconds
//   771  on the tile: the tile itself turns black and has the three in it
//   772  round the finger: three drops leave it and stand round it
// 770 and 773 are one Home (home23), as on the phone: apps/open/home/src/hold.rs and bins.rs have the same numbers.
'use strict'
signs22({
  code23: '<path d="M8.800 7.400L4.200 12l4.600 4.600M15.200 7.400l4.600 4.600-4.600 4.600"/>',
  lock23: '<rect x="5.600" y="10.600" width="12.800" height="9.200" rx="3"/><path d="M8.600 10.400V8a3.400 3.400 0 0 1 6.800 0v2.400"/>',
  off23: '<circle cx="12" cy="12" r="8"/><path d="M8.400 12h7.200"/>',
  back23: '<path d="M4.500 5v5h5"/><path d="M4.900 9.990a8 8 0 1 1 -.600 5.510"/>',
  caret23: '<path d="M8.600 4.600Q12 8.200 15.400 4.600"/><path d="M12 6.400v11.200"/><path d="M8.600 19.400Q12 15.800 15.400 19.400"/><path d="M9.800 12h4.400"/>',
})
const APPS23 = [['Missions', 'missions'], ['Music', 'music'], ['Tide Table', 'tide'], ['Compass', 'compass'], ['Notes', 'notes'], ['Calculator', 'calculator'], ['App Store', 'store'], ['Settings', 'settings'], ['Recorder', 'recorder'], ['OS Store', 'system']]
const mark23 = (n) => APPS23.find((a) => a[0] === n)[1]
/** what can be done with an app: Tide Table is one's own, Settings and the stores stay on Home, the others are the phone's own */
const can23 = (n) => (n === 'Tide Table' ? ['edit', 'open', 'bin'] : ['Settings', 'App Store', 'OS Store', 'Recorder'].includes(n) ? ['edit', 'name'] : ['edit', 'off'])
const THINGS23 = {
  edit: ['Edit', 'write'], open: ['Open source', 'code23'], shut: ['Make private', 'lock23'], bin: ['Delete', 'trash'], off: ['Take off', 'off23'], name: ['Rename', 'caret23'],
  takes: ['Take off', 'trash'], back: ['Undo', 'back23'], opened: ['Open source', 'check'], shutted: ['Private', 'check'],
}
const item23 = (t) => { const e = document.createElement('span'), [w, s] = THINGS23[t]; e.className = 'it23'; e.dataset.t = t; e.innerHTML = sg12(s, 22) + `<span>${w}</span>`; return e }

/* ================================================================== THE BODY */
const HOLD23 = { WAIT: .35, COMES: [.5, 1], GOES: [.38, 1], AWAY: [.44, 1], SWELL: [.2, 1], NEAR: 58, SIGN: .7 }
/* what stands round the neck, from its middle, upwards; the body; how softly all of it runs together; so far it reaches up, down and to a side */
const BODY23 = {
  3: { heads: [[-80, -64, 45], [0, -99, 44], [80, -64, 45]], body: [0, -20, 128, 106], soft: 86, up: 145, down: 34, side: 126 },
  2: { heads: [[-54, -70, 45], [54, -70, 45]], full: [0, -76, 44], body: [0, -19, 110, 100], soft: 70, up: 124, down: 34, side: 100 },
}
/** where the body stands for a tile (its left and top) under a finger: over it where there is room, never under the finger, 8 from the glass */
const place23 = ([x, y], [, fy], n) => {
  const B = BODY23[n], mx = x + 83, my = y + 83, up = Math.min(my, fy + 16) - B.up > 52, cy = up ? Math.min(my, fy + 16) : Math.max(my, fy - 16)
  return { x: clamp(mx, 8 + B.side, 352 - B.side), y: clamp(cy, 52 + (up ? B.up : B.down), 792 - (up ? B.down : B.up)), s: up ? 1 : -1 }
}
/** the body, u of it there, out of a round at `from`; h: how much each head is meant */
const body23 = (B, at, from, u, h) => {
  const v = clamp(u, 0, 1.04), there = smooth19(.12, 1, v), r0 = 24 * smooth19(.03, .18, v), [bx, by, bw, bh] = B.body
  const X = mix(from[0], at.x, v), Y = mix(from[1], at.y, v), y = Y + at.s * by * v, w = mix(2 * r0, bw, v), t = mix(2 * r0, bh, v), k = B.soft * Math.min(1, .3 + there)
  const els = [Object.assign(pill19(X + bx * v, y, w, t, t / 2), { span: 60, k: .02, far: .02 })]
  for (const [i, [hx, hy, r]] of [...B.heads, ...(B.full ? [B.full] : [])].entries()) {
    const s = h[i] || 0
    if (there > .02) els.push({ ...disc19(mix(X, at.x + hx, there), mix(y, at.y + at.s * (hy - 5 * s), there), r * mix(.5, 1, there) * (1 + .09 * s)), k, far: k })
  }
  return els
}

/* ================================================================== THE FOOT */
const FOOT23 = { X: [[180], [108, 252]], Y: 762, UNDER: 104, NEAR: 72, COMES: [.46, 1], GOES: [.36, 1], OPENS: [.24, 1], CLOSES: [.42, .5], INTO: [.36, 1], KEEPS: 7, RESTS: .12, GIVES: [.34, 1], EACH: .025 }
/** what comes up out of the foot of the glass, `up` of it there: one low wide body with two in it, or a hill with one; n: how far each opens towards what is held over it */
const foot23 = (two, up, n) => {
  if (up < .003) return []
  const low = FOOT23.UNDER * (1 - up), soft = smooth19(0, .3, up), one = (x, y, w, h, k) => ({ ...pill19(x, y + low, w, h), k: k * soft, far: k * soft }), els = [Object.assign(edge19('foot', () => 0, 40), { span: 4 })]
  if (!two) return [...els, one(180, 778 - 9 * n[0], 100 + 14 * n[0], 96 + 12 * n[0], 104)]
  els.push(one(180, 778, 234, 84, 100)); FOOT23.X[1].forEach((x, i) => els.push(one(x, 776 - 18 * n[i], 104 + 28 * n[i], 84 + 26 * n[i], 80)))
  return els
}

/* ================================================================== HOME */
const spot23 = (i) => [12 + (i % 2) * 170, 48 + Math.floor(i / 2) * 170]
const grid23 = () => `<div class="zhome hm23"><div class="zgrid">${APPS23.map((a, i) => tile12(a, i)).join('')}</div></div>`
/** the order once the one at i has gone to k (or away: k < 0), so that as few as can be change their column: in its own column only those between the two move up or down by one; else every one between them moves on by one */
const moved23 = (order, i, k) => {
  const all = [...order], [n] = all.splice(i, 1), way = (l) => l.reduce((s, m, j) => { const d = order.indexOf(m) - j; return s + (d === 0 || m === n ? 0 : d % 2 ? 3 : 1) }, 0); if (k >= 0) all.splice(k, 0, n); if (k >= 0 && (k - i) % 2) return all
  const own = [...order], by = k < 0 || k > i ? 2 : -2, last = k < 0 ? order.length - 1 : k; let hole = i; for (let j = i + by; by > 0 ? j <= last : j >= last; j += by) { own[hole] = order[j]; hole = j } if (k < 0) own.splice(hole, 1); else own[hole] = n
  return way(own) <= way(all) ? own : all
}
/** what stands in front while a tile is held: the tile itself, clear */
const front23 = (p, name, [x, y]) => { const e = document.createElement('div'); e.className = 'up23'; e.style.transform = `translate(${x}px, ${y}px)`; e.innerHTML = `<span class="nm">${name}</span><span class="sg23">${M7(mark23(name), 48)}</span>`; p.s.append(e); life7(e); return e }
const gone23 = (...l) => l.forEach((e) => e.parentNode?.removeChild(e))

/** Home, whose tiles can be held (770) and moved (773). play(t, h): what it shows by itself */
const home23 = ({ dark = false, play } = {}) => (root) => {
  const T = HOLD23, F = FOOT23, p = phone23(root, { page: grid23(), dark, pale: .24 }), L = p.L, slow = window.slow12 || 1
  let mode = 'rest', me = null, over = -1, wait = 0, order = APPS23.map((a) => a[0]), hand = null, kept = null, two = false
  const open = new Set(), later = (s, f) => setTimeout(f, s * 1000 / slow)
  L.clip = L.inn; if (dark) L.tone('#232323', 'rgb(255 255 255 / .1)')

  /* ---- the tiles. What is on its way keeps the gap round it that all of them have between them (.up in the hand, .mv to another place) */
  const tiles = new Map(); p.$$('.zgrid .zt').forEach((e, i) => {
    const [x, y] = spot23(i), t = { e, name: e.dataset.app, goal: [x, y] }; e.style.left = e.style.top = 0
    t.m = moves22({ x, y, s: 1 }, (m) => { e.style.transform = `translate(${m.x.toFixed(2)}px, ${m.y.toFixed(2)}px)${m.s === 1 ? '' : ` scale(${m.s.toFixed(4)})`}` }).fine('s'); tiles.set(t.name, t)
  })
  const up = (t, on) => t.e.classList.toggle('up', on)
  /* the list gives way one tile after the other, from the gap on; one that changes its row goes under those that stay in theirs (.low): so never more than two lie over each other */
  const flow = (but, gap = 0) => {
    const go = order.map((n, i) => [i, tiles.get(n), spot23(i)]).filter(([, t, [x, y]]) => t.name !== but && (t.goal[0] !== x || t.goal[1] !== y)).sort((a, b) => Math.abs(a[0] - gap) - Math.abs(b[0] - gap)), each = Math.min(F.EACH, .2 / go.length)
    go.forEach(([, t, [x, y]], k) => {
      t.goal = [x, y]; t.e.classList.add('mv'); t.e.classList.toggle('low', Math.abs(t.m.y - y) > 1); clearTimeout(t.off); clearTimeout(t.sets); t.sets = later(k * each, () => t.m.to({ x, y }, F.GIVES)); t.off = later(k * each + .5, () => t.e.classList.remove('mv', 'low'))
    })
  }
  /* each turns by 0.7 degrees to and fro, 2.6 times a second, in its own time */
  let raf = 0, t0 = 0, far = 0, clock = 0
  const wiggles = (now) => {
    raf = 0; const dt = Math.min(.05, (now - t0) / 1000) * slow; t0 = now; far = clamp(far + (mode === 'edit' ? dt : -dt) / .26); clock += dt
    ;[...tiles.values()].forEach((t, i) => { const a = .7 * smooth19(0, 1, far) * Math.sin(2 * Math.PI * (2.6 * (1 + .05 * Math.sin(i * 2.4)) * clock + i * .618)); t.e.style.rotate = far > 0 && t.name !== hand?.name ? a.toFixed(3) + 'deg' : '' })
    if (far > 0) raf = requestAnimationFrame(wiggles)
  }
  const wiggle = () => { if (!raf && !still) { t0 = performance.now(); raf = requestAnimationFrame(wiggles) } }

  /* ---- what stands in the foot: the trash, or the way back; open source, or private again */
  const heads = [['bin', 'takes', 'back'], ['open', 'shut', 'opened', 'shutted']].map((all) => { const key = document.createElement('button'); key.className = 'ky23'; key.append(...all.map(item23)); L.inn.append(key); return { key, says(t) { key.setAttribute('aria-label', THINGS23[t][0]); [...key.children].forEach((e) => e.classList.toggle('on', e.dataset.t === t)) } } })
  heads[0].says('bin'); heads[1].says('open')
  const xs = () => F.X[+two], mine = () => [...order, kept?.name].some((n) => n && can23(n).includes('open'))

  const m = moves22({ u: 0, o: 0, h0: 0, h1: 0, h2: 0, d: 0, f: 0, n0: 0, n1: 0, c0: 1, c1: 1 }, (m) => {
    p.away(m.o); const els = foot23(two, m.f, [m.n0, m.n1])
    heads.forEach((h, i) => {
      const x = xs()[i], n = m['n' + i], v = smooth19(.6, .98, m.f) * mix(.36, 1, m['c' + i]); h.key.style.visibility = x === undefined || v < .01 ? 'hidden' : ''; if (x === undefined) return
      h.key.style.transform = `translate(${x}px, ${(F.Y - 7 * n).toFixed(2)}px) scale(${(1 + .1 * n).toFixed(4)}) translate(-50%, -50%)`; h.key.style.opacity = v.toFixed(3)
    })
    if (me && m.u > .03) els.push(...body23(me.B, me.at, me.from, m.u, [m.h0, m.h1, m.h2]))
    L.draw(els); if (!me) return
    const { at, from, xy, sign, inkd, items, name } = me, u = m.u, x = mix(from[0], at.x, u), y = mix(from[1], at.y, u), size = ` scale(${mix(1, T.SIGN, u).toFixed(4)}) translate(-50%, -50%)`
    sign.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)${size}`; inkd.style.transform = `translate(${(x - xy[0]).toFixed(2)}px, ${(y - xy[1]).toFixed(2)}px)${size}`; name.style.opacity = at.s > 0 ? (1 - smooth19(.05, .5, u)).toFixed(3) : ''
    items.forEach((e, i) => { const v = smooth19(.55, .96, u); e.style.opacity = (v * (1 - .5 * m.d * (1 - m['h' + i]))).toFixed(3); e.style.filter = v > .98 || v < .01 ? '' : `blur(${(3 * (1 - v)).toFixed(1)}px)` })
  }).fine('u', 'o', 'h0', 'h1', 'h2', 'd', 'f', 'n0', 'n1', 'c0', 'c1')

  /* ---- 770: a tile is held */
  const say = (i) => { if (i === over) return; over = i; m.to({ h0: i === 0 ? 1 : 0, h1: i === 1 ? 1 : 0, h2: i === 2 ? 1 : 0, d: i < 0 ? 0 : 1 }, T.SWELL) }
  const near = (q) => { let b = -1, d = T.NEAR; me?.B.heads.forEach(([hx, hy], i) => { const k = Math.hypot(q[0] - me.at.x - hx, q[1] - me.at.y - me.at.s * hy); if (k < d) { d = k; b = i } }); return b }
  const opens = (t, q) => {
    const things = can23(t.name).map((k) => (k === 'open' && open.has(t.name) ? 'shut' : k)), B = BODY23[things.length], xy = [t.m.x, t.m.y], at = place23(xy, q, things.length), tile = front23(p, t.name, xy), sign = document.createElement('span')
    sign.className = 'sg23'; sign.innerHTML = M7(mark23(t.name), 48); L.inn.append(sign); life7(sign)
    const items = things.map((k, i) => { const e = item23(k), [hx, hy] = B.heads[i]; e.style.transform = `translate(${at.x + hx}px, ${at.y + at.s * hy - (at.s < 0 ? 7 : 0)}px) translate(-50%, -50%)`; L.inn.append(e); return e })
    me = { t, B, at, from: [xy[0] + 48, xy[1] + 118], xy, tile, sign, inkd: tile.lastChild, name: tile.firstChild, items, things }; mode = 'open'; t.e.style.visibility = 'hidden'; all.style.pointerEvents = 'auto'; m.to({ u: 1 }, T.COMES); m.to({ o: 1 }, T.AWAY)
  }
  /** it goes back behind the sign. quick: something else begins at once */
  const shuts = async (quick) => {
    if (mode !== 'open') return; const it = me; mode = quick ? 'rest' : 'goes'; say(-1); all.style.pointerEvents = 'none'; m.to({ u: 0 }, quick ? [.26, 1] : T.GOES); m.to({ o: 0 }, quick ? [.26, 1] : T.AWAY)
    while (me === it && (m.u > .004 || m.o > .02)) await new Promise((r) => requestAnimationFrame(r))
    if (me !== it) return; gone23(it.tile, it.sign, ...it.items); it.t.e.style.visibility = ''; me = null; if (mode === 'goes') mode = 'rest'; m.draw()
  }
  const pick = async (i) => {
    const what = me.things[i], t = me.t; say(i); await rest19(.12); if (mode !== 'open') return
    if (what === 'open' || what === 'shut') { open[what === 'open' ? 'add' : 'delete'](t.name); const e = item23(what === 'open' ? 'opened' : 'shutted'); e.style.transform = me.items[i].style.transform; me.items[i].replaceWith(e); me.items[i] = e; m.draw(); await rest19(.7); return shuts() }
    if (what === 'edit') { shuts(true); return edits(true) }
    if (what === 'bin' || what === 'off') { shuts(true); await rest19(.14); return goes(t.name) }
    shuts()
  }

  /* ---- 773: all of them move */
  const edits = (on) => {
    if (on === (mode === 'edit')) return; if (!on) drop(); mode = on ? 'edit' : 'rest'; wiggle()
    if (on) { two = !!mine(); m.to({ f: 1, c0: 1, c1: 1 }, F.COMES); p.edge.show({ words: ['Done'], end: sg12('check', 20), endW: 20, stay: 999, tap: () => edits(false) }) } else { p.edge.hide(); if (!kept) m.to({ f: 0 }, F.GOES) }
  }
  const at = (q) => { let b = -1, d = F.NEAR; xs().forEach((x, i) => { const k = Math.hypot(q[0] - x, q[1] - F.Y); if (k < d) { d = k; b = i } }); return b }
  const may = (n, i) => (i === 0 ? can23(n).some((k) => k === 'bin' || k === 'off') : can23(n).includes('open'))
  const mean = (i) => { if (hand && i !== hand.over) { hand.over = i; m.to({ n0: i === 0 ? 1 : 0, n1: i === 1 ? 1 : 0 }, F.OPENS) } }
  const take = (t, q, grab) => {
    hand = { name: t.name, t, grab: grab || [q[0] - t.m.x, q[1] - t.m.y], over: -1, last: 0, was: [...order], at: q, rests: q }; up(t, true); t.m.to({ s: 1.04 }, [.2, 1]); heads[0].says(can23(t.name).includes('off') ? 'takes' : 'bin')
    heads[1].says(open.has(t.name) ? 'shut' : 'open'); m.to({ c0: may(t.name, 0) ? 1 : 0, c1: may(t.name, 1) ? 1 : 0 }, F.OPENS)
  }
  const move = (q) => {
    const h = hand, i = at(q); h.at = q; h.t.m.set({ x: q[0] - h.grab[0], y: q[1] - h.grab[1] }); mean(i >= 0 && may(h.name, i) ? i : -1)
    /* near one of the two at the foot the order is what it was before: the way there moves nothing */
    if (i >= 0) { clearTimeout(h.wait); h.rests = [-99, -99]; if (order.join() !== h.was.join()) { const gap = order.indexOf(h.name); order = [...h.was]; flow(h.name, gap) } return }
    if (Math.hypot(q[0] - h.rests[0], q[1] - h.rests[1]) > 10) { h.rests = q; clearTimeout(h.wait); h.wait = later(F.RESTS, gives) }
  }
  /* the list gives way once the finger has rested over a new place, and not while it passes over the tiles */
  const gives = () => {
    const h = hand; if (!h || at(h.at) >= 0) return; const wait = h.last + 340 / slow - performance.now(); if (wait > 0) { h.wait = later(wait / 1000 * slow, gives); return }
    const c = [h.at[0] - h.grab[0] + 83, h.at[1] - h.grab[1] + 83], k = order.findIndex((n, i) => { const [a, b] = spot23(i); return i > 0 && n !== h.name && c[0] > a + 33 && c[0] < a + 133 && c[1] > b + 33 && c[1] < b + 133 }); if (k < 0) return
    const gap = order.indexOf(h.name); order = moved23(order, gap, k); h.last = performance.now(); flow(h.name, gap)
  }
  const drop = (v = [0, 0]) => {
    const h = hand; if (!h) return; hand = null; clearTimeout(h.wait); m.to({ c0: 1, c1: 1 }, F.OPENS); if (h.over === 0) return goes(h.name)
    heads[0].says(kept ? 'back' : 'bin'); const [x, y] = h.t.goal = spot23(order.indexOf(h.name)); h.t.m.to({ s: 1 }, [.2, 1]); h.t.m.to({ x, y }, [.38, 1], { x: v[0], y: v[1] }); later(.42, () => hand?.t !== h.t && up(h.t, false))
    if (h.over !== 1) return heads[1].says('open'); const was = open.has(h.name); m.to({ n1: 0 }, F.CLOSES); open[was ? 'delete' : 'add'](h.name); heads[1].says(was ? 'shutted' : 'opened'); later(1.5, () => !hand && heads[1].says('open'))
  }
  /** a tile goes into the trash, and that keeps it for seven seconds */
  const goes = async (name) => {
    const t = tiles.get(name), i = order.indexOf(name); if (i < 0) return; if (mode !== 'edit' && m.f < .01) two = false; if (kept) clearTimeout(kept.until); up(t, true); m.to({ f: 1 }, F.COMES); if (m.f < .5) { m.to({ n0: 1 }, F.OPENS); await rest19(.16) }
    kept = { name, i, order: [...order] }; order = moved23(order, i, -1); kept.then = order.join(); t.m.to({ x: xs()[0] - 83, y: F.Y - 73, s: .16 }, F.INTO); later(.09, () => flow('', i)); later(.2, () => { m.to({ n0: 0 }, F.CLOSES); if (kept) heads[0].says('back') }); later(.4, () => { if (!order.includes(name)) t.e.style.visibility = 'hidden' })
    kept.until = later(F.KEEPS, () => { kept = null; heads[0].says('bin'); if (mode !== 'edit') m.to({ f: 0 }, F.GOES) })
  }
  /** out of it again: into its place, or into the hand that pulls it */
  const comes = (q) => {
    if (!kept) return; const { name, order: was, i, until, then } = kept, t = tiles.get(name); clearTimeout(until); kept = null; heads[0].says('bin'); if (then === order.join()) order = was; else order.splice(Math.min(i, order.length), 0, name)
    t.e.style.visibility = ''; up(t, true); m.to({ n0: 1 }, [.14, 1]); later(.12, () => m.to({ n0: 0 }, F.CLOSES)); if (q) { t.m.set({ x: q[0] - 83, y: q[1] - 83 }); take(t, q, [83, 83]); return flow(name, order.length) }
    const [x, y] = t.goal = spot23(order.indexOf(name)); t.m.to({ x, y, s: 1 }, [.44, 1]); flow(name, order.length); later(.5, () => hand?.t !== t && up(t, false)); if (mode !== 'edit') later(.2, () => !kept && mode !== 'edit' && m.to({ f: 0 }, F.GOES))
  }

  /* ---- fingers */
  tiles.forEach((t) => finger19(p, t.e, {
    down: (q) => { if (mode === 'edit') return; if (mode !== 'rest') return false; clearTimeout(wait); wait = later(T.WAIT, () => opens(t, q)) },
    move: (q) => { if (mode === 'open') return say(near(q)); if (mode === 'rest') return clearTimeout(wait); if (mode === 'edit') { if (!hand) take(t, q); move(q) } },
    up: (q, { tap, v }) => { clearTimeout(wait); if (mode === 'open') { const i = near(q); return !tap && i >= 0 ? pick(i) : say(-1) } if (mode === 'edit' && hand) drop(v) },
  }))
  const all = document.createElement('div'); all.className = 'tk23 hit'; all.style.pointerEvents = 'none'; L.inn.prepend(all)
  finger19(p, all, { down: (q) => say(near(q)), move: (q) => say(near(q)), up: (q) => { const i = near(q); if (i >= 0) return pick(i); say(-1); shuts() } })
  finger19(p, heads[0].key, { down: () => kept && m.to({ n0: .5 }, F.OPENS), move: (q, [, dy]) => { if (hand) return move(q); if (kept && dy < -10) comes(q) }, up: (q, { tap, v }) => { m.to({ n0: 0 }, F.CLOSES); if (hand) { drop(v); if (mode !== 'edit' && !kept) m.to({ f: 0 }, F.GOES) } else if (tap && kept) comes() } })
  p.$('.zgrid').addEventListener('pointerdown', (e) => { if (e.target === e.currentTarget && mode === 'edit') edits(false) })
  p.dev.go23 = { p, m, tiles, opens: (n, q) => opens(tiles.get(n), q), shuts, edits, goes, comes, get mode() { return mode }, get order() { return order } }
  return still || !play ? undefined : loop22(root, (t) => play(t, { p, edits, comes }))
}

/* ================================================================== TWO OTHER WAYS */
/** Home with something else that comes when a tile is held: way({ L, xy, q, name, things }) → { comes(m), lay(u, h), near(q), says(i), end() } */
const other23 = (way, plays) => (root) => {
  const T = HOLD23, p = phone23(root, { page: grid23(), pale: .24 }), L = p.L; let me = null, mode = 'rest', over = -1, wait = 0; L.clip = L.inn
  const m = moves22({ u: 0, u1: 0, u2: 0, o: 0, h0: 0, h1: 0, h2: 0 }, (m) => { p.away(m.o); if (me) me.lay([m.u, m.u1, m.u2], [m.h0, m.h1, m.h2]); else L.draw([]) }).fine('u', 'u1', 'u2', 'o', 'h0', 'h1', 'h2')
  const say = (i) => { if (i === over) return; over = i; m.to({ h0: i === 0 ? 1 : 0, h1: i === 1 ? 1 : 0, h2: i === 2 ? 1 : 0 }, T.SWELL); me?.says?.(i) }
  const opens = (e, q) => {
    const name = e.dataset.app, xy = spot23(+e.dataset.i), tile = front23(p, name, xy); tile.lastChild.style.transform = 'translate(24px, 94px)'
    me = way({ L, tile, xy, q, name, things: can23(name).length > 2 ? can23(name) : ['edit', 'name', 'off'] }); Object.assign(me, { e, tile }); mode = 'open'; e.style.visibility = 'hidden'; all.style.pointerEvents = 'auto'; m.to({ o: 1 }, T.AWAY); me.comes(m)
  }
  const shuts = async () => { if (mode !== 'open') return; mode = 'goes'; say(-1); all.style.pointerEvents = 'none'; m.to({ u: 0, u1: 0, u2: 0 }, me.BACK); m.to({ o: 0 }, T.AWAY); await m.rests(); if (mode !== 'goes') return; me.end(); gone23(me.tile); me.e.style.visibility = ''; me = null; mode = 'rest'; m.draw() }
  const pick = async (i) => { say(i); await rest19(.32); shuts() }
  p.$$('.zgrid .zt').forEach((e, i) => { const [x, y] = spot23(i); e.style.left = x + 'px'; e.style.top = y + 'px'; finger19(p, e, {
    down: (q) => { if (mode !== 'rest') return false; clearTimeout(wait); wait = setTimeout(() => opens(e, q), T.WAIT * 1000 / (window.slow12 || 1)) },
    move: (q) => (mode === 'open' ? say(me.near(q)) : mode === 'rest' && clearTimeout(wait)),
    up: (q, { tap }) => { clearTimeout(wait); if (mode !== 'open') return; const i = me.near(q); if (!tap && i >= 0) pick(i); else say(-1) },
  }) })
  const all = document.createElement('div'); all.className = 'tk23 hit'; all.style.pointerEvents = 'none'; L.inn.prepend(all); finger19(p, all, { down: (q) => say(me.near(q)), move: (q) => say(me.near(q)), up: (q) => { const i = me.near(q); i >= 0 ? pick(i) : shuts() } })
  p.dev.go23 = { p, m, opens, shuts }; return still ? undefined : loop22(root, (t) => plays(t, p))
}
const line23 = (L, t) => { const e = document.createElement('span'); e.className = 'ln24'; e.innerHTML = sg12(THINGS23[t][1], 24); L.inn.append(e); return e }

/** 771: the tile turns black from under the finger, and the three stand on it. Its name becomes the word of the one the finger is on */
const on23 = ({ L, xy: [x, y], q, name, things }) => {
  const mid = [x + 83, y + 83], at = things.map((_, i) => [x + 36 + i * 47, y + 118]), signs = things.map((t, i) => { const e = line23(L, t); e.style.transform = `translate(${at[i][0]}px, ${at[i][1]}px) translate(-50%, -50%)`; return e })
  const words = document.createElement('span'); words.className = 'wd23'; words.style.transform = `translate(${x + 24}px, ${y + 22}px)`; words.innerHTML = [name, ...things.map((t) => THINGS23[t][0])].map((w, i) => `<i class="${i ? '' : 'on'}">${w}</i>`).join(''); L.inn.append(words)
  return {
    BACK: [.3, 1], comes: (m) => m.to({ u: 1 }, [.4, 1]), says: (i) => [...words.children].forEach((e, k) => e.classList.toggle('on', k === i + 1)), end: () => gone23(words, ...signs),
    near: ([a, b]) => at.findIndex((s) => Math.abs(a - s[0]) < 22 && b > y - 12 && b < y + 178),
    lay([u], h) {
      const r = mix(8, 83, u), k = smooth19(.5, 1, u), d = Math.max(...h)
      L.draw(u > .01 ? [pill19(mix(q[0], mid[0], u), mix(q[1], mid[1], u), 2 * r, 2 * r, mix(r, 29, k), mix(2, 2.64, k))] : []); signs.forEach((e, i) => (e.style.opacity = (smooth19(.6, .98, u) * (1 - .55 * d * (1 - h[i]))).toFixed(3)))
    },
  }
}
/** 772: three drops leave the tile one after the other and stand round the finger; over the one that is meant is its word */
const ring23 = ({ L, tile, q, things }) => {
  const R = 106, n = things.length, turns = [0, 14, -14, 28, -28, 42, -42, 56, -56, 70, -70, 90, -90], put = (a) => things.map((_, i) => { const v = (a + (i - (n - 1) / 2) * 50) * Math.PI / 180; return [q[0] + R * Math.sin(v), q[1] - R * Math.cos(v)] })
  const fits = (l) => l.every(([x, y]) => x > 42 && x < 318 && y > 112), at = put(turns.find((a) => fits(put(a))) ?? 180), signs = things.map((t) => line23(L, t)), word = document.createElement('span'); word.className = 'ov23'; tile.parentNode.append(word)
  return {
    BACK: [.3, 1], end: () => gone23(word, ...signs), says: (i) => { word.classList.toggle('on', i >= 0); if (i < 0) return; word.textContent = THINGS23[things[i]][0]; const w = word.offsetWidth / 2; word.style.transform = `translate(${clamp(at[i][0], 14 + w, 346 - w)}px, ${at[i][1] - 50}px) translate(-50%, -50%)` },
    comes(m) { m.to({ u: 1 }, LQ19.GROW); [50, 95].forEach((t, i) => setTimeout(() => m.at.o && m.to({ ['u' + (i + 1)]: 1 }, LQ19.GROW), t)) },
    near: (p) => { let b = -1, d = 50; at.forEach(([x, y], i) => { const k = Math.hypot(p[0] - x, p[1] - y); if (k < d) { d = k; b = i } }); return b },
    lay(us, h) {
      const els = [Object.assign(disc19(q[0], q[1], 24 * smooth19(0, .35, us[0]) * (1 - smooth19(.45, .95, us[n - 1])) - 1), { span: 60 })], d = Math.max(...h)
      at.forEach((a, i) => {
        const g = us[i], x = mix(q[0], a[0], g), y = mix(q[1], a[1], g); if (g > .02) els.push({ ...disc19(x, y, mix(14, 32, smooth19(0, .8, g)) + 4 * h[i]), k: 26 * (1 - smooth19(.5, .9, g)) + .02, far: .02 })
        signs[i].style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) translate(-50%, -50%)`; signs[i].style.opacity = (smooth19(.6, 1, g) * (1 - .55 * d * (1 - h[i]))).toFixed(3)
      })
      L.draw(us[0] > .02 ? els : [])
    },
  }
}

/* ================================================================== BY THEMSELVES */
/** held, and on to one of the three; held once more and let go, and then a touch beside it */
const plays770 = async (t, h) => {
  await t.drag(h.p, [[92, 336], [94, 330], [128, 268], [134, 214]], 1.1, .95); await t.wait(1.6)
  await t.drag(h.p, [[262, 500], [262, 501]], .06, .75); await t.wait(1); await t.tap(h.p, 180, 720); await t.wait(.6)
}
/** a finger that rests at a place for a while on its way (it is led by how far it goes) */
const rests23 = ([x, y], n = 60) => [...Array(n)].map((_, i) => [x + (i % 2) * 1.6, y])
/** Edit; one gets another place and is taken back; one's own is opened; one goes into the trash and comes back out of it; Done */
const plays773 = async (t, h) => {
  await t.drag(h.p, [[92, 336], [94, 330], [70, 280], [54, 244]], .9, .8); await t.wait(1.1)
  await t.drag(h.p, [[96, 480], [180, 400], [266, 300], ...rests23([266, 300])], 1.5, .1); await t.wait(1)
  await t.drag(h.p, [[96, 300], [180, 500], [254, 748]], 1, .1); await t.wait(1.8)
  await t.drag(h.p, [[96, 480], [100, 620], [108, 748]], .9, .1); await t.wait(1.8)
  await t.tap(h.p, 108, 758); await t.wait(1.2); await t.tap(h.p, 180, 30); await t.wait(.8)
}
const plays771 = async (t, p) => { await t.drag(p, [[92, 322], [70, 330], [60, 334], [100, 336], [138, 336]], 1.6, .95); await t.wait(1.5) }
const plays772 = async (t, p) => { await t.drag(p, [[104, 330], [100, 312], [60, 262], [110, 236], [168, 240], [198, 268]], 1.6, 1); await t.wait(1.5) }

// from: v12/home.js
;(window.ROWS23 ||= []).push(() => group23('An app that is held', [
  [770, 'hd23-out', 'The tile lets three out', home23({ play: plays770 })],
  [771, 'hd23-tile', 'On the tile', other23(on23, plays771)],
  [772, 'hd23-ring', 'Round the finger', other23(ring23, plays772)],
  [773, 'hd23-move', 'All of them move', home23({ play: plays773 })],
]))

}
