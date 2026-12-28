// Made by make.py from v19/liquid19.js, v19/scene19.js, v18/control18.js, v20/top20.js, v22/kit22.js, v23/kit23.js, v23/top23.js
'use strict'
{ const group23 = (title, list) => GROUP23('top', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/top/', HERE22 = 'v22/built/'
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

// Version 18: the control center. Light and sound are lines again, a search stands over the keys, and there is room between the lines and the edge. What stands in it lies in the black from the
// first moment on: the liquid uncovers it as it comes, and one movement goes from the edge to the keys and on to Violet. Her large ring does not travel: it comes softly where it belongs.
'use strict'
const CC18 = { X: 26, W: 308, FIND: 46, KEYS: 102, KEY: 56, LINES: 168, ROW: 40, ROOM: 26, UNDER: 18, RING: 52, BIG: [278, 164] }
const LINE18 = { LINE: [16, 30], SIGN: 24, GAP: 14, FIG: 34, GIVE: 12, THIN: 3 } //   a line of 16 between its sign and its figure; held it is 30
const PILL18 = { LINE: [32, 40], SIGN: 18, GIVE: 12, THIN: 3 } //                      a line of 32 with its sign in it
/* the forms. calm, pulled: as in belly17.js. out: its own lower corners are round, not the page's. card: it stands free, 8 from the glass */
const EDGE18 = { ...TOP17, pulled: [128, 200] }
const HANG18 = { ...TOP17, calm: [16, 150], pulled: [104, 180], bows: 0, tilt: 60, round: [49.5, 49.5], out: true }
const CARD18 = { ...TOP17, calm: [0, 120], pulled: [44, 150], bows: 0, tilt: 0, round: [44, 44], out: true, card: true }

/* ------------------------------------------------------------------ the lines */
/** A line between its sign and its figure: under a finger it gets thick, and it answers at once wherever it is taken */
const line18 = (el, { icon, w = 308, h = CC18.ROW, steps = 0, get, set, fig = true }) => { const S = LINE18, x0 = S.SIGN + S.GAP, L = w - x0 - (fig ? S.FIG + S.GAP - 4 : 0)
  el.innerHTML = `<div class="zsl13b" role="slider" tabindex="0" aria-label="${icon}" style="width:${w}px;height:${h}px"><span class="sgn">${sg12(icon, S.SIGN)}</span><span class="trk13"><i></i></span><span class="fgr zn"${fig ? '' : ' hidden'}></span></div>`
  const e = el.firstChild, s = e.querySelector('.sgn'), t = e.querySelector('.trk13'), i = t.firstChild, n = e.querySelector('.fgr')
  const m = live12({ v: get(), g: 0, o: 0 }, ({ v, g, o }) => { const over = Math.max(0, o), under = Math.min(0, o), th = mix(...S.LINE, g) - S.THIN * Math.abs(o) / S.GIVE, len = L + over - under
    Object.assign(t.style, { left: x0 + under + 'px', width: len + 'px', height: th + 'px', top: h / 2 - th / 2 + 'px', borderRadius: th / 2 + 'px' }); i.style.width = `${(len * clamp(v, 0, 1)).toFixed(2)}px`
    const q = Math.round((steps ? Math.round(v * steps) / steps : v) * 100); if (n._n !== q) n.textContent = n._n = q; n.style.color = `rgb(${[154, 154, 154].map((c) => Math.round(mix(c, 236, g))).join(' ')})`; s.style.transform = `translateX(${under.toFixed(1)}px)`; n.style.transform = `translateX(${over.toFixed(1)}px)` })
  m.draw(); return drag13(el, m, { len: L, get, set, steps, give: S.GIVE }) }
/** A thicker line with its sign in it */
const pill18 = (el, { icon, w = 308, h = PILL18.LINE[0], steps = 0, get, set }) => { const S = PILL18, in_ = `${sg12(icon, S.SIGN)}<em class="zn"></em>`
  el.innerHTML = `<div class="pl18" role="slider" tabindex="0" aria-label="${icon}" style="width:${w}px;height:${h}px"><span class="trk"><b>${in_}</b><i></i><b class="ov">${in_}</b></span></div>`
  const t = el.querySelector('.trk'), i = t.querySelector('i'), ov = t.querySelector('.ov'), n = [...t.querySelectorAll('em')]
  const m = live12({ v: get(), g: 0, o: 0 }, ({ v, g, o }) => { const over = Math.max(0, o), under = Math.min(0, o), th = mix(...S.LINE, g) - S.THIN * Math.abs(o) / S.GIVE, len = w + over - under, f = len * clamp(v, 0, 1)
    Object.assign(t.style, { left: under + 'px', width: len + 'px', height: th + 'px', top: h / 2 - th / 2 + 'px', borderRadius: th / 2 + 'px' }); i.style.width = f.toFixed(2) + 'px'; ov.style.clipPath = `inset(0 ${(len - f).toFixed(2)}px 0 0)`; const q = Math.round((steps ? Math.round(v * steps) / steps : v) * 100); n.forEach((e) => { if (e._n !== q) e.textContent = e._n = q }) })
  m.draw(); return drag13(el, m, { len: w, get, set, steps, give: S.GIVE }) }
const find18 = (y) => `<button class="fd18" data-find aria-label="Search" style="left:${CC18.X}px;top:${y}px;width:${CC18.W}px">${sg12('search14', 20)}<span>Search</span></button>`
/** What stands in the black: a search, five keys, light and sound. lines: 'line', 'pill' (the sign is in it) or 'two' (beside each other) */
const stands18 = (lines) => { const C = CC18, two = lines === 'two', pill = lines === 'pill', w = two ? (C.W - 20) / 2 : C.W, step = pill ? PILL18.LINE[0] + 8 : C.ROW, y = C.LINES + (pill ? 6 : 0), at = two ? [[C.X, y], [C.X + w + 20, y]] : [[C.X, y], [C.X, y + step]]
  const box = (n, [l, t]) => `<div data-${n} style="position:absolute;left:${l}px;top:${t}px;width:${w}px"></div>`
  return { w, ends: at[1][1] + (pill ? PILL18.LINE[0] : C.ROW / 2 + LINE18.LINE[0] / 2), html: `${find18(C.FIND)}<div class="zrow5" style="position:absolute;left:${C.X}px;width:${C.W}px;top:${C.KEYS}px">${SWS13.map(([n, t]) => `<button class="zk" data-sw="${n}" aria-label="${t}" style="width:${C.KEY}px;height:${C.KEY}px"></button>`).join('')}</div>${box('sun', at[0])}${box('sound', at[1])}` } }

/* ------------------------------------------------------------------ the black */
const drop18 = { x: 180, w: 14.2, h: 36, r: 14.2, k: 22 }
/** How far down the black is at x */
const at18 = (E, b, x) => { if (b.tip <= 0) return 0; if (!E.out) return at17(E, b, x); const long = long17(E, b), base = b.tip - long, runs = Math.min(26, b.tip * .8), dry = runs * (1 - smooth16(0, 40, base)), w = mix(E.calm[1], E.pulled[1], own17(E, b)) * mix(E.first, 1, smooth16(0, E.full, b.tip)), k = b.off / 180, v = x - 180 - b.off, h = hill17(v / Math.max(40, w * (v > 0 ? 1 - E.skew * k : 1 + E.skew * k)), E.belly)
  if (E.card) return Math.max(0, base + long * h); const R = Math.min(E.round[0], base * .8) * (1 - smooth16(660, 800, b.tip)); return Math.max(0, smax16(base - (1 - h) * dry + long * h, 0, runs) - (R > 0 ? round17(Math.abs(x - 180) - (180 - R), R) : 0)) }
const cardAt18 = (E, b) => { const e = smooth16(26, 132, b.tip), f = smooth16(E.FIRST + 40, 680, b.tip); return { l: mix(mix(180 - drop18.w, 8, e), 0, f), t: mix(mix(-22, 8, e), 0, f), R: mix(mix(drop18.r, 44, e), 49.5, f) } }
const path18 = (E, b, small) => { if (!E.card) { if (!E.out) return topPath17(E, b, small); const m = small && small.w < 40 ? smooth16(4, 30, b.tip) : 0; let d = 'M-10 -10'; for (let x = -10; x <= 370; x += b.tip < 90 ? .75 : 1) { const y = at18(E, b, clamp(x, 0, 360)), s = small ? hangs16(small, x - small.x, m) : 0; d += `L${x} ${(s <= 0 || y > small.h + 20 ? Math.max(y, s) : smax16(y, s, Math.max(.01, Math.min(y, s, 14)))).toFixed(2)}` } return d + 'L370 -10Z' }
  if (b.tip < 27) return topPath17(TOP17, { ...b, tip: 0 }, { ...small, h: Math.max(36, b.tip + 10) }); const { l, t, R } = cardAt18(E, b), r = 360 - l, h = Math.max(36, b.tip), rr = Math.min(R, (r - l) / 2, (h - t) / 2), cut = (x) => round17(Math.abs(x - 180) - ((r - l) / 2 - rr), rr), up = [], down = []; const N = 120; for (let i = 0; i <= N; i++) { const q = i / N, x = l + (r - l) * (.5 - .5 * Math.cos(q * Math.PI)); up.push(`${x.toFixed(2)} ${(t + cut(x)).toFixed(2)}`); down.unshift(`${x.toFixed(2)} ${(Math.max(36, at18(E, b, x)) - cut(x)).toFixed(2)}`) } return 'M' + up.join('L') + 'L' + down.join('L') + 'Z' }
/** So far down it stands when the keys are there: room under the lines over all of their width, and her ring under them */
const first18 = (E, ends) => { const C = CC18; if (E.out) return ends + 18 + 2 * .33 * C.RING + (E.card ? 26 : 30); let t = ends + 60; while (Math.min(...[26, 40, 60, 80].map((x) => at17(E, { tip: t, off: 0, pull: 0 }, x))) < ends + C.ROOM) t += .5; return t }

/* ================================================================== THE CONTROL CENTER */
/** form: EDGE18, HANG18, CARD18. comes: 'lies' (the liquid uncovers it) or 'hangs' (it comes down with the edge). begin: 0 up, 1 the keys. word: what stands at the top is hers and flows open */
const control18 = ({ form = EDGE18, lines = 'line', comes = 'hangs', begin = 0, word = '', play } = {}) => (root) => { const C = CC18, B = BELLY16, IN = stands18(lines), E = { ...form }, FIRST = (E.FIRST = first18(form, IN.ends)), ALL = ALL17(E), p = phone12(root, home12(), { dark: false, edge: false }), host = p.dev.querySelector('.edge'), st = state12(p); st.busy = 0
  const WORD = { x: 180, w: 126, h: 43.7, r: 21.8, k: 26 }, SEAT = [72, 21.85, 30], small = word ? WORD : drop18
  host.innerHTML = '<svg viewBox="0 0 360 800" aria-hidden="true" style="position:absolute;inset:0;width:360px;height:800px;overflow:visible"><path fill="#000"/></svg><div class="zg" tabindex="-1"></div><div class="zi zd"><div class="c"></div></div>'; const path = host.querySelector('path'), g = host.querySelector('.zg'), zi = host.querySelector('.zi'), c = zi.firstElementChild
  c.innerHTML = `<div data-a style="inset:0">${IN.html}</div><svg data-rim viewBox="0 0 360 800" aria-hidden="true" style="left:0;top:0;width:360px;height:800px;overflow:visible;pointer-events:none"><path fill="none" stroke="#000"/></svg><div data-r style="left:98px;top:0;width:164px;height:164px"><i class="hl18"></i></div>${word ? `<div data-w style="inset:0"><span class="wd16" style="left:92px;top:11.85px">${word}</span><span class="ed16" style="right:71px;top:11.85px">${BARS15}</span></div>` : ''}<div class="bg18" data-big style="left:98px;top:${C.BIG[0] - 82}px;width:164px;height:164px"></div><div data-b style="inset:0"><div data-say style="position:absolute;left:28px;top:378px;width:304px"></div><div data-talk style="position:absolute;left:24px;top:682px"></div></div><div class="zg" data-foot style="left:0;width:360px;top:752px;height:48px"></div>`
  const $ = (q) => c.querySelector(q), A = $('[data-a]'), R = $('[data-r]'), P = $('[data-b]'), G = $('[data-big]'), foot = $('[data-foot]'), T = $('[data-w]'), rim = $('[data-rim] path'), band = [...p.s.querySelectorAll(':scope > .band > span')], dim = dims12(p, st), veil = document.createElement('i'); veil.className = 'zdim'; p.s.append(veil)
  const slider = lines === 'pill' ? pill18 : line18; switches12(c, p, st, () => $('.zrow5')); slider($('[data-sun]'), { icon: 'sun', w: IN.w, fig: lines !== 'two', get: () => st.sun, set: dim }); slider($('[data-sound]'), { icon: 'sound', steps: 15, w: IN.w, fig: lines !== 'two', get: () => st.sound, set: (v) => (st.sound = v) })
  const ring = ringIn16(R), large = ringIn16(G), bar = bar13(p, $('[data-talk]'), { w: 312, onmute: (q) => { large.voice = q ? null : VOICE12.you }, onstop: () => { run++; words.hush(); say('listen', VOICE12.you) }, onend: () => to(0) }), words = words13($('[data-say]'), { w: 304, kind: 'said', align: 'mid' }); let stage = 0, run = 0, poured = false, leaves = false; if (T) barsLife15(T, VOICE12.you)
  const quiet = word ? 'listen' : 'idle', say = (k, v) => { large.mode(k); large.voice = v || null; bar.set(k) }
  /* her page: the ring comes softly where it stands, then what belongs to it */
  const page = live12({ o: 0, r: 0 }, ({ o, r }) => { if (leaves) return; P.style.opacity = o.toFixed(3); P.style.visibility = o < .01 ? 'hidden' : ''; G.style.opacity = r.toFixed(3); G.style.visibility = r < .01 ? 'hidden' : ''; G.style.transform = `scale(${(.92 + .08 * r).toFixed(4)})`; G.style.filter = r > .99 ? '' : `blur(${(7 * (1 - r)).toFixed(1)}px)` })
  const base0 = at18(E, { tip: FIRST, off: 0, pull: 0 }, 40)
  const m = body17(E, (b) => { const t = b.tip, d = path18(E, b.on ? b : { ...b, tip: 0 }, small), deep = (x) => (b.on ? (E.card ? (Math.abs(x - 180) < 180 - cardAt18(E, b).l && t > 27 ? at18(E, b, x) : 0) : at18(E, b, x)) : 0); path.setAttribute('d', d); zi.style.clipPath = `path('${d}')`; rim.setAttribute('d', b.on && !E.card ? d : 'M0 0'); rim.style.strokeWidth = 14; rim.style.filter = 'blur(4px)'
    const way = clamp((t - FIRST) / (ALL - FIRST), 0, 1), goes = poured ? 0 : 1 - smooth16(.03, .26, way), o = b.on ? (comes === 'hangs' ? 1 : smooth16(26, 104, t)) * goes : 0; A.style.opacity = o.toFixed(3); A.style.visibility = o < .01 ? 'hidden' : ''; A.inert = goes < .5
    const down = comes === 'hangs' ? Math.min(0, deep(40) - base0) : -16 * (1 - smooth16(20, FIRST, t)); A.style.transform = `translateY(${down.toFixed(1)}px)`; A.style.maskImage = A.style.webkitMaskImage = down < -.5 && comes === 'hangs' ? `linear-gradient(rgb(0 0 0 / 0) ${(6 - down).toFixed(1)}px, #000 ${(46 - down).toFixed(1)}px)` : ''
    let x = 180 + (E.card ? .4 : 1) * b.off, y = t - (E.card ? 26 : C.UNDER) - .33 * C.RING, k = smooth16(58, 112, t) * (1 - smooth16(FIRST + 40, FIRST + 190, t)); if (leaves) k = 0; if (word && (poured || !b.on)) { [x, y] = SEAT; k = poured ? clamp(1 - (t - 6) / 34, 0, 1) : 1; ring.size = SEAT[2] } else ring.size = C.RING
    R.style.transform = `translate(${(x - 180).toFixed(2)}px, ${(y - 82).toFixed(2)}px)`; R.style.opacity = k.toFixed(3); R.style.visibility = k < .01 ? 'hidden' : ''
    if (leaves) { const q = smooth16(420, 800, t), y0 = -(ALL - t) / 3; P.style.opacity = q.toFixed(3); P.style.transform = G.style.transform = `translateY(${y0.toFixed(1)}px)`; G.style.opacity = smooth16(260, 780, t).toFixed(3); G.style.visibility = ''; G.style.filter = '' } else { P.style.transform = ''; const there = t > 520 && (stage === 2 || m.held); if (there !== !!page._t) { page._t = there; page.to({ r: there ? 1 : 0 }, there ? [.5, 1] : [.2, 1]) } }
    if (T) { const h = poured ? clamp(1 - (t - 6) / 34, 0, 1) : 1; T.style.opacity = h.toFixed(3); T.style.filter = h > .99 ? '' : `blur(${(5 * (1 - h)).toFixed(1)}px)` }
    veil.style.opacity = (.36 * smooth16(40, FIRST, t)).toFixed(3); band.forEach((e, i) => (e.style.opacity = (1 - Math.max(smooth16(0, 15, deep(i ? 286 : 74)), word ? 1 : 0)).toFixed(3))); Object.assign(g.style, { left: (t > 20 ? 0 : 180 - small.w - 24) + 'px', width: (t > 20 ? 360 : 2 * small.w + 48) + 'px', top: 0, height: Math.max(t > 20 ? deep(60) : 0, small.h + 6) + 'px' }); foot.style.visibility = stage === 2 ? '' : 'hidden' })
  const talk = async (on) => { const me = ++run; words.clear(); if (!on) { ring.mode(quiet); bar.set(''); return } say('listen', VOICE12.you); await sleep12(900); if (me !== run) return; await words.say('Is my tide table ready?', { every: 'voice', heard: true }); if (me !== run) return; await sleep12(400); if (me !== run) return; say('think'); await sleep12(1100); if (me !== run) return; await words.leave(); if (me !== run) return; say('speak', VOICE12.her); await words.say('Two more minutes. It draws the curve of the day now.', { every: 'voice' }); if (me === run) say('listen', VOICE12.you) }
  const to = (n, v = 0) => { const was = stage; stage = n; if (n === 2) { if (was !== 2 || !leaves) talk(true); if (leaves) m.go(ALL, B.HERS, v); else m.all(v); m.rest(() => { if (stage !== 2) return; leaves = false; P.style.transform = G.style.transform = ''; page.to({ o: 1, r: 1 }, [.34, 1]) }) } else if (n) { page.set({ o: 0 }); m.go(FIRST, B.KEYS, v) } else { if (was === 2 && !leaves) leaves = true; talk(false); m.away(v); m.rest(() => { if (stage) return; leaves = poured = false; page._t = false; page.set({ o: 0, r: 0 }); m.draw() }) } }
  /* a finger: the lowest point is under it, one to one, all the way: nothing holds it at the keys */
  const grab = (el) => el.addEventListener('pointerdown', (ev) => { if (ev.button) return; ev.stopPropagation(); const box = p.s.getBoundingClientRect(), k = box.width / 360, x = (q) => (q.clientX - box.left) / k, y = (q) => (q.clientY - box.top) / k, y0 = y(ev), t0 = m.b.tip, from = stage, up = from === 2, fresh = !from && t0 < 1; let on = false, v = 0, py = y0, tm = performance.now(); try { el.setPointerCapture(ev.pointerId) } catch {}
    const mv = (q) => { const dy = y(q) - y0, now = performance.now(); if (!on && Math.abs(dy) < 4) return; if (!on) { on = true; if (fresh) poured = !!word; if (up) { leaves = true; run++; words.hush() } } v = v * .5 + (y(q) - py) / Math.max(.004, (now - tm) / 1000) * .5; py = y(q); tm = now; const t = up ? y(q) + (ALL - y0) * (1 - smooth16(0, 260, -dy)) : fresh ? dy + (y0 + 22) * smooth16(0, 64, dy) : t0 + dy; m.hold(Math.min(t, ALL), x(q) - 180) }
    const fin = () => { for (const [n, f] of [['pointermove', mv], ['pointerup', fin], ['pointercancel', fin]]) el.removeEventListener(n, f); if (performance.now() - tm > 90) v = 0; const t = m.b.tip; if (!on) return el === g && !stage ? (word ? ((poured = true), to(2)) : to(1)) : el === hang ? to(2) : 0; if (up) return to(t < 640 || v < -480 ? 0 : 2, v); if (poured) return to(t > 60 && v > -160 ? 2 : 0, v); to(t > FIRST + 70 && v > -480 || (from === 1 && v > 480) ? 2 : fresh ? (v > 480 || (v > -480 && t > FIRST * .36) ? 1 : 0) : v > -480 && t > FIRST * .78 ? 1 : 0, v) }
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', fin); el.addEventListener('pointercancel', fin) })
  const hang = document.createElement('div'); hang.className = 'zpend on'; hang.style.cssText = 'left:42px;top:42px;width:80px;height:80px'; R.append(hang); grab(g); grab(hang); grab(foot); p.pend = hang; p.foot = foot
  /* the search: Home's own. The field stays where it is, the black goes up round it */
  const S = search18(p), findKey = $('[data-find]'); press12(findKey, { tap: () => { stage = 0; m.away(-900); S.open(() => { leaves = poured = false; m.draw() }) } })
  ring.mode(quiet); large.mode('listen'); if (word) ring.voice = VOICE12.you; page.set({ o: 0, r: 0 }); homeOpens12(p); p.dev.go12 = { p, m, to, FIRST, ALL, get stage() { return stage } }; p.dev.homeward = () => (S.on ? S.close() : stage === 2 && to(0))
  if (begin === 1) { stage = 1; m.set(FIRST) } else m.draw()
  const o = { p, $, st, to, m, g, hang, foot, FIRST, ALL, S, findKey }
  play12(root, p.dev, (w, h) => (play || (begin ? plays18.keys : plays18.all))(w, h, o), { reset: () => { S.close(true); if (stage !== begin) to(begin) }, rest: () => stage === begin && !S.on }) }

/* ------------------------------------------------------------------ the search */
const search18 = (p) => { const e = document.createElement('div'); e.className = 'hs18'; e.innerHTML = `<div class="q">Search or ask</div><div class="lb">Suggested</div><div class="rs"></div><div class="kb"></div>`; p.s.append(e); const q = e.querySelector('.q'), lb = e.querySelector('.lb'), rs = e.querySelector('.rs'), kb = e.querySelector('.kb'); const sign = (a) => tileSign18(a)
  let typed = '', on = false; const m = live12({ o: 0, k: 0 }, ({ o, k }) => { e.style.opacity = clamp(o * 2, 0, 1).toFixed(3); const q2 = clamp(o * 2 - 1, 0, 1).toFixed(3); for (const x of e.children) if (x !== kb) x.style.opacity = q2; e.style.visibility = o < .01 ? 'hidden' : ''; kb.style.transform = `translateY(${(320 * (1 - k)).toFixed(1)}px)` })
  const list = () => { const all = [...HOME12.map((a) => a[0]), 'Tide Table', 'Timer'], hit = typed ? all.filter((n) => n.toLowerCase().startsWith(typed.toLowerCase())) : all.slice(0, 4); q.textContent = typed || 'Search or ask'; q.classList.toggle('t', !!typed); lb.textContent = typed ? (hit.length ? 'Applications' : 'No application is called that') : 'Suggested'; rs.innerHTML = hit.slice(0, 4).map((n) => `<div class="rw"><i class="ic">${sign(n)}</i><span>${n}</span></div>`).join('') + (typed ? `<div class="ak">${ring16('idle')(28)}Ask Violet: ${typed}</div>` : ''); rings16(rs); marks7(rs) }
  kb.innerHTML = typeof kb9 === 'function' ? `<div class="kw11">${kb9().replace('search', 'done')}</div>` : ''; m.draw(); list()
  return { get on() { return on }, el: e, type: (s) => { typed = s; list() }, open: (done) => { on = true; typed = ''; list(); e.classList.add('on'); m.to({ o: 1 }, [.24, 1]); setTimeout(() => m.to({ k: 1 }, [.36, 1]), 60); done?.() }, close: (now) => { on = false; e.classList.remove('on'); if (now) m.set({ o: 0, k: 0 }); else { m.to({ k: 0 }, [.28, 1]); m.to({ o: 0 }, [.26, 1]) } } } }
const tileSign18 = (n) => { const a = [...HOME12, ['Tide Table', 'weather'], ['Timer', 'clock']].find((x) => x[0] === n); return a ? M7(a[1], 32) : '' }

/* ------------------------------------------------------------------ what a hand does */
const plays18 = {
  /** from the keys: a line, a key, and her key pulled down to her page; up again */
  keys: async (w, h, { hang, foot, $, FIRST }) => { await w(.5); const s = $('[data-sun]'), [x, y] = h.mid(s); await h.drag(s, [[x + 50, y], [x - 30, y]], .8, { from: [x + 20, y] }); await w(.7); await h.tap($('[data-sw="night"]')); await w(.9); await h.tap($('[data-sw="night"]')); await w(.8); await h.drag(hang, [[186, FIRST + 80], [198, FIRST + 230], [194, FIRST + 330]], .8, { from: [180, FIRST - 36] }); await w(5.6); await h.drag(foot, [[182, 690], [184, 420]], .5, { from: [180, 786] }); await w(2) },
  /** down to the keys in one go, a line, a key; on to her, and back up */
  all: async (w, h, { g, hang, foot, $, FIRST }) => { await h.drag(g, [[192, 90], [198, 200], [190, FIRST - 20]], .7, { from: [184, 16] }); await w(1.3); const s = $('[data-sun]'), [x, y] = h.mid(s); await h.drag(s, [[x + 50, y], [x - 30, y]], .8, { from: [x + 20, y] }); await w(.7); await h.tap($('[data-sw="night"]')); await w(.9); await h.tap($('[data-sw="night"]')); await w(.8); await h.drag(hang, [[186, FIRST + 80], [198, FIRST + 230], [194, FIRST + 330]], .8, { from: [180, FIRST - 36] }); await w(5.6); await h.drag(foot, [[182, 690], [184, 420]], .5, { from: [180, 786] }); await w(2) },
  /** the same way by a slow hand: everything is there as it comes */
  slow: async (w, h, { g, FIRST }) => { await h.drag(g, [[186, 80], [190, 150], [188, 230], [184, FIRST]], 2.6, { from: [182, 16] }); await w(2.2); await h.drag(g, [[186, 150], [184, 60]], .5, { from: [180, 200] }); await w(1.6) },
  /** let go early: it goes on by itself, in the same movement */
  thrown: async (w, h, { g, FIRST }) => { await h.drag(g, [[186, 70], [190, 170]], .16, { from: [182, 16] }); await w(2.4); await h.drag(g, [[186, 130], [184, 50]], .16, { from: [180, 200] }); await w(1.8) },
  /** all the way to her without a stop */
  hers: async (w, h, { g, foot }) => { await h.drag(g, [[190, 90], [200, 240], [204, 400], [198, 600]], 1, { from: [182, 16] }); await w(5.4); await h.drag(foot, [[182, 690], [190, 520], [186, 380]], .6, { from: [180, 786] }); await w(2) },
  search: async (w, h, { findKey, S }) => { await w(.9); await h.tap(findKey); await w(1.5); for (const t of ['t', 'ti', 'tim']) { S.type(t); await w(.32) } await w(2.4); S.close(); await w(1) },
  word: plays16.word,
}

// Version 20: the control center and the top edge, as they were picked. The control center lies still and only the edge moves over it; the card is the same with room on every side; beside the camera a
// word stands left and its sign right; what charges is a bolt and a figure; what one tries on has two keys; and Violet comes to the thumb.
'use strict'

/* ================================================================== HOW THE BLACK MOVES */
const CALM20 = { FORMS: .2, SETTLES: .3, LETS: .22, HALF: 3.2, KEYS: 10, UP: 11.5, HERS: 9, PAST: 26 } // (s) the tongue forms, settles in a hand that holds still, and once it is let go; how quick it goes by itself (1 / s): six of these and it is there: 0.6, 0.5 and 0.67 s
/* the hill: 454, with a shorter tongue that hardly leans. the card: 8 from the glass on three sides */
const HILL20 = { ...EDGE18, pulled: [92, 188], skew: 1.2, tilt: 60 }
const CARD20 = { ...TOP17, calm: [0, 120], pulled: [26, 170], bows: 0, tilt: 0, round: [44, 44], out: true, card: true }
/** The body and its way: version 17's, slower and softer. draw(b): b = { tip, off, pull, more, on } */
const body20 = (E, draw) => { const P = CALM20, b = { tip: 0, off: 0, pull: 0, more: 0, on: false }; let raf = 0, last = 0, way = null, held = false, was = 0, off = 0, ov = 0, ends = []
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1); last = now; if (way) { b.tip = way.step(b.tip, dt); if (way.over(b.tip)) { b.tip = way.to; way = null } }
    const n = Math.ceil(dt / .004), h = dt / n; for (let i = 0; i < n; i++) { ov += (240 * (off - b.off) - 31 * ov) * h; b.off += ov * h }
    const g = behind16((b.tip - was) / dt); was = b.tip; b.more += (g - b.more) * (1 - Math.exp(-dt / (g > b.more ? P.FORMS : held ? P.SETTLES : P.LETS))); if (!g && b.more < .02) b.more = 0; const q = (b.more / P.HALF) ** 2; b.pull = q / (1 + q)
    if (!held && way && way.to > E.depth && whole17(E, b)) { b.tip = was = ALL17(E); b.more = b.pull = 0; way = null } if (!held && way && way.to < 0 && b.tip <= .3) { Object.assign(b, { tip: 0, off: 0, pull: 0, more: 0, on: false }); ov = 0; way = null }
    draw(b); if (way || held || b.more || Math.abs(off - b.off) > .02 || Math.abs(ov) > .5) wake(); else { const e = ends; ends = []; e.forEach((f) => f()) } }
  const wake = () => { if (!raf) raf = requestAnimationFrame(frame) }, start = () => { if (!raf) { last = performance.now(); wake() } }
  const o = { b, get held() { return held }, hold(tip, aside = 0) { held = true; way = null; b.on = true; b.tip = Math.max(0, tip); off = lean16(E, aside); start() },
    go(to, quick, speed = 0) { const v = way && !held ? way.speed : speed, a = way && !held ? way.push : 0; held = false; b.on = true; off = 0; if (still) { b.tip = clamp(to, 0, ALL17(E)); b.on = to > 0; b.pull = 0; draw(b); return o } way = glide16(b.tip, to, v, quick, a); start(); return o },
    all: (v = 0) => o.go(ALL17(E) + 40, P.HERS, v), away: (v = 0) => o.go(-P.PAST, P.UP, v), set(tip) { held = false; way = null; was = b.tip = tip; Object.assign(b, { off: 0, pull: 0, more: 0, on: tip > 0 }); off = ov = 0; draw(b); return o }, rest: (f) => (way || held ? ends.push(f) : f()), draw: () => draw(b) }
  return o }

/** The card at this moment. It grows out of the drop round the camera as one liquid with the edge, lets go of that at its two ends first and round the camera last, and stands free, 8 from the glass; pulled
 *  on past the keys it becomes all of the glass, its sides, its head and its corners together. hw: half its width, top: its head, R: its corners, k: how softly it hangs on the edge, bow: its head is higher in the middle */
const cardAt20 = (E, b) => { const t = b.tip, e = smooth16(18, 168, t), f = smooth16(E.FIRST, E.FIRST + 300, t); return { hw: mix(mix(drop18.w, 172, e), 194, f), top: mix(mix(-22, 8, smooth16(70, 196, t)), -14, f), R: mix(mix(drop18.r, 44, smooth16(14, 84, t)), 30, f), k: mix(24, 9, smooth16(96, 210, t)), bow: 16 * smooth16(40, 120, t) * (1 - smooth16(130, 226, t)) } }
const cardPath20 = (E, b) => { const t = Math.max(b.tip, 0), { hw, top, R, k, bow } = cardAt20(E, b), low = Math.max(36, t), long = E.card ? mix(E.calm[0], E.pulled[0], own17(E, b)) * smooth16(60, 170, t) : 0, c = 180 + .4 * b.off, r0 = Math.min(R, hw, (low - top) / 2 + 8), n = mix(2, 2.64, smooth16(20, 90, hw)), col = (x) => { const u = clamp((x - c) / hw, -1, 1), a = top + bow * u * u, z = low - long * (1 - hill17(u * .96, E.belly)); return [(a + z) / 2, (z - a) / 2] }
  return trace19((x, y) => { const [cy, hh] = col(x), r = Math.min(r0, hh), qx = Math.abs(x - c) - hw + r, qy = Math.abs(y - cy) - hh + r, d = qx <= 0 || qy <= 0 ? Math.max(qx, qy) - r : (qx ** n + qy ** n) ** (1 / n) - r; return smin19(y + .5, d, k) }, [-14, -14, 374, Math.min(low, 808) + 6]) }

/* ================================================================== HER PAGE, as it comes out of the black: the large ring where it stands, what is said 60 under it, the bar at the foot */
const her20 = (p, c, { onend } = {}) => { const e = document.createElement('div'); e.style.cssText = 'inset:0'; e.innerHTML = '<div data-big style="position:absolute;left:98px;top:188px;width:164px;height:164px;pointer-events:none"></div><div data-b style="position:absolute;inset:0"><div data-say style="position:absolute;left:28px;top:384px;width:304px"></div><div data-talk style="position:absolute;left:24px;top:682px"></div></div>'; c.append(e)
  const G = e.children[0], P = e.children[1], big = ringIn16(G), words = words13(P.children[0], { w: 304, kind: 'said', align: 'mid' }); let run = 0; const say = (k, v) => { big.mode(k); big.voice = v || null; bar.set(k) }, bar = bar13(p, P.children[1], { w: 312, onmute: (q) => { big.voice = q ? null : VOICE12.you }, onstop: () => { run++; words.hush(); say('listen', VOICE12.you) }, onend: () => onend?.() })
  const m = live12({ o: 0, r: 0 }, ({ o, r }) => { P.style.opacity = o.toFixed(3); P.style.visibility = o < .01 ? 'hidden' : ''; G.style.opacity = r.toFixed(3); G.style.visibility = r < .01 ? 'hidden' : ''; G.style.transform = `scale(${(.94 + .06 * r).toFixed(4)})`; G.style.filter = r > .99 ? '' : `blur(${(7 * (1 - r)).toFixed(1)}px)` }); m.draw()
  const talk = async () => { const me = ++run, ok = () => me === run; words.clear(); say('listen', VOICE12.you); await sleep12(900); if (!ok()) return; await words.say('Is my tide table ready?', { every: 'voice', heard: true }); if (!ok()) return; await sleep12(400); if (!ok()) return; say('think'); await sleep12(1100); if (!ok()) return; await words.leave(); if (!ok()) return; say('speak', VOICE12.her); await words.say('Two more minutes. It draws the curve of the day now.', { every: 'voice' }); if (ok()) say('listen', VOICE12.you) }
  return { el: e, m, talk, hush() { run++; words.hush() }, clear() { run++; words.clear() }, come: () => m.to({ o: 1, r: 1 }, [.5, 1]), go: (k = [.2, 1]) => m.to({ o: 0, r: 0 }, k), set: (v) => m.set({ o: v, r: v }) } }

/* ================================================================== 552, 553: THE CONTROL CENTER */
/** Everything in it lies where it stands and never moves: the edge goes over it, and what it leaves comes out of the dark over 44 points. Her small ring lies there too; pulled on, it goes with the hand */
const control20 = ({ form = HILL20, begin = 0, play } = {}) => (root) => { const C = CC18, IN = stands18('line'), E = { ...form }, FIRST = (E.FIRST = E.card ? IN.ends + 24 + 2 * .33 * C.RING + 24 : first18(form, IN.ends)), ALL = ALL17(E), UNDER = E.card ? 24 : C.UNDER, SEAT = FIRST - UNDER - .33 * C.RING, p = phone12(root, home12(), { dark: false, edge: false }), host = p.dev.querySelector('.edge'), st = state12(p)
  host.innerHTML = '<svg viewBox="0 0 360 800" aria-hidden="true" style="position:absolute;inset:0;width:360px;height:800px;overflow:visible"><path fill="#000"/></svg><div class="zg" tabindex="-1"></div><div class="zi zd"><div class="c"></div></div>'; const path = host.querySelector('path'), g = host.querySelector('.zg'), zi = host.querySelector('.zi'), c = zi.firstElementChild
  c.innerHTML = `<div data-a style="inset:0">${IN.html}</div><div data-r style="left:98px;top:0;width:164px;height:164px"></div><svg data-rim viewBox="0 0 360 800" aria-hidden="true" style="left:0;top:0;width:360px;height:800px;overflow:visible;pointer-events:none"><path fill="none" stroke="#000"/></svg><div data-her style="inset:0;pointer-events:none"></div><div class="zg" data-foot style="left:0;width:360px;top:752px;height:48px"></div>`
  const $ = (q) => c.querySelector(q), A = $('[data-a]'), R = $('[data-r]'), foot = $('[data-foot]'), rim = $('[data-rim] path'), band = [...p.s.querySelectorAll(':scope > .band > span')], dim = dims12(p, st), veil = document.createElement('i'); veil.className = 'zdim'; p.s.append(veil)
  switches12(c, p, st, () => $('.zrow5')); line18($('[data-sun]'), { icon: 'sun', w: IN.w, get: () => st.sun, set: dim }); line18($('[data-sound]'), { icon: 'sound', steps: 15, w: IN.w, get: () => st.sound, set: (v) => (st.sound = v) })
  const ring = ringIn16(R), her = her20(p, $('[data-her]'), { onend: () => to(0) }); ring.size = C.RING; let stage = 0, leaves = false, seen = false
  const m = body20(E, (b) => { const t = b.tip, d = E.card ? cardPath20(E, b.on ? b : { ...b, tip: 0 }) : topPath17(E, b.on ? b : { ...b, tip: 0 }, drop18), deep = (x) => (!b.on ? 0 : E.card ? (Math.abs(x - 180) < cardAt20(E, b).hw ? t : 0) : at17(E, b, x)); path.setAttribute('d', d); zi.style.clipPath = `path('${d}')`
    const way = clamp((t - FIRST) / (ALL - FIRST), 0, 1), goes = 1 - smooth16(.02, .3, way), near = smooth16(FIRST * .62, FIRST, t); A.style.opacity = goes.toFixed(3); A.style.visibility = !b.on || goes < .01 ? 'hidden' : ''; A.inert = goes < .5
    /* what it has just left lies in the dark still: a soft band along the edge, narrow once it has come to rest */
    rim.setAttribute('d', b.on ? d : 'M0 0'); rim.style.strokeWidth = mix(76, 14, near); rim.style.filter = `blur(${mix(13, 4, near).toFixed(1)}px)`; rim.style.opacity = (1 - smooth16(.3, .5, way)).toFixed(3)
    const y = SEAT + Math.max(0, t - FIRST), x = 180 + b.off * smooth16(FIRST, FIRST + 60, t), k = b.on ? 1 - smooth16(FIRST + 30, FIRST + 190, t) : 0; R.style.transform = `translate(${(x - 180).toFixed(2)}px, ${(y - 82).toFixed(2)}px)`; R.style.opacity = k.toFixed(3); R.style.visibility = k < .01 ? 'hidden' : ''
    const all = !leaves && t > ALL - 190 && stage === 2; if (all !== seen) { seen = all; all ? her.come() : her.go() }
    veil.style.opacity = (.36 * smooth16(30, FIRST, t)).toFixed(3); band.forEach((e, i) => (e.style.opacity = (1 - smooth16(0, 15, deep(i ? 286 : 74))).toFixed(3))); Object.assign(g.style, { left: (t > 20 ? 0 : 142) + 'px', width: (t > 20 ? 360 : 76) + 'px', top: 0, height: Math.max(t > 20 ? deep(60) : 0, 42) + 'px' }); foot.style.visibility = stage === 2 ? '' : 'hidden' })
  const to = (n, v = 0) => { const was = stage; stage = n; if (n === 2) { leaves = false; m.all(v); if (was !== 2) her.talk() } else { her.hush(); leaves = was === 2; if (n) m.go(FIRST, CALM20.KEYS, clamp(v, -900, 900)); else m.away(clamp(v, -1500, 1500)) } m.draw() }
  /* a finger: the lowest point is under it, one to one, all the way: nothing holds it at the keys */
  const grab = (el) => finger19(p, el, { slop: 4, down: (q) => { const from = stage, t0 = m.b.tip; el._g = { from, t0, y0: q[1], fresh: !from && t0 < 1 } }, move: (q, d) => { const { t0, y0, fresh } = el._g, dy = d[1]; m.hold(clamp(fresh ? dy + (y0 + 22) * smooth16(0, 80, dy) : t0 + dy, 0, ALL), q[0] - 180); if (el._g.from === 2) { leaves = true; her.go() } }, up: (q, { tap, v: [, v] }) => { const { from, fresh } = el._g, t = m.b.tip; if (tap) return el === g && !stage ? to(1) : el === hang ? to(2) : 0; if (from === 2) return to(t < 640 || v < -480 ? 0 : 2, v); to(t > FIRST + 70 && v > -480 || (from === 1 && v > 480) ? 2 : fresh ? (v > 480 || (v > -480 && t > FIRST * .36) ? 1 : 0) : v > -480 && t > FIRST * .78 ? 1 : 0, v) } })
  const hang = document.createElement('div'); hang.className = 'zpend on'; hang.style.cssText = 'left:42px;top:42px;width:80px;height:80px'; R.append(hang); grab(g); grab(hang); grab(foot)
  const S = search18(p), findKey = $('[data-find]'); press12(findKey, { tap: () => { stage = 0; m.away(-600); S.open(() => m.draw()) } }); ring.mode('idle'); homeOpens12(p)
  p.dev.go12 = { p, m, to, FIRST, ALL, her, get stage() { return stage } }; p.dev.homeward = () => (S.on ? S.close() : stage && to(0)); if (begin) { stage = begin; m.set(begin === 2 ? ALL : FIRST) } else m.draw(); if (still) { stage = 1; m.set(FIRST) }
  const o = { p, $, st, to, m, g, hang, foot, FIRST, ALL, S, findKey, SEAT }
  play19(root, p.dev, (w, h) => play(w, h, o), { reset: () => { S.close(true); if (stage !== begin) to(begin) }, rest: () => stage === begin && !S.on }) }
const plays20 = {
  /** a calm hand down; a line; up; then a quick one: it is as calm by itself; and all the way to her */
  hill: async (w, h, { g, hang, foot, $, FIRST, SEAT, to }) => { await h.drag(g, [[184, 70], [188, 160], [186, FIRST - 6]], 1.5, { from: [182, 14] }); await w(1.5); const s = $('[data-sun]'), [x, y] = h.mid(s); await h.drag(s, [[x + 50, y], [x - 24, y]], 1, { from: [x + 10, y] }); await w(1); await h.drag(g, [[184, 120], [182, 40]], .7, { from: [180, 210] }); await w(1.5); await h.drag(g, [[186, 60], [188, 130]], .16, { from: [182, 14] }); await w(2.2); await h.drag(hang, [[184, FIRST + 60], [190, FIRST + 190], [188, FIRST + 270]], 1.1, { from: [180, SEAT] }); await w(5.4); await h.drag(foot, [[182, 690], [184, 420]], .6, { from: [180, 786] }); await w(1.8) },
  /** the card: down, and pulled on it is all of the glass */
  card: async (w, h, { g, hang, foot, FIRST, SEAT }) => { await h.drag(g, [[184, 70], [188, 160], [186, FIRST - 6]], 1.4, { from: [182, 14] }); await w(1.8); await h.drag(hang, [[184, FIRST + 60], [190, FIRST + 200], [186, FIRST + 330]], 1.7, { from: [180, SEAT] }); await w(5.6); await h.drag(foot, [[182, 690], [184, 420]], .6, { from: [180, 786] }); await w(1.8); await h.drag(g, [[186, 60], [188, 130]], .16, { from: [182, 14] }); await w(2); await h.drag(g, [[184, 120], [182, 40]], .6, { from: [180, 210] }); await w(1.6) },
}

/* ================================================================== BESIDE THE CAMERA: a word left, its sign right. As wide on both sides, and only as wide as it needs to be */
const BEAD20 = { CAM: 14.2, GAP: 18, END: 20, H: 43.7, R: 21.8, RING: 28, GO: [.46, 1], BACK: [.42, 1], STAYS: 3 }
const copy20 = (s = 19) => `<svg class="zsv" width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" aria-hidden="true"><rect x="8.600" y="8.600" width="11.600" height="11.600" rx="3.400"/><path d="M15.400 5.200A3 3 0 0 0 12.800 3.800H7.200A3.400 3.400 0 0 0 3.800 7.200v5.600a3 3 0 0 0 1.400 2.600"/></svg>`
/** b.say({ word, sign, w: how wide the sign is, ring: what she does }), b.hush(). opens: touched it flows open over all of the glass, and her page comes out of it. b.more(m): what grows out of it, as shapes (try) */
const bead20 = (p, { opens, tap } = {}) => { const B = BEAD20, K = WORDS12.SIZES.text, host = p.dev.querySelector('.edge'), E = { ...HILL20 }, mid = B.H / 2
  host.innerHTML = '<svg viewBox="0 0 360 800" aria-hidden="true" style="position:absolute;inset:0;width:360px;height:800px;overflow:visible"><path fill="#000"/></svg><div class="zi zd"><div class="c"><div data-l style="inset:0"></div><div data-e style="inset:0"></div><div data-r style="left:0;top:0;width:164px;height:164px"></div><div data-her style="inset:0;pointer-events:none"></div><div class="zg" data-foot style="left:0;width:360px;top:752px;height:48px;visibility:hidden"></div></div></div><div class="zg" tabindex="-1"></div>'
  const path = host.querySelector('path'), zi = host.querySelector('.zi'), c = zi.firstElementChild, $ = (q) => c.querySelector(q), L = $('[data-l]'), Rr = $('[data-e]'), R = $('[data-r]'), g = host.lastElementChild, ring = ringIn16(R), band = [...p.s.querySelectorAll(':scope > .band > span')], her = opens ? her20(p, $('[data-her]'), { onend: () => shut() }) : null, foot = $('[data-foot]'); ring.size = B.RING; let on = null, lw = 0, seen = false, open = false
  const draw = () => { const { w, h, o, r } = m, s = { x: 180, w, h, r: mix(mix(14.2, B.R, o), 38, smooth16(50, 116, h)), k: mix(22, 27, o) }, t = b.b.on ? b.b.tip : 0, d = topPath17(E, b.b.on ? b.b : { ...b.b, tip: 0 }, s); path.setAttribute('d', d); zi.style.clipPath = `path('${d}')`; const v = clamp(o * 1.5 - .5, 0, 1) * (1 - smooth16(6, 44, t))
    L.style.opacity = Rr.style.opacity = v.toFixed(3); R.style.opacity = (v * r).toFixed(3); R.style.visibility = v * r < .01 ? 'hidden' : ''; const x1 = 180 + m.w0 - B.END; R.style.transform = `translate(${(x1 - B.RING * .33 - 2 - 82).toFixed(2)}px, ${(mid - 82).toFixed(2)}px)`; for (const e of L.children) e.style.left = (180 - m.w0 + B.END).toFixed(2) + 'px'; for (const e of Rr.children) e.style.left = (x1 - e._w).toFixed(2) + 'px'
    band.forEach((e, i) => (e.style.opacity = (1 - Math.max(smooth16(i ? 74 : 78, i ? 92 : 100, w), smooth16(0, 15, t))).toFixed(3))); Object.assign(g.style, { left: 180 - w + 'px', width: 2 * w + 'px', top: 0, height: h + 'px', display: open ? 'none' : '' }); foot.style.visibility = open ? '' : 'hidden'; const all = open && t > ALL17(E) - 190; if (her && all !== seen) { seen = all; all ? her.come() : her.go() } o_.after?.() }
  const m = live12({ w: B.CAM, w0: B.CAM, h: 36, o: 0, r: 0 }, () => draw()), b = body20(E, () => draw())
  const put = (host, html, w, style = '', q20 = false) => { for (const e of [...host.children]) { if (e._goes) continue; e._goes = 1; still ? e.remove() : e.animate([{ opacity: 1, filter: 'blur(0px)' }, { opacity: 0, filter: 'blur(4px)' }], { duration: 170, fill: 'both' }).finished.then(() => e.remove(), () => {}) } if (!html) return; const e = document.createElement('span'); e.className = q20 ? 'wd16' : 'wd20'; e.innerHTML = html; e._w = w; e.style.cssText = style; host.append(e); if (!still) e.animate([{ opacity: 0, filter: 'blur(5px)' }, { opacity: 1, filter: 'blur(0px)' }], { duration: 280, delay: 100, fill: 'both' }) }
  const o_ = { p, m, b, c, her, g, get on() { return on }, say(q) { const same = on && on.word === q.word; on = q; const ww = q.word ? Math.ceil(q.wide || wide12(q.word, K)) : 0, sw = q.ring ? B.RING * .66 + 4 : q.w || 0; if (!same) put(L, q.html || q.word, ww, `top:${mid - 10}px`, !!q.ring); put(Rr, q.ring ? '' : q.sign, sw, `top:${mid - (q.h || 19) / 2}px;height:${q.h || 19}px;display:flex;align-items:center`); if (q.ring) { ring.mode(q.ring); ring.voice = q.ring === 'listen' ? VOICE12.you : q.ring === 'speak' ? VOICE12.her : null } const w = B.CAM + B.GAP + Math.max(ww, sw) + B.END; if (m.o < .02) m.set({ w0: w }); m.to({ w, w0: w, h: B.H, o: 1 }, B.GO); m.to({ r: q.ring ? 1 : 0 }, [.24, 1]) }, hush() { on = null; ring.voice = null; m.to({ w: B.CAM, h: 36, o: 0 }, B.BACK) } }
  const flows = () => { open = true; ring.voice = null; b.all(); her.talk() }, shut = (v = 0) => { if (!open) return; open = false; her.hush(); her.go(); b.away(v); b.rest(() => { her.clear(); draw() }) }; o_.flows = flows; o_.shut = shut
  finger19(p, g, { down: () => m.to({ h: (on ? B.H : 36) + 2 }, [.1, 1]), up: (q, { tap: t, v }) => { m.to({ h: on ? B.H : 36 }, [.3, 1]); if (on && (t || v[1] > 200)) opens ? flows() : tap?.() } }); if (opens) finger19(p, foot, { up: (q, { tap: t, v }) => !t && (v[1] < -200 || q[1] < 640) && shut(v[1]) })
  m.draw(); return o_ }

/** 554: her word left, her ring right; touched it flows open, and her large ring comes where it stands, with more room round it */
const word20 = (root) => { const p = phone12(root, home12(), { dark: false, edge: false }), b = bead20(p, { opens: true }); let run = 0; homeOpens12(p); const SAYS = [['Listening', 'listen', 2.6], ['Thinking', 'think', 2], ['Speaking', 'speak', 2.6]]
  const all = async () => { const me = ++run; for (const [word, ring, s] of SAYS) { b.say({ word, ring }); await sleep12(s * 1000); if (me !== run) return } }, end = () => { run++; b.shut(); b.hush() }; p.dev.homeward = () => b.shut(); p.dev.go12 = { p, b, all, end }; if (still) { b.say({ word: 'Listening', ring: 'listen' }); return }
  play19(root, p.dev, async (w, h) => { await w(.3); all(); await w(7.6); b.say({ word: 'Listening', ring: 'listen' }); run++; await w(1.6); await h.tap(b.g); await w(5.6); b.shut(-600); b.hush(); await w(1.4) }, { reset: end, rest: () => !b.on }) }

const timer20 = (left) => ({ html: sg12('timer', 20), word: ' timer', wide: 20, sign: `<span data-t class="zn">${clock12(left)}</span>`, w: Math.ceil(wide12(clock12(left), WORDS12.SIZES.text)), h: 20 })
/** 555: a timer runs; something is copied. The word left, its sign right, for three seconds; then the timer again */
const copied20 = (root) => { const p = phone12(root, home12(), { dark: false, edge: false }), b = bead20(p); let left = 161, run = 0; homeOpens12(p); loop7(p.$('.zhome'), (t, dt) => { left = left > 1 ? left - dt : 161; const x = b.c.querySelector('[data-t]'); if (x) x.textContent = clock12(left) })
  const timer = () => b.say(timer20(left)), copied = async () => { const me = ++run; b.say({ word: 'Copied', sign: copy20(19), w: 19 }); await sleep12(BEAD20.STAYS * 1000); if (me === run) timer() }, end = () => { run++; b.hush() }; p.dev.go12 = { p, b, timer, copied, end }; if (still) { b.say({ word: 'Copied', sign: copy20(19), w: 19 }); return }
  play19(root, p.dev, async (w) => { await w(.3); timer(); await w(2.6); copied(); await w(6); end(); await w(1.2) }, { reset: end, rest: () => !b.on }) }
/** 556: the cable goes in: a bolt and the figure, small, for a moment; nothing larger comes of it, also when it is touched */
const charge20 = (root) => { const p = phone12(root, home12(), { dark: false, edge: false }), b = bead20(p, { tap: () => b.hush() }); homeOpens12(p); const say = () => b.say({ html: sg12('bolt', 20), word: ' bolt', wide: 20, sign: '<span class="zn">62%</span>', w: Math.ceil(wide12('62%', WORDS12.SIZES.text)), h: 20 }), end = () => b.hush(); p.dev.go12 = { p, b, say, end }; if (still) { say(); return }
  play19(root, p.dev, async (w) => { await w(.6); say(); await w(3); end(); await w(1.6) }, { reset: end, rest: () => !b.on }) }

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

// Version 23, the top edge: the volume's keys held (790, 791), the slim control center pulled on to Violet (792), and Violet at the thumb with her larger ring (793).
// The numbers are the phone's own: apps/lib/violet/src/faceplate/slider.rs ("a key"), apps/open/topedge/src/cloth.rs ("Sheet"), thumb.rs.
'use strict'

/* ================================================================== SPRINGS */
/** One step of a spring, exact: v and s are where it is (from where it goes to) and its speed; k: [response s, damping] */
const spring23 = ([v, s], [r, z], dt) => { const w = 2 * Math.PI / r, a = w * z, e = Math.exp(-a * dt); if (z >= 1) { const c = s + w * v; return [(v + c * dt) * e, (c - w * (v + c * dt)) * e] } const b = w * Math.sqrt(1 - z * z), c = (s + a * v) / b, n = Math.sin(b * dt), k = Math.cos(b * dt); return [(v * k + c * n) * e, ((c * b - a * v) * k - (a * c + v * b) * n) * e] }
/** By how much a spring passes its place that sets off `way` before it at `speed` */
const passes23 = (way, speed, [r, z]) => { const w = 2 * Math.PI / r, a = w * z, b = w * Math.sqrt(Math.max(1 - z * z, 1e-6)), x = -way, y = (speed - a * way) / b, t = (speed ? (Math.atan2(speed, a * y + b * x) + 2 * Math.PI) % (2 * Math.PI) : Math.PI) / b; return Math.exp(-a * t) * (x * Math.cos(b * t) + y * Math.sin(b * t)) }
/** Something that draws only while it moves: step(dt) says whether it goes on */
const runs23 = (step) => { let raf = 0, last = 0; const f = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1); last = now; if (step(dt)) raf = requestAnimationFrame(f) }; return () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(f) } } }

/* ================================================================== THE LINE, AND ITS KEYS */
const KEY23 = { SETTLES: [.34, .72], STOPS: [.34, 1], CATCHES: [.9, 1], GIVES: [.38, .55], HELD: [.30, .80], HOLDS: .28, RUNS: .5, FASTER: .6, NEAR: .5, MOST: 10 }
/** w: how long it is, n: its step of 15. down(1 | -1), up(); step(dt) → it moves; end: where the white ends, gives: [left, right], thick 0 to 1, figure 0 to 100, silent */
const line23 = (w, n) => { const K = KEY23, gap = w / 15, L = { w, n, end: n * gap, gives: [0, 0], thick: 0, figure: 0, key: null }; let e = [0, 0], by = null, g = [[0, 0], [0, 0]], th = [0, 0], press = 0, came = true
  const lean = Math.min(.5 * gap, 5), runs = (t) => { if (t < K.HOLDS) { const u = t / K.HOLDS, p = K.RUNS * w * K.HOLDS / lean; return [lean * u ** p, p * lean / K.HOLDS * u ** (p - 1)] } t -= K.HOLDS; const f = Math.min(t, K.FASTER); return [lean + w * K.RUNS * (f + f * f / (2 * K.FASTER) + 2 * (t - f)), w * K.RUNS * (1 + f / K.FASTER)] }
  const pulled = (all, v) => { const at = clamp(all, 0, w); L.end = at; e = [at, at === all ? v : 0]; [[-all, -1], [all - w, 1]].forEach(([past, o], i) => { if (past > 0) { const k = K.MOST / (K.MOST + past); g[i] = [past * k, v * o * k * k]; L.gives[i] = g[i][0] } }) }
  Object.assign(L, {
    down(out) { if (L.key) return; const from = L.n, i = out > 0 ? 1 : 0, wall = out > 0 ? w : 0, stuck = from === (out > 0 ? 15 : 0); L.n = clamp(from + out, 0, 15); const to = stuck ? wall + out * 6 : L.n * gap, k = 1 - Math.min(g[i][0] / K.MOST, .95), at = stuck && g[i][0] > 0 ? [wall + out * g[i][0] / k, out * g[i][1] / k / k] : e, way = (to - (at === e ? L.end : at[0])) * out
      let v = Math.min(Math.max(way, 0) * 40, 400); while (passes23(way, v, K.SETTLES) > 4 && v > 1) v *= .96; L.key = { out, t: 0, first: L.n, to, off: [(at === e ? L.end : at[0]) - to, out * Math.max(v, at[1] * out)] }; by = null; came = false; press = .14 },
    up() { const k = L.key; if (!k) return; L.key = null; const to = L.n * gap, way = (to - L.end) * k.out, v = Math.max(e[1] * k.out, 0), held = k.t >= K.HOLDS; came = way <= 0; if (!way && !v) return; let s = held ? [.5, .55] : K.SETTLES; const most = held ? 8 : 4; while (held && passes23(way, v, s) < 2.6 && s[1] > .42) s = [s[0], s[1] - .01]; while (passes23(way, v, s) > most && s[1] < .78) s = [s[0], s[1] + .01]; while (passes23(way, v, s) > most && s[0] > .1) s = [s[0] * .96, s[1]]; by = { to, s }; e = [L.end, v * k.out] },
    step(dt) { const k = L.key; press = Math.max(0, press - dt); if (still) { L.end = L.n * gap; L.gives = [0, 0]; L.thick = 0; L.figure = L.n / .15; return false }
      if (k) { k.t += dt; const past = k.off[0] * k.out >= 0, on = k.off[1] * k.out > 0; if (!past) k.off = spring23(k.off, K.SETTLES, dt); else if (on) k.off = spring23(k.off, K.STOPS, dt); else if (k.t < K.HOLDS) k.off[1] = 0; else k.off = spring23(k.off, K.CATCHES, dt)
        const [ran, v] = runs(k.t); if (k.t >= K.HOLDS) L.n = clamp(k.first + k.out * (1 + Math.floor((ran - lean) / gap + K.NEAR)), 0, 15); pulled(k.to + k.out * ran + k.off[0], k.out * v + k.off[1]); const q = k.to + k.out * ran; L.figure = clamp(k.out > 0 ? Math.min(L.end, q, L.n * gap) : Math.max(L.end, q, L.n * gap), 0, w) / w * 100 }
      else { if (by) { const was = e[0] - by.to, [d, v] = spring23([was, e[1]], by.s, dt); came ||= was * d <= 0; if (Math.abs(d) < .02 && Math.abs(v) < .3 || came && (by.to === 0 || by.to >= w - .01) && by.to + d > 0 && by.to + d < w) { e = [by.to, 0]; by = null } else e = [by.to + d, v] } L.end = clamp(e[0], 0, w); L.figure = clamp(came ? L.n * gap : L.end, 0, w) / w * 100
        for (const i of [0, 1]) { if (g[i][0] || g[i][1]) { g[i] = spring23(g[i], K.GIVES, dt); if (Math.abs(g[i][0]) < .01 && Math.abs(g[i][1]) < .1) g[i] = [0, 0] } L.gives[i] = g[i][0] + Math.max(0, i ? e[0] - w : -e[0]) } }
      const to = k ? (k.t >= K.HOLDS ? 1 : .5) : press > 0 ? .5 : 0, [d, v] = spring23([th[0] - to, th[1]], K.HELD, dt); th = Math.abs(d) < .003 && Math.abs(v) < .03 ? [to, 0] : [to + d, v]; L.thick = clamp(th[0], 0, 1.1); return !!(k || by || press || th[0] !== to || g.some((q) => q[0] || q[1])) } })
  L.figure = n / .15; return L }

/* The speaker: silent, its waves close and it is crossed out. m: 0 to 1 */
const speaker23 = '<path d="M4.6 9.9v4.2h2.8l4 3.3V6.600l-4 3.300z" fill="currentColor" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path data-w/><path data-w/><path data-x d="M15.600 9.600l4.800 4.800"/><path data-x d="M20.400 9.600l-4.800 4.800"/></g>'
const silence23 = (el, m) => { const part = (a, b) => clamp((m - a) / (b - a), 0, 1), W = el.querySelectorAll('[data-w]'), X = el.querySelectorAll('[data-x]'), a = 45 * (1 - part(0, .4)) * Math.PI / 180; [4.7, 8.6].forEach((r, i) => { W[i].setAttribute('d', `M${(11.6 + r * Math.cos(a)).toFixed(2)} ${(12 - r * Math.sin(a)).toFixed(2)}A${r} ${r} 0 0 1 ${(11.6 + r * Math.cos(a)).toFixed(2)} ${(12 + r * Math.sin(a)).toFixed(2)}`); W[i].style.opacity = 1 - part(.2, .4) }); [part(.36, .7), part(.66, 1)].forEach((k, i) => { X[i].style.strokeDasharray = `${(6.8 * k).toFixed(2)} 20`; X[i].style.visibility = k > .01 ? '' : 'hidden' }) }
const grey23 = (a, b, k) => { const c = Math.round(mix(a, b, k)); return `rgb(${c} ${c} ${c})` }

/** Two keys at the phone's side, louder over quieter; held(out) as one goes down, let_() as it is let go of. They stand beside the phone, and the finger that shows them does too: `p` for loop22 is theirs. */
const sides23 = (p, held, let_) => { const out_ = document.createElement('div'); out_.className = 'sd23'; p.root.append(out_); const keys = [[1, 'Louder', 150], [-1, 'Quieter', 208]].map(([out, name, y]) => { const b = document.createElement('button'); b.className = 'sk23'; b.setAttribute('aria-label', name); b.style.top = y + 'px'; out_.append(b); let on = false
    const down = (e) => { if (e.button) return; e.stopPropagation(); try { b.setPointerCapture(e.pointerId) } catch {} on = true; b.classList.add('dn'); held(out) }, up = () => { if (!on) return; on = false; b.classList.remove('dn'); let_() }
    b.addEventListener('pointerdown', down); for (const t of ['pointerup', 'pointercancel', 'lostpointercapture']) b.addEventListener(t, up); b.addEventListener('keydown', (e) => { if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) { e.preventDefault(); down({ stopPropagation() {}, pointerId: 0 }) } }); b.addEventListener('keyup', up); return b })
  return { p: { s: p.s, dev: out_ }, keys, at: (i) => [366, 164 + 58 * i] } }

/* ================================================================== 790: IN ITS CARD, BESIDE THE CAMERA */
/** Held to its loudest, where it gives; let go of; and two single presses down */
const volume23 = (root) => { const p = phone23(root), inn = p.L.inn, X = 120, Y = 58, W = 114, L = line23(W, 6), S = document.createElement('div'); S.className = 'vc23'
  S.innerHTML = `<svg viewBox="0 0 360 120"><g data-s><g transform="translate(78 ${Y - 12})" color="#ececec">${speaker23}</g></g><path data-t fill="#232323"/><path data-f fill="#fff"/><text data-n y="${Y + 5}" text-anchor="end">40</text></svg>`; inn.append(S); p.L.clip = S
  const $ = (q) => S.querySelector(q), [sign, track, full, n] = ['[data-s]', '[data-t]', '[data-f]', '[data-n]'].map($), M = { w: [14.2, 0], h: [36, 0], r: [14.2, 0], k: [22, 0], here: [0, 0], mute: [0, 0] }; let open = false, stays = 0, dry = true
  /* a body with round ends, and what is full of it: its end is upright, a little round */
  const pill = (x0, x1, t, end) => { const r = t / 2, y = Y - r; if (end === undefined || end >= x1 - .02) return `M${x0 + r} ${y}H${x1 - r}A${r} ${r} 0 0 1 ${x1 - r} ${y + t}H${x0 + r}A${r} ${r} 0 0 1 ${x0 + r} ${y}Z`; const q = Math.min(3, .2 * t), d = end - x0; if (d <= .02) return ''; if (d < r) { const a = Math.sqrt(r * r - (r - d) ** 2); return `M${end} ${Y - a}A${r} ${r} 0 0 0 ${end} ${Y + a}Z` } return `M${x0 + r} ${y}H${Math.max(end - q, x0 + r)}Q${end} ${y} ${end} ${y + q}V${y + t - q}Q${end} ${y + t} ${Math.max(end - q, x0 + r)} ${y + t}H${x0 + r}A${r} ${r} 0 0 1 ${x0 + r} ${y}Z` }
  const draw = () => { const [l, r] = L.gives, a = .3 * (l + r), len = W + l + r, t = mix(12, 18, L.thick) * W / len, x0 = X - l, v = clamp(M.here[0], 0, 1), hw = M.w[0] + .8 * a, h = M.h[0] + a
    p.L.draw(hw < 14.3 && h < 36.1 ? [] : [Object.assign(edge19('top', () => 0, 120), { span: 120 }), { ...pill19(180, (h - 120) / 2, 2 * hw, h + 120, Math.min(M.r[0], hw), 2.64), k: M.k[0], far: M.k[0] }])
    track.setAttribute('d', pill(x0, x0 + len, t)); full.setAttribute('d', pill(x0, x0 + len, t, x0 + L.end * len / W + (L.end >= W - .01 ? 99 : 0))); n.textContent = Math.round(L.figure); n.setAttribute('x', (278 + .5 * r).toFixed(2)); n.setAttribute('fill', grey23(154, 236, clamp(L.thick, 0, 1))); sign.setAttribute('transform', `translate(${(-.5 * l).toFixed(2)} 0)`); silence23(sign, M.mute[0]); S.style.opacity = v.toFixed(3); S.style.filter = v > .985 ? '' : `blur(${(6 * (1 - v)).toFixed(2)}px)`; S.style.visibility = v < .01 ? 'hidden' : ''
    const away = smooth19(96, 116, hw); p.s.querySelectorAll('.b10').forEach((b) => (b.style.opacity = (1 - away).toFixed(3))) }
  const go = (m, to, k, dt, e = .02) => { const [d, v] = spring23([m[0] - to, m[1]], k, dt); if (Math.abs(d) < e && Math.abs(v) < 10 * e) { m[0] = to; m[1] = 0; return false } m[0] = to + d; m[1] = v; return true }
  const wake = runs23((dt) => { const line = L.step(dt); if (open && !L.key && (stays -= dt) <= 0) open = false; const o = open ? 1 : 0, Q = open ? [[.24, .94], [.28, .95], [.28, .9], [.34, 1], [.2, 1]] : [[.42, .92], [.42, .92], [.95, 1], [.42, .92], [.14, 1]]
    const m = [go(M.w, o ? 118 : 14.2, Q[0], dt), go(M.h, o ? 90 : 36, Q[1], dt), go(M.r, o ? 40.6 : 14.2, Q[2], dt), go(M.k, o ? 34 : 22, Q[3], dt), go(M.here, o, M.h[0] < 52 && open ? [9, 1] : Q[4], dt, .003), go(M.mute, L.n ? 0 : 1, [.3, 1], dt, .003)]; if (M.r[0] > M.w[0]) M.r[0] = M.w[0]; draw(); return line || open || m.some(Boolean) })
  const K = sides23(p, (out) => { open = true; stays = 1.2; L.down(out); wake() }, () => { L.up(); stays = 1.2; wake() })
  if (still) { open = true; Object.assign(M, { w: [118, 0], h: [90, 0], r: [40.6, 0], k: [34, 0], here: [1, 0] }) } draw()
  return loop22(root, async (t) => { await t.tap(K.p, ...K.at(0), 2.5); await t.wait(1.9); await t.tap(K.p, ...K.at(1), .11); await t.wait(.5); await t.tap(K.p, ...K.at(1), .11); await t.wait(1.9); await t.tap(K.p, ...K.at(1), .84); await t.wait(1.2) }, { first: .8, again: 1.4 }) }

/* ================================================================== 791: UPRIGHT, WHERE THE KEYS ARE */
/** Another thought: the line stands upright beside the key that is pressed. It grows out of the glass's side as liquid, and goes back into that. */
const side23 = (root) => { const p = phone23(root), inn = p.L.inn, W = 132, L = line23(W, 6), Y0 = 142, X = 333, S = document.createElement('div'); S.className = 'vc23 up'
  S.innerHTML = `<svg viewBox="0 0 360 400"><g data-s><g transform="translate(${X - 12} ${Y0 + W + 12})" color="#ececec">${speaker23}</g></g><path data-t fill="#232323"/><path data-f fill="#fff"/></svg>`; inn.append(S); p.L.clip = S
  const $ = (q) => S.querySelector(q), [sign, track, full] = ['[data-s]', '[data-t]', '[data-f]'].map($), M = { d: [0, 0], h: [70, 0], here: [0, 0], mute: [0, 0] }, MID = Y0 + (W + 36) / 2, H = W + 36 + 40, D = 54; let open = false, stays = 0
  const pill = (y0, y1, t, top) => { const r = t / 2, x = X - r; if (top === undefined || top <= y0 + .02) return `M${x} ${y0 + r}A${r} ${r} 0 0 1 ${x + t} ${y0 + r}V${y1 - r}A${r} ${r} 0 0 1 ${x} ${y1 - r}Z`; const q = Math.min(3, .2 * t), d = y1 - top; if (d <= .02) return ''; if (d < r) { const a = Math.sqrt(r * r - (r - d) ** 2); return `M${X - a} ${top}A${r} ${r} 0 0 0 ${X + a} ${top}Z` } const b = Math.min(top + q, y1 - r); return `M${x} ${b}Q${x} ${top} ${x + q} ${top}H${x + t - q}Q${x + t} ${top} ${x + t} ${b}V${y1 - r}A${r} ${r} 0 0 1 ${x} ${y1 - r}Z` }
  const draw = () => { const [l, r] = L.gives, a = .3 * (l + r), len = W + l + r, t = mix(12, 18, L.thick) * W / len, y1 = Y0 + W + l, y0 = y1 - len, v = clamp(M.here[0], 0, 1), d = M.d[0] + .6 * a, h = M.h[0] + 2 * .8 * a, mid = MID + .8 * a * (l > r ? 1 : -1)
    p.L.draw(d < .3 ? [] : [Object.assign(edge19('right', () => 0, 100), { span: 120 }), { ...pill19(360 + 30 - d / 2, mid, d + 60, h, Math.min(33, h / 2, d / 2 + 30), 2.64), k: Math.min(30, 1.6 * d), far: Math.min(30, 1.6 * d) }])
    track.setAttribute('d', pill(y0, y1, t)); full.setAttribute('d', pill(y0, y1, t, y1 - L.end * len / W - (L.end >= W - .01 ? 99 : 0))); sign.setAttribute('transform', `translate(0 ${(.5 * l).toFixed(2)})`); silence23(sign, M.mute[0]); S.style.opacity = v.toFixed(3); S.style.filter = v > .985 ? '' : `blur(${(6 * (1 - v)).toFixed(2)}px)`; S.style.visibility = v < .01 ? 'hidden' : '' }
  const go = (m, to, k, dt, e = .02) => { const [d, v] = spring23([m[0] - to, m[1]], k, dt); if (Math.abs(d) < e && Math.abs(v) < 10 * e) { m[0] = to; m[1] = 0; return false } m[0] = to + d; m[1] = v; return true }
  const wake = runs23((dt) => { const line = L.step(dt); if (open && !L.key && (stays -= dt) <= 0) open = false; const m = [go(M.d, open ? D : -6, open ? [.32, .92] : [.40, 1], dt), go(M.h, open ? H : 70, open ? [.34, .92] : [.46, 1], dt), go(M.here, open ? 1 : 0, open ? (M.h[0] < H - 50 ? [9, 1] : [.2, 1]) : [.14, 1], dt, .003), go(M.mute, L.n ? 0 : 1, [.3, 1], dt, .003)]; draw(); return line || open || m.some(Boolean) })
  const K = sides23(p, (out) => { open = true; stays = 1.2; L.down(out); wake() }, () => { L.up(); stays = 1.2; wake() })
  if (still) { open = true; Object.assign(M, { d: [D, 0], h: [H, 0], here: [1, 0] }) } draw()
  return loop22(root, async (t) => { await t.tap(K.p, ...K.at(0), 2.5); await t.wait(1.9); await t.tap(K.p, ...K.at(1), .11); await t.wait(.5); await t.tap(K.p, ...K.at(1), .11); await t.wait(1.9); await t.tap(K.p, ...K.at(1), .84); await t.wait(1.2) }, { first: .8, again: 1.4 }) }

/* ================================================================== 792: SLIM, PULLED ON TO VIOLET */
/* where everything stands in it (panel.rs): 266 wide, 47 from the glass; its first stop is the tip under the last row, with her ring between */
const SLIM23 = { ...TOP17, calm: [40, 118], pulled: [84, 142], bows: 0, tilt: 0, skew: .6, leans: [16, 90], half: 149, X: 47, W: 266, FIND: 46, KEYS: 110, LINES: 188, FIRST: 348.3, RING: 52, UNDER: 20, TURNS: 182, CORNER: 49.5, TONGUE: [20, 128] }
/** Its lower end at this moment: a drop that hangs from two sides at the keys, and pulled on the end of a page, with a low tongue under the hand (cloth.rs, "Sheet") */
const sheet23 = (b) => { const S = SLIM23, t = Math.max(b.tip, 0), page = smooth16(S.FIRST, S.FIRST + S.TURNS, t), comes = smooth16(14, 150, t), grows = smooth16(20, 150, t), pull = b.pull * (1 - smooth16(480, 870, t)) * smooth16(30, 130, t), own = 1 - page, half = Math.min(180, mix(mix(14.2, S.half, comes), 186, page))
  const q = { page, half, low: Math.max(36, t), k: mix(mix(22, 34, smooth16(40, 150, t)), 8, page), x: 180 + .3 * b.off * own, deep: mix(mix(14.2, 118, grows) + 44 * pull * own, S.CORNER, page), full: (1.2 * grows + .8 * pull) * own, bend: mix(mix(2, 3.4, smooth16(20, 60, t)), 2.64, page), turn: mix(2, 2.64, smooth16(0, .14, page)), flat: (1 - S.CORNER / 180) * smooth16(.1, 1, page), aside: .7 * b.off * own / half, tongue: S.TONGUE[0] * pull * smooth16(.2, 1, page), middle: 180 + b.off * smooth16(0, 60, t - S.FIRST) }
  q.at = (x) => { let s = (x - q.x) / half; if (Math.abs(s) >= 1) return q.low - q.tongue - q.deep; s -= q.aside * (1 - s * s); const v = clamp((Math.abs(s) - q.flat) / (1 - q.flat), 0, 1), w = v ** q.turn, u = Math.abs(x - q.middle) / S.TONGUE[1], h = u >= 1 ? 0 : Math.sin((1 - u * (1 - .3 * (1 - u * u))) * Math.PI / 2) ** 3; return q.low - q.tongue - q.deep * (1 - Math.max(0, 1 - w * (1 + q.full) / (1 + q.full * w)) ** (1 / q.bend)) + q.tongue * h }
  return q }
const sheetPath23 = (q) => { const n2 = (v) => v.toFixed(2), l = q.x - q.half, r = q.x + q.half, k = q.k * .92, N = 72, top = q.low - q.tongue - q.deep; let d = `M${n2(l - k)} -3L${n2(l - k)} 0C${n2(l - k * .32)} 0 ${n2(l)} ${n2(k * .32)} ${n2(l)} ${n2(Math.min(k, top))}V${n2(top)}`; for (let i = 1 - N; i < N; i++) { const x = q.x + q.half * Math.sin(i / N * Math.PI / 2); d += `L${n2(x)} ${n2(q.at(x))}` } return d + `L${n2(r)} ${n2(top)}V${n2(Math.min(k, top))}C${n2(r)} ${n2(k * .32)} ${n2(r + k * .32)} 0 ${n2(r + k)} 0V-3Z` }

/** It hangs there; her ring is pulled on, slowly, and back; and on to her page. From the foot it goes up again, and a finger pulls it down */
const slim23 = (root) => { const S = SLIM23, p = phone23(root, { edge: false }), L = p.L, inn = L.inn, st = state12(p), ALL = 890, C = document.createElement('div'), G = document.createElement('div'); let stage = 1, leaves = false, seen = false; L.el.classList.add('sl23')
  C.className = 'cc23 zd'; C.innerHTML = `<button class="fd23" style="left:${S.X}px;top:${S.FIND}px;width:${S.W}px">${sg12('search14', 20)}<span>Search</span></button><div class="zrow5" style="position:absolute;left:${S.X}px;width:${S.W}px;top:${S.KEYS}px">${[['wifi', 'Wi-Fi'], ['bluetooth', 'Bluetooth'], ['night', 'Night light'], ['dark', 'Dark']].map(([n, t]) => `<button class="zk" data-sw="${n}" aria-label="${t}" style="width:56px;height:56px"></button>`).join('')}</div><div data-sun style="position:absolute;left:${S.X}px;top:${S.LINES}px;width:${S.W}px"></div><div data-sound style="position:absolute;left:${S.X}px;top:${S.LINES + 40}px;width:${S.W}px"></div>`
  G.className = 'gr23'; L.el.append(G); inn.append(C); // (what is cut away with the black cannot be touched: the drop at the camera is taken beside it)
  const $ = (q) => C.querySelector(q); st.bluetooth = 1; switches12(C, p, st); line18($('[data-sun]'), { icon: 'sun', w: S.W, h: 40, get: () => st.sun, set: (v) => (st.sun = v) }); line18($('[data-sound]'), { icon: 'sound', steps: 15, w: S.W, h: 40, get: () => st.sound, set: (v) => (st.sound = v) })
  const R = document.createElement('button'); R.className = 'rg23'; R.setAttribute('aria-label', 'Violet'); inn.append(R); const ring = ringIn16(R, 80); ring.size = S.RING; ring.mode('idle'); const H = document.createElement('div'); H.className = 'hr20 zd'; inn.append(H); const her = her20(p, H, { onend: () => to(0) }), foot = document.createElement('div'); foot.className = 'ft23'; inn.append(foot)
  /* let go of, the page comes down straight: what the hand pulled out of its lower end sinks back */
  let m = null; m = body20(S, (b) => { if (stage === 2 && m && !m.held) { b.more *= .82; b.pull = (b.more / CALM20.HALF) ** 2 / (1 + (b.more / CALM20.HALF) ** 2) } const t = b.tip, q = sheet23(b.on ? b : { ...b, tip: 0 }), d = sheetPath23(q); L.path.setAttribute('d', d); inn.style.clipPath = `path('${d}')`; 
    const way = clamp((t - S.FIRST) / (870 - S.FIRST), 0, 1), v = b.on ? smooth16(.25 * S.FIRST, .85 * S.FIRST, t) * (1 - smooth16(.02, .3, way)) : 0; C.style.opacity = v.toFixed(3); C.style.filter = v > .992 ? '' : `blur(${(9 * (1 - v)).toFixed(1)}px)`; C.style.visibility = v < .01 ? 'hidden' : ''; C.inert = v < .6
    const far = Math.max(0, t - S.FIRST), y = S.FIRST - S.UNDER - 17.2 + far, there = b.on ? smooth16(-2, 14, t - y) * (1 - smooth16(30, 190, far)) : 0; R.style.transform = `translate(${(q.middle - 40).toFixed(2)}px, ${(y - 40).toFixed(2)}px)`; R.style.opacity = there.toFixed(3); R.style.visibility = there < .01 ? 'hidden' : ''
    const all = !leaves && stage === 2 && t > 700; if (all !== seen) { seen = all; all ? her.come() : her.go() } const o = b.on ? smooth16(20, S.FIRST, t) : 0; p.away(.62 * o); G.style.pointerEvents = stage ? 'none' : ''; foot.style.pointerEvents = stage === 2 ? '' : 'none'; p.s.querySelectorAll('.b10').forEach((e) => (e.style.opacity = (1 - smooth16(12, 60, t)).toFixed(3))) })
  const to = (n, v = 0) => { const was = stage; stage = n; if (n === 2) { leaves = false; m.go(ALL + 40, CALM20.HERS, v); if (was !== 2) her.talk() } else { her.hush(); her.go(); leaves = was === 2; if (n) m.go(S.FIRST, CALM20.KEYS, clamp(v, -900, 900)); else m.go(-CALM20.PAST, CALM20.UP, clamp(v, -1500, 1500)) } m.draw() }
  const pulls = (el) => finger19(p, el, { slop: 4, down: (q) => { el._g = { from: stage, t0: m.b.tip, y0: q[1], fresh: !stage && m.b.tip < 1 } }, move: (q, [, dy]) => { const { from, t0, y0, fresh } = el._g; if (from === 2) { leaves = true; her.go() } m.hold(clamp(fresh ? dy + (y0 + 22) * smooth16(0, 80, dy) : t0 + dy, 0, ALL), q[0] - 180) }, up: (q, { tap, v: [, v] }) => { const { from, fresh } = el._g, t = m.b.tip; if (tap) return el === R ? to(2) : 0; if (from === 2) return to(t < 640 || v < -480 ? 0 : 2, v); to(t > S.FIRST + 80 && v > -480 || from === 1 && v > 480 ? 2 : fresh ? (v > 480 || v > -480 && t > S.FIRST * .36 ? 1 : 0) : v > -480 && t > S.FIRST * .78 ? 1 : 0, v) } })
  pulls(R); pulls(G); pulls(foot); m.set(S.FIRST); if (still) return
  /* pulled on and pushed back again by one hand; then on to her; from the foot all of it goes up; and down again */
  const y = S.FIRST - S.UNDER - 17; return loop22(root, async (t) => { if (stage !== 1) { to(1); await t.wait(1.2) } await t.drag(p, [[182, y], [190, y + 100], [194, y + 210], [188, y + 90], [184, y + 6]], 3, .15); await t.wait(1.1); await t.drag(p, [[182, y], [188, y + 90], [190, y + 190]], 1.3, .1); await t.wait(4.6); await t.drag(p, [[180, 786], [182, 690], [184, 440]], .6); await t.wait(1.5); await t.drag(p, [[181, 14], [185, 110], [184, S.FIRST - 8]], 1.1); await t.wait(.6) }, { first: 1, again: 1 }) }

/* ================================================================== 793: AT THE THUMB */
signs22({ build23: '<rect x="4" y="4" width="6.800" height="6.800" rx="1.700"/><rect x="13.200" y="4" width="6.800" height="6.800" rx="1.700"/><rect x="4" y="13.200" width="6.800" height="6.800" rx="1.700"/><path d="M16.600 13.200v6.800M13.200 16.600H20"/>', pen23: '<path d="M4.700 19.300l1-4.400L16 4.600a2.300 2.300 0 0 1 3.300 3.300L9.100 18.300z"/><path d="M13.900 6.700l3.400 3.400"/>', keys23: '<rect x="2.600" y="5" width="18.800" height="14" rx="3"/><path d="M7 9.400h.01M10.330 9.400h.01M13.670 9.400h.01M17 9.400h.01M9 14.800h6"/>' })
/* where the four stand on their arc, the round of each, the body, her ring, and the drop she is at rest (thumb.rs) */
const THUMB23 = { FOUR: [['Talk', 'mic', 64.5, 681.5, 45, -.5, 1.4], ['Build', 'build23', 139.5, 652, 41.4, 0, -1], ['Mod', 'pen23', 220.5, 652, 41.4, 0, -1], ['Other', 'keys23', 295.5, 681.5, 45, .5, 1.4]], BODY: [180, 730, 156, 112], HER: [180, 746], RING: 48.5, DROP: [180, 762, 24], COMES: [.5, 1], GOES: [.4, 1], ALL: [.62, 1] }
/** Her ring is two thirds of the drop. The four get clear where they stand, once there is black round them, and never move */
const thumb23 = (root) => { const T = THUMB23, p = phone23(root), L = p.L, inn = L.inn, over = document.createElement('div'), H = document.createElement('div'); let mode = 'rest', means = -1; over.className = 'gr23 all'; H.className = 'hr20 zd'; inn.append(over)
  const heads = T.FOUR.map(([t, s, x, y]) => { const e = document.createElement('button'); e.className = 'hd23'; e.setAttribute('aria-label', t); e.style.left = x - 37 + 'px'; e.style.top = y - 32 + 'px'; e.innerHTML = sg12(s, 24) + `<span>${t}</span>`; inn.append(e); return e }), key = her19(p, T.RING); inn.append(H); const her = her20(p, H, { onend: () => home() })
  const m = live12({ u: 0, o: 0, f: 0, p: 0, h0: 0, h1: 0, h2: 0, h3: 0 }, (m) => { const u = clamp(m.u, 0, 1), f = clamp(m.f, 0, 1), [bx, by, bw, bh] = T.BODY, [, dy, r] = T.DROP, y = mix(mix(dy, by, u), 400, f), w = mix(mix(2 * r, bw, u), 400, f) - 3 * m.p, h = mix(mix(2 * r, bh, u), 872, f) - 3 * m.p, g = smooth19(.12, 1, u) * (1 - smooth19(.86, .98, f)), els = [Object.assign(pill19(bx, y, w, h, mix(h / 2, 50, f), mix(2, 2.64, f)), { span: 60 })], soft = 84 * Math.min(1, .3 + g)
    if (g > .02) T.FOUR.forEach(([, , x, ay, R, out, down], i) => els.push({ ...disc19(mix(bx, x + out, g), mix(y + 4, ay + down, g), R * mix(.5, 1, g) * (1 + .09 * m['h' + i])), k: soft, far: soft })); L.draw(els)
    const v = smooth19(.78, .97, u) * (1 - smooth19(0, .3, f)); heads.forEach((e, i) => { e.style.opacity = v.toFixed(3); e.style.filter = v > .985 ? '' : `blur(${(5 * (1 - v)).toFixed(2)}px)`; e.style.visibility = v < .01 ? 'hidden' : ''; e.style.color = grey23(236, 255, clamp(m['h' + i], 0, 1)); e.inert = v < .5 }); stand19(key, T.HER[0], mix(dy, T.HER[1], u), 1, 1 - smooth19(0, .3, f)); p.away(.72 * m.o); over.style.pointerEvents = mode === 'rest' ? 'none' : ''; H.style.visibility = f > .5 ? '' : 'hidden' }); m.draw()
  const say = (i) => { if (i === means) return; means = i; m.to(Object.fromEntries([0, 1, 2, 3].map((j) => ['h' + j, j === i ? 1 : 0])), [.22, 1]) }, near = (q) => { let b = -1, d = 58; T.FOUR.forEach(([, , x, y], i) => { const k = Math.hypot(q[0] - x, q[1] - y); if (k < d) { d = k; b = i } }); return b }
  const come = () => { mode = 'on'; m.to({ u: 1 }, T.COMES); m.to({ o: 1 }, [.44, 1]) }, home = () => { const all = mode === 'all'; mode = 'rest'; say(-1); her.hush(); her.go(); m.to({ f: 0 }, all ? T.ALL : T.GOES); m.to({ u: 0 }, all ? [.6, 1] : T.GOES); m.to({ o: 0 }, [.44, 1]) }, pick = (i) => { say(-1); mode = 'all'; m.to({ f: 1 }, T.ALL); her.set(0); setTimeout(() => { if (mode === 'all') { her.come(); her.talk() } }, 420) }
  let was = false; finger19(p, key, { down: () => { was = mode === 'on'; m.to({ p: 1 }, [.16, 1]); if (!was) come() }, move: (q) => say(near(q)), up: (q, { tap }) => { m.to({ p: 0 }, [.16, 1]); if (tap) return was ? pick(0) : 0; const i = near(q); i >= 0 ? pick(i) : say(-1) } }); heads.forEach((e, i) => finger19(p, e, { down: () => say(i), move: (q) => say(near(q)), up: (q, { tap }) => { const j = tap ? i : near(q); j >= 0 ? pick(j) : say(-1) } }))
  finger19(p, over, { move: (q) => mode === 'on' && say(near(q)), up: (q, { tap, v }) => { if (mode === 'all') return v[1] < -200 && home(); const i = near(q); tap && i < 0 ? home() : i >= 0 && pick(i) } }); if (still) { mode = 'on'; m.set({ u: 1, o: 1 }); return }
  return loop22(root, async (t) => { await t.tap(p, 180, 762, .12); await t.wait(2.2); await t.tap(p, 180, 330); await t.wait(1.8); await t.drag(p, [[180, 760], [204, 706], [221, 658], [142, 654], [68, 684]], 1.9, .5) ; await t.wait(4.6); await t.drag(p, [[180, 788], [182, 640]], .3); await t.wait(1) }, { first: 1, again: 1.6 }) }

// from: v18/control18.js v20/top20.js
;(window.ROWS23 ||= []).push(() => {
  group23('The volume, held', [
    [790, 'tp23-volume', 'In its card', volume23, 400],
    [791, 'tp23-side', 'Upright, where the keys are', side23, 400],
  ])
  group23('Down to Violet, and at the thumb', [
    [792, 'tp23-slim', 'Slim, pulled on', slim23],
    [793, 'tp23-thumb', 'At the thumb', thumb23],
  ])
})

}
