// Made by make.py from v19/liquid19.js, v19/scene19.js, v23/edges23.js, v22/kit22.js, v23/kit23.js, v23/apps23.js
'use strict'
{ const group23 = (title, list) => GROUP23('apps', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/apps/', HERE22 = 'v22/built/'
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

// Version 23: the App Store's head, the page of an app, an update, its versions. Every length and every spring is the phone's own (apps/open/store/src/head.rs, apps/lib/violet/src/shop/product.rs, versions.rs and arrival.rs).
//   store23                      830, the head of the store: it stands, and what scrolls goes softly out of sight under it, also while one category goes and another comes
//   app23a({ at, play })         My Violet's list, the page of an app, its versions, one over the other. at: which of them one begins on
//   update23                     832, Update in the place of Open, on the page and in My apps
//   phones23                     834, the versions as whole phones beside each other
'use strict'
Object.assign(SG12, { more23: { d: '<circle cx="5.500" cy="12" r="1.650"/><circle cx="12" cy="12" r="1.650"/><circle cx="18.500" cy="12" r="1.650"/>' }, get23: { s: '<path d="M12 4.200v10.600M7.600 10.700L12 15.100l4.400-4.400M5.200 19.400h13.600"/>' }, look23: { s: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="M15.600 15.600L20 20"/>' }, phone23: { s: '<rect x="6.500" y="3" width="11" height="18" rx="3"/><path d="M10.800 6h2.400"/>' } })
const px23 = (v) => Math.round(v * 2) / 2, SPEED23 = () => window.slow12 || 1
/** One list under a finger: 1 : 1, thrown it goes on, beyond its ends it gives */
const list23 = (draw, max) => { let v = 0, raf = 0, last = 0, from = 0, aim = null; const l = { off: 0, get max() { return Math.max(0, max()) } }
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * SPEED23(), M = l.max; last = now; const to = aim ?? (l.off < 0 ? 0 : l.off > M ? M : null)
    if (to !== null) { const w = 2 * Math.PI / .4; for (let i = 0; i < 8; i++) { v += (-w * w * (l.off - to) - 2 * w * v) * dt / 8; l.off += v * dt / 8 } if (Math.abs(l.off - to) < .4 && Math.abs(v) < 20) { l.off = to; v = 0; aim = null } } else { l.off += v * dt; v *= .998 ** (dt * 1000); if (Math.abs(v) < 20) v = 0 }
    draw(); if (v || aim !== null || l.off < 0 || l.off > M) raf = requestAnimationFrame(frame) }
  const go = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  return Object.assign(l, { down() { from = l.off; v = 0; aim = null; cancelAnimationFrame(raf); raf = 0 }, pull(dy) { const M = l.max, o = from - dy; l.off = o < 0 ? -rubber22(-o, 800) : o > M ? M + rubber22(o - M, 800) : o; draw() }, up(s) { v = -s; go() }, to(o) { if (still) { l.off = o; draw() } else { aim = o; go() } }, set(o) { l.off = o; v = 0; aim = null; draw() }, stop() { cancelAnimationFrame(raf) } }) }
/** The soft edge at the head over src, which scrolls or goes sideways: pictures of it, further and further out of focus. What of it moves by itself has data-m. again(): something in it is new */
const edge23a = (src, bar) => {
  const { RUN, SHARE, FOCUS } = EDGE23.half, high = bar + RUN, e = document.createElement('div'), pc = (u) => (100 * Math.min(1, u / high)).toFixed(2) + '%', L = []; e.className = 'ed23a'; e.style.height = high + 'px'
  for (const [r, a, b] of FOCUS) { const i = document.createElement('i'), m = `linear-gradient(to top, transparent ${pc(a)}, #000 ${pc(b)})`; i.style.cssText = `overflow:hidden;background:#fff;mask-image:${m};-webkit-mask-image:${m}`; i.innerHTML = `<i class="in" style="filter:blur(${r}px)"></i>`; e.append(i); L.push(i.firstChild) }
  const g = document.createElement('i'); g.style.background = `linear-gradient(to top, ${SHARE.map(([u, s]) => `rgb(255 255 255 / ${s}) ${pc(u)}`).join(', ')})`; e.append(g); src.after(e); let pairs = []
  const lay = (off) => { const v = smooth19(0, 16, off); e.style.visibility = v < .004 ? 'hidden' : ''; for (const i of e.children) i.style.opacity = v.toFixed(3); if (v > 0) for (const [a, b] of pairs) if (a.style.cssText !== b.style.cssText) b.style.cssText = a.style.cssText }
  const again = () => { pairs = []; for (const l of L) { const c = src.cloneNode(true); c.inert = true; for (const q of c.querySelectorAll('[data-do]')) q.removeAttribute('data-do'); for (const q of c.querySelectorAll('os-ring')) { const e = document.createElement('i'); e.style.cssText = q.style.cssText; q.replaceWith(e) } l.replaceChildren(c); pairs.push([src, c]); const B = c.querySelectorAll('[data-m]'); src.querySelectorAll('[data-m]').forEach((a, n) => pairs.push([a, B[n]])) } }
  again(); return { again, lay }
}
/** A page: html in it scrolls, keys stand over it. tap(what, element) is told what was touched (data-do) */
const page23a = (p, host, { html, high, keys = '', bar = 88, tap }) => {
  const e = document.createElement('div'); e.className = 'pg23a'; e.innerHTML = `<div class="sc23">${html}</div>${keys}`; host.append(e); marks7(e)
  const sc = e.firstChild, soft = edge23a(sc, bar), lay = () => { sc.style.transform = `translateY(${(-px23(list.off)).toFixed(1)}px)`; soft.lay(list.off); e.style.setProperty('--ov', smooth19(0, 24, list.off).toFixed(3)) }, list = list23(() => lay(), () => high() - 800); let on = null
  finger19(p, e, { down: (_, q) => { on = q.target.closest?.('[data-do]') || null; on?.classList.add('dn'); list.down() }, move: (_, [, dy]) => { on?.classList.remove('dn'); on = null; list.pull(dy) }, up: (_, { tap: is, v }) => { const b = on; b?.classList.remove('dn'); on = null; list.up(v[1]); if (is && b) tap(b.dataset.do, b) } })
  e.addEventListener('wheel', (q) => { if (q.ctrlKey || q.metaKey) return; const o = clamp(list.off + q.deltaY / (p.s.getBoundingClientRect().width / 360), 0, list.max); if (o === list.off) return; q.preventDefault(); q.stopPropagation(); list.set(o) }, { passive: false })
  lay(); return { e, sc, list, lay, soft }
}
const back23 = `<button class="rk23a" data-do="back" style="left:12px" aria-label="Back">${sg12('left', 20)}</button>`, dots23 = `<button class="rk23a" data-do="rest" style="left:304px" aria-label="More">${sg12('more23', 20)}</button>`
/** Pages one over the other: the next comes from the right as a card, the one under it gives way by 0.3 of the way */
const stack23 = () => { const S = []
  const put = (q, x) => { q.pg.e.style.transform = x ? `translateX(${px23(x)}px)` : ''; q.pg.e.classList.toggle('card', x > .4); const u = q.under; if (u) { u.e.style.transform = x < 360 && x > .4 ? `translateX(${-px23(.3 * (360 - x))}px)` : ''; u.e.style.filter = x < 360 && x > .4 ? `brightness(${(1 - .1 * (1 - x / 360)).toFixed(3)})` : ''; u.e.style.visibility = x > .4 ? '' : 'hidden' } }
  return { get top() { return S.at(-1)?.pg }, get size() { return S.length },
    open(pg, at = false) { const q = { pg, under: S.at(-1)?.pg }; S.push(q); if (!q.under) return pg; const m = q.m = moves22({ x: 360 }, (m) => { if (q.goes && m.x >= 359.5) { m.stop(); put(q, 360); pg.e.remove(); return } put(q, m.x) }); if (at || still) m.set({ x: 0 }); else m.to({ x: 0 }, [.35, 1]); return pg },
    back() { if (S.length < 2) return; const q = S.pop(); q.goes = true; if (still) { put(q, 360); q.pg.e.remove() } else q.m.to({ x: 420 }, [.32, 1]) } } }

/** The one black key: what it says goes out of focus where it stands, and what it says next comes into focus where it will stand. say({ word, icon, share }): share, and at its right end stands how much of it is there */
const key23a = (el) => { let word = '', now = null; const at = (a) => { a.playbackRate = SPEED23(); return a }
  return { get word() { return word }, share(v) { const e = now?.querySelector('em'); if (e) e.textContent = Math.round(100 * v) + '%' },
    say({ word: w, icon = '', share }, once = false) { if (w === word) return; word = w; const old = now; now = document.createElement('span'); now.className = 'w'; now.innerHTML = `${icon ? sg12(icon, 19, false, 1.7) : ''}<b class="${share === undefined ? '' : 'lt23a'}">${w}</b>${share === undefined ? '' : `<em>${Math.round(100 * share)}%</em>`}`
      if (once || still || !old) { el.replaceChildren(now); return } el.append(now)
      at(old.animate([{ opacity: 1, filter: 'blur(0px)' }, { opacity: 0, filter: 'blur(5px)' }], { duration: 120, easing: 'cubic-bezier(.5, 0, 1, 1)', fill: 'forwards' })).finished.then(() => old.remove(), () => 0)
      at(now.animate([{ opacity: 0, filter: 'blur(5px)' }, { opacity: 1, filter: 'blur(0px)' }], { duration: 260, delay: 120, easing: 'cubic-bezier(.2, .8, .2, 1)', fill: 'backwards' })) } } }

/** What stands on the page of an app, and how high that is (product.rs). figures: [how many, what, where a touch leads]; facts: [name, value, where it leads] */
const product23 = (a) => {
  const w = 344 / a.figures.length, tag = (to) => (to ? 'button' : 'div'); let y = 667
  let out = `<h2 class="nm23a">${a.name}</h2><p class="ln23a">${a.line}</p><button class="ph23a" data-do="look" aria-label="Open ${a.name}"><i><img data-pic data-m src="v7/looks/${a.pic}.png" alt="" draggable="false"></i></button>` + a.figures.map(([n, word, to], i) => `<${tag(to)} class="fg23a" ${to ? `data-do="${to}"` : ''} style="left:${(8 + w * i).toFixed(2)}px;width:${w.toFixed(2)}px"><b>${n}</b><span>${word}</span></${tag(to)}>`).join('')
  out += (a.star ? `<button class="st23a" data-do="star" aria-label="Star">${sg12('star23', 24, false, 1.7)}</button>` : '') + `<button class="ky23a" data-do="key" data-key ${a.star ? 'style="left:88px;width:264px"' : ''}></button>`
  if (a.text) { y += 20; out += `<p class="tx23a" style="top:${y}px">${a.text.join('<br>')}</p>`; y += 20 * a.text.length }
  out += `<span class="gp23a" style="top:${y + 32}px">Information</span>`; y += 64; a.facts.forEach(([n, v, to], i) => { if (i) y += 4; out += `<${tag(to)} class="rw23a ${to ? 'go' : ''}" ${to ? `data-do="${to}"` : ''} style="top:${y}px"><span class="a">${n}</span><span class="v" data-fact="${n}">${v}</span>${to ? `<span class="ar">${sg12('right', 18, false, 1.7)}</span>` : ''}</${tag(to)}>`; y += 64 })
  if (a.mod) { y += 32; out += `<button class="ky23a" data-do="mod" style="top:${y}px"><span class="w">${ring7(22)}<b>Mod with Violet</b></span></button>`; y += 63 }
  return { html: out, high: y + 48 }
}
Object.assign(SG12, { star23: { s: '<path d="M12 4.300l2.350 4.900 5.350.700-3.930 3.700 1 5.300L12 16.300l-4.770 2.600 1-5.300L4.300 9.900l5.350-.700z"/>' } })
/** Its picture on its phone: d 1 it is clear, 0 out of focus by 16; every quarter of the way takes half of that away (arrival.rs) */
const clear23 = (img) => moves22({ d: 1 }, ({ d }) => { const b = d > .985 ? 0 : 16 * (.5 ** (4 * clamp(d, 0, 1)) - .0625) / .9375; img.style.filter = b < .05 ? '' : `blur(${b.toFixed(2)}px)`; img.style.transform = b < .05 ? '' : `scale(${(1 + b * .013).toFixed(4)})` }).fine('d')

/** Its versions (versions.rs): rows that open where they are touched, one at a time. rows: { name, day, got, news: [lines], key, here } */
const versions23 = (p, host, { app, all, line, rows, tap }) => {
  const top = all ? 232 : 112, M = Object.fromEntries(rows.map((_, i) => ['h' + i, 0])), full = rows.map((r) => 60 + (r.news.length ? 8 + 20 * r.news.length : 0) + (r.key ? 76 : 20)), way = (n) => rows[n].news.length || rows[n].key; let open = rows[0].news.length ? 0 : -1, end = 0, pg = null, along = null
  const html = `<h2 class="nm23a">Versions</h2><p class="ln23a">${app}</p>${all ? `<div class="bg23a">${all}</div><div class="bl23a">${line}</div>` : ''}` + rows.map((r, n) => `<div class="vr23a" data-m role="button" tabindex="0" data-do="row:${n}"><span class="a">${r.name}${r.here ? sg12('check', 18, false, 1.7) : ''}</span><span class="b">${r.day}</span><span class="v">${r.got}</span><p class="t" data-m>${r.news.join('<br>')}</p>${r.key ? `<button class="k" data-m data-do="take:${n}" style="top:${full[n] - 60}px">${r.key}</button>` : ''}</div>`).join('')
  const m = moves22(M, (m) => { if (!pg) return; let y = top; E.forEach((e, n) => { const t = clamp(m['h' + n], 0, 1), from = y + (n ? 4 : 0), to = from + 80 + (full[n] - 80) * t, a = px23(from), v = smooth19(.35, 1, t); y = to; e.style.top = a + 'px'; e.style.height = px23(to) - a + 'px'; for (const q of [e.querySelector('.t'), e.querySelector('.k')]) if (q) { q.style.opacity = v.toFixed(3); q.style.filter = v > .99 || v < .01 ? '' : `blur(${(5 * (1 - v)).toFixed(2)}px)`; q.style.visibility = v < .01 ? 'hidden' : '' } }); end = y + 40; if (along) pg.list.off = mix(along[0], along[1], clamp(m['h' + open], 0, 1)); pg.lay() }).fine(...Object.keys(M))
  const touch = (n) => { if (!way(n)) return; open = open === n ? -1 : n; const to = Object.fromEntries(rows.map((_, i) => ['h' + i, i === open ? 1 : 0])); along = null; if (open >= 0) { let y = top; for (let i = 0; i < open; i++) y += 84; const o = pg.list.off, z = clamp(Math.min(Math.max(o, y + full[open] + 28 - 800), y - 112), 0, 1e4); if (Math.abs(z - o) > .5) along = [o, z] } m.to(to, [.36, 1]) }
  pg = page23a(p, host, { html, high: () => end, keys: back23, tap: (what, b) => { const [k, n] = what.split(':'); if (k === 'row') touch(+n); else tap(k, +n, b) } }); const E = [...pg.sc.querySelectorAll('.vr23a')]; m.set(Object.fromEntries(rows.map((_, i) => ['h' + i, i === open ? 1 : 0]))); m.draw(); return Object.assign(pg, { touch })
}

/** The box with the rest of what one does: words on it. The page goes out of focus as far as it has come */
const rest23 = (p, page, rows) => { const e = document.createElement('div'), h = 16 + 52 * rows.length, sh = document.createElement('div'); sh.className = 'sh23a'; e.className = 'bx23a'; e.innerHTML = rows.map(([w, v]) => `<button data-do="${w}">${w}${v === true ? '<u></u>' : v ? `<em>${v}</em>` : ''}</button>`).join(''); page.after(sh, e); const cover = document.createElement('div'); cover.className = 'cv23a'; page.append(cover); let up = false
  const m = moves22({ k: 0 }, ({ k }) => { const c = clamp(k, 0, 1); e.style.visibility = k > .003 ? 'visible' : 'hidden'; e.style.transform = `translateY(${px23((1 - k) * (h + 8))}px)`; e.style.pointerEvents = up ? '' : 'none'; cover.style.visibility = c > .003 ? 'visible' : 'hidden'; cover.style.top = (800 - 8 - h + 24 + (1 - k) * h).toFixed(1) + 'px'; page.style.filter = c > .003 ? `blur(${(12 * c).toFixed(2)}px)` : ''; sh.style.opacity = (.406 * c).toFixed(3); sh.style.pointerEvents = up ? 'auto' : 'none'; for (const b of e.children) b.style.opacity = smooth19(.5, 1, c).toFixed(3) }).fine('k')
  const show = (on) => { up = on; m.to({ k: on ? 1 : 0 }, on ? [.34, 1] : [.26, 1]) }; finger19(p, sh, { up: () => show(false) }); for (const b of e.children) finger19(p, b, { down: () => b.classList.add('dn'), move: () => b.classList.remove('dn'), up: (_, { tap }) => { b.classList.remove('dn'); if (tap) show(false) } }); return { show, get up() { return up } } }

const SUNSLIP23 = { name: 'Sunslip', line: 'Fly low over the red sand', pic: 'sunslip', figures: [['12', 'stars'], ['1,204', 'downloads', 'versions'], ['3', 'versions', 'versions']], text: ['One finger steers. What you brush past', 'makes you faster.'], facts: [['Size', '11.2 MB'], ['Version', '1.2', 'versions'], ['Saved data', '1.2 MB']], mod: true }
const PAST23 = [{ name: 'Version 1.2', day: '20 December', got: '803', news: ['The glider leans into its turns, and its shadow', 'runs along under it.'] }, { name: 'Version 1.1', day: '11 December', got: '221', news: ['It begins slower, so that one has learned it', 'after one flight.'] }, { name: 'Version 1.0', day: '2 December', got: '180', news: [] }]
const mine23 = [['Sunslip', 'Today', 'arcade'], ['Dead West', 'Today', 'arcade'], ['Typewriter', 'Monday', 'notes'], ['Rounds', '2 December', 'myviolet']]
/** 831 and 833: from My Violet's list to the page of an app, its rest, its versions, and back to one of them */
const app23a = ({ at = 'app', play }) => (root) => {
  const p = phone23(root, { page: '<i hidden></i>' }), host = document.createElement('div'); host.className = 'ap23'; p.s.insertBefore(host, p.s.firstChild); const S = stack23(); let is = 0, app = null, end = false, raf = 0
  const list = page23a(p, host, { high: () => 800, keys: back23, tap: (w) => { if (w === 'open') open() }, html: `<h2 class="nm23a">Your apps</h2><span class="gp23a" style="top:112px">Made by me</span>` + mine23.map(([n, v, m], i) => `<button class="rw23a sg" ${i ? '' : 'data-do="open"'} style="top:${144 + 68 * i}px">${M7(m, 28)}<span class="a">${n}</span><span class="v">${v}</span></button>`).join('') }); S.open(list)
  const comes = (word, then) => { app.key.say({ word, share: 0 }); app.pic.to({ d: 0 }, [.4, 1]); let t0 = 0; const step = (now) => { t0 ||= now; const u = clamp((now - t0) / 1000 * SPEED23() / 2.4 - .16, 0, 1); app.key.share(u); if (u > .02) app.pic.to({ d: .06 + .7 * u }, [.6, 1]); if (u < 1 && !end) raf = requestAnimationFrame(step); else { app.pic.to({ d: 1 }, [.6, 1]); setTimeout(() => { if (!end) { app.key.say({ word: 'Open' }); then?.() } }, 420 / SPEED23()) } }; raf = requestAnimationFrame(step) }
  const open = (once) => { const a = product23(SUNSLIP23), pg = page23a(p, host, { ...a, high: () => a.high, keys: back23 + dots23, tap: (w) => { if (w === 'back') S.back(); if (w === 'rest') app.rest.show(true); if (w === 'versions') past() } }); app = Object.assign(pg, { key: key23a(pg.e.querySelector('[data-key]')), pic: clear23(pg.e.querySelector('[data-pic]')), rest: rest23(p, pg.e, [['Rename'], ['On Home', true], ['Permissions'], ['In the App Store', 'Since Sunday'], ['Clear saved data', '1.2 MB'], ['Delete']]) }); app.key.say({ word: 'Open' }, true); pg.soft.again(); S.open(pg, once); life7(root) }
  const past = (once) => { const rows = PAST23.map((r, n) => ({ ...r, here: n === is, key: n === is ? '' : n < is ? 'Update' : 'Go back to this' })); S.open(versions23(p, host, { app: 'Sunslip', all: '1,204', line: 'downloads, 98 in the last 7 days', rows, tap: (k, n) => { S.back(); if (k !== 'take') return; is = n; comes('Installing', () => { app.sc.querySelector('[data-fact="Version"]').textContent = PAST23[n].name.slice(8) }) } }), once) }
  if (at === 'app') { list.e.remove(); S.back = ((b) => () => (S.size > 2 ? b() : 0))(S.back); open(true) } if (still && at === 'app') past(true); if (still && at === 'list') open(true)
  const stop = loop22(root, play({ p, S, list, get app() { return app }, get is() { return is }, open, past }), { first: 1.2, again: 1.6 }); return () => { end = true; cancelAnimationFrame(raf); stop() }
}
const plays831 = (o) => async (t) => { while (o.S.size > 1) { o.S.back(); await t.wait(.5) } await t.tap(o.p, 150, 176); await t.wait(1.5); await t.drag(o.p, [[190, 640], [186, 330]], .7); await t.wait(1.4); await t.drag(o.p, [[190, 380], [194, 720]], .5); await t.wait(.8); await t.tap(o.p, 326, 66); await t.wait(1.9); await t.tap(o.p, 180, 220); await t.wait(1); await t.tap(o.p, 34, 66); await t.wait(.8) }
const plays833 = (o) => async (t) => { while (o.S.size > 2) { o.S.back(); await t.wait(.5) } o.app.list.to(0); await t.wait(.4); await t.tap(o.p, 180, 560); await t.wait(1.4); const n = o.is === 1 ? 0 : 1; if (n) { await t.tap(o.p, 150, 400); await t.wait(1.5); await t.tap(o.p, 90, 460) } else { await t.tap(o.p, 90, 380) } await t.wait(4.4) }

/** 832: an app of somebody else's, on its page and in My apps, side by side: one state, said in both places. Open; there is a newer one: Update, in its place; how much of it is there; Open */
const update23 = (root) => {
  const [ra, rb] = beside22(root, 2), pa = phone23(ra, { page: '<i hidden></i>' }), pb = phone23(rb, { page: '<i hidden></i>' }), host = (p) => { const h = document.createElement('div'); h.className = 'ap23'; p.s.insertBefore(h, p.s.firstChild); return h }; let state = '', raf = 0, end = false
  const a = product23({ name: 'Moon Lander', line: 'Land softly on the pad', pic: 'moonlander', star: true, figures: [['530', 'stars'], ['2,310', 'downloads'], ['4', 'forks']], text: ['Burn too late and you break, too early and', 'you run dry. Eight moons.'], facts: [['Category', 'Games'], ['Size', '620 KB'], ['Version', '1.4', 'v']] }), tap = (w) => { if (w === 'key' && state === 'update') go() }
  const A = page23a(pa, host(pa), { ...a, high: () => a.high, keys: back23 + dots23, tap }), key = key23a(A.e.querySelector('[data-key]')), pic = clear23(A.e.querySelector('[data-pic]')), fact = A.e.querySelector('[data-fact="Version"]')
  const B = page23a(pb, host(pb), { high: () => 960, bar: 148, tap, html: `<span class="gp23a" style="top:168px">Installed</span>` + [['Moon Lander', 'Land softly on the pad', 'moonlander'], ['Meld', 'Two become one', 'meld'], ['Hypernova', 'Outlast a dying star', 'hypernova'], ['Orbit', 'One touch turns you', 'orbit'], ['Chess', 'Against the phone', 'chess'], ['Sunslip', 'Fly low over the sand', 'arcade'], ['Rounds', 'Made by me', 'myviolet']].map(([n, l, m], i) => `<div class="rw23a two" style="top:${200 + 84 * i}px">${M7(m, 34)}<span class="a">${n}</span><span class="b" ${i ? '' : 'data-line'}>${l}</span><button class="pl23a" ${i ? '' : 'data-do="key" data-pill'}>Open</button></div>`).join(''),
    keys: `<h2 class="nm23a">App Store</h2>${back23}<div class="hr23a"><i class="sp" style="left:4px;width:168px"></i><span class="wd23a" style="left:4px;width:168px;text-align:center;color:#000">My apps</span><span class="wd23a" style="left:172px;width:168px;text-align:center">Leaderboard</span></div>` }), pill = B.e.querySelector('[data-pill]'), line = B.e.querySelector('[data-line]')
  const say = (s) => { state = s; pill.classList.toggle('n', s === 'comes'); if (s === 'open') { key.say({ word: 'Open' }); pill.textContent = 'Open'; line.textContent = 'Land softly on the pad' } if (s === 'update') { key.say({ word: 'Update', icon: 'get23' }); pill.textContent = 'Update' } if (s === 'comes') { key.say({ word: 'Updating', share: 0 }); line.textContent = 'Updating'; pill.innerHTML = '<span class="lt23a d">0%</span>' } }
  const go = () => { say('comes'); pic.to({ d: 0 }, [.4, 1]); let t0 = 0; const step = (now) => { t0 ||= now; const u = clamp((now - t0) / 1000 * SPEED23() / 3 - .14, 0, 1); key.share(u); const n = pill.firstElementChild; if (n) n.textContent = Math.round(100 * u) + '%'; if (u > .02) pic.to({ d: .06 + .7 * u }, [.6, 1]); if (u < 1 && !end) raf = requestAnimationFrame(step); else { pic.to({ d: 1 }, [.6, 1]); setTimeout(() => { if (end) return; say('open'); fact.textContent = '1.5'; A.soft.again() }, 420 / SPEED23()) } }; raf = requestAnimationFrame(step) }
  say(still ? 'update' : 'open'); A.soft.again()
  const stop = loop22(ra, async (t) => { if (state === 'open') { await t.wait(.8); fact.textContent = '1.4'; say('update') } await t.wait(1.6); await t.tap(pa, 220, 636); await t.wait(5.6) }, { first: .8, again: 1.2 }); return () => { end = true; cancelAnimationFrame(raf); stop() }
}

/** 830: the store's head. All of it stands: the name, the round keys, one row with the glass and the four kinds. A page goes under it softly, also while one goes and another comes: the edge belongs to the row, not to a page */
const store23 = (root) => {
  const KINDS = [['Games', 48.7], ['Tools', 38.5], ['Media', 42.8], ['Other', 38.9]], p = phone23(root, { page: '<i hidden></i>' }), host = document.createElement('div'); host.className = 'ap23'; p.s.insertBefore(host, p.s.firstChild)
  const ids = KINDS.map(([k]) => ST11[k].filter((a) => APPS[a])), high = (n) => 168 + Math.ceil(n / 2) * 434 - 32 + 40, gap = (331 - 73 - KINDS.reduce((s, k) => s + k[1], 0)) / 3; let x = 73; const AT = KINDS.map(([, w]) => { const a = x; x += w + gap; return [a, w] })
  const cell = (k, i) => `<button class="ce23a" data-do="app" style="left:${i % 2 ? 186 : 12}px;top:${168 + Math.floor(i / 2) * 434}px" aria-label="${APPS[k].name}"><i><img src="v7/looks/${k}.png" alt="" draggable="false"></i><span>${APPS[k].name}</span><span>@${APPS[k].by}</span></button>`
  host.innerHTML = `<div class="sc23" style="height:800px">${ids.map((l) => `<div data-m style="position:absolute;left:0;top:0;width:360px">${l.map(cell).join('')}</div>`).join('')}</div><h2 class="nm23a" style="position:absolute">App Store</h2><button class="rk23a" style="left:12px" aria-label="My apps">${sg12('phone23', 20)}</button><button class="rk23a" style="left:304px" aria-label="Add an app">${sg12('plus', 20)}</button>
    <div class="hr23a"><i class="sp"></i>${KINDS.map(([k], i) => `<span class="wd23a" style="left:${(AT[i][0] - 8).toFixed(2)}px">${k}</span>`).join('')}<span class="gl">${sg12('look23', 20, false, 1.7)}</span><span class="hn"><i></i><span>Search</span></span><span class="xx">${sg12('x', 20, false, 1.7)}</span></div><div class="kb23a">${kb9()}</div>`
  const strip = host.querySelector('.sc23'), pages = [...strip.children], row = host.querySelector('.hr23a'), white = row.querySelector('.sp'), words = [...row.querySelectorAll('.wd23a')], [hint, cross, keys] = ['.hn', '.xx', '.kb23a'].map((q) => host.querySelector(q)), soft = edge23a(strip, 148), lists = ids.map((l) => list23(() => draw(), () => high(l.length) - 800)); let goal = 0, open = false, text = '', S = null
  const draw = () => { if (!S) return; const v = S.v, n = clamp(Math.floor(v), 0, 2), z = clamp(v - n, 0, 1), o = clamp(S.o, 0, 1), here = 1 - smooth19(0, .45, o); pages.forEach((e, i) => { e.style.transform = `translate(${px23(360 * (i - v))}px, ${-px23(lists[i].off)}px)`; e.style.visibility = Math.abs(i - v) < .999 ? '' : 'hidden' })
    /* the edge has as much of it as has gone under the row, of the one page and of the other */
    const off = mix(lists[n].off, lists[n + 1].off, z); soft.lay(Math.max(off, Math.min(lists[n].off, 16) * (1 - z) + Math.min(lists[n + 1].off, 16) * z)); host.style.setProperty('--ov', smooth19(0, 24, off).toFixed(3))
    const a = AT[n], b = AT[n + 1], l = mix(a[0], b[0], z) - 17, w = mix(a[1], b[1], z) + 34; white.style.left = (l - 8).toFixed(2) + 'px'; white.style.width = w.toFixed(2) + 'px'; white.style.opacity = here.toFixed(3); words.forEach((e, i) => { e.style.color = `rgb(0 0 0 / ${mix(.58, 1, clamp(1 - Math.abs(i - v), 0, 1)).toFixed(3)})`; e.style.opacity = here.toFixed(3) })
    const q = smooth19(.4, 1, o); hint.style.opacity = cross.style.opacity = q.toFixed(3); hint.style.filter = q > .98 || q < .02 ? '' : `blur(${(4 * (1 - q)).toFixed(1)}px)`; keys.style.transform = `translateY(${px23(244 * (1 - o))}px)`; keys.style.visibility = o < .003 ? 'hidden' : '' }
  S = moves22({ v: 0, o: 0 }, () => draw()).fine('v', 'o')
  const write = () => { hint.innerHTML = text ? `<b>${text}</b><i></i>` : '<i></i><span>Search</span>' }, search = (on) => { open = on; text = ''; write(); S.to({ o: on ? 1 : 0 }, [.35, 1]) }, turn = (i, v) => { goal = clamp(i, 0, 3); S.to({ v: goal }, [.38, 1], v === undefined ? undefined : { v }) }; let on = null, way = '', from = 0
  finger19(p, host, { down: ([x, y], q) => { way = ''; from = S.v; on = q.target.closest?.('.ce23a, .rk23a') || null; on?.classList.add('dn'); on = on && { e: on }; lists[goal].down(); on ||= y > 90 && y < 152 ? { row: x } : y > 560 && open ? { key: q.target.closest?.('[data-k]') } : null },
    move: (_, [dx, dy]) => { on?.e?.classList.remove('dn'); if (on && (on.row || on.key)) return; on = null; if (open) return; way ||= Math.abs(dx) > Math.abs(dy) ? 'x' : 'y'; if (way === 'y') lists[goal].pull(dy); else { const v = from - dx / 360; S.set({ v: v < 0 ? v / 3 : v > 3 ? 3 + (v - 3) / 3 : v }) } },
    up: (_, { tap, v }) => { const b = on; on = null; b?.e?.classList.remove('dn'); if (way === 'x') { const to = Math.round(S.v - v[0] / 360 * .16); return turn(clamp(to, Math.round(from) - 1, Math.round(from) + 1), -v[0] / 360) } lists[goal].up(way === 'y' ? v[1] : 0); if (!tap || !b) return
      if (b.row) { if (open) { if (b.row > 300) search(false) } else if (b.row < 56) search(true); else turn(AT.reduce((m, a, i) => (Math.abs(a[0] + a[1] / 2 - b.row) < Math.abs(AT[m][0] + AT[m][1] / 2 - b.row) ? i : m), 0)) } else if (b.key) { const k = b.key.dataset.k; text = k === 'del' ? text.slice(0, -1) : (text + k).slice(0, 18); write() } } })
  host.addEventListener('wheel', (q) => { if (q.ctrlKey || q.metaKey || open) return; const l = lists[goal], o = clamp(l.off + q.deltaY / (p.s.getBoundingClientRect().width / 360), 0, l.max); if (o === l.off) return; q.preventDefault(); q.stopPropagation(); l.set(o) }, { passive: false })
  write(); lists[1].set(210); S.draw(); if (still) { lists[0].set(260) } return loop22(root, async (t) => { if (open) search(false); turn(0); await t.wait(.4); await t.drag(p, [[180, 640], [184, 380]], .6); await t.wait(.9); await t.tap(p, 171, 122); await t.wait(1.3); await t.drag(p, [[90, 520], [320, 516]], .45); await t.wait(1.2); await t.tap(p, 34, 122); await t.wait(1.8); await t.tap(p, 326, 122); await t.wait(.7); lists[0].to(0) }, { first: 1, again: 1.6 })
}

/** 834: another thought. A version is how the app looked: whole phones beside each other, pushed by a finger; what there is to say of the one in the middle gets clear under it, and the key at the foot brings it back */
const phones23 = (root) => {
  const p = phone23(root, { page: '<i hidden></i>' }), host = document.createElement('div'), LOOK = ['', 'saturate(.55) brightness(1.04)', 'grayscale(1) contrast(.92) brightness(1.1)']; host.className = 'ap23'; p.s.insertBefore(host, p.s.firstChild)
  host.innerHTML = `<h2 class="nm23a" style="position:absolute">Versions</h2><p class="ln23a" style="position:absolute">Sunslip, 1,204 downloads</p>${PAST23.map((r, n) => `<div class="vp23a" style="left:85.2px;top:105.2px"><img src="v7/looks/sunslip.png" alt="${r.name}" draggable="false" style="filter:${LOOK[n]}"></div>`).join('')}${PAST23.map((r, n) => `<div class="vw23a"><b>${r.name}${n ? '' : sg12('check', 18, false, 1.7)}</b><span>${r.day}, ${r.got} downloads</span><p>${r.news.join(' ')}</p></div>`).join('')}${back23}<button class="ky23a" style="top:725px;left:12px;width:336px"></button>`
  const phones = [...host.querySelectorAll('.vp23a')], words = [...host.querySelectorAll('.vw23a')], el = host.querySelector('.ky23a'), key = key23a(el); let goal = 0, from = 0
  const says = () => key.say(goal ? { word: 'Go back to this' } : { word: 'Open' }), m = moves22({ v: 0 }, ({ v }) => { phones.forEach((e, n) => { const d = n - v, k = 1 - .1 * Math.min(1, Math.abs(d)); e.style.transform = `translateX(${(206 * d).toFixed(2)}px) scale(${k.toFixed(4)})`; e.style.opacity = (1 - .34 * Math.min(1, Math.abs(d))).toFixed(3) }); words.forEach((e, n) => { const o = 1 - smooth19(0, .5, Math.abs(n - v)); e.style.opacity = o.toFixed(3); e.style.filter = o > .98 || o < .02 ? '' : `blur(${(5 * (1 - o)).toFixed(1)}px)`; e.style.visibility = o < .01 ? 'hidden' : '' }) }).fine('v')
  const go = (n, v) => { goal = clamp(n, 0, 2); says(); m.to({ v: goal }, [.38, 1], v === undefined ? undefined : { v }) }; key.say({ word: 'Open' }, true); let on = null
  finger19(p, host, { down: (_, q) => { from = m.v; on = q.target.closest?.('button') || null; on?.classList.add('dn') }, move: (_, [dx]) => { on?.classList.remove('dn'); on = null; const v = from - dx / 206; m.set({ v: v < 0 ? v / 3 : v > 2 ? 2 + (v - 2) / 3 : v }) }, up: ([x], { tap, v }) => { const b = on; b?.classList.remove('dn'); on = null; if (!tap) return go(clamp(Math.round(m.v - v[0] / 206 * .16), Math.round(from) - 1, Math.round(from) + 1), -v[0] / 206); if (!b && x < 84) go(goal - 1); if (!b && x > 276) go(goal + 1) } })
  if (still) go(1); return loop22(root, async (t) => { go(0); await t.wait(.8); await t.drag(p, [[250, 320], [70, 324]], .5); await t.wait(1.6); await t.drag(p, [[250, 320], [70, 324]], .5); await t.wait(1.4); await t.drag(p, [[90, 320], [300, 318]], .4); await t.wait(1.2) }, { first: 1, again: 1 })
}

// from: v23/edges23.js
;(window.ROWS23 ||= []).push(() => {
  group23('App Store', [
    [830, 'ap23-head', 'All of the head stands', store23],
  ])
  group23('The page of an app', [
    [831, 'ap23-mine', 'One page, from My Violet too', app23a({ at: 'list', play: plays831 })],
    [832, 'ap23-update', 'Update in the place of Open', update23, 792],
    [833, 'ap23-versions', 'Its versions, one opens', app23a({ at: 'app', play: plays833 })],
    [834, 'ap23-phones', 'Its versions as phones', phones23],
  ])
})

}
