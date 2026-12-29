// Made by make.py from v19/liquid19.js, v19/scene19.js, v23/ring/engine23.js, v22/kit22.js, v23/kit23.js, v23/ring23.js
'use strict'
{ const group23 = (title, list) => GROUP23('ring', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/ring/', HERE22 = 'v22/built/'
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

// Violet's ring as the phone draws it, sum for sum (apps/lib/violet/src/faceplate: ring.rs, made.rs, made/outline.rs, made/small.rs): so what stands on the canvas is what one gets.
//
//   const r = ring23()                  her ring at rest: r.set('rest' | 'listen' | 'think' | 'speak' | 'make' | 'fetch' | 'load' | 'wait' | 'stop'), r.hard(0..1), r.fetched(0..1), r.push(loudness), r.step(s), r.draw(g, x, y, size, ink)
//   const m = made23('app' | 'phone')   what she makes, large: m.step(share, 'goes' | 'waits' | 'failed' | 'done', s), m.draw(g, x, y, size, ink), m.is: seconds since it is the thing itself (null: not yet)
//   small23(g, x, y, size, { what: 'app' | 'phone' | 'copy', share, t, over, last }, ink)       the small one, which is the outline itself
const TAU23 = Math.PI * 2, cl23 = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v)), mx23 = (a, b, k) => a + (b - a) * k, md23 = (v, m) => ((v % m) + m) % m
const sm23 = (a, b, x) => { const t = cl23((x - a) / (b - a)); return t * t * (3 - 2 * t) }
/* a spring by its response and damping, stepped by the closed form */
const sp23 = (value, target = value) => ({ value, target, velocity: 0 })
const go23 = (m, dt, response, damping, near) => {
  const w = TAU23 / response, d = m.value - m.target, a = w * damping, e = Math.exp(-a * dt); let x, v
  if (damping < 1) { const b = w * Math.sqrt(1 - damping * damping), c = (m.velocity + a * d) / b, s = Math.sin(b * dt), o = Math.cos(b * dt); x = d * o + c * s; v = (c * b - a * d) * o - (a * c + d * b) * s } else { const c = m.velocity + w * d; x = d + c * dt; v = c - w * x }
  m.value = m.target + x * e; m.velocity = v * e; if (Math.abs(m.value - m.target) < near && Math.abs(m.velocity) < near * 10) { m.value = m.target; m.velocity = 0 }
}

/* ---------------------------------------------------------------- the lines round things: each from the middle of its top, clockwise, 1 high */
const LINE23 = (() => {
  const CURVE = 2.639, stretch = (1 - Math.SQRT1_2) / (1 - .5 ** (1 / CURVE)), N = 720
  const table = (w, corner) => {
    const r = Math.min(corner * stretch, w / 2, .5), bend = Array.from({ length: 61 }, (_, i) => { const a = i / 60 * Math.PI / 2; return [w / 2 - r + r * Math.sin(a) ** (2 / CURVE), -.5 + r - r * Math.max(0, Math.cos(a)) ** (2 / CURVE)] })
    const on = (x, y) => bend.map((p) => [p[0] * x, p[1] * y]), back = (x, y) => on(x, y).reverse(), l = [[0, -.5], ...on(1, 1), ...back(1, -1), ...on(-1, -1), ...back(-1, 1), [0, -.5]]
    let long = 0; for (let i = 1; i < l.length; i++) long += Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1])
    const at = []; let left = 0, i = 0; while (at.length < N) { const a = l[i], b = l[Math.min(i + 1, l.length - 1)], d = Math.hypot(b[0] - a[0], b[1] - a[1]); if (left <= d && d > 0) { at.push([a[0] + (b[0] - a[0]) * left / d, a[1] + (b[1] - a[1]) * left / d]); left += long / N } else if (i + 2 < l.length) { left -= d; i++ } else at.push(l[0]) }
    return { w, corner, long, at: at.map((p, k) => { const a = at[(k + N - 2) % N], b = at[(k + 2) % N], dx = b[0] - a[0], dy = b[1] - a[1], n = Math.hypot(dx, dy) || 1; return [p[0], p[1], dy / n, -dx / n] }) }
  }
  return { tile: table(1, 23 / 166), sign: table(1, .25), phone: table(.472, .082), circle: { w: 1, corner: .5, long: Math.PI, at: null } }
})()
const on23 = (line, round) => { if (!line.at) { const a = round * TAU23, s = Math.sin(a), c = Math.cos(a); return [s / 2, -c / 2, s, -c] } const u = md23(round, 1) * 720, i = Math.floor(u) % 720, a = line.at[i], b = line.at[(i + 1) % 720], k = u % 1; return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k, a[3] + (b[3] - a[3]) * k] }

/* ---------------------------------------------------------------- her dust */
const grains23 = (() => { const kept = {}; return (points) => kept[points] ||= (() => {
  let s = (points * 7 + 3) >>> 0; const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let x = Math.imul(s ^ (s >>> 15), 1 | s); x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x; return ((x ^ (x >>> 14)) >>> 0) / 4294967296 }, out = []
  for (let i = 0; i < Math.floor(points * 3.4); i++) { const stray = rnd() < .2, o = stray ? (rnd() < .72 ? 1 : -.7) * (.07 + rnd() ** 2 * .3) : (rnd() + rnd() + rnd() - 1.5) * .085, a = rnd() * TAU23, z = .55 + rnd() ** 2 * 1.3, v0 = .35 + rnd() * .9, v = v0 * (rnd() < .85 ? 1 : -.5), ph = rnd() * TAU23, k = .35 + rnd() * .9; out.push({ a, o, s: z, v, ph, k, faint: stray ? .55 : 1, rate: .7 + .9 * Math.abs(ph % 1), extra: false }) }
  for (let i = 0; i < Math.floor(points * 2.4); i++) { const o = (rnd() + rnd() + rnd() - 1.5) * .06, ph = rnd() * TAU23, a = rnd() * TAU23, z = .4 + rnd() ** 2 * .9, v = .3 + rnd() * .8, k = .4 + rnd() * .9, rate = .7 + .9 * rnd(); out.push({ a, o, s: z, v, ph, k, faint: 1, rate, extra: true }) }
  return out })() })()
const own23 = (i, what) => { let z = Math.imul(i, 0x9e3779b9) ^ Math.imul(what, 0x85ebca6b) ^ 0x5bd1e995; z = Math.imul(z ^ (z >>> 15), 0x2c1b3c6d); z = Math.imul(z ^ (z >>> 12), 0x297a2d39); return ((z ^ (z >>> 15)) >>> 0) / 4294967296 }
const fallen23 = (i, size) => { const own = (n) => { let z = Math.imul(i ^ 0x5bd1e995, 0x9e3779b9) ^ Math.imul(n, 0x85ebca6b); z = Math.imul(z ^ (z >>> 15), 0x2c1b3c6d); return ((z ^ (z >>> 13)) >>> 0) / 4294967296 }, k = cl23(size / 130, .22, 1.15), a = own(1) * TAU23; return [Math.cos(a) * (.8 + 3.6 * own(2)) * k, (Math.sin(a) * 2.4 + 1.5 + 4.5 * own(3)) * k] }
const dot23 = (g, x, y, r) => { if (r < .55) { const h = r * .8862269; g.fillRect(x - h, y - h, 2 * h, 2 * h) } else { g.beginPath(); g.arc(x, y, r, 0, TAU23); g.fill() } }

const WAY23 = { rest: 0, key: 0, listen: 1, think: 2, load: 2, speak: 3, make: 4, fetch: 5, wait: 6, stop: 7 }, LIGHT23 = 2.6, TAIL23 = [3.2, .9]
const turns23 = (m, voice) => ({ think: 1.3, load: 1.3, make: 1.3, fetch: 1.3, rest: .25, key: .12, wait: .12, stop: 0 })[m] ?? .45 + voice * 1.2, pace23 = (m) => ({ wait: .6, stop: 0 })[m] ?? 1
const behind23 = (hard) => { const b = cl23(hard, 0, .5), c = Math.max(0, cl23(hard) - .5); return [0, TAU23 * (b + c / 3), TAU23 * c * 2 / 3] }
const lit23 = (head, a, tail) => { const b = md23(head - a, TAU23); return b < Math.PI ? Math.exp(-b * tail) : Math.exp(-((TAU23 - b) ** 2) * 14) }
const waiting23 = (t) => .5 - .5 * Math.cos(t / 2.8 * TAU23)

const ring23 = ({ points = 120, mode = 'rest', t = 7 } = {}) => {
  const G = grains23(points), main = G.filter((g) => !g.extra).length, HIST = 40, hist = new Float32Array(HIST); let head = 0, acc = 0, level = 0, eased = 0, spin, turns, lives, pace, asked = .5
  const ways = Array.from({ length: 8 }, () => sp23(0)), hard = sp23(.5), there = sp23(0), past = (u) => hist[(head + 2 * HIST - 1 - Math.round(cl23(u) * (HIST - 1))) % HIST]
  const goal = () => (mode === 'load' ? 0 : asked)
  const settle = (m, at) => { mode = m; t = at; level = eased = 0; hist.fill(0); ways.forEach((w, i) => { w.value = w.target = +(i === WAY23[m]); w.velocity = 0 }); turns = turns23(m, 0); spin = at * turns; pace = pace23(m); lives = at * pace; hard.value = hard.target = goal(); there.value = there.target }
  const tick = (dt) => {
    t += dt; eased += (level - eased) * (1 - Math.exp(-dt * (level > eased ? 14 : 4.5))); level *= Math.exp(-dt * 2.6); acc += dt; while (acc > 1 / 60) { hist[head] = eased; head = (head + 1) % HIST; acc -= 1 / 60 }
    hard.target = goal(); if (ways[2].value < .01) { hard.value = hard.target; hard.velocity = 0 } go23(there, dt, .9, 1, .0005); ways.forEach((w, i) => { w.target = +(i === WAY23[mode]); go23(w, dt, .48, 1, .001) })
    const to = (is, v) => (Math.abs(v - is) < .002 ? v : is + (v - is) * (1 - Math.exp(-dt * 5))); turns = to(turns, turns23(mode, eased)); pace = to(pace, pace23(mode)); spin += dt * turns; lives += dt * pace; go23(hard, dt, 1, 1, .002)
  }
  const each = (size, turned, put) => {
    const [rests, listens, thinks, speaks, makes, fetches, waits, fell] = ways.map((w) => cl23(w.value)), small = 1 - cl23((size - 34) / 42), P = Math.min(1, pace), breathe = 1 + P * (.028 * Math.sin(lives * .82) + .011 * Math.sin(lives * 1.93 + 1.3))
    const line = size * .33 * breathe * (1 + .2 * eased ** .7 * speaks), half = Math.max(.5, size / 2 - line - 1) / 2, fine = size <= 44 ? .8 : Math.min(1, .8 + .2 * (size - 44) / 46), px = Math.max(1, size / 170 * (2.1 - .65 * cl23((size - 48) / 42))) * fine * (1 + .2 * small)
    const heads = behind23(hard.value).map((b) => t * LIGHT23 - b), tail = mx23(TAIL23[0], TAIL23[1], cl23(hard.value)), comes = waiting23(t), voiced = listens + speaks > .001 && hist.some((h) => h > .0005), joins = listens + thinks + makes + fetches, share = there.value
    for (let i = 0; i < G.length; i++) {
      const d = G[i], few = small > 0 ? cl23((1 - small * .28 - (i % main) / main) * 12) : 1, is = few * (d.extra ? joins * .85 : 1); if (is < .01) continue
      const a = turned(i, d); if (a === null) continue; const s = Math.sin(a), c = Math.cos(a)
      let g = rests + fell, out = 0, large = .85 * (rests + fell), bright = .72 * rests + .26 * fell
      if (listens > .001) { const l = voiced ? past(Math.abs(Math.atan2(c, -s)) / Math.PI) : 0; g += listens * (.42 + 3 * l * d.k * (1 - cl23(Math.abs(d.o) - .08, 0, .2) * 3.2)); out += listens * .05 * l; large += listens * (.84 + .36 * l); bright += listens * (.78 + .22 * l) }
      if (thinks > .001) { const n = Math.max(lit23(heads[0], a, tail), lit23(heads[1], a, tail), lit23(heads[2], a, tail)); g += thinks * (1.15 - .7 * n); out += thinks * .016 * Math.sin(3 * a - t * 2.2); large += thinks * (.8 + .52 * n); bright += thinks * (.22 + .78 * n) }
      if (speaks > .001) { const l = voiced ? past(Math.min(1, Math.abs(d.o) * 1.3)) ** .7 : 0; g += speaks * (d.o > 0 ? 1 + 2.2 * l * d.k : 1 - .5 * l); large += speaks * (.85 + .3 * l); bright += speaks * (.72 + .28 * l) }
      if (makes > .001) { const n = lit23(heads[0], a, 2); g += makes * (.62 - .2 * n); large += makes * (.84 + .42 * n); bright += makes * (.42 + .58 * n) }
      if (fetches > .001) { const at = md23(a / TAU23 + .25, 1), L = share > .998 ? 1 : cl23((share - at) / .03 + .5) * Math.min(1, at / .02), n = lit23(heads[0], a, 2) * (1 - .8 * L); g += fetches * mx23(1 - .3 * n, .08, L); large += fetches * mx23(.82 + .4 * n, 1 + .2 * n, L); bright += fetches * mx23((.3 + .7 * n) * (d.extra ? .5 : 1), .95, L) }
      if (waits > .001) { const off = md23(a + Math.PI * 1.5, TAU23) - Math.PI, n = comes * Math.exp(-((off / .55) ** 2)); g += waits * (.85 - .35 * n); large += waits * (.85 + .35 * n); bright += waits * (.18 + .82 * n) }
      const own = P * (.02 * Math.sin(lives * 1.3 * d.rate + d.ph) + .008 * Math.sin(lives * .6 + d.ph * 2)); let off = line * (d.o * g + out + own); if (off > half) off = half + (off - half) / (1 + (off - half) / half)
      put(i, s, c, a, line + off, Math.min(px * 2.6, px * d.s * large * (1 + .06 * Math.sin(lives * 1.1 * d.rate + d.ph))), Math.min(1, bright * (.94 + .06 * Math.sin(lives * .9 * d.rate + d.ph * 3)) * (d.faint < 1 ? .7 : 1) * (1 - Math.min(.45, Math.abs(d.o) * 1.2))) * is)
    }
  }
  settle(mode, t)
  return {
    points, each, settle, get mode() { return mode }, get turned() { return [spin, md23(t * LIGHT23, TAU23)] }, set: (m) => { mode = m }, hard: (v) => { asked = cl23(v) }, fetched: (v) => { there.target = cl23(v) }, push: (v) => { const l = cl23(v); level = Math.max(level, l * l / (l + .1) * 1.1) },
    step: (dt) => { for (let left = Math.min(dt, 1); left > 0; left -= .05) tick(Math.min(left, .05)) },
    draw: (g, x, y, size, ink, seen = 1) => {
      const makes = ways[4].value, fell = ways[7].value, line = size * .33, w = 2 * line * .9, o = size <= 76 ? LINE23.sign : LINE23.tile; g.fillStyle = ink
      each(size, (i, d) => d.a + spin * d.v * .5, (i, s, c, a, r, large, light) => {
        light *= seen; if (light < .004) return; let px = c * r, py = s * r
        if (makes > .001) { const p = on23(o, a / TAU23 + .25), off = r - line; px += (p[0] * w + p[2] * off - px) * makes; py += (p[1] * w + p[3] * off - py) * makes }
        if (fell > .001) { const f = fallen23(i, size); px += f[0] * fell; py += f[1] * fell }
        g.globalAlpha = light; dot23(g, x + px, y + py, large / 2)
      }); g.globalAlpha = 1
    },
  }
}

/* ---------------------------------------------------------------- what she makes, large */
const RING23 = [33, 44], HIGH23 = { app: 58, phone: 64 }, NEVER23 = Infinity
const round23 = (u) => { u = cl23(u); return u * u * (10 + u * (-20 + u * (15 - 4 * u))) }, inwards23 = (u) => { u = cl23(u); return u * u * u * (20 + u * (-45 + u * (36 - 10 * u))) }, between23 = (a, b) => md23(b - a + Math.PI, TAU23) - Math.PI
const made23 = (what, { side = 190, from, share: begun = 0 } = {}) => {
  const ring = from || ring23(), G = grains23(ring.points), main = G.filter((g) => !g.extra), n = main.length, line = LINE23[what === 'app' ? 'tile' : 'phone'], high = HIGH23[what], T = 1 / 120
  const size = (k) => (.92 + .8 * own23(k, 6) ** 2) * Math.max(1, side / 132) ** .6 * 100 / side, first = what === 'phone' ? 18 : 0
  const seats = Array.from({ length: n }, (_, k) => {
    if (k < first) { const r = .03, down = .092 - r, at = (k + .5) / first * (2 * down + Math.PI * r), [x, y] = at < down ? [r, at] : at < down + Math.PI * r ? [r * Math.cos((at - down) / r), down + r * Math.sin((at - down) / r)] : [-r, 2 * down + Math.PI * r - at]; return { x: x * high, y: (y - .5) * high, ox: 0, oy: 0, size: size(k), round: 0 } }
    const j = k - first, round = (j + .5 + .5 * (own23(j, 5) - .5)) / (n - first), p = on23(line, round), off = (own23(j, 1) + own23(j, 2) + own23(j, 3) - 1.5) * 3; return { x: p[0] * high, y: p[1] * high, ox: p[2] * off, oy: p[3] * off, size: size(j), round }
  })
  const spin = ring.turned[0], D = main.map((g) => ({ a: g.a + spin * g.v * .5, had: [33, 1, 1], turn: 0, to: 0, left: NEVER23, takes: 1, seat: 0, short: null, sits: NEVER23, ox: 0, oy: 0, vx: 0, vy: 0 })), taken = new Uint8Array(n)
  let R = D.map((_, i) => i), gone = 0, lastAt = -1, light = from ? ring.turned[1] : -1.2, lapped = false, stands = 'goes', since = 0, t = 0, rest = 0, lives = 0, pace = 1, flies = 0, haste = 1, busy = false, whole = 0, comes = !from, share = 0; const far = sp23(0); far.velocity = .16; ring.set('rest')
  const empty = () => gone / n, even = () => sm23(.15, .7, empty()), radius = () => mx23(RING23[0], RING23[1], sm23(0, 1, empty())), zoom = () => radius() / RING23[1], waits = () => (stands === 'failed' ? 0 : cl23((1 - pace) / .6))
  const passed = (r) => (whole <= 0 || stands !== 'done' ? 0 : sm23(0, .16, (whole + rest) / .72 * 1.1 - r))
  const place = (k, z) => { const s = seats[k], l = mx23(1.25, .55, sm23(.1, .95, empty())) * mx23(.7, 1, Math.min(1, pace)) * (1 - .9 * passed(s.round)); return [(s.x + s.ox * l) * z, (s.y + s.oy * l) * z] }
  const way = (d, at, z) => { const u = cl23((at - d.left) / d.takes), [x, y] = place(d.seat, z); if (u >= 1) return [x, y, 1]; const v = d.short ? u / .8 : u, down = d.short ? sm23(.52, 1, u) : 0, sx = d.short ? d.short[0] : 0, sy = d.short ? d.short[1] : 0, tx = x + sx, ty = y + sy, w = Math.min(1, u * 2), r = mx23(d.had[0], Math.hypot(tx, ty), inwards23(v)) + 24 * w * w * (1 - w) * (1 - w), a = d.a + (d.turn + between23(d.to, Math.atan2(ty, tx))) * round23(v); return [Math.cos(a) * r - sx * down, Math.sin(a) * r - sy * down, u] }
  const lights = () => (stands === 'done' ? haste * TAU23 / .6 : pace * TAU23 / 2.6)
  const around = (S) => { const now = t + rest, e = empty(), w = waits(), f = stands === 'failed' ? now - since : 0; return { line: S * radius() / 100 * (comes ? mx23(.93, 1, round23(now / .8)) : 1), wide: radius() / 33, close: mx23(1, .4, e) * mx23(1, .65, w), heavy: mx23(1, 1.2, e), quiet: mx23(1, .92, e) * mx23(1, .3, w), light: light + rest * lights(), lamp: (1 - w) * (1 - sm23(0, .32, f)) * sm23(0, .6, now) * mx23(1, .7, e), waits: w * waiting23(now) * mx23(1.3, .8, e) } }
  const mark = (h, a, s, c, r0, z, q) => { const r = h.line + (r0 * h.wide - h.line) * h.close, b = md23(h.light - a, TAU23), l = h.lamp * Math.min(1, b / .12) * sm23(1.9, 0, b) + h.waits * sm23(.9, 0, Math.abs(between23(-Math.PI / 2, a))); return [c * r, s * r, z * h.heavy * (1 + .4 * l), Math.min(1, q * h.quiet + .42 * l)] }
  const sort = () => { D.forEach((d) => { d.a = md23(d.a, TAU23) }); R.sort((a, b) => D[a].a - D[b].a) }
  const closes = (by, most, dt) => { const m = R.length; if (m < 2) return; const e = even(); let before = D[R[m - 1]].a - TAU23; const f = D[R[0]].a; for (let k = 0; k < m; k++) { const d = D[R[k]], is = d.a, after = k + 1 < m ? D[R[k + 1]].a : f + TAU23; d.a += dt * .125 * mx23(.35 + .9 * own23(R[k], 11), .8, e) + cl23(by * ((before + after) / 2 - is), -most, most); before = is } sort() }
  const leaves = (i) => { const h = around(side), d = D[i]; let had = null; ring.each(side, (j) => (j === i ? d.a : null), (_, s, c, a, r, z, q) => { had = mark(h, d.a, s, c, r, z, q) }); const [x, y] = place(d.seat, zoom()); if (had) d.had = [Math.hypot(had[0], had[1]) * 100 / side, had[2], had[3]]; d.to = Math.atan2(y, x); d.turn += between23(d.a + d.turn, d.to) }
  const letsGo = (k, due) => {
    const i = R[k], m = R.length, at = (q) => D[R[q % m]].a; if (m > 3 && md23(at(k + 1) - at(k + m - 1), TAU23) / 2 > TAU23 / m * (1.5 + .03 * due)) return false
    const d = D[i], z = zoom(); let best = [NEVER23, 0, 0], c = 0; for (let s = 0; s < n && c < 8; s++) { if (taken[s]) continue; const [x, y] = place(s, z), turn = md23(Math.atan2(y, x) - d.a, TAU23), off = Math.abs(turn - mx23(1.4, 2.4, own23(i, 21))) / 1.4 + .03 * c++; if (off < best[0]) best = [off, s, turn] }
    if (best[0] > 1 + due * .03) return false; taken[best[1]] = 1; d.seat = best[1]; d.turn = best[2]; d.takes = 1.2 + .3 * own23(i, 22) + .24 * d.turn; d.short = null
    if (own23(i, 23) < .34) { const s = seats[d.seat], a = Math.atan2(s.y, s.x) + mx23(-.9, .2, own23(i, 24)), f = mx23(4, 7.5, own23(i, 25)); d.short = [Math.cos(a) * f, Math.sin(a) * f]; d.takes *= 1.18 }
    d.left = flies; leaves(i); R.splice(k, 1); gone++; lastAt = t; return true
  }
  const givesAll = () => { lapped = true; const z = zoom(), free = []; for (let s = 0; s < n; s++) if (!taken[s]) free.push(s); if (!free.length) return; const [x, y] = place(free[0], z), to = Math.atan2(y, x) - .5, left = R.slice().sort((a, b) => md23(to - D[a].a, TAU23) - md23(to - D[b].a, TAU23)); left.forEach((i, k) => { const s = free[k], d = D[i]; if (s === undefined) return; taken[s] = 1; const [px, py] = place(s, z), w = md23(to - d.a, TAU23); d.seat = s; d.turn = w + md23(between23(to, Math.atan2(py, px)), TAU23); d.left = flies + .6 * md23(d.a - light, TAU23) / TAU23; d.takes = 1 + .26 * d.turn + .1 * own23(i, 22); d.short = null }) }
  const gives = () => {
    if (stands === 'done') { if (!lapped) givesAll(); const now = R.filter((i) => D[i].left <= flies); now.forEach(leaves); R = R.filter((i) => D[i].left > flies); gone = n - R.length; light = md23(light + T * lights(), TAU23); return }
    const want = Math.round(cl23(far.value) * n), due = stands === 'goes' ? Math.max(0, want - gone) : 0, goes = T * lights() * (1 + 1.2 * due / Math.max(1, R.length)), was = light; light = md23(was + goes, TAU23); if (!due) return
    const apart = cl23(.9 / due, .004, .12), wide = goes + TAU23 * .6 * Math.max(0, due / n - .02); let k = 0; while (k < R.length && gone < want && t - lastAt >= apart) { const touched = md23(was + goes - D[R[k]].a, TAU23) <= wide; if (!(touched && letsGo(k, due))) k++ }
  }
  const arrives = () => {
    const z = zoom(); busy = false
    D.forEach((d, i) => { if (d.left <= flies && flies < d.left + d.takes) busy = true; if (d.sits !== NEVER23 || flies < d.left + d.takes * .8) return; const at = place(d.seat, z), b = way(d, flies - .05, z); d.sits = t; d.vx = (at[0] - b[0]) * 9; d.vy = (at[1] - b[1]) * 9; D.forEach((e, j) => { if (j === i || e.sits === NEVER23) return; const p = place(e.seat, z), dx = p[0] - at[0], dy = p[1] - at[1], f = Math.hypot(dx, dy); if (f < 7) { const q = (1 - f / 7) ** 2 * 14 / Math.max(f, .6); e.vx += dx * q; e.vy += dy * q } }) })
    const W = TAU23 / .5; D.forEach((d) => { if (!d.ox && !d.oy && !d.vx && !d.vy) return; d.vx += T * (-W * W * d.ox - .84 * W * d.vx); d.ox = cl23(d.ox + T * d.vx, -1.4, 1.4); d.vy += T * (-W * W * d.oy - .84 * W * d.vy); d.oy = cl23(d.oy + T * d.vy, -1.4, 1.4); if (Math.abs(d.ox) < .003 && Math.abs(d.oy) < .003 && Math.abs(d.vx) < .03 && Math.abs(d.vy) < .03) d.ox = d.oy = d.vx = d.vy = 0; busy = true })
  }
  const tick = () => {
    t += T; const [p, h] = { goes: [1, 1], waits: [.4, 1], done: [1, 1.75], failed: [0, 0] }[stands]; pace += (p - pace) * (1 - Math.exp(-T * 3.2)); haste += (h - haste) * (1 - Math.exp(-T * 9)); lives += T * pace; flies += T * haste; ring.step(T * pace)
    if (stands === 'failed') return; if (stands === 'done') { far.value = far.target = 1; far.velocity = 0 } else if (!(comes && t < .45) && stands !== 'waits') { far.target = Math.max(cl23(share), far.target, far.value); go23(far, T, 2.6, 1, 1e-4) }
    closes(lapped ? 0 : T * pace * mx23(.25, 2.45, even()), T * pace * .3, T * pace); gives(); arrives(); whole = far.value >= 1 && D.every((d) => d.sits !== NEVER23) ? whole + T : 0
  }
  const stand = (s) => { far.value = far.target = s; far.velocity = 0; comes = false; const k = Math.round(s * n); for (let q = 0; q < k; q++) { const i = R.splice(Math.floor(((q * .618034) % 1) * R.length), 1)[0]; taken[q] = 1; Object.assign(D[i], { seat: q, left: -99, sits: -99 }) } gone = k; for (let i = 0; i < 40; i++) closes(.5, Math.PI, 0); lapped = k === n; whole = lapped ? 99 : 0 }
  sort(); if (begun) stand(begun)
  return {
    what, get far() { return cl23(far.value) }, /** so much of it has settled */ get sits() { let k = 0; for (const d of D) k += d.sits !== NEVER23; return k / n }, get whole() { return whole }, get is() { const q = whole + rest - .66; return stands === 'done' && lapped && q >= 0 ? q : null },
    /** how wide and how high what it becomes is in a picture so large */
    stands: (S) => [high * line.w * S / 100, high * S / 100], corner: (S) => high * line.corner * S / 100,
    step: (s, how, dt) => { if (how !== stands) { stands = how; since = t } share = s; rest += Math.min(dt, .1); while (rest >= T) { rest -= T; tick() } },
    draw: (g, x, y, S, ink, seen = 1) => {
      const k = S / 100, z = zoom(), now = t + rest, F = flies + rest * haste, L = lives + rest * pace, falls = stands === 'failed' ? round23(Math.min(1, (now - since) / 1.3)) : 0, is = stands === 'done' && lapped ? cl23((whole + rest - .66) / .34) : 0
      seen *= (comes ? sm23(0, .45, now) : 1) * (stands === 'failed' ? mx23(1, .35, sm23(0, .75, now - since)) : 1) * (1 - is * is * (3 - 2 * is)); if (seen < .004) return; g.fillStyle = ink; g.strokeStyle = ink; g.lineCap = 'round'
      const h = around(S), sp = ring.turned[0], fall = (i) => { if (!falls) return [0, 0]; const f = fallen23(i, S); return [f[0] * falls, f[1] * falls] }
      ring.each(S, (i, d) => (i < n ? (D[i].left > flies ? D[i].a : null) : d.extra ? d.a + sp * d.v * .5 : null), (i, s, c, a, r, q, l) => { const m = i < n ? mark(h, a, s, c, r, q, l) : [c * r, s * r, q, l], f = fall(i); g.globalAlpha = m[3] * seen; dot23(g, x + m[0] + f[0], y + m[1] + f[1], m[2] / 2) })
      const w = waits(), calm = mx23(1, .55, w), lap = stands === 'done' && whole > 0 ? (whole + rest) / .72 * 1.1 : NEVER23
      D.forEach((d, i) => {
        if (d.left > flies) return; const [px, py, u] = way(d, F, z), s = seats[d.seat], b = md23(L / 3.8 - s.round, 1), lit = .82 + .18 * Math.min(1, b / .04) * sm23(.42, 0, b); let q = lap - s.round; q = q > 0 && q < 1 ? Math.min(1, q / .05) * sm23(.36, 0, q) : 0
        const e = md23(s.round + .5, 1) - .5, top = w * waiting23(now) * sm23(.16, 0, Math.abs(e)), ph = own23(i, 31) * TAU23, beat = (.7 + .6 * own23(i, 32)) * L, stirs = .4 * sm23(.5, 1, u) * (1 - passed(s.round)), fresh = d.sits === NEVER23 ? 0 : Math.exp(-(now - d.sits) / .35), f = fall(i)
        const X = x + (px + d.ox) * k + stirs * Math.sin(1.1 * beat + ph) + f[0], Y = y + (py + d.oy) * k + stirs * Math.cos(.8 * beat + 2 * ph) + f[1], z2 = mx23(d.had[1], s.size * k, sm23(0, .6, u)) * (1 + .45 * sm23(0, .2, u) * sm23(.75, .4, u) + .3 * fresh + .5 * q + .3 * top)
        let l = Math.min(1, Math.max(Math.max(mx23(mx23(d.had[2], .95, sm23(0, .15, u)), lit, sm23(.55, 1, u)), .98 * fresh) * calm + .45 * top, q)) * seen
        if (u < .8 && !falls) { const [bx, by] = way(d, Math.max(d.left, F - .013 * haste), z), dx = (bx - px) * k, dy = (by - py) * k, long = Math.hypot(dx, dy); if (long > z2 / 4) { g.globalAlpha = l * Math.sqrt(z2 / 2 / (z2 / 2 + long * .45)) * .8; g.lineWidth = z2; g.beginPath(); g.moveTo(X, Y); g.lineTo(X + dx, Y + dy); g.stroke(); return } }
        g.globalAlpha = l; dot23(g, X, Y, z2 / 2)
      }); g.globalAlpha = 1
    },
  }
}

/* ---------------------------------------------------------------- the small one */
const small23 = (g, x, y, side, { what = 'app', share = 0, t = 0, over = 1, last = share >= 1 ? 9 : -1, waits = 0, fell = 0, seen = 1 }, ink) => {
  const N = 150, large = sm23(20, 46, side), circle = side * .36, line = LINE23[{ app: 'sign', phone: 'phone', copy: 'circle' }[what]], high = side * .72 * { app: .9, phone: 1.16, copy: 1 }[what], wide = mx23(1.7, 2.6, large), few = mx23(.42, .75, large), end = wide / 2 / (high * line.long) * sm23(1, .97, share), light = t / 2.6, top0 = waits * waiting23(t)
  const where = (at) => { const p = on23(line, at), a = at * TAU23, s = Math.sin(a), c = Math.cos(a); return [mx23(s * circle, p[0] * high, over), mx23(-c * circle, p[1] * high, over), mx23(s, p[2], over), mx23(-c, p[3], over)] }
  g.fillStyle = ink; g.strokeStyle = ink; g.lineCap = 'round'; g.lineJoin = 'round'
  /* what is dust still */
  for (let i = 0; i < N; i++) {
    const at = (i + .8 * (own23(i, 61) - .5)) / N, full = sm23(-.004, .004, share - end - at) * sm23(-.004, .004, at - end + (end > 0 ? 0 : 1)); if (full > .5 || (i * .618034) % 1 >= few) continue
    const b = md23(light - at, 1), lit = Math.min(1, b / .02) * sm23(.32, 0, b) * (1 - waits), top = top0 * sm23(.15, 0, .5 - Math.abs(at - .5)), beside = ((own23(i, 62) + own23(i, 63) + own23(i, 64) - 1.5) * mx23(.1, .13, large) + .02 * Math.sin(t * 1.3 + own23(i, 65) * TAU23)) * circle * (1 - .4 * waits), p = where(at), f = fell ? fallen23(i, side) : [0, 0]
    g.globalAlpha = Math.min(1, mx23(.42 + .5 * lit, .2, waits) + .7 * top) * seen; dot23(g, x + p[0] + p[2] * beside + f[0] * fell, y + p[1] + p[3] * beside + f[1] * fell, (.75 + .95 * own23(i, 66) ** 2) * mx23(1, 1.25, large) * (1 + .3 * lit + .3 * top) / 2)
  }
  /* what is a line */
  if (share > 2 * end || share >= 1) { const a = share >= 1 ? 0 : end, b = share >= 1 ? 1 : share - end, m = Math.max(4, Math.ceil(140 * (b - a))), run = (from, to, w, alpha) => { const q = Math.max(2, Math.ceil(m * (to - from) / (b - a))); g.globalAlpha = alpha * seen; g.lineWidth = w; g.beginPath(); for (let i = 0; i <= q; i++) { const p = where(mx23(from, to, i / q)); i ? g.lineTo(x + p[0], y + p[1]) : g.moveTo(x + p[0], y + p[1]) } if (from <= 0 && to >= 1) g.closePath(); g.stroke() }
    run(a, b, wide, (last > 1 ? 1 : .84) * mx23(1, .55, waits)); if (last > 0 && last < 1.35) { const h = Math.min(1, last), tail = Math.max(0, last - .3); if (last <= 1) run(0, h, wide, 1); if (h > tail) run(tail, h, wide * 1.24, 1) } if (top0 > .02) run(0, Math.min(b, .1), wide, .45 * top0) }
  g.globalAlpha = 1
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

// Version 23: Violet's ring is a system. The ring itself is ring/engine23.js, the same sums as on the phone; the letters are the phone's own (ring/letters.webp, drawn by apps/lib/violet/src/faceplate/sets.rs).
'use strict'
/* what is said, as loudness: [when, how loud, how long] of each syllable, and after how long it is said again */
const VOICE23 = {
  you: { all: 3.4, of: [[.10, .82, .20], [.34, .46, .10], [.47, .34, .08], [.60, 1, .30], [.98, .42, .10], [1.12, .48, .09], [1.26, .95, .22], [1.54, .52, .16]] },
  her: { all: 3.8, of: [[.08, .78, .22], [.36, .9, .16], [.56, .6, .14], [.80, .34, .08], [.92, .4, .08], [1.06, .5, .10], [1.2, 1, .18], [1.42, .55, .14], [1.66, .86, .18], [1.88, .6, .12], [2.08, .92, .26]] },
}
const loud23 = (who, t) => { const v = VOICE23[who]; t %= v.all; let l = 0; for (const [a, h, d] of v.of) { const x = t - a; if (x > 0) l = Math.max(l, h * Math.min(1, x / .045) * Math.exp(-Math.max(0, x - d) * 13) * (1 - .22 * Math.min(1, x / d))) } return l }
/* what is fetched comes in steps */
const steps23 = (t) => { let v = 0; for (const [a, p] of [[0, .05], [.8, .14], [1.6, .31], [2.3, .38], [3.1, .58], [3.8, .64], [4.6, .86], [5.4, 1]]) if (t >= a) v = p; return v }

/* the letters as the phone draws them: each a row of eight, at rest and then as it draws itself; its box is 160 of the 192 of a field */
const ROW23 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789*', LETTERS23 = new Image(), INKED23 = {}
LETTERS23.src = HERE23 + 'letters.webp'
const inked23 = (ink) => { if (!LETTERS23.complete || !LETTERS23.naturalWidth) return null; if (!INKED23[ink]) { const c = document.createElement('canvas'), g = c.getContext('2d'); c.width = LETTERS23.naturalWidth; c.height = LETTERS23.naturalHeight; g.drawImage(LETTERS23, 0, 0); g.globalCompositeOperation = 'source-in'; g.fillStyle = ink; g.fillRect(0, 0, c.width, c.height); INKED23[ink] = c } return INKED23[ink] }
/** A letter in a box `side` wide at (x, y), t seconds after it began to draw itself (Infinity: it stands) */
const letter23 = (g, c, x, y, side, t, ink) => { if (t < 0) return; const im = inked23(ink); if (!im) return; const k = t >= .7 ? 0 : 1 + Math.floor(t / .1), o = side / 10; g.drawImage(im, k * 192, ROW23.indexOf(c) * 192, 192, 192, x - o, y - o, side + 2 * o, side + 2 * o) }
/** Where a letter 48 across stands on a tile of Home: what one sees of it begins under the first letter of the name, 24 in, and ends 24 over the foot (home/src/tile.rs, `optical`) */
const SEEN23 = {}, onTile23 = (c) => { if (!SEEN23[c] && LETTERS23.naturalWidth) { let l = 192, low = 0; try { const k = document.createElement('canvas'), q = k.getContext('2d', { willReadFrequently: true }); k.width = k.height = 192; q.drawImage(LETTERS23, 0, ROW23.indexOf(c) * 192, 192, 192, 0, 0, 192, 192); const d = q.getImageData(0, 0, 192, 192).data; for (let i = 0; i < 192 * 192; i++) if (d[4 * i + 3] > 96) { l = Math.min(l, i % 192); low = Math.max(low, Math.floor(i / 192) + 1) } } catch { l = 27; low = 165 } const half = (v) => Math.round(v * 2) / 2; SEEN23[c] = [half(24 - (l - 16) * .3), half(166 - 24 - (low - 16) * .3)] } return SEEN23[c] || [21, 97] }
/** The shape round (x, y), `h` high, whose outline is that line */
const shape23 = (g, line, x, y, h) => { g.beginPath(); for (let i = 0; i < 180; i++) { const p = on23(line, i / 180); i ? g.lineTo(x + p[0] * h, y + p[1] * h) : g.moveTo(x + p[0] * h, y + p[1] * h) } g.closePath() }
/** What a made23 has become: the tile with its letter, or the phone. dark: on black */
const thing23 = (g, m, x, y, S, letter, dark, seen = 1) => {
  if (m.is === null) return; const t = m.is, [w, h] = m.stands(S), a = sm23(0, .34, t) * seen; g.globalAlpha = a
  if (m.what === 'app') { g.fillStyle = dark ? '#171717' : '#f0f0f0'; shape23(g, LINE23.tile, x, y, h); g.fill(); g.globalAlpha = seen; const side = w / 2; letter23(g, letter, x - side / 2, y - side / 2, side, t - .16, dark ? '#ececec' : '#1c1c1c') } else {
    const e = w * .021 + 1; g.fillStyle = dark ? '#3a3a3a' : '#000'; shape23(g, LINE23.phone, x, y, h); g.fill(); g.fillStyle = dark ? '#171717' : '#f0f0f0'; g.beginPath(); g.roundRect(x - w / 2 + e, y - h / 2 + e, w - 2 * e, h - 2 * e, h * .082 - e); g.fill(); g.fillStyle = '#000'; g.beginPath(); g.roundRect(x - h * .03, y - h / 2 + e, h * .06, h * .092 - e, [0, 0, h * .03, h * .03]); g.fill() }
  g.globalAlpha = 1
}
/** A canvas over all of el, in its own points; draw(g, t, dt) with every picture while it is seen */
const over23 = (el, w, h, draw) => { const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); c.width = Math.round(w * D); c.height = Math.round(h * D); c.setAttribute('aria-hidden', 'true'); c.style.cssText = `position:absolute;left:0;top:0;width:${w}px;height:${h}px;pointer-events:none`; el.append(c); let at = 0
  loop7(c, (t, dt) => { dt = still ? 0 : dt * (window.slow12 || 1); at += dt; g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); draw(g, at, dt) }); LETTERS23.addEventListener('load', () => still && draw(g, 0, 0)); return c }

/* ================================================================== 800: EVERY STATE BESIDE THE OTHERS, all alive, white on black and the same black on white */
const STATES23 = ['At rest', 'She listens', 'She thinks', 'She speaks', 'She makes an app', 'She fetches', 'She waits for you', 'It is done', 'It failed']
const system23 = (cell = 168, S = 158, H = 236) => (root) => {
  const W = STATES23.length * cell; root.innerHTML = `<div class="sy23" style="width:${W}px"><div class="k" style="height:${H}px"></div><div class="w" style="height:${H + 48}px"><div class="n">${STATES23.map((t) => `<span style="width:${cell}px">${t}</span>`).join('')}</div></div></div>`
  /* each has its own time, so nothing ever begins at once with another */
  const plain = (mode, feed) => { const r = ring23({ t: 5 + 3 * Math.random() }); r.set(mode); if (still) { r.settle(mode, 7); if (mode === 'speak') for (let i = 0; i < 12; i++) { r.push(.6); r.step(1 / 60) } } return { step: (dt, t) => { feed?.(r, t); r.step(dt) }, draw: (g, x, y, ink) => r.draw(g, x, y, S, ink) } }
  /* one that ends: it goes, and begins anew */
  const again = (make, all, off = 0) => { let q = make(), t = off; return { step: (dt) => { t += dt; if (t > all) { q = make(); t = 0 } q.step(dt, t) }, draw: (g, x, y, ink, dark) => q.draw(g, x, y, ink, dark, sm23(all, all - .45, t)) } }
  const all = [
    plain('rest'), plain('listen', (r, t) => r.push(loud23('you', t))), plain('think'), plain('speak', (r, t) => r.push(loud23('her', t))),
    again(() => { const m = made23('app', { side: S, share: still ? .6 : 0 }); return { step: (dt, t) => m.step(cl23(.02 + t / 9.5 * .9, 0, .9), 'goes', dt), draw: (g, x, y, ink, _, seen) => m.draw(g, x, y, S, ink, seen) } }, 11.5),
    again(() => { const r = ring23({ t: 4 }); r.set('fetch'); if (still) { r.fetched(.6); r.settle('fetch', 7) } return { step: (dt, t) => { r.fetched(steps23(t - .6)); r.step(dt) }, draw: (g, x, y, ink, _, seen) => r.draw(g, x, y, S, ink, seen) } }, 8, 2),
    plain('wait'),
    again(() => { const m = made23('app', { side: S, share: .86 }); if (still) for (let i = 0; i < 400; i++) m.step(1, 'done', 1 / 60); return { step: (dt, t) => m.step(t > .9 ? 1 : .86, t > .9 ? 'done' : 'goes', dt), draw: (g, x, y, ink, dark, seen) => { m.draw(g, x, y, S, ink, seen); thing23(g, m, x, y, S, 'T', dark, seen) } } }, 7.6),
    again(() => { const m = made23('app', { side: S, share: .62 }); if (still) for (let i = 0; i < 120; i++) m.step(.62, 'failed', 1 / 60); return { step: (dt, t) => m.step(.62, t > 1.1 ? 'failed' : 'goes', dt), draw: (g, x, y, ink, _, seen) => m.draw(g, x, y, S, ink, seen) } }, 6.4, .5),
  ]
  over23(root.firstChild, W, 2 * H, (g, t, dt) => all.forEach((q, i) => { if (dt) q.step(dt, t); q.draw(g, (i + .5) * cell, H / 2, '#fff', true, 1); q.draw(g, (i + .5) * cell, H * 1.5, '#1c1c1c', false, 1) }))
}

/* ================================================================== 804: HOW HARD SHE THINKS. A finger pulls her level, and the lights in her ring follow each other as it says */
const LEVELS23 = ['Low', 'Medium', 'High']
const thinks23 = (root) => {
  const p = phone23(root, { page: '<div class="pg23r"><div class="lv23" role="slider" tabindex="0" aria-label="How hard Violet thinks" aria-valuemin="0" aria-valuemax="2"><i class="on"></i><b></b><u></u><u></u><u></u></div></div>', dark: true }), { $ } = p, line = $('.lv23'), on = $('.lv23 .on'), word = $('.lv23 b'), dots = [...p.s.querySelectorAll('.lv23 u')]
  const r = ring23({ t: 6 }), X = 24, W = 312, LEAST = 104, at = (v) => LEAST + (W - LEAST) * v; let is = 1; r.set('think'); r.hard(.5); r.settle('think', 7)
  over23($('.pg23r'), 360, 640, (g, t, dt) => { if (dt) r.step(dt); r.draw(g, 180, 300, 236, '#fff') })
  dots.forEach((d, i) => (d.style.left = at(i / 2) - 22 + 'px'))
  const says = (i) => { if (word.textContent === LEVELS23[i]) return; word.textContent = LEVELS23[i]; line.setAttribute('aria-valuenow', i); line.setAttribute('aria-valuetext', LEVELS23[i]); if (!still) word.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 160, easing: 'ease-out' }) }
  /* v: how far, 0 to 1; past its ends it gives */
  const m = moves22({ v: .5, big: 0 }, ({ v, big }) => { const over = v < 0 ? v : v > 1 ? v - 1 : 0; on.style.width = at(cl23(v)) + (over > 0 ? over * 40 : 0) + 'px'; line.style.transform = `translateX(${(over * 30).toFixed(2)}px) scaleY(${(1 + .05 * big).toFixed(4)})`; dots.forEach((d, i) => (d.style.opacity = v > i / 2 - .06 ? 0 : 1)); r.hard(cl23(v)); says(Math.round(cl23(v) * 2)) }).fine('v', 'big')
  let from = 0; finger19(p, line, {
    down: () => { from = m.v; m.set({ v: from }); m.to({ big: 1 }, [.25, 1]) },
    move: (_, [dx]) => { const v = from + dx / (W - LEAST), near = Math.round(cl23(v) * 2) / 2, d = v - near, held = Math.abs(d) < .07 && v > 0 && v < 1 ? near + d * .35 : v; m.set({ v: v < 0 ? -rubber22(-v, .4) : v > 1 ? 1 + rubber22(v - 1, .4) : held }) },
    up: ([x], { tap, v: [vx] }) => { m.to({ big: 0 }, [.3, 1]); const to = tap ? (x - X - LEAST) / (W - LEAST) + .05 : m.v + lands22(vx, .99) / (W - LEAST); is = Math.round(cl23(to) * 2); m.to({ v: is / 2 }, [.38, .72], tap ? undefined : { v: vx / (W - LEAST) }) },
  })
  line.addEventListener('keydown', (e) => { const d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key]; if (!d) return; e.preventDefault(); is = cl23(is + d, 0, 2); m.to({ v: is / 2 }, [.38, .72]) })
  const px = (v) => X + at(v) - 24; if (still) return
  return loop22(root, async (t) => { is = 1; m.to({ v: .5 }, [.4, 1]); await t.wait(.6); await t.drag(p, [[px(.5), 590], [px(0), 591]], .8, .1); await t.wait(3); await t.drag(p, [[px(0), 590], [px(1), 589]], 1.6, .1); await t.wait(3.6); await t.drag(p, [[px(1), 590], [px(.5), 591]], .7, .1); await t.wait(1.6) }, { first: .8, again: .2 })
}

/* ================================================================== 801: THE SAME SMALL, WHERE IT LIVES: at the top edge (22), at the thumb (32), where a sign will be on Home (56), in a row (30), in a key (28) */
/** Home. She is asked at the thumb, she listens, thinks, and makes a tea timer; the word at the camera and the tile say how far it is, and then it is there */
const home23 = (r0) => {
  const p = phone23(r0, { page: home12(HOME12.slice(0, 7)) }), { L } = p, [tx, ty] = spot12(7), CAM = 14.2, tile = document.createElement('button'), word = word19(p, '', 'bw23'), top = ring23({ t: 5, points: 90 }), thumb = ring23({ t: 6, points: 90 })
  tile.className = 'zt tl23'; tile.style.cssText = `left:${tx}px;top:${ty}px`; tile.innerHTML = '<span class="nm">Tea timer</span><span class="pc23"></span>'; p.$('.zgrid').append(tile); const per = tile.querySelector('.pc23'), band = [...p.s.querySelectorAll(':scope > .band > span')]
  let half = 60, share = 0, seen = 0, small = 'ring', over = 0, last = -1, done = -1, run = 0, state = 'rest', T = 0
  const m = moves22({ b: 0, t: 0, p: 0 }, ({ b, t, p: pr }) => { const q = clamp(b, 0, 1.03), wide = mix(CAM, half, q); L.draw([...crown19(q, half), disc19(180, 762, 24 - 1.5 * pr)]); lies19(word, 180 - wide + 20, 21.85, smooth19(.55, 1, q), 'left'); band.forEach((e) => (e.style.opacity = (1 - (half > 74 ? smooth19(.2, .7, q) : 0)).toFixed(3))); tile.style.opacity = clamp(t * 1.3, 0, 1).toFixed(3); tile.style.transform = `scale(${mix(.94, 1, clamp(t, 0, 1)).toFixed(4)})`; tile.style.visibility = t < .01 ? 'hidden' : '' }).fine('b', 't', 'p')
  const say = (t, kind) => { word.textContent = t; half = CAM + 18 + Math.max(wide12(t, [15, 20, 400, -.008]) + 20, 22 + 16) - 1; small = kind }
  over23(p.L.inn, 360, 800, (g, t, dt) => {
    T = t; if (dt) { if (state === 'listen') { const l = loud23('you', t); top.push(l); thumb.push(l) } top.step(dt); thumb.step(dt); seen += (share - seen) * (1 - Math.exp(-dt * 2.2)); if (state !== 'rest') over = Math.min(1, over + dt / .9); if (done >= 0) done += dt }
    thumb.draw(g, 180, 762, 32, '#fff'); const b = smooth19(.55, 1, clamp(m.b, 0, 1)), cx = 180 + mix(CAM, half, clamp(m.b, 0, 1)) - 14 - 11, last = done < 0 ? -1 : done / .72 * 1.1
    if (b > .01) { if (small === 'ring') top.draw(g, cx, 21.85, 26, '#fff', b); else if (small === 'made') small23(g, cx, 21.85, 26, { what: 'app', share: done >= 0 ? 1 : seen, t, last, seen: b }, '#fff'); else { g.globalAlpha = b; letter23(g, 'T', cx - 11, 21.85 - 11, 22, done - .9, '#fff'); g.globalAlpha = 1 } }
  })
  over23(tile, 166, 166, (g, t) => { if (m.t < .02) return; const last = done < 0 ? -1 : done / .72 * 1.1, goes = done < .8 ? 1 : 1 - sm23(.8, 1, done); if (goes > .01) small23(g, 24 + 19.4, 166 - 24 - 19.4, 56, { what: 'app', share: done >= 0 ? 1 : seen, t, last, over: sm23(0, 1, over), seen: goes }, '#1c1c1c'); if (done > .85) letter23(g, 'T', ...onTile23('T'), 48, done - .87, '#1c1c1c'); const s = done >= 0 ? '' : Math.round(seen * 100) + '%'; if (per.textContent !== s) per.textContent = s })
  const reset = () => { state = 'rest'; share = seen = over = 0; done = -1; thumb.set('rest'); top.set('rest'); m.to({ b: 0, t: 0 }, [.4, 1]) }
  const go = async () => {
    const me = ++run, w = async (s) => { await new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))); return me === run }
    reset(); if (!await w(.7)) return; state = 'listen'; thumb.set('listen'); top.set('listen'); say('Listening', 'ring'); m.to({ b: 1 }, [.42, .9]); if (!await w(3)) return
    state = 'think'; thumb.set('think'); top.set('think'); say('Thinking', 'ring'); m.to({ b: 1.0001 }, [.3, 1]); if (!await w(2.6)) return
    state = 'make'; thumb.set('rest'); m.to({ t: 1 }, [.5, 1]); say('Tea timer', 'made'); m.to({ b: 1 }, [.34, .95]); for (const s of [.08, .24, .4, .62, .8]) { share = s; if (!await w(1.15)) return } share = 1; if (!await w(1)) return
    done = 0; if (!await w(.95)) return; small = 'sign'; if (!await w(3.4)) return; m.to({ b: 0 }, [.36, 1])
  }
  if (still) { share = seen = .62; over = 1; m.set({ b: 1, t: 1 }); say('Tea timer', 'made'); m.draw(); return p }
  finger19(p, p.$('.tl23'), {}); const key = document.createElement('button'); key.className = 'th23'; key.setAttribute('aria-label', 'Violet'); p.L.inn.append(key); finger19(p, key, { down: () => m.to({ p: 1 }, [.12, 1]), up: () => { m.to({ p: 0 }, [.3, .7]); go() } }); say('Listening', 'ring'); m.draw(); return Object.assign(p, { go })
}
/** Her chats: what goes on has her ring in its row */
const chats23 = (r0) => {
  const rows = [['Tea timer', 'Violet makes it', 'make'], ['Night', 'Your Mac builds it', 'phone'], ['Rounds', 'Ready. Install it?', 'wait'], ['Bigger drops', 'It took too long', 'fail'], ['When is low water tomorrow', 'Yesterday', '']]
  const p = phone23(r0, { page: `<div class="ch23"><button class="rd23" style="left:12px">${sg12('left', 20)}</button><h1>Chats</h1><button class="rd23" style="right:12px">${sg12('write', 20)}</button><h2>Now</h2>${rows.map(([a, b, k], i) => `<div class="rw23" style="top:${140 + i * 84 + (i > 3 ? 48 : 0)}px"><p style="left:${k ? 70 : 24}px"><b>${a}</b><span>${b}</span></p></div>`).join('')}<h2 style="top:${496 + 0}px">Before</h2></div>`, dark: true })
  let made = .12, sys = .3; over23(p.$('.ch23'), 360, 800, (g, t, dt) => { if (dt) { made = md23(made + dt / 26, 1.06); sys = md23(sys + dt / 60, 1.03) } const y = (i) => 140 + i * 84 + 40, x = 8 + 24 + 14; small23(g, x, y(0), 30, { what: 'app', share: Math.min(.98, still ? .48 : made), t: still ? 3 : t }, '#ececec'); small23(g, x, y(1), 30, { what: 'phone', share: Math.min(.98, sys), t: still ? 2.4 : t + 1.1 }, '#ececec'); small23(g, x, y(2), 30, { what: 'app', share: .88, t: still ? 1.4 : t, waits: 1 }, '#ececec'); small23(g, x, y(3), 30, { what: 'app', share: .6, t: 2, waits: 1, fell: 1, seen: .8 }, '#ececec') }); return p
}
/** An application one made: it is changed with her, and her ring is in the key */
const key23 = (r0) => {
  const p = phone23(r0, { page: `<div class="ap23"><button class="rd23" style="left:12px">${sg12('left', 20)}</button><h1>Tea timer</h1><p>Made with Violet, yesterday</p><div class="ls23"><div><span>Version</span><em>1.2</em></div><div><span>Data</span><em>412 KB</em></div><div><span>Opened</span><em>Today, 11:40</em></div></div><button class="mk23"><i></i>Mod with Violet</button></div>` }), r = ring23({ t: 5, points: 90 }), key = p.$('.mk23'); r.set('key')
  over23(p.$('.ap23'), 360, 800, (g, t, dt) => { letter23(g, 'T', 132, 136, 96, Infinity, '#1c1c1c'); if (dt) r.step(dt) }); over23(key.querySelector('i'), 28, 28, (g) => r.draw(g, 14, 14, 28, '#fff'))
  let on = 0; press12(key, { tap: () => { const me = ++on; r.set('think'); r.hard(0); setTimeout(() => me === on && r.set('key'), 2600) } }); return p
}
const small23s = (root) => {
  const [a, b, c] = beside22(root, 3), h = home23(a); chats23(b); key23(c); if (still) return
  return loop22(a, async (t) => { await t.tap(h, 180, 762, .12); await t.wait(20) }, { first: .6, again: .4 })
}

/* ================================================================== 802, 803: WHAT SHE MAKES, from her ring to the thing itself */
/** Words that change where they stand: the old ones go, then the new ones come. → say(text) */
const says23 = (e) => { let is = '', run = 0; return (t, more) => { if (t === is) return; is = t; const me = ++run; if (still || !e.textContent) { e.textContent = t; return more?.() } e.style.opacity = 0; setTimeout(() => { if (me !== run) return; e.textContent = t; more?.(); e.style.opacity = 1 }, 120 / (window.slow12 || 1)) } }
const sleeps23 = () => { let run = 0; return { fresh: () => { const me = ++run; return async (s) => { await new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))); return me === run } }, stop: () => run++ } }

/** 802. A build's own page (agent, pages/grows.rs: where its middle is, how large it is and where its words begin, at rest and with keys under it) */
const app23 = (root) => {
  const p = phone23(root, { page: `<div class="bp23"><button class="rd23" style="left:12px" aria-label="Back">${sg12('left', 20)}</button><h1></h1><button class="rd23" style="right:12px" aria-label="New chat">${sg12('write', 20)}</button><div class="wo23"><b></b><span></span></div><div class="ky23"><button class="a">Open</button><button>Change something</button></div><div class="fl23"><span>Ask Violet</span><i>${sg12('mic', 20)}</i></div></div>`, dark: true }), { $ } = p
  const REST = [292, 268, 182], KEYS = [236, 220, 146], line = $('.wo23'), keys = $('.ky23'), title = $('.bp23 h1'), say = says23($('.wo23 b')), step = says23($('.wo23 span')), name = says23(title), S = sleeps23()
  let ring = ring23({ t: 5 }), made = null, share = 0, how = 'goes'
  const m = moves22({ k: 0, a: 0 }, ({ k, a }) => { const y = mix(REST[0], KEYS[0], k) + mix(REST[2], KEYS[2], k); line.style.transform = `translateY(${y.toFixed(2)}px)`; keys.style.opacity = clamp(a, 0, 1).toFixed(3); keys.style.pointerEvents = a > .5 ? '' : 'none' }).fine('k', 'a')
  over23($('.bp23'), 360, 800, (g, t, dt) => { const y = mix(REST[0], KEYS[0], m.k), size = mix(REST[1], KEYS[1], m.k); if (made) { if (dt) made.step(share = Math.min(.86, share + dt * .165), how, dt); made.draw(g, 180, y, size, '#fff'); thing23(g, made, 180, y, size, 'T', true) } else { if (dt) ring.step(dt); ring.draw(g, 180, y, size, '#fff') } })
  const begin = () => { made = null; ring = ring23({ t: 5 + 3 * Math.random() }); ring.set('think'); share = 0; how = 'goes'; m.set({ k: 0, a: 0 }); say('Thinking'); step(''); name('') }
  const go = async () => {
    const w = S.fresh(); begin(); if (!await w(1.5)) return
    made = made23('app', { side: 268, from: ring }); share = .06; say('Writing the code'); step('Step 1'); if (!await w(1.1)) return
    name('Tea timer'); if (!await w(1.2)) return; say('Testing it'); step('Step 2'); if (!await w(1.7)) return
    say('Putting it on your phone'); step('Step 3'); if (!await w(1.2)) return; how = 'done'; while (made && !made.whole) if (!await w(.03)) return
    say('Tea timer is on Home'); step('Worked for 4 minutes'); m.to({ k: 1 }, [.5, 1]); if (!await w(.2)) return; m.to({ a: 1 }, [.36, 1])
  }
  if (still) { made = made23('app', { side: 268, share: .6 }); say('Testing it'); step('Step 2'); name('Tea timer'); m.draw(); return }
  keys.querySelectorAll('button').forEach((b) => press12(b, { tap: () => go() })); begin(); m.draw(); p.dev.go12 = { go }
  return loop22(root, async (t) => { go(); await t.wait(13.2) }, { first: .4, again: .3 })
}
/** 803. Software update in Settings, as in 692: the phone is put together as far as the version is in its place */
const version23 = (root) => {
  const p = phone23(root, { page: `<div class="up23"><button class="rd23" style="left:12px" aria-label="Back">${sg12('left', 20)}</button><h1>Software update</h1><b>Installing Violet 23</b><em>0%</em><span>You can use the phone meanwhile</span><button class="rs23">Restart</button></div>` }), { $ } = p
  const S = sleeps23(), title = says23($('.up23 b')), per = $('.up23 em'), line = says23($('.up23 span')), key = $('.rs23'); let made = made23('phone', { side: 190 }), share = 0, on = false, how = 'goes', done = false
  const m = moves22({ a: 0 }, ({ a }) => { key.style.opacity = clamp(a, 0, 1).toFixed(3); per.style.opacity = clamp(1 - 3 * a, 0, 1).toFixed(3); $('.up23 span').style.transform = `translateY(${(-20 * clamp(a, 0, 1)).toFixed(2)}px)`; key.style.pointerEvents = a > .5 ? '' : 'none' }).fine('a')
  over23($('.up23'), 360, 800, (g, t, dt) => { if (dt) { if (on) share = Math.min(.97, share + dt * .108); made.step(share, how, dt); const s = Math.round(100 * made.sits) + '%'; if (!done && per.textContent !== s) per.textContent = s } made.draw(g, 180, 284, 190, '#1c1c1c'); thing23(g, made, 180, 284, 190, '', false) })
  const begin = () => { made = made23('phone', { side: 190 }); share = 0; on = false; how = 'goes'; done = false; m.set({ a: 0 }); title('Installing Violet 23'); line('You can use the phone meanwhile') }
  const go = async () => {
    const w = S.fresh(); begin(); if (!await w(.8)) return; on = true; share = .02; if (!await w(8.6)) return; how = 'done'; while (!made.whole) if (!await w(.03)) return
    done = true;     title('Violet 23'); line('It is in place, and begins with a restart'); m.to({ a: 1 }, [.4, 1])
  }
  if (still) { made = made23('phone', { side: 190, share: .42 }); share = .42; per.textContent = '42%'; m.draw(); return }
  press12(key, { tap: () => go() }); m.draw(); p.dev.go12 = { go }
  return loop22(root, async (t) => { go(); await t.wait(15.4) }, { first: .4, again: .3 })
}

/* ================================================================== 805: THE LETTERS OF THE MARKER, all of them, and Home with two apps that have only theirs. A touch writes one again */
const letters23 = (root) => {
  const COLS = 8, CELL = 96, SIDE = 64, all = [...ROW23], rows = Math.ceil(all.length / COLS), W = COLS * CELL + 48, H = rows * CELL + 48, [a, b] = [document.createElement('div'), document.createElement('div')]
  root.innerHTML = '<div class="lt23"></div>'; const box = root.firstChild; a.className = 'al23'; a.style.cssText = `width:${W}px;height:${H}px`; b.className = 'hm23'; box.append(a, b)
  const since = all.map(() => -Infinity), at = (i) => [24 + (i % COLS + .5) * CELL, 24 + (Math.floor(i / COLS) + .5) * CELL]; let now = 0, first = true
  over23(a, W, H, (g, t) => { now = t; if (first && LETTERS23.complete && LETTERS23.naturalWidth && !still) { first = false; all.forEach((_, i) => (since[i] = t + .25 + i * .045)) } all.forEach((c, i) => { const [x, y] = at(i); letter23(g, c, x - SIDE / 2, y - SIDE / 2, SIDE, still ? Infinity : first ? -1 : t - since[i], '#1c1c1c') }) })
  a.addEventListener('pointerdown', (e) => { e.stopPropagation(); const r = a.getBoundingClientRect(), k = r.width / W, i = Math.floor(((e.clientX - r.left) / k - 24) / CELL) + COLS * Math.floor(((e.clientY - r.top) / k - 24) / CELL); if (all[i] && !still) since[i] = now })
  const host = document.createElement('div'); host.style.cssText = 'position:relative;width:384px;height:824px'; b.append(host); const q = host.attachShadow({ mode: 'open' }); q.adoptedStyleSheets = root.adoptedStyleSheets
  const mine = [['Tea timer', 'T'], ['Kettle', 'K']], p = phone23(q, { page: home12(HOME12.slice(0, 6)) }); mine.forEach(([name, c], i) => { const [x, y] = spot12(6 + i), e = document.createElement('button'); let from = Infinity, t0 = 0; e.className = 'zt tl23'; e.style.cssText = `left:${x}px;top:${y}px`; e.innerHTML = `<span class="nm">${name}</span>`; p.$('.zgrid').append(e); over23(e, 166, 166, (g, t) => { t0 = t; letter23(g, c, ...onTile23(c), 48, from === Infinity ? Infinity : t - from, '#1c1c1c') }); press12(e, { tap: () => (from = t0) }) })
}

// from: v23/ring/engine23.js
;(window.ROWS23 ||= []).push(() => {
  group23("Violet's ring is a system", [
    [800, 'rg23-system', 'Every state, large', system23(), 1512, 520],
    [801, 'rg23-small', 'Small, where it lives', small23s, 1200],
    [802, 'rg23-app', 'She makes an app', app23],
    [803, 'rg23-version', 'A new version', version23],
    [804, 'rg23-thinks', 'How hard she thinks', thinks23],
    [805, 'rg23-letters', 'The letters of our marker', letters23, 1240],
  ])
})

}
