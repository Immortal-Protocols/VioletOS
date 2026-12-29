// Made by make.py from v19/liquid19.js, v19/scene19.js, v22/ring/field22.js, v22/ring/liquid22.js, v22/ring/scribble22.js, v22/ring/ink22.js, v22/kit22.js, v22/ring22.js
'use strict'
{ const group22 = (title, list) => GROUP22('ring', title, list), group21 = () => 0, group20 = () => 0, HERE22 = 'v22/ring/'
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

// Version 22: what a liquid is drawn with. Used by the two rings that are liquid (liquid22.js, ink22.js); one of everything for all rings of a page, they are drawn one after the other.
//
//   1. FIELD22.open(…)                 an empty field: at each of its places stands how far the liquid is away (9: too far to matter; less than 0: in it). A place every 1 to 2.4
//   2. FIELD22.cone(…)                 a piece of thread from one round disc to the next; pieces of one body lie in each other without a seam (the smaller distance counts)
//      FIELD22.join(…), apart, meet    another body, which runs softly into what is there (a soft minimum, k wide): so necks and shoulders come by themselves
//   3. FIELD22.line(e)                 the outline: the line where the field is e, as loops of points
//   4. skin22(loop, …)                 its skin is drawn tight. This is what makes it a liquid: hollows fill, corners get round, and nothing of it gets lost by that
//   5. pour22(g, loops)                filled as one path
//
// All of it for a ring of 132 with a field of 160 by 160 costs 0.2 ms.
'use strict'
const TAU22 = Math.PI * 2
/** An angle the short way round, from minus to plus half a turn */
const wrap22 = (a) => a - TAU22 * Math.round(a / TAU22)
const bend22 = (u) => u * u * (3 - 2 * u)
/** The smaller of two, with a soft bend where they are nearly the same */
const melt22 = (a, b, k) => {
  const h = k - Math.abs(a - b), low = Math.min(a, b)
  return h <= 0 ? low : low - (h * h * h) / (6 * k * k)
}

/** A value on a spring k: [response in seconds, damping]. It goes to `to` from where it is, with the speed s it has; run22 lets time go by (exactly, whatever the step) */
const sp22 = (v, k = [.45, 1]) => ({ v, to: v, s: 0, k })
const run22 = (p, dt) => {
  const w = TAU22 / p.k[0], z = p.k[1], x = p.v - p.to
  if (!x && !p.s) return
  if (z < .999) {
    const a = z * w, b = w * Math.sqrt(1 - z * z), c = (p.s + a * x) / b, e = Math.exp(-a * dt), S = Math.sin(b * dt), K = Math.cos(b * dt)
    p.v = p.to + e * (x * K + c * S)
    p.s = e * ((c * b - a * x) * K - (a * c + x * b) * S)
  } else {
    const c = p.s + w * x, e = Math.exp(-w * dt)
    p.v = p.to + (x + c * dt) * e
    p.s = (c - w * (x + c * dt)) * e
  }
}
/** So much of the way something goes in dt that goes towards another value at `rate` (1/s) */
const part22 = (rate, dt) => 1 - Math.exp(-dt * rate)
/** From 0 to 1, off softly and in softly */
const glide22 = (u) => u * u * u * (u * (6 * u - 15) + 10)

const cubic22 = (a, b, c, d, t) => { const u = 1 - t; return u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d }
/** M and C of a path on 100, its middle at 0, as points */
const strokes22 = (d) => {
  const v = d.match(/[MC]|-?[\d.]+/g), out = []; let i = 0, x = 0, y = 0, c = ''; const n = () => +v[i++] - 50
  while (i < v.length) {
    if (/[MC]/.test(v[i])) c = v[i++]
    if (c === 'M') { x = n(); y = n(); out.push([x, y]); c = 'C'; continue }
    const a = [n(), n(), n(), n(), n(), n()], m = Math.max(4, Math.round(Math.hypot(a[4] - x, a[5] - y) / 1.7))
    for (let k = 1; k <= m; k++) out.push([cubic22(x, a[0], a[2], a[4], k / m), cubic22(y, a[1], a[3], a[5], k / m)])
    x = a[4]; y = a[5]
  }
  return out
}

/* ================================================================== THE FIELD */
const FIELD22 = {
  X: 190, Y: 220, //                              the most places it ever has
  d: new Float32Array(190 * 220), over: new Float32Array(190 * 220), main: null, next: new Int32Array(190 * 220 * 2),
  nx: 0, ny: 0, x0: 0, y0: 0, f: 1.2,

  open(x0, y0, x1, y1, f) {
    const i0 = Math.floor(x0 / f), j0 = Math.floor(y0 / f)
    this.f = f; this.x0 = i0 * f; this.y0 = j0 * f
    this.nx = Math.min(this.X, Math.ceil(x1 / f) - i0 + 1)
    this.ny = Math.min(this.Y, Math.ceil(y1 / f) - j0 + 1)
    this.d.fill(9, 0, this.nx * this.ny)
  },
  /** the places in a box: first and last across, first and last down */
  box(x0, y0, x1, y1) {
    const { f, nx, ny } = this
    return [Math.max(0, Math.ceil((x0 - this.x0) / f)), Math.min(nx - 1, Math.floor((x1 - this.x0) / f)), Math.max(0, Math.ceil((y0 - this.y0) / f)), Math.min(ny - 1, Math.floor((y1 - this.y0) / f))]
  },
  /** (exactly: what two discs and the two lines that touch both enclose; one that lies in the other counts for nothing) */
  cone(ax, ay, ar, bx, by, br, far = 3) {
    const { nx, x0, y0, f, d } = this, m = Math.max(ar, br) + far, dx = bx - ax, dy = by - ay, dr = ar - br, L = dx * dx + dy * dy, side = L - dr * dr
    const [i0, i1, j0, j1] = this.box(Math.min(ax, bx) - m, Math.min(ay, by) - m, Math.max(ax, bx) + m, Math.max(ay, by) + m)
    if (side <= 1e-6) { // only the larger one is to be seen
      const [cx, cy, r] = ar > br ? [ax, ay, ar] : [bx, by, br]
      for (let j = j0; j <= j1; j++) for (let i = i0, n = j * nx + i0; i <= i1; i++, n++) { const px = x0 + i * f - cx, py = y0 + j * f - cy, v = Math.sqrt(px * px + py * py) - r; if (v < d[n]) d[n] = v }
      return
    }
    const q = 1 / L, up = Math.sqrt(side * q), sign = dr < 0 ? -1 : 1, rr = sign * dr * dr
    for (let j = j0; j <= j1; j++) {
      const py = y0 + j * f - ay
      for (let i = i0, n = j * nx + i0; i <= i1; i++, n++) {
        const px = x0 + i * f - ax, y = px * dx + py * dy, z = y - L, ox = px * L - dx * y, oy = py * L - dy * y, x2 = ox * ox + oy * oy, k = rr * x2, z2 = z * z * L, y2 = y * y * L
        const v = (z > 0 ? 1 : -1) * side * z2 > k ? Math.sqrt(x2 + z2) * q - br : (y > 0 ? 1 : -1) * side * y2 < k ? Math.sqrt(x2 + y2) * q - ar : (Math.sqrt(x2) * up + y * dr) * q - ar
        if (v < d[n]) d[n] = v
      }
    }
  },
  /** what is laid from here on is a body of its own … */
  apart() { this.main = this.d; this.d = this.over; this.d.fill(9, 0, this.nx * this.ny) },
  /** … and now runs softly into what was there before */
  meet(k) {
    const a = this.main, b = this.over, n = this.nx * this.ny, q = 1 / (6 * k * k)
    for (let i = 0; i < n; i++) {
      const v = b[i]; if (v > 8.9) continue
      const o = a[i], low = v < o ? v : o, h = k - (v > o ? v - o : o - v)
      a[i] = h <= 0 ? low : low - h * h * h * q
    }
    this.d = a
  },
  /** something in a box that runs softly into what is there: fn says how far a point is from it */
  join(fn, x0, y0, x1, y1, k) {
    const { nx, f, d } = this, [i0, i1, j0, j1] = this.box(x0 - k, y0 - k, x1 + k, y1 + k)
    for (let j = j0; j <= j1; j++) for (let i = i0, n = j * nx + i0; i <= i1; i++, n++) d[n] = melt22(fn(this.x0 + i * f, this.y0 + j * f), d[n], k)
  },
  /** the line round everything nearer than e: { loops: [x, y, x, y …] each, round: how long all of it is }. (Marching squares; an edge of a cell is 2 n across from place n, 2 n + 1 down from it) */
  line(e) {
    const { nx, ny, d, next, f, x0, y0 } = this, starts = [], loops = []; let round = 0
    /* nothing leaves the field: its rim is always outside */
    for (let i = 0; i < nx; i++) d[i] = d[(ny - 1) * nx + i] = 9
    for (let j = 0; j < ny; j++) d[j * nx] = d[j * nx + nx - 1] = 9
    next.fill(-1, 0, nx * ny * 2)
    for (let j = 0; j < ny - 1; j++) for (let i = 0, q = j * nx; i < nx - 1; i++, q++) {
      const a = d[q], b = d[q + 1], c = d[q + nx + 1], g = d[q + nx], m = (a < e ? 1 : 0) | (b < e ? 2 : 0) | (c < e ? 4 : 0) | (g < e ? 8 : 0)
      if (!m || m === 15) continue
      const T = 2 * q, L = T + 1, B = T + 2 * nx, R = T + 3, full = a + b + c + g < 4 * e; let s = 0, u = 0
      switch (m) {
        case 1: s = L; u = T; break; case 2: s = T; u = R; break; case 3: s = L; u = R; break; case 4: s = R; u = B; break; case 6: s = T; u = B; break; case 7: s = L; u = B; break
        case 8: s = B; u = L; break; case 9: s = B; u = T; break; case 11: s = B; u = R; break; case 12: s = R; u = L; break; case 13: s = R; u = T; break; case 14: s = T; u = L; break
        case 5: next[R] = full ? T : B; next[L] = full ? B : T; starts.push(R, L); continue
        default: next[T] = full ? L : R; next[B] = full ? R : L; starts.push(T, B); continue
      }
      next[s] = u; starts.push(s)
    }
    for (const s of starts) {
      if (next[s] < 0) continue
      const P = []; let k = s, px = 0, py = 0
      while (k >= 0 && next[k] >= 0) {
        const q = k >> 1, i = q % nx, j = (q - i) / nx, a = d[q], b = k & 1 ? d[q + nx] : d[q + 1], t = (e - a) / (b - a), x = x0 + (k & 1 ? i : i + t) * f, y = y0 + (k & 1 ? j + t : j) * f
        if (P.length) round += Math.hypot(x - px, y - py)
        P.push(x, y); px = x; py = y
        const n = next[k]; next[k] = -1; k = n
      }
      if (P.length > 7) loops.push(P)
    }
    return { loops, round }
  },
}

/* ================================================================== THE SKIN */
const area22 = (X, Y) => { let a = 0; for (let i = 0, k = X.length; i < k; i++) { const j = (i + 1) % k; a += X[i] * Y[j] - X[j] * Y[i] } return a / 2 }
/** n times each value goes towards its two neighbours, round the loop */
const even22 = (V, n) => {
  const k = V.length
  for (let q = 0; q < n; q++) { let p = V[k - 1]; const first = V[0]; for (let i = 0; i < k; i++) { const o = V[i]; V[i] = .25 * p + .5 * o + .25 * (i < k - 1 ? V[i + 1] : first); p = o } }
}
/** A loop with its skin drawn tight: it is walked in even steps, and each point goes towards its neighbours, `times` times. → [x, y, x, y …], .area what is in it */
const skin22 = (P, step, times) => {
  const m = P.length / 2; let all = 0
  for (let i = 0; i < m; i++) { const j = (i + 1) % m; all += Math.hypot(P[2 * j] - P[2 * i], P[2 * j + 1] - P[2 * i + 1]) }
  const k = Math.max(8, Math.round(all / step)), d = all / k, X = new Float32Array(k), Y = new Float32Array(k)
  for (let i = 0, c = 0, s = 0; i < m && c < k; i++) {
    const j = (i + 1) % m, x = P[2 * i], y = P[2 * i + 1], dx = P[2 * j] - x, dy = P[2 * j + 1] - y, l = Math.hypot(dx, dy)
    while (c < k && c * d <= s + l) { const u = l ? (c * d - s) / l : 0; X[c] = x + dx * u; Y[c++] = y + dy * u }
    s += l
    if (i === m - 1) while (c < k) { X[c] = P[0]; Y[c++] = P[1] }
  }
  /* what is thin has tight bends and is drawn less, or its ends would get pointed */
  const was = area22(X, Y), n = Math.max(3, Math.round(Math.min(times, k / 3, times * 2 * Math.abs(was) / all / 13))), ox = X.slice(), oy = Y.slice()
  even22(X, n); even22(Y, n)
  /* a long bend loses a little by that everywhere; it gets that back, so a ring stays exactly where it is. What was sharp (it lost much) stays round */
  for (let i = 0; i < k; i++) { const u = ox[i] - X[i], v = oy[i] - Y[i], w = 1 - smooth19(.45, 1.5, Math.hypot(u, v)); ox[i] = u * w; oy[i] = v * w }
  even22(ox, n); even22(oy, n)
  for (let i = 0; i < k; i++) { X[i] += ox[i]; Y[i] += oy[i] }
  /* what is in it stays in it: what the tips lost is given back all round */
  const z = clamp((was - area22(X, Y)) / all, -2.5, 2.5), out = new Array(2 * k)
  for (let i = 0; i < k; i++) { const h = (i + k - 1) % k, j = (i + 1) % k, dx = X[j] - X[h], dy = Y[j] - Y[h], l = Math.hypot(dx, dy) || 1; out[2 * i] = X[i] + dy / l * z; out[2 * i + 1] = Y[i] - dx / l * z }
  for (let i = 0; i < k; i++) { X[i] = out[2 * i]; Y[i] = out[2 * i + 1] }
  out.area = area22(X, Y); return out
}
/** All loops as one path, each point a bend from the middle of one side to the middle of the next, and filled */
const pour22 = (g, loops) => {
  g.beginPath()
  for (const p of loops) {
    const n = p.length; g.moveTo((p[n - 2] + p[0]) / 2, (p[n - 1] + p[1]) / 2)
    for (let i = 0; i < n; i += 2) { const j = (i + 2) % n; g.quadraticCurveTo(p[i], p[i + 1], (p[i] + p[j]) / 2, (p[i + 1] + p[j + 1]) / 2) }
  }
  g.fill()
}

// Version 22, the ring as a liquid (610, 612, 614): one body of it, never a drawing of one.
//
//   const l = liquid22({ …LIQSIZE22[28] })      l.set('think')   l.push(loudness)   l.load(.4)   l.step(dt)   l.draw(g, x, y, size, colour)   l.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, hand (in a key), and sign (on a tile, at last: it becomes the sign that will stand there)
//
// WHAT IT IS. Three pieces of thread lie on a circle one behind the other. Each has half a length (l) and a gap (g) to the next. No gap anywhere: a ring. That is all a state says; everything goes there on
// springs from where it is, so any state can come after any other, at any moment. From it follows by itself:
//   how thick a piece is      from its third of the liquid and its length: short is thick, long is thin (thick())
//   what parts                a gap that opens is a thread that gets thin; longer than 1.15 (ra + rb) + 9 it snaps, and both ends flow back in 0.18 s
//   what meets                two ends that touch hold on to each other and are one body 0.24 s later (GAP.fuse); then they have one shape, thick at its head and thin at its tail
//   what runs through it      a wave along the ring (the voice, a drop that left, a drop that came): one line of springs, 96 of them
// Then it is laid into the field as round discs, traced, and its skin is drawn tight (field22.js). The area is measured each time and what is missing is given back: there is never more or less of it.
//
// All lengths on a ring of 132, all angles from the top and to the right.
'use strict'
const LIQ22 = {
  R: 62, T: 3.75, //                              the middle of the thread from the ring's middle; half as thick is it
  FINE: 1.2, SKIN: [2.2, 16], //                  the field has a place every 1.2; the skin is walked in steps of 2.2 and drawn tight 16 times
  SWELL: .35, SLOW: .95, DOWN: .3, //             at rest a swell runs round: so much thicker (of T), so fast (rad/s; once in 6.6 s), so much faster downhill
  WAVE: { NODES: 96, SPEED: 5.2, GONE: 1.1, SOFT: .0026, HIGH: 1.33, OUT: 2.6 }, // how fast a wave runs (rad/s: from the top to the foot in 0.6 s), how soon it is gone (1/s), how high the loudest is (of T) and how far it goes out
  LOBES: { OUT: 3.4, HIGH: [4.2, 3.6, 2.2], K: [[.34, .42], [.30, .42], [.26, .42]] }, // speaking: all of it goes out by that, and gives in two, three and four places by these; their springs
  THINK: { ROUND: 1.9, TURN: 2.2, LONG: [.05, .47, .2], LEAN: [.42, .26], FUSE: .24 }, // it goes round (rad/s); how fast the three take turns; half as long is a drop that waits, and so much longer one that runs (rad), and one of two by that; its head thicker by, waiting and running
  FILM: 1.05, //                                  loading: half as thick is what is left of the ring where it is empty
  SIGN: ['T', 'tide'], DROP: 90, EACH: .33, //     building: what it makes, first and then; how much liquid a drop has; one falls so long after the other (s)
  STROKES: null, PEN: 6.2, //                     on a tile, at last: the strokes of the sign that will stand there, and how thick they are (paths on 100)
  HANG: 11.5, FALLS: 1500, //                     waiting: how large the drop at its foot is; how fast something falls (1/s²)
  STILL: { idle: 1, listen: .84, think: 1, speak: 1.3, build: 4.9, load: 2.5, done: .8, fail: 1.2, ask: 2.2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same ring for its smaller places: thicker, looked at less closely, its swell higher, and what is left of an empty one never thinner than the glass can show */
const LIQSIZE22 = {
  20: { R: 56, T: 8.4, FINE: 2.4, SKIN: [3.6, 7], SWELL: .5, FILM: 3.4, WAVE: { ...LIQ22.WAVE, HIGH: .9 } },
  24: { R: 57, T: 7.4, FINE: 2.2, SKIN: [3.4, 8], SWELL: .48, FILM: 2.9, WAVE: { ...LIQ22.WAVE, HIGH: .95 } },
  28: { R: 58, T: 6.6, FINE: 2, SKIN: [3.2, 9], SWELL: .45, FILM: 2.5, WAVE: { ...LIQ22.WAVE, HIGH: 1 } },
  48: { R: 60, T: 5.1, FINE: 1.6, SKIN: [2.6, 12], SWELL: .4, FILM: 1.7, WAVE: { ...LIQ22.WAVE, HIGH: 1.15 }, SIGN: ['small'], DROP: 165, EACH: .55 },
}
/** WHAT IT MAKES: the places its liquid goes to, in this order, and which of them hang together (from the one that is there to the one that comes).
 *  It drips from the top of the ring onto the letter, and the letter grows from there, where its strokes meet: down, left, down, right, in turns, so it is that letter from the fifth drop on. (First the drops came from all
 *  sides: two of them beside each other in a ring are eyes, whatever they are for.) A sign has the same places as the letter, only elsewhere: so the letter an app has at first flows into its sign.
 *  lets: this place comes off the first one then */
const MADE22 = {
  T: { drops: [[0, -22], [0, -12.5], [-10.5, -22], [0, -3.5], [10.5, -22], [0, 5.5], [-21, -22], [0, 14.5], [21, -22], [0, 23.5]], links: [[0, 1], [0, 2], [1, 3], [0, 4], [3, 5], [2, 6], [5, 7], [4, 8], [7, 9]], lets: 1 },
  tide: { drops: [[0, -9], [-25, 11], [-12.5, -18], [-12.5, 3], [12.5, -3], [0, 12], [-25, -10], [12.5, 18], [25, -12], [25, 9]] },
  small: { drops: [[0, -21], [0, -6], [-20, -21], [0, 9], [20, -21], [0, 24]], links: [[0, 1], [0, 2], [1, 3], [0, 4], [3, 5]] }, // on a tile (48): six large ones, and it stays a letter
}

const liquid22 = (o = {}) => {
  const C = { ...LIQ22, ...o }, PI = Math.PI, ALL = 4 * PI * C.R * C.T, THIRD = TAU22 / 6 // how much of it there is; half of a piece when three of them are the ring
  let mode = 'idle', at = 0, t = 0, gone = 1 / 60, level = 0, loud = 0, was = 0, said = 0, share = 0
  let turn = 0, speed = C.SLOW, phase = 0, once = 0, filmed = false, from = [THIRD, THIRD, THIRD], lift = 0, lines = null, seed = 11
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647

  /* ---------------------------------------------------------------- everything that moves, each on its spring */
  const P = {
    l0: sp22(THIRD), l1: sp22(THIRD), l2: sp22(THIRD), g0: sp22(0), g1: sp22(0), //    half the length of each piece, the gaps behind the first and the second (the third is what is left of the circle)
    off: sp22(0, [.6, 1]), //                                                          so far from where it should be is all of it when a state begins; it goes to 0
    swell: sp22(1, [.9, 1]), full: sp22(1, [.7, .8]), reach: sp22(0, [.5, 1]), //      the swell; how much of the ring is full; how far the film reaches from what is full (rad)
    fall: sp22(0), foot: sp22(0), //                                                   done: how far the top and the foot of the ring have run to its middle
    flat: sp22(0), rim: sp22(0), belly: sp22(0), //                                    failed: how flat it lies, how thick its ends are, how high its middle is
    hang: sp22(0, [.5, .8]), drip: sp22(0, [.4, 1]), //                                waiting: whether something hangs at its foot, and how long it has got
    push: sp22(0, [.26, .6]), x2: sp22(0, C.LOBES.K[0]), y2: sp22(0, C.LOBES.K[0]), x3: sp22(0, C.LOBES.K[1]), y3: sp22(0, C.LOBES.K[1]), x4: sp22(0, C.LOBES.K[2]), y4: sp22(0, C.LOBES.K[2]),
    one: sp22(0, [.44, .9]), take: sp22(0, [.3, 1]), //                                what it made runs together to one drop; the ring takes that in
    writes: sp22(0, [.56, .9]), //                                                      how far the full drop has run out into the strokes of the sign
    squash: sp22(0, [.4, .3]), dy: sp22(0, [.42, .5]), ox: sp22(0, [.44, .34]), oy: sp22(0, [.44, .34]), // it gives; it dips; a finger pushed it
  }
  const to = (l, k) => { for (const n in l) { P[n].to = l[n]; if (k) P[n].k = k } }
  const angle = [0, TAU22 / 3, 2 * TAU22 / 3], runs = [0, 0, 0], lean = [0, 0, 0], R3 = [C.T, C.T, C.T] // of each piece: where its middle is, how fast it goes, how much thicker its head is, how thick it is
  /* the gap behind each piece. held: what lies on both sides is one body however far it is pulled; torn: how long ago its thread snapped, long: how long that was; fuse: how much the two are one shape */
  const GAP = [0, 1, 2].map(() => ({ g: 0, held: true, open: false, torn: 9, long: 0, was: 0, snap: 20, fuse: sp22(1, [C.THINK.FUSE, 1]) }))
  const sum3 = () => P.l0.v + P.l1.v + P.l2.v, LOBE = [2, 3, 4].map((n) => ({ n, a: .4 * n, k: .6 }))

  /* ---------------------------------------------------------------- the wave in it */
  const N = C.WAVE.NODES, STEP = TAU22 / N, U = new Float32Array(N), V = new Float32Array(N)
  /** something happens at an angle: a wave leaves it to both sides */
  const kick = (a, by, wide = .22) => { for (let i = 0; i < N; i++) { const x = wrap22(i * STEP - a) / wide; if (x > -3 && x < 3) V[i] += by * Math.exp(-x * x) } }
  const wave = (a) => { const x = ((a / STEP) % N + N) % N, i = Math.floor(x), f = x - i; return U[i % N] * (1 - f) + U[(i + 1) % N] * f }
  const waves = (dt, hears) => {
    const { SPEED, GONE, SOFT } = C.WAVE, n = Math.max(1, Math.ceil(dt / .0066)), h = dt / n, k = (SPEED / STEP) ** 2
    for (let s = 0; s < n; s++) {
      for (let i = 0; i < N; i++) {
        const l = (i + N - 1) % N, r = (i + 1) % N
        V[i] += (k * (U[l] + U[r] - 2 * U[i]) - GONE * V[i]) * h
        V[i] += SOFT * k * (V[l] + V[r] - 2 * V[i]) * h
      }
      for (let i = 0; i < N; i++) U[i] += V[i] * h
      /* a voice holds the top of the ring where it is as loud as that (it takes hold in 0.2 s) */
      if (hears) for (let i = -4; i <= 4; i++) { const n = (i + N) % N, k = Math.min(1, h * 150 * hears * Math.exp(-(i * i) / 7)); U[n] += (loud - U[n]) * k; V[n] *= 1 - k }
    }
    /* a wave brings no liquid with it: what it is higher here it is lower elsewhere */
    let u = 0, v = 0; for (let i = 0; i < N; i++) { u += U[i]; v += V[i] }
    const k0 = part22(7, dt) / N; for (let i = 0; i < N; i++) { U[i] -= u * k0; V[i] -= v * k0 }
  }

  /* ---------------------------------------------------------------- what it makes. fly: the drops on their way, at: the places that are there already (each on springs: where it is, how much of it), y, v: when it falls */
  const B = { as: '', n: 0, wait: 0, t: 0, fly: [], at: [], cut: false, leaves: false, y: 0, v: 0, sign: false }, BUD = .36, FALL = .3 // a drop grows out of the ring so long, and falls so long
  const r0 = Math.sqrt(C.DROP / PI) // a drop's radius
  /** where a drop on its way is: [x, y, its radius, and its tail]. It hangs from the ring's inside, its neck snaps, it falls, and comes to the letter at its first place */
  const falls = (d) => {
    const s = Math.sin(d.a), c = -Math.cos(d.a), OUT = 13, R = C.R - 1; if (d.t < BUD) { const q = glide22(Math.max(0, d.t / BUD)); return [(R - OUT * q) * s, (R - OUT * q) * c, r0 * (.45 + .55 * Math.sqrt(q)), s * 5 * q, c * 5 * q] }
    const w = clamp((d.t - BUD) / FALL, 0, 1), J = B.at[0], [jx, jy] = J && d.i ? [J.x.v, J.y.v] : MADE22[C.SIGN[0]].drops[0], ax = (R - OUT) * s, ay = (R - OUT) * c, dx = jx - ax, dy = jy - ay, l = Math.hypot(dx, dy) || 1, long = 5 * (1 - smooth19(0, .6, w))
    return [ax + dx * w, ay + dy * w * w, Math.sqrt(Math.max(1, r0 * r0 - long * r0 * .5)), -dx / l * long, -dy / l * long]
  }
  const begin = () => { Object.assign(B, { as: '', n: 0, wait: .12, t: 0, fly: [], at: [], cut: false, leaves: false, y: 0, v: 0 }); for (const k of ['one', 'take']) P[k].v = P[k].to = P[k].s = 0 }
  /** what is made goes: all of it runs together to one drop, and that falls into the ring's foot (or, if the ring itself runs together, is in the middle of it) */
  const leave = () => {
    B.leaves = true; B.v = 0; P.one.to = 1
    B.fly = B.fly.filter((d) => { if (d.lands) return true; if (d.t < BUD) { d.back = true; return true } const [x, y] = falls(d); B.at[d.i] = { x: sp22(x, [.4, .9]), y: sp22(y, [.4, .9]), g: sp22(1), loose: true }; return false })
  }
  const making = (dt) => {
    for (const d of B.fly) {
      if (d.back) { d.t -= dt; continue }
      const was = d.t; d.t += dt
      if (was < BUD && d.t >= BUD) kick(d.a, -2.6, .2) // it has left: the ring swings
      if (d.lands || d.t < BUD + FALL * (d.i ? .78 : .9)) continue
      /* the first one is caught, and swings a little where it is; the others touch the letter, which gives, and flow into it */
      d.lands = true; const [x, y] = d.i ? [d.x, d.y] : falls(d), q = B.at[d.i] = { x: sp22(x, [.5, .8]), y: sp22(y, [.5, .7]), g: sp22(d.i ? 0 : 1, [.24, .75]) }; Object.assign(q.x, { to: d.x }); q.y.to = d.y; q.g.to = 1
      if (d.i) { for (const o of B.at) if (o && o !== q) o.y.s += 40 } else { q.y.s = 150; d.t = 9 }
    }
    B.fly = B.fly.filter((d) => d.t > 0 && d.t < BUD + FALL + .3)
    if (B.leaves) {
      for (const q of B.at) if (q) { q.x.k = q.y.k = [.4, .95]; q.x.to = q.y.to = 0; q.g.to = 1 }
      if (mode === 'done' || mode === 'sign') { if (!P.take.to && C.R * (1 - (P.fall.v + P.foot.v) / 2) < 11) { P.take.v = P.take.to = 1; P.take.s = 0 } }
      else if (P.one.v > .9) { B.v += C.FALLS * dt; B.y += B.v * dt; if (B.y > C.R - 14 && !P.take.to) { P.take.to = 1; kick(PI, 9, .34) } B.y = Math.min(B.y, C.R + 1) }
    }
    for (const q of B.at) if (q) { run22(q.x, dt); run22(q.y, dt); run22(q.g, dt) }
  }

  /* ---------------------------------------------------------------- THE STATES. Each says where everything shall go, and how fast it turns (rad/s) */
  const ring = (k = [.55, .9]) => to({ l0: THIRD, l1: THIRD, l2: THIRD, g0: 0, g1: 0 }, k)
  const upright = () => { to({ fall: 0, foot: 0 }, [.62, .62]); to({ flat: 0 }, [.5, .9]); to({ rim: 0, belly: 0 }) }
  /** A gap between two drops: it is decided, never hovering. Nearer than they are thick they go the rest by themselves, and they part only once they shall be far enough apart */
  const apart = (g, k) => { const q = GAP[k], r = (R3[k] + R3[(k + 1) % 3]) / C.R; if (q.open ? g < 1.05 * r : g > 1.35 * r) q.open = !q.open; return q.open ? g : 0 }
  const STATES = {
    idle() { ring(); upright(); to({ swell: 1 }); return C.SLOW },
    hand() { ring(); upright(); to({ swell: 1.4 }); return TAU22 / 2.6 },
    /* your voice comes in at the top and runs down both sides (waves) */
    listen() { ring(); upright(); to({ swell: 0 }); return C.SLOW },
    /* her words push it from inside; each word another place gives */
    speak(dt) {
      ring(); upright(); to({ swell: .25, push: loud }); const up = loud - was; was = loud; said += dt
      if (up > .02 && said > .15) { said = 0; for (const q of LOBE) { q.a += (.5 + rnd()) * 2 / q.n; q.k = [.55, .5, .3][q.n - 2] + .5 * rnd() } }
      for (const q of LOBE) { P['x' + q.n].to = loud * q.k * Math.cos(q.n * q.a); P['y' + q.n].to = loud * q.k * Math.sin(q.n * q.a) }
      return C.SLOW
    },
    /* the three part and chase each other: who runs is long, who waits is round. The gaps take turns, each closed for about a third of the time, and neither their pace nor their share is ever quite the same */
    think(dt) {
      upright(); to({ swell: 0 }); const { ROUND, TURN, LONG } = C.THINK, k0 = [0, 1, 2]
      phase += dt * (TURN + .35 * Math.sin(t * .71))
      const base = .62 + .2 * Math.sin(t * .53 + 1), wish = k0.map((k) => { const x = phase - k * TAU22 / 3; return Math.max(0, base + Math.cos(x + .35 * Math.sin(x))) ** 1.5 }), all = wish[0] + wish[1] + wish[2], free = TAU22 - 2 * sum3()
      const fused = (k) => (GAP[k].open ? 0 : GAP[k].fuse.v), long = (k) => (LONG[0] + LONG[1] * clamp((runs[k] - .8) / 3, 0, 1)) * (1 + LONG[2] * Math.max(fused(k), fused((k + 2) % 3)))
      to({ l0: long(0), l1: long(1), l2: long(2) }, [.55, .8])
      const g = wish.map((v, k) => apart(free * v / all, k)), sum = g[0] + g[1] + g[2] || 1
      to({ g0: free * g[0] / sum, g1: free * g[1] / sum }, [.3 + .3 * (1 - Math.min(1, at / .6)), 1]); return ROUND
    },
    /* as much of it is full as there is; the front leans forward (lean), the film stays where it is empty */
    load() {
      upright(); to({ swell: 0, reach: 3.3 }); const p = P.full.v, ends = 2 * R3[2] / C.R * (1 - smooth19(.93, 1, p)), half = Math.max(.02, (TAU22 * p - ends) / 2)
      to({ l0: half / 3, l1: half / 3, l2: half / 3, g0: 0, g1: 0 }, [.12, 1]); return C.SLOW
    },
    /* a drop hangs at its foot: it gets longer (2.2 s), trembles, does not fall, and is pulled up again */
    ask() {
      ring(); upright(); to({ swell: .3, hang: sum3() > 2.95 && P.foot.v < .15 ? 1 : 0 }); const ALL = 3.4, n = Math.floor(at / ALL) + 1, u = at / ALL % 1, down = u >= .14 && u < .8
      if (u >= .8 && once !== n) { once = n; P.drip.s -= 4; kick(PI, 5, .3) }
      const long = down ? glide22((u - .14) / .66) ** .8 : 0, shakes = u > .66 && u < .8 ? .03 * Math.sin(at * 46) * smooth19(.66, .74, u) : 0
      to({ drip: long + shakes }, down ? [.2, 1] : [.44, .5]); return .5
    },
    /* it breathes in, runs together to one full drop, the top a little sooner than the foot, gives once under its weight, and opens again */
    done() {
      ring([.3, 1]); to({ swell: 0, rim: 0, belly: 0 }); to({ flat: 0 }, [.34, 1])
      if (B.leaves && !P.take.to && (P.one.v < .9 || B.at.some((q) => q && Math.hypot(q.x.v, q.y.v) > 1.5))) at = Math.min(at, .13) // what it made first gets one drop itself, in the middle
      if (at < .13) to({ fall: -.05, foot: -.05 }, [.3, 1])
      else if (at < 1.2) { to({ fall: 1 }, [.46, 1]); to({ foot: 1 }, [.58, 1]); if (!once && (P.fall.v + P.foot.v) / 2 > .74) { once = 1; P.squash.s += 2.3; P.dy.s += 90 } }
      else { upright(); to({ swell: smooth19(1.6, 2.4, at) }) }
      return C.SLOW
    },
    /* all of it runs together, parts into the strokes of the sign, and runs out in them */
    sign() { ring([.3, 1]); to({ swell: 0, rim: 0, belly: 0 }); to({ flat: 0, fall: 1, foot: 1 }, [.34, 1]); if (C.R * (1 - (P.fall.v + P.foot.v) / 2) < 6 && P.take.v === P.take.to) B.sign = true; if (B.sign) to({ writes: 1 }); return C.SLOW },
    /* it lets go at the top, runs down both sides (0.62 s, ever faster), lies flat, tries once (at 1.35), and at 2.1 pulls itself up again and closes */
    fail() {
      to({ swell: 0, g0: 0, g1: 0 }, [.3, 1]); const DOWN = .62, UP = 2.1, LIES = .25, all = (v, k) => to({ l0: v, l1: v, l2: v }, k)
      if (at < DOWN) {
        const u = at / DOWN, q = u * u * (1.6 - .6 * u)
        to({ l0: mix(from[0], LIES, q), l1: mix(from[1], LIES, q), l2: mix(from[2], LIES, q) }, [.1, 1]); to({ rim: .5 }, [.3, 1]); to({ flat: smooth19(.55, 1, u) }, [.16, 1])
      } else if (at < UP) {
        if (!once) { once = 1; for (const k of ['l0', 'l1', 'l2']) P[k].s = .55 } // it lands, and runs on a little to both sides
        const tries = at > 1.35 && at < 1.62; all(tries ? .19 : LIES, tries ? [.3, .8] : [.36, .38]); to({ rim: 0, belly: tries ? 1.1 : .9 }, [.3, .8]); to({ flat: 1 }, [.2, 1])
      } else {
        all(THIRD, [.85, .82]); to({ rim: .35 * (1 - smooth19(UP + .3, UP + .7, at)), belly: 0 }, [.3, 1]); to({ flat: 0 }, [.42, .9])
        if (once === 1 && GAP[2].held && at > UP + .2) { once = 2; kick(0, 4, .3) }
      }
      return C.SLOW
    },
    /* it drips: one drop after the other falls from its top onto the letter, which grows by that, and the ring gets thinner by as much. Then the letter flows into the sign */
    build(dt) {
      ring(); upright(); to({ swell: .5 }); const S = MADE22[C.SIGN[0]].drops, next = C.SIGN[1]; B.wait -= dt; B.t += dt
      if (B.leaves) { if (P.take.v > .98 && B.wait <= 0) begin(); return C.SLOW * .7 }
      if (B.n < S.length) {
        if (B.wait <= 0) {
          const [x, y] = S[B.n]; B.fly.push({ i: B.n++, a: .16 * (rnd() - .5), x, y, t: 0 }); B.wait = C.EACH * (.88 + .24 * rnd()); B.t = 0
        }
      } else if (B.t > 1.9 && next && B.as !== next) { B.as = next; MADE22[next].drops.forEach(([x, y], i) => { const q = B.at[i]; if (q) { q.x.k = q.y.k = [.62 + .05 * Math.abs(x) / 25, .72]; q.x.to = x; q.y.to = y } }) }
      else if (B.t > 5.2) { leave(); B.wait = 1.6 }
      return C.SLOW * .7
    },
  }
  /** The strokes of the sign it becomes: each as points with how far along they are, and its middle, from where it runs out to both sides */
  const STROKES = (C.STROKES || []).map((d) => {
    const p = strokes22(d).map(([x, y]) => [x * 1.32, y * 1.32]), s = [0]; for (let i = 1; i < p.length; i++) s.push(s[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]))
    const at = (l) => { let i = 1; while (i < p.length - 1 && s[i] < l) i++; const u = clamp((l - s[i - 1]) / (s[i] - s[i - 1] || 1), 0, 1); return [mix(p[i - 1][0], p[i][0], u), mix(p[i - 1][1], p[i][1], u)] }, long = s[s.length - 1]
    return { long, mid: at(long / 2), part: (a, b) => { const n = Math.max(1, Math.ceil((b - a) / 3)); return Array.from({ length: n + 1 }, (_, i) => at(a + (b - a) * i / n)) } }
  })
  /** where the middle of the second piece shall be: all three are laid from there */
  const middle = () => {
    const { l0, l1, l2, g0, g1 } = P
    if (mode === 'load') return R3[0] / C.R * (1 - smooth19(.93, 1, P.full.v)) + 2 * l0.v + g0.v + l1.v // the tail stands at the top
    if (mode === 'fail') return PI - (l0.v - l2.v)
    return turn - ((l1.v + g1.v + l2.v) - (l0.v + g0.v + l1.v)) / 3
  }
  const set = (m) => {
    if (m === mode) return
    const was = mode, stood = angle[1], whole = TAU22 - 2 * sum3() < .02; mode = m; at = 0; once = 0; from = [P.l0.v, P.l1.v, P.l2.v]
    if (whole) P.off.v = P.off.s = 0 // a whole ring has no seam: the pieces may lie anywhere in it
    else { P.off.v = wrap22(stood - middle()); P.off.s = clamp(runs[1], -4, 4) }
    if (m === 'think') phase = 1.2
    if (m === 'load') { P.full.v = 1; P.full.s = 0; P.full.to = share } else P.full.to = 1
    if (m === 'build') begin(); else if (was === 'build') leave()
  }

  const step = (dt) => {
    dt = Math.min(.05, Math.max(0, dt)); if (!dt) return
    gone = dt; t += dt; at += dt; loud += (level - loud) * part22(level > loud ? 26 : 9, dt); level *= Math.exp(-dt * 7)
    const want = (STATES[mode] || STATES.idle)(dt)
    if (mode !== 'ask') to({ hang: 0, drip: 0 })
    if (B.sign && mode !== 'sign') {
      /* from the sign back into the full drop first, and only then into what is next */
      at = 0; to({ writes: 0 }); for (const [n, v] of [['fall', 1], ['foot', 1], ['l0', THIRD], ['l1', THIRD], ['l2', THIRD], ['g0', 0], ['g1', 0], ['hang', 0], ['drip', 0]]) Object.assign(P[n], { v, to: v, s: 0 })
      for (const q of GAP) { q.held = true; q.open = false; q.fuse.v = q.fuse.to = 1 } if (P.writes.v < .04) B.sign = false
    }
    if (mode !== 'speak') to({ push: 0, x2: 0, y2: 0, x3: 0, y3: 0, x4: 0, y4: 0 })
    /* the film stays until the ring is full again and hides it; drops draw it in */
    if (mode === 'load') filmed = true
    else if (filmed) { if (sum3() > PI - .02) { filmed = false; P.reach.v = P.reach.to = P.reach.s = 0 } else P.reach.to = ['think', 'fail', 'done'].includes(mode) ? 0 : 3.3 }
    speed += (want - speed) * part22(3, dt); turn += speed * dt
    for (const n in P) run22(P[n], dt)
    waves(dt, mode === 'listen' ? smooth19(0, .2, at) ** 2 : 0)
    const { l0, l1, l2, g0, g1 } = P, a1 = middle() + P.off.v, now = [a1 - l1.v - g0.v - l0.v, a1, a1 + l1.v + g1.v + l2.v], [L0, L1] = C.THINK.LEAN
    for (let k = 0; k < 3; k++) {
      runs[k] += (clamp(wrap22(now[k] - angle[k]) / dt, -9, 9) - runs[k]) * part22(12, dt); angle[k] = now[k]
      const head = mode === 'load' ? .22 * (1 - smooth19(.86, .97, P.full.v)) : mode === 'think' ? L0 + L1 * clamp((runs[k] - .5) / 3, 0, 1) : 0; lean[k] += (head - lean[k]) * part22(6, dt)
    }
    /* what holds, what snaps, what has met */
    const Rm = C.R * (1 - (P.fall.v + P.foot.v) / 2), left = [g0.v, g1.v, TAU22 - 2 * sum3() - g0.v - g1.v]
    GAP.forEach((q, k) => {
      q.g = Math.max(0, left[k]); const G = q.g * Rm, a = R3[k], b = R3[(k + 1) % 3], closes = G < q.was
      if (q.held) { q.snap = 1.15 * (a + b) + 9; if (G > q.snap) { q.held = false; q.torn = 0; q.long = G } }
      else { q.torn += dt; if (closes && G < a + b + .6) q.held = true }
      q.fuse.to = q.held && (closes || G < .9 * Math.min(a, b)) ? 1 : 0; q.was = G; run22(q.fuse, dt)
    })
    making(dt); weigh(); lines = null
  }

  /* ---------------------------------------------------------------- how much of it is where: what it made, the drops on their way, what hangs at its foot; the ring has the rest. So thick is each piece */
  const H = { half: [], Rm: C.R, made: 0, mine: ALL, hangs: 0, film: 0 }
  /** half as thick is `much` of it when it is `long` and has so many round ends (each half a disc) */
  const thick = (much, long, ends) => { const b = 2 * long, c = PI * ends / 2; return ends < .02 ? much / Math.max(b, .01) : (-b + Math.sqrt(b * b + 4 * c * much)) / (2 * c) }
  const weigh = () => {
    H.half = [P.l0.v, P.l1.v, P.l2.v].map((l) => Math.max(.004, l)); H.Rm = Math.max(.01, C.R * (1 - (P.fall.v + P.foot.v) / 2)); H.hangs = C.HANG * Math.sqrt(clamp(P.hang.v, 0, 1.2)); H.film = P.reach.v > .02 ? C.FILM : 0
    H.made = C.DROP * B.at.reduce((a, q) => a + (q ? clamp(q.g.v, 0, 1) : 0), 0) * (1 - clamp(P.take.v, 0, 1)); const flies = C.DROP * B.fly.reduce((a, d) => a + (d.t < BUD ? smooth19(0, BUD, d.t) : d.lands ? 1 - clamp(B.at[d.i].g.v, 0, 1) : 1), 0)
    H.mine = ALL * mix(1, .4 + .6 * P.full.v, clamp(P.reach.v / 3, 0, 1)) - H.made - flies - PI * H.hangs * H.hangs; const free = GAP.map((q) => 1 - clamp(q.fuse.v, 0, 1)); for (let k = 0; k < 3; k++) R3[k] = Math.min(31, thick(H.mine / 3, 2 * H.half[k] * H.Rm, free[(k + 2) % 3] + free[k]))
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW: discs, field, line, skin */
  const shape = () => {
    const F = FIELD22, { half, Rm, made, mine, hangs, film } = H, { flat, rim, belly, hang, drip, push, x2, y2, x3, y3, x4, y4 } = P
    const least = GAP.every((q) => q.held && q.fuse.v > .9) ? C.FILM - lift : .5 // however loud she is, a ring does not tear
    /** a disc of the thread at an angle: where it is, how thick it is there. Here comes in what the whole ring does: the swell, the wave, her words, what hangs, how it lies flat */
    const disc = (a, r) => {
      const x = wrap22(a - PI), u = wave(a), [H2, H3, H4] = C.LOBES.HIGH, out = push.v * C.LOBES.OUT, lobe = H2 * (x2.v * Math.cos(2 * a) + y2.v * Math.sin(2 * a)) + H3 * (x3.v * Math.cos(3 * a) + y3.v * Math.sin(3 * a)) + H4 * (x4.v * Math.cos(4 * a) + y4.v * Math.sin(4 * a))
      const swell = ((1 + Math.cos(wrap22(a - turn + C.DOWN * Math.cos(turn)))) / 2) ** 1.6 - .36, heavy = hang.v ? 1.5 * Math.exp(-x * x * 1.6) + 2.2 * Math.exp(-x * x * 14) : 0
      const thickness = Math.max(least, r + C.SWELL * C.T * P.swell.v * swell + C.WAVE.HIGH * C.T * (u > 0 ? u : .44 * u) + .5 * lobe + hang.v * (heavy - .6))
      const R = C.R * (1 - mix(P.foot.v, P.fall.v, (1 + Math.cos(a)) / 2)) + C.WAVE.OUT * u + out + lobe + .6 * Math.sin(t * 1.5) * (Rm / C.R) + hang.v * (.8 + heavy), X = R * Math.sin(a), Y = -R * Math.cos(a), f = clamp(flat.v, 0, 1.2)
      if (f < .001) return [X, Y, thickness]
      const along = Math.abs(x) < 2.4 ? x : Math.sign(x) * (PI - Math.abs(x)) * 3.24 // flat: the thread straightens out and stands on the table (what is over the top comes back to the middle)
      return [mix(X, -along * Math.max(Rm, C.R * .3), f), mix(Y, C.R + C.T - thickness, f), thickness]
    }
    const own = (k, u) => R3[k] * (1 + lean[k] * smooth19(.1, 1.3, half[k] * Rm / R3[k]) * (2 * bend22(u) - 1)) // a piece by itself, from its tail (0) to its head (1); a short one is only round

    /** Pieces that hang together, one behind the other, as discs [angle, half as thick, which of them, whether it lies in the thread behind it]. closed: all three, and the first is behind the last */
    const thread = (ks, closed) => {
      const D = [], last = ks.length - 1
      ks.forEach((k, n) => {
        const l = half[k], m = Math.max(1, Math.ceil(2 * l * Rm / 3.6)); let a = angle[k]; if (D.length) while (a < D[D.length - 1][0] - 1) a += TAU22
        for (let i = 0; i <= m; i++) D.push([a - l + 2 * l * i / m, own(k, i / m), n, false])
        const q = GAP[k], G = q.g * Rm; if ((n === last && !closed) || G <= .4) return
        /* the thread between two that part: wide at both ends, thinnest in the middle, thinner the longer it is */
        const x = clamp(G / q.snap, 0, 1), ra = own(k, 1), rb = own((k + 1) % 3, 0), thin = Math.min(ra, rb) * (1 - x) ** 1.15 + .4, p = 2 + 1.4 * x, c = Math.max(2, Math.ceil(G / 3))
        for (let i = 1; i < c; i++) { const u = i / c; D.push([a + l + q.g * u, thin + (ra - thin) * (1 - u) ** p + (rb - thin) * u ** p, n, true]) }
      })
      if (!last) return D
      /* Some of them are one shape already, each two as much as they have fused. So every way it can be counts, each as much as it is so */
      const fuse = (closed ? ks : ks.slice(0, -1)).map((k) => clamp(GAP[k].fuse.v, 0, 1)), sum = new Float32Array(D.length), begins = [], ends = []
      ks.forEach((k, n) => { let a = angle[k]; while (n && a - half[k] < ends[n - 1] - 1) a += TAU22; begins.push(a - half[k]); ends.push(a + half[k]) })
      for (let way = 0; way < 1 << fuse.length; way++) {
        const so = fuse.reduce((w, f, i) => w * (way >> i & 1 ? f : 1 - f), 1); if (so < .002) continue
        if (closed && way === (1 << fuse.length) - 1) {
          /* the whole ring; once the hole in it is closed (by itself, or by what it made) it is one full drop */
          const R = Rm + push.v * C.LOBES.OUT, open = mine / (4 * PI * R), inside = made > 1 && P.one.v > .8 ? Math.sqrt(made / PI) : 0, r = R - open < inside ? Math.sqrt((mine + made) / PI) - R : open
          for (let j = 0; j < D.length; j++) sum[j] += so * r; continue
        }
        for (let i = 0, j; i <= last; i = j + 1) {
          j = i; while (j < last && way >> j & 1) j++
          const r = j > i ? thick(mine * (j - i + 1) / 3, (ends[j] - begins[i]) * Rm, 2) : 0, head = lean[ks[j]]
          D.forEach(([a, mine1, n, between], q) => {
            if (n < i || n > j) return
            if (i === j || (n === j && between)) { sum[q] += so * mine1; return }
            const u = clamp((a - begins[i]) / Math.max(1e-4, ends[j] - begins[i]), 0, 1), v = Math.abs(2 * u - 1)
            sum[q] += so * r * (1 + head * (2 * bend22(u) - 1)) * (1 + rim.v * (v ** 6 - .15) + belly.v * (1.3 * Math.sqrt(1 - .7 * v * v) - 1.03))
          })
        }
      }
      /* it evens itself out along the way, as much as it is one; its two ends stay as they are */
      const most = Math.max(...sum), much = smooth19(0, .5, Math.min(...fuse)), V = Float32Array.from(sum), L = V.length
      if (much > .001) for (let i = Math.min(14, Math.ceil(most * most / 22) + 2); i > 0; i--) { let p = V[L - 1]; const first = V[0]; for (let j = 0; j < L; j++) { const o = V[j]; if (closed || (j && j < L - 1)) V[j] = .25 * p + .5 * o + .25 * (j < L - 1 ? V[j + 1] : first); p = o } }
      D.forEach((d, i) => (d[1] = mix(sum[i], V[i], much))); return D
    }
    /** the end of a thread that has snapped flows back into its drop: at the head of piece k, or at the tail of the next */
    const flowsBack = (k, head, r) => {
      const q = GAP[k], s = 1 - Math.min(1, q.torn / .18); if (s <= 0) return []
      const n = (k + 1) % 3, long = s * s * q.long * .5 / Rm, a = head ? angle[k] + half[k] : angle[n] - half[n], low = mix(r * .5, 1.2, s), D = []
      for (let i = 1; i <= 6; i++) { const u = i / 6; D.push([a + (head ? 1 : -1) * long * u, low + (r - low) * (1 - u) ** 1.8]) }
      return head ? D : D.reverse()
    }
    const lay = (D, closed) => { const Q = D.map((d) => disc(d[0], d[1])); for (let i = 1; i < Q.length; i++) F.cone(...Q[i - 1], ...Q[i]); if (closed) F.cone(...Q[Q.length - 1], ...Q[0]) }

    const E = C.R + 30; F.open(-E, -E, E, E + 24 * clamp(hang.v, 0, 1), C.FINE); if (B.sign) { strokes(F); return traced(F, false) }
    /* the film */
    if (film) {
      const far = (a) => Math.min(...half.map((h, k) => Math.abs(wrap22(a - angle[k])) - h)), M = 90; let D = []
      for (let i = 0; i < M; i++) { const a = i * TAU22 / M; if (far(a) < P.reach.v) D.push([a, film]); else { if (D.length > 1) lay(D); D = [] } }
      if (D.length > 1) { lay(D, D.length === M); if (D.length < M && far(0) < P.reach.v) lay([D[D.length - 1], [TAU22, film]]) }
    }
    /* the bodies: from one torn gap to the next. Two that come near run softly into each other, less the nearer they are (then they overlap anyway) */
    const torn = [0, 1, 2].filter((k) => !GAP[k].held), softly = (k) => { const G = GAP[k].g * Rm, r = Math.min(R3[k], R3[(k + 1) % 3]); return [G, 9 * smooth19(.25 * r, 1.1 * r, G)] }; let some = !!film
    const body = (D, closed, k) => { if (some) { F.apart(); lay(D, closed); F.meet(Math.max(.5, k)) } else lay(D, closed); some = true }
    if (!torn.length) body(thread([0, 1, 2], true), true, 5)
    torn.forEach((c, n) => {
      const ks = []; let k = (c + 1) % 3; for (;;) { ks.push(k); if (!GAP[k].held) break; k = (k + 1) % 3 }
      const D = thread(ks, false), near = (n === torn.length - 1 ? [softly(c), softly(k)] : [softly(c)]).sort((a, b) => a[0] - b[0])[0]
      body([...flowsBack(c, false, D[0][1]), ...D, ...flowsBack(k, true, D[D.length - 1][1])], false, film ? 4 : near[1])
    })
    /* what hangs at its foot: a drop on a neck that gets thinner. The ring's inside stays round */
    if (hang.v > .002) {
      const there = bend22(clamp(hang.v * 1.6, 0, 1)), y0 = C.R * (1 - Math.max(0, P.foot.v)) + 7 * there - 2, h = there + 20 * drip.v, y1 = y0 + h, neck = mix(8, 2.2, clamp(drip.v, 0, 1)) * there - 4 * (1 - there) // (there: it comes out of the thread, and goes back into it)
      F.join((x, y) => { const u = clamp((y - y0) / h, 0, 1); return melt22(Math.hypot(x, y - y1) - hangs, Math.hypot(x, y - y0 - h * u) - neck - Math.max(0, hangs * .8 - neck) * u ** 3, 4) + 2.4 * Math.max(0, C.R + 2.5 - Math.hypot(x, y)) }, -hangs - 4, y0 - 6, hangs + 4, y1 + hangs, 15 * clamp(hang.v, .1, 1))
    }
    if (made > 1) sign(F, made)
    for (const d of B.fly) drop(F, d)

    return traced(F, mode !== 'load' && P.reach.v < .05)
  }
  /** Its outline and its skin. gives: what is missing, or too much, is given to all of it, as if the water rose (but not while it is being filled) */
  const traced = (F, gives) => {
    lines = F.line(lift); lines.loops = lines.loops.map((p) => skin22(p, ...C.SKIN)); lines.area = Math.abs(lines.loops.reduce((a, p) => a + p.area, 0))
    lift = gives ? clamp(lift + clamp((ALL - lines.area) / Math.max(60, lines.round), -.4, .4) * (1 - .65 ** (gone * 60)), -1.4, 1.4) : lift * .92 ** (gone * 60); return lines
  }
  /** The full drop on its way into the strokes: first it parts (each stroke's middle goes to its place), and each part runs out to both sides. What the sign does not need goes into the tile */
  const strokes = (F) => {
    const u = clamp(P.writes.v, 0, 1), e = smooth19(0, .7, u), n = STROKES.length, half = C.PEN * .66, long = STROKES.reduce((a, q) => a + q.long, 0), much = mix(ALL, 2 * half * long + n * PI * half * half, smooth19(0, 1, u)), b = mix(1, n, smooth19(.05, .5, e)), r = (-long * u + Math.sqrt((long * u) ** 2 + b * PI * much)) / (b * PI)
    STROKES.forEach(({ long, mid, part }, i) => {
      const D = part(long * (1 - u) / 2, long * (1 + u) / 2).map(([x, y]) => [x - mid[0] * (1 - e), y - mid[1] * (1 - e), r]); if (i) F.apart()
      for (let j = 1; j < D.length; j++) F.cone(...D[j - 1], ...D[j]); if (i) F.meet(mix(14, 3, e))
    })
  }
  /** What it made: its strokes are as thick as there is liquid for them */
  const sign = (F, made) => {
    const S = MADE22[C.SIGN[0]], q = B.at, one = clamp(P.one.v, 0, 1), mid = C.R * (P.fall.v - P.foot.v) / 2, pos = q.map((v) => v && [v.x.v, v.y.v + B.y + mid]), link = []; let long = 0, bodies = 1 // (the top of the ring closes a little sooner than the foot: what is in it stays in the middle of the hole)
    for (const [i, j] of S.links) {
      const a = q[i], b = q[j]; if (!a || !b || a.loose || b.loose) continue
      const g = clamp(b.g.v, 0, 1.1), end = [mix(pos[i][0], pos[j][0], g), mix(pos[i][1], pos[j][1], g)], l = Math.hypot(end[0] - pos[i][0], end[1] - pos[i][1]), lets = j === S.lets
      if (lets) { if (l > 25) B.cut = true; else if (l < 10) B.cut = false; if (B.cut) { bodies++; continue } } // from letter to sign: the second stroke comes off the first
      link.push([pos[i], end, lets ? clamp((l - 10) / 16, 0, 1) : 0]); long += l
    }
    const full = Math.sqrt(made / PI), r = mix(long < 1 ? full : (-long + Math.sqrt(long * long + bodies * PI * made)) / (bodies * PI), full, one * one)
    F.apart()
    for (const [a, b, x] of link) if (x > .02) { const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], n = Math.max(.8, r * (1 - x) ** 1.2); F.cone(...a, r, ...m, n); F.cone(...m, n, ...b, r) } else F.cone(...a, r, ...b, r)
    q.forEach((v, i) => { if (v && (v.loose || !link.length || B.cut)) { const z = v.loose ? mix(r0 * .95, r, one) : i ? r * Math.min(1, v.g.v) : r; F.cone(...pos[i], z, ...pos[i], z) } })
    F.meet(mix(5, 14, smooth19(C.R - 40, C.R - 12, B.y)))
  }
  /** A drop on its way, laid into the field */
  const drop = (F, d) => {
    let [x, y, r, lx, ly] = falls(d)
    /* where it lands it spreads along the letter instead of standing on it */
    if (d.lands) { const g = clamp(B.at[d.i].g.v, 0, 1), flat = Math.min(1, 1.6 * g); r *= Math.sqrt(1 - g) * (1 - .3 * flat); if (r < .6) return; F.apart(); F.cone(x - 5 * flat, y, r, x + 5 * flat, y, r); F.meet(7); return }
    if (r < .6) return
    const L2 = lx * lx + ly * ly, u = d.t / BUD
    F.join((px, py) => { const ex = px - x, ey = py - y, v = L2 > .01 ? clamp((ex * lx + ey * ly) / L2, 0, 1) : 0; return Math.hypot(ex - lx * v, ey - ly * v) - r * (1 - .45 * v) }, Math.min(x, x + lx) - r, Math.min(y, y + ly) - r, Math.max(x, x + lx) + r, Math.max(y, y + ly) + r, u < 1 ? 8 : 8 - 2 * smooth19(1, 1.3, u))
  }

  weigh()
  const draw = (g, x, y, size, colour) => {
    const l = lines || shape(), k = size / 132, w = 1 + P.squash.v
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(P.ox.v, P.oy.v + P.dy.v); g.scale(w, 1 / w); g.fillStyle = colour; pour22(g, l.loops); g.restore()
  }
  return {
    set, step, draw, get mode() { return mode }, get lines() { return lines }, ALL, still: C.STILL,
    /** how loud it is, 0 to 1 (yours while it listens, hers while she speaks) */ push(l) { level = Math.max(level, clamp(l, 0, 1)) },
    /** how much is there, 0 to 1 */ load(v) { share = v; if (mode === 'load') P.full.to = v },
    /** a finger touches it at x, y (1: its rim): it gives way, and a wave leaves the place */ poke(x, y) { const l = Math.hypot(x, y) || 1; P.ox.s -= x / l * 70; P.oy.s -= y / l * 70; kick(Math.atan2(x, -y), 7, .3) },
  }
}

// Version 22, the ring as a scribble (611, 613, 615): one line, drawn by one pen that never leaves the glass.
//
//   const s = scribble22({ …PENSIZE22[28] })      s.set('think')   s.push(loudness)   s.load(.4)   s.step(dt)   s.draw(g, x, y, size, colour)   s.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, and hand (in a key)
//
// WHAT IT IS. The line has a head (the pen) and a tail that follows; everything it is at any moment is what lies between the two. So nothing ever changes over into something else: the pen goes on from
// where it is and draws the next thing, and the tail takes the old one away. A state is a list of things to draw (DRAWS), each with how fast the hand is, and how long the line shall be meanwhile (want).
//
// THE HAND. It is slower in a tight bend and faster on a long one (its speed goes with the cube root of the bend's radius, as measured on people), sets off slowly, and stops for a moment where one would.
// THE LINE is the marker of Home's signs: a thick one, and a thin one that wanders over its edge, drawn anew 9 times a second by a hand that is never quite sure (UNREST22). What it does runs at 60.
//
// All lengths on a ring of 100. (sp22, run22, part22, strokes22: field22.js)
'use strict'
const PEN22 = {
  R: 45, WIDE: 3.5, THIN: .36, STEP: 1.7, //      the ring's middle line; how thick the pen is, and its second line (of that); a point every 1.7
  ROUNDS: 2.62, LOOSE: 3.4, //                    so many rounds lie on each other, and so far they are from each other at most
  BOIL: [9, .42, 6], //                           drawn anew so many times a second, so far off, over that length
  SHAKE: [31, 21.7, 11], //                       a voice shakes the pen: two trembles, so often on a round (they never fall together), and so far
  HATCH: 7.3, BOW: 1, EAR: true, //               from one stroke to the next when it fills itself; how much of a bow the upper lip has; an ear first
  SNAIL: 0, //                                    small there is no tangle: the line winds itself up like a snail, so many times round
  ROLL: [1.3, 1.75, .62], //                      failed: how far the piece that rolls away goes (rad), when it comes back (s), and how fast (its spring). On a page it leaves the glass: [3, 1.95, .9]
  MADE: null, //                                  what it makes: null a boat, or the strokes of the sign that will stand there (paths on 100)
  STILL: { idle: 1, listen: 2.6, think: 1.3, speak: 1.3, build: 3.6, load: 3, done: .8, fail: 1.2, ask: 2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same line for its smaller places: thicker, hardly more than one round, fewer strokes, and nothing that would only be noise there */
const PENSIZE22 = {
  20: { WIDE: 9.6, THIN: 0, ROUNDS: 1.13, LOOSE: 3, BOIL: [6, .9, 6], SHAKE: [8, 5.3, 12], HATCH: 17, BOW: 0, EAR: false, SNAIL: 1.75 },
  24: { WIDE: 8.2, THIN: 0, ROUNDS: 1.18, LOOSE: 3.4, BOIL: [6, .8, 6], SHAKE: [9, 6.1, 12], HATCH: 14.5, BOW: 0, EAR: false, SNAIL: 2 },
  28: { WIDE: 7.2, THIN: 0, ROUNDS: 1.3, LOOSE: 4, BOIL: [7, .75, 6], SHAKE: [11, 7.3, 11], HATCH: 13, BOW: .3, EAR: false, SNAIL: 2.3 },
  48: { WIDE: 5.4, ROUNDS: 2.1, LOOSE: 4, BOIL: [8, .6, 6], SHAKE: [19, 13.7, 11], HATCH: 9.4, BOW: .6 },
}
/** What it draws: an ear, in one go from its inside; the two halves of a check; two strokes that cross something out; a boat in five, and the water under it */
const DRAWN22 = {
  ear: [[-9, 14], [-3, 9], [3, 1], [3, -9], [-5, -15], [-15, -10], [-20, -2], [-22, -18], [-13, -34], [4, -41], [22, -34], [29, -16], [25, 1], [15, 13], [11, 25], [4, 37], [-8, 40], [-15, 32], [-14, 24]],
  check: [[[-21, 3], [-14, 10.5], [-6.5, 18.5]], [[-6.5, 18.5], [8, -2], [25, -21]]],
  cross: [[[-25, -22], [0, 0], [24, 24]], [[25, -20], [1, 1], [-24, 24]]], small: [[[-24, -20], [0, 2], [23, 21]], [[23, -17], [0, 3], [-22, 20]]],
  boat: [[[-1, 1.5], [9, 1.8], [18, 1]], [[18, 1], [10, -15], [-1.2, -32]], [[-1.2, -32], [-1.6, -12], [-2, 7.5]], [[-2, 7.5], [10, 7.7], [23, 7]], [[23, 7], [18, 14], [11, 18.6], [-1, 19.4], [-13, 18], [-20, 13], [-24.5, 6]]],
  water: [[-30, 26], [-20, 27.6], [-8, 25], [4, 27.2], [16, 25], [29, 26.6]],
}

/** The hand's unrest: twelve drawings of it, each a row of steps that hang together a little (as in the film of Home's marker signs): how far off x and y are, how thick, and where the second line lies */
const UNREST22 = (() => {
  let s = 11; const r = () => (s = (s * 16807) % 2147483647) / 2147483647 - .5
  return Array.from({ length: 12 }, () => { const a = new Float32Array(1024 * 4); let x = 0, y = 0, u = 0, v = 0; for (let i = 0; i < 1024; i++) { x = x * .55 + r() * 1.9; y = y * .55 + r() * 1.9; u = u * .7 + r() * 1.5; v = v * .7 + r() * 1.5; a.set([x, y, u, v], i * 4) } return a })
})()
/** A smooth line through some points, a point every `step` */
const through22 = (Q, step = PEN22.STEP) => {
  const out = [], n = Q.length
  for (let i = 0; i < n - 1; i++) {
    const a = Q[Math.max(0, i - 1)], b = Q[i], c = Q[i + 1], d = Q[Math.min(n - 1, i + 2)], m = Math.max(1, Math.round(Math.hypot(c[0] - b[0], c[1] - b[1]) / step))
    for (let j = 0; j < m; j++) { const t = j / m, f = (k) => .5 * (2 * b[k] + (c[k] - a[k]) * t + (2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * t * t + (3 * b[k] - a[k] - 3 * c[k] + d[k]) * t * t * t); out.push([f(0), f(1)]) }
  }
  out.push(Q[n - 1].slice()); return out
}
const long22 = (l) => { let s = 0; for (let i = 1; i < l.length; i++) s += Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1]); return s }
const to22 = (a, b) => { const x = b[0] - a[0], y = b[1] - a[1], l = Math.hypot(x, y) || 1; return [x / l, y / l] }
const turn22 = (a) => ((a % TAU22) + TAU22) % TAU22 // from 0 to a whole turn

const scribble22 = (o = {}) => {
  const C = { ...PEN22, ...o }, ROUND = TAU22 * C.R, ALL = C.ROUNDS * ROUND
  let mode = 'idle', at = 0, stage = 0, level = 0, loud = 0, share = 0, seed = 5; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647

  /* ---------------------------------------------------------------- THE WAY OF THE PEN. Points { x, y, s: how far along, t: when the pen is there, kind, a: its angle on the ring, z: how much a voice shook it there } */
  const WAY = [], RING = 'ring', KNOT = 'knot', FOOT = 'foot', SIGN = 'sign', UP = 'up' // up: the pen is off the glass there
  let pen = 0, head = 0, tail = 0, round = -.6 // the time of the pen; how far along the line begins and ends; the angle of the ring's last point
  const last = () => WAY[WAY.length - 1]
  /** more way: pts [x, y, angle?], fast: how fast the hand is (the speed is that times the cube root of the bend's radius), rest: so long it stays at the end */
  const go = (pts, fast, kind = '', { rest = 0 } = {}) => {
    const n0 = WAY.length, v = []
    for (const [x, y, a = 0] of pts) { const q = last(), d = q ? Math.hypot(x - q.x, y - q.y) : 0; if (q && d < .25) continue; WAY.push({ x, y, s: q ? q.s + d : 0, t: 0, kind, a, z: 0 }) }
    /* when it is where: as fast as the bend allows, and no hand changes its speed at once (a fifth from point to point) */
    for (let i = Math.max(1, n0); i < WAY.length; i++) {
      const a = WAY[Math.max(0, i - 3)], b = WAY[i], c = WAY[Math.min(WAY.length - 1, i + 3)], ax = b.x - a.x, ay = b.y - a.y, bx = c.x - b.x, by = c.y - b.y, la = Math.hypot(ax, ay), lb = Math.hypot(bx, by)
      const bends = Math.abs(Math.asin(clamp((ax * by - ay * bx) / (la * lb || 1), -1, 1))) + (ax * bx + ay * by < 0 ? 1.5 : 0)
      v.push(fast * Math.cbrt(clamp((la + lb) / 2 / Math.max(bends, .02), 1.2, 90)))
    }
    if (v.length && n0 > 1) { const a = WAY[n0 - 2], b = WAY[n0 - 1]; v[0] = Math.min(v[0], Math.max(90, (b.s - a.s) / Math.max(1e-4, b.t - a.t) * 1.22)) } // it sets off with the speed it has, or slowly from rest
    for (let i = 1; i < v.length; i++) v[i] = Math.min(v[i], v[i - 1] * 1.22)
    for (let i = v.length - 2; i >= 0; i--) v[i] = Math.min(v[i], v[i + 1] * 1.22)
    for (let i = Math.max(1, n0), j = 0; i < WAY.length; i++, j++) WAY[i].t = WAY[i - 1].t + (WAY[i].s - WAY[i - 1].s) / v[j]
    if (rest) { const q = last(); WAY.push({ ...q, x: q.x + .3, s: q.s + .3, t: q.t + rest, kind, z: 0 }) }
  }
  /** it stays there for so long (or as long as it is asked again) */
  const stay = (s, kind, by = .01, x = 0, y = 0) => { const q = last(); WAY.push({ ...q, x: q.x + x, y: q.y + y, s: q.s + by, t: q.t + s, kind: kind ?? q.kind, z: 0 }) }
  /** from where the pen is, in the direction it goes, softly to p, which it comes to in the direction d. hold: how long it keeps to both */
  const reach = (p, d, fast, kind = '', hold = .55) => {
    const q = last(), w = WAY[Math.max(0, WAY.length - 3)], e = to22([w.x, w.y], [q.x, q.y]), l = Math.hypot(p[0] - q.x, p[1] - q.y); if (l < 1) return
    const h = l * hold, n = Math.max(2, Math.ceil(l * 1.2 / C.STEP)), out = []
    for (let i = 1; i <= n; i++) out.push([cubic22(q.x, q.x + e[0] * h, p[0] - d[0] * h, p[0], i / n), cubic22(q.y, q.y + e[1] * h, p[1] - d[1] * h, p[1], i / n)])
    go(out, fast, kind)
  }
  const draws = (pts, fast, kind, more) => go(through22(pts).slice(1), fast, kind, more)

  /* ---------------------------------------------------------------- how long the line shall be, and where its tail has to wait: said for a place on the way, and so when the pen comes there */
  const THERE = [], here = (f) => THERE.push([last().s, f]), want = (n, k, s = 0) => here(() => { len = n; slow = s; if (k !== undefined) keep = k })
  const LONG = sp22(ALL, [.7, 1]); let len = ALL, keep = -1, slow = 0 // (slow: how long it takes to get so long, if not as usual)

  /* ---------------------------------------------------------------- figures */
  /** the circle of a hand: no round is like the one before */
  const spot = (f) => {
    const L = C.LOOSE, r = C.R + L * (.62 * Math.sin(1.13 * f + .7) + .5 * Math.sin(2.13 * f + 2.1) + .16 * Math.sin(3.21 * f))
    return [r * Math.sin(f) + L * 1.05 * Math.sin(.47 * f + .4), -r * Math.cos(f) + L * .9 * Math.sin(.39 * f + 1.9), f]
  }
  /** where on the ring it is, or would come to it so far ahead */
  const angle = (ahead = 0) => { const q = last(); return q.kind === RING ? q.a : Math.atan2(q.x, -q.y) + ahead }
  /** so many rounds; from anywhere else it comes to the ring so far ahead (rad), already going round. 0: it is on the ring where it is */
  const rounds = (n, fast, { ahead = .75, ...more } = {}) => {
    const q = last(), there = q && q.kind === RING
    if (q && !there) { const a = Math.atan2(q.x, -q.y) + ahead; round = a + TAU22 * Math.ceil((round - a) / TAU22); if (ahead) reach(spot(round), to22(spot(round), spot(round + .05)), fast) }
    const m = Math.max(2, Math.ceil(n * ROUND / C.STEP)), out = []; for (let i = there ? 1 : 0; i <= m; i++) out.push(spot(round + n * TAU22 * i / m))
    round += n * TAU22; go(out, fast, RING, more)
  }
  /** a ball of loops, never the same: a circle on a circle, and both change their minds */
  const tangle = (turns, small) => {
    const q = last(), a0 = Math.atan2(q.x, -q.y), f = 2.23 + .5 * rnd(), b = TAU22 * rnd(), c = TAU22 * rnd(), out = [], n = Math.ceil(turns * 15), cx = 4 * (rnd() - .5), cy = 4 * (rnd() - .5)
    for (let i = 2; i <= n; i++) {
      const u = i / 15, a = a0 + .5 + u * TAU22 * .62, w = f * a + b + .7 * Math.sin(u * 1.3 + c), r = (small ? 9 : 14) + 4 * Math.sin(1.7 * u + c), e = (small ? 15 : 14) + 5 * Math.sin(2.9 * u + b)
      out.push([cx + r * Math.sin(a) + e * Math.sin(w), cy - r * Math.cos(a) - e * Math.cos(w) * .94])
    }
    reach(out[1], to22(out[0], out[2]), 200, KNOT, .7); return through22(out.slice(1)).slice(1)
  }
  /** the strokes that fill it, 62 degrees steep, from the left to the right, one down and the next one up */
  const HATCH = (() => {
    const a = -62 * Math.PI / 180, c = Math.cos(a), k = Math.sin(a), gap = C.HATCH, R = C.R - 4 - C.WIDE, n = Math.floor(2 * R / gap), out = []
    for (let i = 0; i <= n; i++) { const d = -n * gap / 2 + i * gap, h = Math.sqrt(Math.max(4, R * R - d * d)) - 1; if (h > 9) out.push([[c * h - k * d, k * h + c * d], [-c * h - k * d, -k * h + c * d]]) } // (what is too short is no stroke)
    return out.map((l, i) => (i % 2 ? l.reverse() : l))
  })()

  /* ---------------------------------------------------------------- what moves by itself, on springs */
  const M = {
    mouth: sp22(0, [.32, .8]), wide: sp22(40, [.17, .7]), open: sp22(3, [.13, .62]), //                                          how much the ring is a mouth, half as wide and how far open
    foot: sp22(0, [.1, .9]), squash: sp22(0, [.3, .38]), dy: sp22(0, [.34, .5]), ox: sp22(0, [.4, .3]), oy: sp22(0, [.4, .3]), // the loose end lifted; it gives; a finger pushed it
    broke: sp22(0, [.12, 1]), left: sp22(0, [.62, .2]), right: sp22(0, [.7, .5]), top: sp22(0, [.4, .6]), tilt: sp22(0, [.36, .25]), // whether it is broken; how far the pieces have rolled (rad), how far the one on top has fallen
  }
  const KNOTS = [] //                                                          the tangles on the way: from, till (s), and where the line leaves them
  /** something else than the ring is still there */
  const messy = () => { for (let i = WAY.length - 1; i >= 0 && WAY[i].s >= tail; i--) if (WAY[i].kind !== RING) return true; return false }
  /** what stood there before has to be gone first: a quick round, and the line only as long as that. Then it may grow again */
  const tidy = () => { if (stage || !messy()) return false; want(1.02 * ROUND); rounds(1.3, 290); return true }

  /* ---------------------------------------------------------------- THE STATES: what the pen draws next, whenever it has nothing more to do (stage: how often it was asked) */
  const DRAWS = {
    /* lazily round once in a while, and in between it rests */
    idle() { tidy(); want(ALL); rounds(1 + .12 * (rnd() - .3), 58, { rest: stage ? 2.8 + 1.6 * rnd() : 1.2 }) },
    hand() { tidy(); want(ALL); rounds(1, 62, { rest: .3 }) },
    /* an ear, and then the needle of a recorder: it writes your voice on the ring, and what it wrote calms down behind it */
    listen() {
      if (!stage && C.EAR) { want(222); reach(DRAWN22.ear[0], [.8, -.6], 280); draws(DRAWN22.ear, 200, SIGN, { rest: .42 }) }
      else if (!stage) { tidy(); want(ALL * .95); rounds(.3, 120) }
      else if (stage === 1) { want(1.12 * ROUND); rounds(1.3, 200) }
      else { want(Math.min(2.1, C.ROUNDS) * ROUND); rounds(.5, 44) }
    },
    /* it scribbles itself into a tangle, stops, pulls, is stuck with the last knot, and pulls once more */
    think() {
      if (C.SNAIL) {
        tidy(); const a = angle(), q = last(), far = Math.hypot(q.x, q.y), out = []
        for (let i = 1; i <= C.SNAIL * 22; i++) { const u = i / (C.SNAIL * 22), b = a + u * C.SNAIL * TAU22, r = mix(far, 5, u ** .92); out.push([r * Math.sin(b), -r * Math.cos(b)]) }
        want(1.05 * ROUND); go(out, 165, SIGN, { rest: .16 }); rounds(1.12, 190, { rest: .22 }); return
      }
      const from = last().s; want(ALL * .96); const big = 3.4 + rnd(); go(tangle(big), 200, KNOT, { rest: .1 + .12 * rnd() }); go(tangle(5.2 + 1.4 * rnd(), true), 285, KNOT, { rest: .3 })
      KNOTS.push({ from, till: last().s, x: last().x, y: last().y }); rounds(1.95, 215, { rest: .24 }); rounds(.72, 440, { rest: .45 + .4 * rnd() })
    },
    speak() { if (!tidy()) rounds(.3, stage ? 26 : 90); want(Math.min(2.1, C.ROUNDS) * ROUND); rounds(.3, 26) },
    build() { return C.MADE ? makesSign() : makesBoat() },
    /* its ring once, then it is filled, stroke after stroke, never further than it is */
    load() {
      if (!stage) { here(() => (keep = head)); const n = turn22(-.55 - angle(.75)) / TAU22; return rounds(1.02 + (n > .8 ? 0 : n), 290) }
      const n = HATCH.length, i = stage - 1; if (i >= n || (i && share < (i + .4) / n)) { stay(.06, SIGN, .1, .15 * (rnd() - .5), .15 * (rnd() - .5)); return false }
      const [a, b] = HATCH[i]; reach(a, to22(a, b), 340, SIGN, i ? 1.1 : .5); draws([a, [(a[0] + b[0]) / 2 + 1.2 * (rnd() - .5), (a[1] + b[1]) / 2 + 1.2 * (rnd() - .5)], b], 360, SIGN)
    },
    /* a check, and its long stroke runs on into the ring */
    done() {
      if (!stage) { want(86); reach(DRAWN22.check[0][0], [.66, .75], 330); draws(DRAWN22.check[0], 210, SIGN); draws(DRAWN22.check[1], 340, SIGN, { rest: .62 }) }
      else { want(ALL); rounds(stage === 1 ? C.ROUNDS : 1, stage === 1 ? 175 : 58, { rest: stage === 1 ? 1.2 : 3 }) }
    },
    fail() { if (stage || !(messy() || LONG.v < Math.min(1.5, C.ROUNDS * .9) * ROUND)) return stay(.2, RING); if (messy()) { want(1.02 * ROUND); rounds(1.3, 330) } want(ALL); rounds(1.25, 330) },
    /* the loose end of its line lies on the floor */
    ask() {
      if (!stage) { tidy(); want(Math.min(1.75, C.ROUNDS + .1) * ROUND); const a = turn22(Math.PI - round - .12), y = C.R + .5; rounds((a + (a < 2 ? TAU22 : 0)) / TAU22, 130); reach([-14, y], [-1, 0], 110, FOOT, .4); draws([[-14, y], [-28, y], [-42, y - .1], [-49, y - 1.7]], 110, FOOT) }
      stay(.1, FOOT)
    },
  }
  /** A boat. The first one goes under and is crossed out; the second one is right; it is underlined (that is the water), and ringed */
  const makesBoat = () => {
    const wrong = ([x, y]) => { const c = Math.cos(.3), k = Math.sin(.3); return [x * c * .96 - y * k * .9 - 1, x * k * .9 + y * c * .9 + 3] }, [one, two] = DRAWN22.cross, first = DRAWN22.boat[0][0]
    want(235); reach(wrong(first), [.96, .25], 220, SIGN, .6); for (const l of DRAWN22.boat) draws(l.map(wrong), 130, SIGN); go([[last().x - .3, last().y - .5]], 100, SIGN, { rest: .3 })
    want(330); reach(one[0], [.72, .7], 330, SIGN, .8); draws(one, 380, SIGN); reach(two[0], [-.7, .7], 380, SIGN, .85); draws(two, 380, SIGN, { rest: .24 })
    want(262); reach(first, [.98, .1], 330, SIGN, .55); here(() => (keep = head)); for (const l of DRAWN22.boat) draws(l, 150, SIGN)
    reach(DRAWN22.water[0], [.9, .3], 230, SIGN, 1.05); draws(DRAWN22.water, 270, SIGN, { rest: .12 }); rounds(1.3, 150, { rest: 1.9 }); want(180, -1)
  }
  /** On a tile: it goes round, tries, crosses that out, goes round again, and then puts down the sign that stays */
  const makesSign = () => {
    if (stage) return stay(.1, SIGN)
    const L = C.MADE.map(strokes22), lift = (l, fast) => reach(l[0], to22(l[0], l[2]), fast, UP, .4), [one, two] = DRAWN22.small, tries = L[0].map(([x, y], i) => [x * .72 + 2 * Math.sin(i * .5), y * .8 + 6 + 5 * Math.sin(i * .31)])
    tidy(); want(ALL * .8); rounds(1.5, 150); want(long22(tries) + 12); lift(tries, 330); go(tries.slice(1), 120, SIGN, { rest: .28 })
    want(180); lift([[-24, -20], [-20, -16], [-16, -12]], 360); draws(one, 380, SIGN); lift([[23, -17], [19, -14], [15, -11]], 400); draws(two, 380, SIGN, { rest: .22 })
    want(1.02 * ROUND); rounds(1.3, 260); want(ALL * .8); rounds(1.6, 170); want(L.reduce((a, l) => a + long22(l) + 30, 0))
    L.forEach((l, i) => { lift(l, 330); if (!i) here(() => (keep = head)); go(l.slice(1), 130, SIGN) })
  }

  /* ---------------------------------------------------------------- and what goes on by itself beside the pen */
  let was = 0, vowel = 1, since = 0, bounces = 0
  const MOVES = {
    /* the ring is a mouth: loud is open, and one vowel is wide, the next one round */
    speak() {
      M.mouth.to = at > .1 && !messy() ? 1 : 0; if (loud - was > .03 && at - since > .13) { since = at; vowel = rnd() } was = loud
      M.open.to = Math.min(33, 1.6 + loud * mix(22, 50, vowel)); M.wide.to = mix(42, 31, vowel * Math.min(1, loud * 1.3))
    },
    /* four taps, a pause, two more */
    ask() { const u = at - .55; if (u < 0) return; const v = u % 2.9, up = [0, .24, .48, .72, 1.75, 1.99].some((a) => v - a > 0 && v - a < .15) ? 1 : 0; if (M.foot.to && !up) { M.squash.s += .5; M.dy.s -= 9 } M.foot.to = up },
    /* it cracks (0.12 s); the piece on top falls and bounces, the left one lies down and rocks, the right one rolls away. Then it comes back, the others get up 0.67 s after that, and it closes the ring after 1.1 */
    fail(dt) {
      if (!since) { if (messy() || head - tail < ROUND * Math.min(1.4, C.ROUNDS * .85)) { at = 0; return } since = 1 }
      const [far, back, k] = C.ROLL, by = (n, to, s) => { M[n].to = to; if (s) M[n].k = s }
      if (at < .12) return by('broke', 1)
      if (at < back + .6) {
        if (!bounces) { bounces = 1; M.left.s = -1.6; M.right.s = 1.4; M.top.s = 0 }
        by('left', -.3, [.72, .13]); by('right', at < back ? far : 0, at < back ? [1.15, .5] : [k, .72])
        if (bounces < 9) { const down = C.R * 1.5; M.top.k = [9, 1]; M.top.to = M.top.v; M.top.s += 620 * dt; if (M.top.v > down) { M.top.v = down; M.top.s *= -.34; M.tilt.s += bounces === 1 ? 2.6 : -1; bounces++; if (Math.abs(M.top.s) < 30) { bounces = 9; M.top.s = 0 } } }
        return by('tilt', 0, [.3, .22])
      }
      by('right', 0, [Math.max(.42, k * .7), .8]); by('left', 0, [.4, .62]); if (at > back + .67) { by('top', 0, [.42, .56]); by('tilt', 0, [.3, .5]) }
      if (at > back + 1.1) { if (bounces < 20) { bounces = 20; M.squash.s += 1.3 } by('broke', 0) }
    },
  }
  /* whoever writes with this pen may have ways of its own (ink22.js) */
  if (o.own) { const w = o.own({ made: C.MADE, scribbles: { ...DRAWS }, last, go, reach, draws, rounds, stay, want, here, tidy, angle, SIGN, UP, get stage() { return stage }, set keep(v) { keep = v }, get head() { return head }, get tail() { return tail }, get share() { return share } }); Object.assign(DRAWS, w.draws); Object.assign(MOVES, w.moves) }

  /** a place between two of the way */
  const between = (a, b, u) => { u = clamp(u, 0, 1); return { x: mix(a.x, b.x, u), y: mix(a.y, b.y, u), s: mix(a.s, b.s, u), t: mix(a.t, b.t, u), kind: b.kind, a: mix(a.a, b.a, u), z: mix(a.z, b.z, u) } }
  const set = (m) => {
    if (m === mode) return
    mode = m; at = stage = since = bounces = slow = 0; keep = -1; THERE.length = 0
    /* what it has not drawn yet it will not draw */
    const i = WAY.findIndex((q) => q.t > pen)
    if (i > 0) { const a = WAY[i - 1], b = WAY[i], u = (pen - a.t) / (b.t - a.t || 1); WAY.length = i; if (u > .02) WAY.push(between(a, b, u)); if (last().kind === RING) round = last().a }
    while (KNOTS.length && KNOTS[KNOTS.length - 1].till > last().s) { const k = KNOTS[KNOTS.length - 1]; k.till = last().s; if (k.till <= k.from) KNOTS.pop(); else { k.x = last().x; k.y = last().y; break } }
    if (m !== 'fail') { M.broke.to = 0; for (const k of ['left', 'right', 'top', 'tilt']) { M[k].to = 0; M[k].k = [.3, .8] } }
    if (m !== 'speak') M.mouth.to = 0
    M.foot.to = 0
  }

  let film = 0, shown = 0, calm = 0, heard = 0, now = null // now: where the pen is
  const step = (dt) => {
    dt = Math.min(.05, Math.max(0, dt)); if (!dt) return
    at += dt; loud += (level - loud) * part22(level > loud ? 34 : 12, dt); level *= Math.exp(-dt * 8)
    for (let n = 0; last().t < pen + dt + .05 && n < 6; n++) if ((DRAWS[mode] || DRAWS.idle)() !== false) stage++
    MOVES[mode]?.(dt); for (const k in M) run22(M[k], dt)
    /* the pen */
    pen += dt; let i = WAY.findIndex((q) => q.t > pen); if (i < 1) i = WAY.length - 1
    const a = WAY[i - 1], b = WAY[i], from = head; now = between(a, b, (pen - a.t) / (b.t - a.t || 1)); head = now.s
    /* while it listens a voice shakes it; what it wrote stays, and slowly calms down */
    for (let j = 0; j < i; j++) if (WAY[j].z) WAY[j].z *= Math.exp(-dt * .62)
    heard = mode === 'listen' ? heard + (loud - heard) * part22(30, dt) : 0; if (heard) for (let j = i; j >= 0 && WAY[j].s > from; j--) WAY[j].z = heard
    while (THERE.length && THERE[0][0] <= head) THERE.shift()[1]()
    /* the tail: as far behind as the line shall be long, and no further than where it has to wait */
    LONG.to = len; LONG.k[0] = slow || (len < LONG.v ? .32 : .7); run22(LONG, dt)
    const goes = Math.max(tail, Math.min(head - 2, head - LONG.v)); tail = keep >= 0 && goes > keep ? Math.max(tail, keep) : goes; if (keep >= 0 && tail >= keep - .01) { LONG.v = head - tail; LONG.s = 0 }
    while (KNOTS.length && KNOTS[0].till < tail) KNOTS.shift()
    let k = 0; while (k < WAY.length - 2 && WAY[k + 1].s < tail) k++; if (k > 40) WAY.splice(0, k - 1)
    /* drawn anew: only while it does something, and half a second longer */
    calm = head - from > .02 || mode !== 'idle' ? 0 : calm + dt; shown += dt; if (calm < .5 && shown > 1 / C.BOIL[0]) { shown = 0; film = (film + 1 + Math.floor(rnd() * 10)) % 12 }
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW */
  /** on which of the three pieces of the ring something is that lies at that angle, and how far from its end (rad) */
  const pieceOf = (a) => { const v = turn22(a + TAU22 / 6), third = TAU22 / 3, n = Math.floor(v / third); return [n, Math.min(v - n * third, (n + 1) * third - v)] }
  /** a point of the ring as it is now: shaken by a voice, as a mouth, or on a piece that has broken off */
  const ringAt = (q, now) => {
    const s = Math.sin(q.a), c = -Math.cos(q.a), z = Math.max(q.z, now); let { x, y } = q
    if (q.z > .01 || now > .01) { const [f, g, by] = C.SHAKE, w = (Math.sin(q.a * f) * .62 + Math.sin(q.a * g + 1) * .5) * by * z ** 1.3; x += s * w; y += c * w }
    if (M.mouth.v > .002) {
      /* the upper lip hardly moves and has its bow, the lower one goes with the jaw */
      const off = (Math.hypot(x, y) - C.R) * .55, up = c < 0, h = M.open.v, bow = up ? C.BOW * (2.6 * Math.exp(-((s / .17) ** 2)) - 1.5 * Math.exp(-(((Math.abs(s) - .36) / .17) ** 2))) : 0
      const lip = c * Math.abs(c) ** (up ? .3 : .42) * (h * (up ? .42 : 1.35) + (up ? 2.4 : 1.2) + off * .7); x = mix(x, s * (M.wide.v + off), M.mouth.v); y = mix(y, lip + bow + off * .2 - h * .3, M.mouth.v)
    }
    if (M.broke.v > .01) {
      /* a piece of a circle that rolls on the floor turns, and its middle goes along at the same height; the one on top falls */
      const [n] = pieceOf(q.a), r = [M.tilt.v * .12, M.right.v, M.left.v][n], k = Math.cos(r), l = Math.sin(r), nx = x * k - y * l; y = x * l + y * k + (n ? 0 : M.top.v); x = nx + (n ? C.R * r : 0)
    }
    return [x, y]
  }
  /** the line as it lies there now, in pieces: points { x, y, w: how thick, u, v: where the second line is, a, z, kind } */
  const line = () => {
    const N = UNREST22[film], [, by, over] = C.BOIL, parts = [[]], now = mode === 'listen' && (at > .8 || !C.EAR) && loud > .02 ? .5 * loud : 0; let piece = -1
    const cut = () => { if (parts[parts.length - 1].length) parts.push([]) }
    const put = (q) => {
      if (q.kind === UP) return cut()
      let { x, y } = q
      if (q.kind === RING) { [x, y] = ringAt(q, now); if (M.broke.v > .01) { const [n, end] = pieceOf(q.a); if (n !== piece) { cut(); piece = n } if (end < .05 * Math.min(1, M.broke.v)) return } }
      else if (q.kind === KNOT) { const n = KNOTS.find((n) => q.s >= n.from - .5 && q.s <= n.till + .5); if (n && head > n.till) { const z = mix(.2, 1, clamp((n.till - Math.max(tail, n.from)) / (n.till - n.from), 0, 1) ** .8); x = n.x + (x - n.x) * z; y = n.y + (y - n.y) * z } } // pulled at, a tangle gets tight
      else if (q.kind === FOOT) { const d = Math.max(0, -x - 9) / 40; y -= M.foot.v * 15 * d ** 1.2; x += M.foot.v * 3.5 * d * d }
      const f = q.s / over, i = Math.floor(f), t = f - i, a = (((i % 1024) + 1024) % 1024) * 4, b = (a + 4) % 4096, m = (k) => N[a + k] * (1 - t) + N[b + k] * t
      parts[parts.length - 1].push({ x: x + m(0) * by, y: y + m(1) * by, w: C.WIDE * (1 + .05 * m(2)), u: m(2), v: m(3), a: q.a, z: q.z, kind: q.kind })
    }
    const at1 = (s, k) => between(WAY[k - 1], WAY[k], (s - WAY[k - 1].s) / (WAY[k].s - WAY[k - 1].s || 1))
    let i = 1; while (i < WAY.length - 1 && WAY[i].s <= tail) i++
    put(at1(tail, i)); for (; i < WAY.length && WAY[i].s < head; i++) put(WAY[i]); if (i < WAY.length) put(at1(head, i)); return parts
  }
  const draw = (g, x, y, size, colour) => {
    const k = size / 100, q = M.squash.v * .1, EACH = 10
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(M.ox.v, C.R + M.dy.v * .1 + M.oy.v); g.scale(1 + q, 1 - q); g.translate(0, -C.R); g.lineJoin = g.lineCap = 'round'; g.strokeStyle = colour
    for (const D of line()) {
      const n = D.length; if (n < 2) continue
      for (let a = 0; a < n; a += EACH) { // ten points at a time, each stretch as thick as the pen was there
        const b = Math.min(n, a + EACH), w = D[Math.min(n - 1, a + (EACH >> 1))].w, a0 = Math.max(0, a - 1); g.beginPath(); if (a) g.moveTo((D[a - 1].x + D[a].x) / 2, (D[a - 1].y + D[a].y) / 2); else g.moveTo(D[0].x, D[0].y)
        for (let j = a; j < b; j++) { const p = D[j], e = D[j + 1] || p; g.quadraticCurveTo(p.x, p.y, (p.x + e.x) / 2, (p.y + e.y) / 2) }
        g.lineWidth = w; g.stroke(); if (!C.THIN) continue
        g.beginPath(); for (let j = a0; j < Math.min(n, b + 1); j++) { const p = D[j], f = w * .288; g[j === a0 ? 'moveTo' : 'lineTo'](p.x + p.u * f, p.y + p.v * f) } g.lineWidth = w * C.THIN; g.stroke()
      }
    }
    g.restore()
  }
  rounds(C.ROUNDS, 60); now = last(); pen = now.t; head = now.s; tail = head - ALL
  return {
    set, step, draw, line, gives: M, still: C.STILL, get mode() { return mode }, get head() { return head }, get tail() { return tail }, get now() { return now }, get loud() { return loud },
    /** how loud it is, 0 to 1 (yours while it listens, hers while she speaks) */ push(l) { level = Math.max(level, clamp(l, 0, 1)) },
    /** how much is there, 0 to 1 */ load(v) { share = v },
    /** a finger touches it at x, y (1: its rim): it gives way */ poke(x, y) { const l = Math.hypot(x, y) || 1; M.ox.s -= x / l * 60; M.oy.s -= y / l * 60; calm = 0 },
  }
}

// Version 22, a third way (616, 617, 618): a drop of ink that writes.
//
//   const i = ink22({ …INKSIZE22[28] })      i.set('think')   i.push(loudness)   i.load(.4)   i.step(dt)   i.draw(g, x, y, size, colour)   i.poke(x, y)          size: how wide the ring is, from outside to outside
//   states: idle listen think speak build load done fail ask, and hand (in a key)
//
// WHAT IT IS. Its movement is the scribble's: one pen that never leaves the glass, with a tail that follows (scribble22.js). Its body is the liquid's: discs in a field, one outline, a skin drawn tight
// (field22.js). And there is always the same amount of it. So a long line is thin and a short one full; where the pen rests it runs together to a drop; where it crosses itself it flows into one.
// It has the wit of the one and the weight of the other, and it is what she does: she writes, with the black that everything here is changed with.
//
// HOW THICK IT IS. mean = ink / (2 × length), never more than MOST; what does not go into the line stays at the pen as a drop. Along the line: 1.55 times that at the pen, half where it ends; a ring that is
// closed has no end, only a ridge where the pen is, that goes round with it. A voice presses the pen (listen), her words push the ring from inside (speak).
//
// All lengths on a ring of 100.
'use strict'
const INK22 = {
  R: 45, INK: 1690, //                            the ring's middle line; how much ink there is (square points)
  MOST: 6.6, LEAST: .9, //                        half as thick is a line at most, and at least
  HEAD: [1.55, 26], TAIL: [.5, 70], //            so many times as thick at the pen, over that length; so much thinner where it ends, over that length
  RIDGE: [.46, 34], //                            the closed ring: so much thicker where the pen is, and how far to both sides
  PRESS: 3.4, //                                  the loudest voice makes the line that much thicker
  LOBES: { OUT: 2.6, HIGH: [3.4, 3, 1.8], K: [[.34, .42], [.30, .42], [.26, .42]] }, // speaking, as in liquid22.js
  LINE: { done: 6.6, sign: 3.1 }, DROP: { done: 12 }, // what it draws has to be read: so thick is a line there at most (sign: on a tile), and so large the drop at the pen
  TURNS: 1.9, HANG: 7.4, EAR: true, //            thinking: so many times round until it is one drop (and up to a quarter more); how large the drop is that hangs at its foot; an ear first
  FINE: 1, SKIN: [1.9, 10], //                    the field and the skin (field22.js)
  STILL: { idle: 1, listen: 2.6, think: .8, speak: 1.3, build: 3.6, load: 2.5, done: .8, fail: 1.5, ask: 3.2, hand: 1 }, // the second of each state that says most: that is shown to somebody who wants nothing to move
}
/** The same for its smaller places: more of it, so it is thicker, and less of everything else */
const INKSIZE22 = {
  20: { R: 41.5, INK: 3300, MOST: 11, LEAST: 3.2, FINE: 1.9, SKIN: [2.8, 6], TURNS: 1.2, LINE: { done: 6.2 }, DROP: { done: 8 }, HANG: 11.1, EAR: false },
  24: { R: 42.5, INK: 3000, MOST: 10, LEAST: 2.8, FINE: 1.7, SKIN: [2.6, 7], TURNS: 1.35, LINE: { done: 5.8 }, DROP: { done: 7.8 }, HANG: 10.5, EAR: false },
  28: { R: 43, INK: 2750, MOST: 9, LEAST: 2.4, FINE: 1.5, SKIN: [2.4, 8], TURNS: 1.5, LINE: { done: 5.5 }, DROP: { done: 7.8 }, HANG: 10, EAR: false },
  48: { R: 44, INK: 2200, MOST: 7.6, LEAST: 1.5, FINE: 1.2, SKIN: [2.1, 9], TURNS: 1.75, LINE: { sign: 3.1, done: 5.4 }, DROP: { done: 8.4 }, HANG: 8.9, EAR: false },
}
/** The boat it writes, in one go from the top of its mast: down, along the sail's foot, up its edge, down the mast again, and the hull (scribble22.js has the same boat, begun at the deck) */
const BOAT22 = [[[-1.2, -32], [-1.4, -14], [-1.6, 1.5]], [[-1.6, 1.5], [8, 1.9], [18, 1]], [[18, 1], [10, -15], [-1.2, -32]], ...DRAWN22.boat.slice(2)]
const ink22 = (o = {}) => {
  const C = { ...INK22, ...o }, R = C.R, ONE = 1.03 * TAU22 * R // one round, and its end lies on its beginning
  let mode = 'idle', at = 0, gone = 1 / 60, was = 0, said = 0, written = 0, seed = 3; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const sign = { from: -1, till: 0 } // on a tile: from where to where on its way it writes the sign
  let air = 0, drop = 0, more = 1, closed = 1, most = C.MOST, whole = false, lines = null // the drop at the pen; how much more ink the line gets because some of it lies on itself; how much it is a closed ring; half as thick as it may be; all of it is one drop

  /* ---------------------------------------------------------------- what it writes in each state, where that is not what the scribble does */
  const own = (p) => {
    const as = (a) => turn22(a - p.angle(.75)) / TAU22 // so much of a round until it is at that angle
    /** it rolls itself up until all of it is one drop */
    const rolls = () => {
      const a = p.angle(), q = p.last(), far = Math.hypot(q.x, q.y), N = C.TURNS + .25 * rnd(), n = Math.ceil(N * 24), out = []
      for (let i = 1; i <= n; i++) { const b = a + i / n * N * TAU22, r = far * (1 - (i / n) ** 1.15); out.push([r * Math.sin(b), -r * Math.cos(b)]) }
      p.want(ONE); p.go(out, 175, p.SIGN); p.want(3)
    }
    return {
      draws: {
        idle() { p.tidy(); p.want(ONE); p.rounds(.5, p.stage ? 15 : 24) },
        hand() { p.tidy(); p.want(ONE); p.rounds(.5, 31) },
        /* an ear for a second. Then it presses with your voice: what was loud stays behind the pen as a swelling, and evens out */
        listen() {
          if (!p.stage && C.EAR) { p.want(222); p.reach(DRAWN22.ear[0], [.8, -.6], 280); p.draws(DRAWN22.ear, 200, p.SIGN, { rest: .4 }) }
          else if (!p.stage) { p.tidy(); p.want(ONE); p.rounds(.5, 70) }
          else { p.want(ONE); p.rounds(p.stage === 1 ? 1.1 : .5, p.stage === 1 ? 190 : 62) }
        },
        /* all of it is one drop; it holds its breath, and writes itself out again */
        think() {
          p.tidy(); rolls(); p.stay(.62 + .2 * rnd(), p.SIGN); p.want(ONE); p.rounds(1.12, 150, { rest: .02 }); p.rounds(.2 + .3 * rnd(), 45)
        },
        speak() { p.tidy(); p.want(ONE); p.rounds(.4, 18) },
        /* the ring stays, and the pen goes on from it into the middle and writes what it makes, in one go: a boat, and the water from rim to rim. So the ring gets thinner by as much. Then the ring is written anew, and what
           was made goes into it. (Nothing is crossed out: that is a felt pen's joke. Ink runs together there, and a blot with holes in it looks at one) */
        build() {
          if (p.made) {
            /* on a tile: the drop writes the sign that will stand there. From the end of one stroke it falls onto the next one, which it writes from there; it gets smaller by what it writes, and at the end there is nothing left of it */
            if (p.stage) return p.stay(.1, p.SIGN)
            p.tidy(); p.want(ONE); p.rounds(2.2, 95); rolls(); p.stay(.4, p.SIGN)
            p.made.map(strokes22).forEach((l, i) => {
              const q = p.last(), far = ([x, y]) => Math.hypot(x - q.x, y - q.y)
              if (!i) { p.reach(l[0], to22(l[0], l[3]), 120, p.SIGN, .5); const from = p.last().s; p.want(999); p.here(() => { p.keep = p.head; sign.from = from }) }
              else { if (far(l[l.length - 1]) < far(l[0])) l.reverse(); const [x, y] = l[0], n = Math.ceil(far(l[0]) / 1.7); p.go(Array.from({ length: n }, (_, k) => [mix(q.x, x, (k + 1) / n), mix(q.y, y, (k + 1) / n)]), 90, p.UP) }
              p.go(l.slice(1), 62, p.SIGN)
            })
            sign.till = p.last().s; return
          }
          p.tidy(); p.want(ONE); const a = as(-.42); p.rounds(a + (a < .25 || p.head - p.tail < .95 * ONE ? 1 : 0), 170); p.here(() => (p.keep = p.head - ONE)); p.want(780) // (there has to be a whole ring first)
          p.reach(BOAT22[0][0], [0, 1], 150, p.SIGN, .62); for (const l of BOAT22) p.draws(l, 135, p.SIGN)
          p.reach([-36, 27], [.8, .5], 210, p.SIGN, .9); p.draws([[-36, 27], [-22, 28], [-9, 25.4], [4, 27.6], [17, 25.4], [36.5, 26.4]], 230, p.SIGN, { rest: 2.1 })
          p.rounds(1.1, 150, { ahead: 0 }); p.want(ONE, -1, 1); p.rounds(.6, 40)
        },
        /* as far as it is, so far the ring is written: it begins at the top, with all of the ink in the pen */
        load() {
          if (!p.stage) { const a = as(0); p.rounds(a + (a < .12 ? 1 : 0), 250); p.want(3); p.stay(.34); p.here(() => (p.keep = p.head - 2)); written = 0; return }
          const by = Math.min(1.02, p.share * 1.02) - written; if (by > .006) { p.rounds(by, 60 + 200 * by); written += by } else p.stay(.05)
        },
        /* a blot: all of it runs together at the foot and lies there; then the pen takes it up again and writes the ring anew */
        fail() {
          if (p.stage) { p.want(ONE); return p.rounds(.5, 20) }
          p.tidy(); const a = as(Math.PI); p.rounds(a + (a < .2 ? 1 : 0), 230); p.want(2); p.stay(1.75); p.want(ONE); p.rounds(.16, 30); p.stay(.12); p.rounds(.95, 125)
        },
        ask() { if (!p.stage) { p.tidy(); p.want(ONE); const a = as(Math.PI); p.rounds(a + (a < .3 ? 1 : 0), 120) } p.stay(.1) },
      },
      moves: { speak() {}, ask() {}, fail() {} },
    }
  }
  const pen = scribble22({ ROUNDS: 1.03, LOOSE: C.EAR ? .5 : 0, BOIL: [.001, 0, 6], THIN: 0, SHAKE: [0, 0, 0], R, EAR: C.EAR, own, ...o.pen })

  /* ---------------------------------------------------------------- what moves by itself: how flat the blot lies, how long the drop at its foot is, her words */
  const P = { flat: sp22(0, [.36, .5]), drip: sp22(0, [.3, 1]), push: sp22(0, [.26, .6]) }, LOBE = [2, 3, 4].map((n, i) => ({ n, a: .4 * n, k: .6, high: C.LOBES.HIGH[i], x: sp22(0, C.LOBES.K[i]), y: sp22(0, C.LOBES.K[i]) }))
  const set = (m) => { if (m === mode) return; mode = m; at = said = 0; sign.from = -1; pen.set(m) }
  const step = (dt) => {
    dt = Math.min(.05, dt); if (!dt) return
    gone = dt; at += dt; pen.step(dt); const loud = pen.loud, speaks = mode === 'speak'
    if (speaks) { said += dt; if (loud - was > .02 && said > .15) { said = 0; for (const q of LOBE) { q.a += (.5 + rnd()) * 2 / q.n; q.k = [.55, .5, .3][q.n - 2] + .5 * rnd() } } } was = loud
    P.push.to = speaks ? loud : 0; for (const q of LOBE) { q.x.to = speaks ? loud * q.k * Math.cos(q.n * q.a) : 0; q.y.to = speaks ? loud * q.k * Math.sin(q.n * q.a) : 0; run22(q.x, dt); run22(q.y, dt) }
    P.flat.to = mode === 'fail' && pen.head - pen.tail < 24 && drop > 12 ? 1 : 0
    /* what hangs gets longer (2.5 s), trembles, does not fall, and is taken up again */
    if (mode === 'ask' && at > 1) { const u = (at - 1) / 3.4 % 1; P.drip.k = u < .8 ? [.3, 1] : [.42, .5]; P.drip.to = u < .8 ? .22 + .78 * smooth19(0, .72, u) + (u > .62 ? .03 * Math.sin(at * 46) : 0) : .22 } else P.drip.to = 0
    for (const k in P) run22(P[k], dt)
    lines = null
  }

  /* ---------------------------------------------------------------- HOW IT LIES THERE NOW */
  const shape = () => {
    const F = FIELD22, parts = pen.line().filter((p) => p.length > 1), end = parts.length - 1, { push, flat, drip } = P, writes = sign.from >= 0, left = writes ? 1 - clamp((pen.head - sign.from) / (sign.till - sign.from), 0, 1) : 1; let all = 0 // left: how much of it is not written yet
    /* her voice pushes it from inside, wherever it is a ring; and how far along each point is */
    const gives = push.v > .003 || LOBE.some((q) => Math.abs(q.x.v) + Math.abs(q.y.v) > .003)
    for (const p of parts) p.forEach((q, i) => {
      if (gives && q.kind === 'ring') { q.out = 0; for (const l of LOBE) q.out += l.high * (l.x.v * Math.cos(l.n * q.a) + l.y.v * Math.sin(l.n * q.a)); const by = q.out + push.v * C.LOBES.OUT; q.x += Math.sin(q.a) * by; q.y -= Math.cos(q.a) * by }
      q.s = i ? p[i - 1].s + Math.hypot(q.x - p[i - 1].x, q.y - p[i - 1].y) : 0; if (i === p.length - 1) all = q.s
    })
    const ring = !end && parts[0][0].kind === 'ring' ? smooth19(.93, 1, all / (TAU22 * R)) : 0; closed += (ring - closed) * part22(ring > closed ? 9 : 30, gone); most += (Math.min(C.MOST, C.LINE[writes ? 'sign' : mode] || 99) - most) * part22(writes ? 14 : 6, gone); air += ((pen.now.kind === 'up' ? 1 : 0) - air) * part22(24, gone)
    /* how thick it is along the way (1: as thick as it is on the whole) */
    const over = all - TAU22 * R, [H, HL] = C.HEAD, [E, EL] = C.TAIL, ridge = (d) => 1 + C.RIDGE[0] * Math.exp(-((d / C.RIDGE[1]) ** 2)); let sum = 0
    parts.forEach((p, k) => p.forEach((q, i) => {
      const a = 1 - Math.min(1, q.s / EL), b = Math.max(0, 1 - (all - q.s) / HL), open = (1 - E * a * a) * (1 + (k === end ? (H - 1) * bend22(b) * (1 - air) * Math.min(1, left * 4) : 0))
      q.r = (closed > .001 ? mix(open, ridge(Math.min(all - q.s, Math.max(0, q.s - over))), closed) : open) * (1 + C.PRESS * q.z) * Math.exp(.1 * (q.out || 0)); if (i) sum += q.r * (q.s - p[i - 1].s)
    }))
    const ink = C.INK * more, mean = clamp(ink / 2 / Math.max(10, sum), C.LEAST, most), pool = Math.min(writes ? Math.max(mean, Math.sqrt(C.INK * left / Math.PI)) : C.DROP[mode] || 99, Math.sqrt(Math.max(0, ink - 2 * mean * sum) / Math.PI)), one = all < 14; drop += (pool - drop) * part22(one ? 22 : 11, gone)

    F.open(-76, -74, 76, 86, C.FINE)
    for (const p of parts) for (let i = 1; i < p.length; i++) F.cone(p[i - 1].x, p[i - 1].y, mean * p[i - 1].r, p[i].x, p[i].y, mean * p[i].r)
    const q = pen.now.kind === 'up' ? pen.now : parts[end]?.[parts[end].length - 1]
    /* the drop at the pen; when it is a blot it lies there as a drop lies on a table, flat below and one long bend above */
    if (q && drop > mean * 1.05) {
      const f = clamp(flat.v, 0, 1.2), floor = R + mean * .6 + 2
      if (f < .02) F.join((x, y) => Math.hypot(x - q.x, y - q.y) - drop, q.x - drop, q.y - drop, q.x + drop, q.y + drop, 7)
      else {
        const w = drop * 1.5 * f, r0 = Math.sqrt(drop * drop / (1 + 1.13 * w / drop)), D = []
        for (let i = -5; i <= 5; i++) { const v = i / 5, r = r0 * mix(1, .45 + .65 * Math.sqrt(1 - .7 * v * v), f); D.push([q.x * (1 - f) + w * v, mix(q.y, floor - r, Math.min(1, f)), r]) }
        for (let i = 1; i < D.length; i++) F.cone(...D[i - 1], ...D[i])
      }
    }
    /* what hangs at its foot */
    if (drip.v > .002 && q) {
      const there = Math.min(1, drip.v * 5), h = (3 + 14.5 * drip.v) * there, r = C.HANG * Math.sqrt(there), y0 = R + 6.4 * there - 3, y1 = y0 + h, neck = mix(5.6, 1.5, clamp(drip.v, 0, 1)) * there - 3 * (1 - there) // (there: it comes out of the line, and goes back into it)
      F.join((x, y) => { const u = clamp((y - y0) / h, 0, 1); return melt22(Math.hypot(x, y - y1) - r, Math.hypot(x, y - y0 - h * u) - neck - (r * .8 - neck) * u ** 3, 3) + 2.4 * Math.max(0, R + 1.5 - Math.hypot(x, y)) }, -r - 3, y0 - 5, r + 3, y1 + r, 11 * Math.min(1, drip.v * 4))
    }
    lines = F.line(0); lines.loops = lines.loops.filter((l) => l.length > 14).map((l) => skin22(l, ...C.SKIN)); lines.area = Math.abs(lines.loops.reduce((a, l) => a + l.area, 0))
    /* where it lies on itself less of it is to be seen than there is: the rest gets that */
    const off = C.INK / Math.max(200, lines.area) - 1; more = one ? more + (1 - more) * Math.min(1, gone * 20) : clamp(more * (1 + off * Math.min(1, gone * (off > 0 ? 7 : 26))), .85, 1.7)
    if (one && drop > 14 && !whole) pen.gives.squash.s += 1.1 // it has run together: it gives, once
    whole = one && drop > 14; return lines
  }
  const draw = (g, x, y, size, colour) => {
    const l = lines || shape(), k = size / 100, M = pen.gives, q = M.squash.v * .1
    g.save(); g.translate(x, y); g.scale(k, k); g.translate(M.ox.v, 45 + M.dy.v * .1 + M.oy.v); g.scale(1 + q, 1 - q); g.translate(0, -45); g.fillStyle = colour; pour22(g, l.loops); g.restore()
  }
  return { set, step, draw, still: C.STILL, push: pen.push, load: pen.load, poke: pen.poke, get mode() { return mode }, get lines() { return lines } }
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

// Version 22, the ring anew, three ways: a liquid (610, 612, 614), a line a pen draws (611, 613, 615), and both at once, a drop of ink that writes (616, 617, 618).
// What each of them is, how it is made and with which numbers: ring/liquid22.js, ring/scribble22.js, ring/ink22.js (and ring/field22.js, what a liquid is drawn with). Here is where they stand:
// large on her page, all states beside each other, and small where they live on the phone.
'use strict'

/* ================================================================== WHAT THEY ARE FED */
/** What is said, as loudness: [when, how loud, how long] for each syllable, and after how long it is said again */
const VOICE22 = {
  you: { all: 3.1, of: [[.10, .82, .20], [.34, .46, .10], [.47, .34, .08], [.60, 1, .30], [.98, .42, .10], [1.12, .48, .09], [1.26, .95, .22], [1.54, .52, .16]] }, // "Show me the tide for tomorrow"
  her: { all: 3.6, of: [[.08, .78, .22], [.36, .9, .16], [.56, .6, .14], [.80, .34, .08], [.92, .4, .08], [1.06, .5, .10], [1.2, 1, .18], [1.42, .55, .14], [1.66, .86, .18], [1.88, .6, .12], [2.08, .92, .26]] }, // "Low water is at eleven forty-two"
}
const loud22 = (who, t) => {
  const v = VOICE22[who]; t %= v.all; let l = 0
  for (const [a, h, d] of v.of) { const x = t - a; if (x > 0) l = Math.max(l, h * Math.min(1, x / .045) * Math.exp(-Math.max(0, x - d) * 13) * (1 - .22 * Math.min(1, x / d))) }
  return l * (.94 + .06 * Math.sin(t * 57))
}
/** How much is there while it loads: it comes as such things come, in steps, and waits */
const comes22 = (t) => { let v = 0; for (const [a, p] of [[0, .04], [.7, .12], [1.5, .31], [2.1, .36], [2.9, .58], [3.5, .64], [4.1, .86], [4.8, 1]]) if (t >= a) v = p; return v }
/** The states in the order one meets them: [state, its word, how long it is shown] */
const STATES22 = [['idle', 'At rest', 3.4], ['listen', 'Listening', 6.4], ['think', 'Thinking', 6.4], ['speak', 'Speaking', 6.4], ['build', 'Building', 8.6], ['load', 'Loading', 6.2], ['done', 'Done', 3.4], ['fail', 'Failed', 5], ['ask', 'Waiting', 7.2]]
const feed22 = (ring, mode, at) => { if (mode === 'listen' && at > .1) ring.push(loud22('you', at - .1)); if (mode === 'speak') ring.push(loud22('her', at)); if (mode === 'load') ring.load(comes22(at)) }

/** A ring as it is in that second of a state that says most (ring.still), without showing how it came there */
const NOTHING22 = new Proxy({}, { get: () => () => {}, set: () => true })
const stands22 = (ring, mode) => { const s = ring.still[mode] || 1; for (let i = 0; i < 72; i++) ring.step(1 / 60); ring.set(mode); for (let t = 0; t < s; t += 1 / 60) { feed22(ring, mode, t); ring.step(1 / 60); if (s - t < 1.3) ring.draw(NOTHING22, 0, 0, 1, '') } return ring }
/** A ring in a canvas of its own: `size` across with `out` round it for what leaves it (or w x h, its middle at x, y). It goes on as long as it is seen. → { ring, set(mode), at: how long it is in it, size, c, show } */
const ringIn22 = (host, make, { size, out = size * .4, w = 0, h = w, x = size / 2 + out, y = x, colour, mode = 'idle' } = {}) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5), W = w || size + 2 * out, H = h || W
  c.width = Math.round(W * D); c.height = Math.round(H * D); c.setAttribute('aria-hidden', 'true'); c.style.cssText = `position:absolute;left:${w ? 0 : -out}px;top:${w ? 0 : -out}px;width:${W}px;height:${H}px;pointer-events:none`; host.append(c)
  const r = {
    ring: make(), c, size, mode, at: 0,
    show() { g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); r.ring.draw(g, x, y, r.size, colour || getComputedStyle(c).color) },
    set(m) { r.mode = m; r.at = 0; if (still) { r.ring = stands22(make(), m); r.show() } else r.ring.set(m) },
  }
  for (let i = 0; i < 72; i++) r.ring.step(1 / 60); r.set(mode)
  loop7(c, (t, dt) => { dt = still ? 0 : dt * (window.slow12 || 1); if (dt) { r.at += dt; feed22(r.ring, r.mode, r.at); r.ring.step(dt) } r.show() }); return r
}

/* ================================================================== 610, 611, 616: LARGE, ON HER PAGE. Under it its states, one line of words; the one it is in stands in the middle. long: what is shown longer or shorter than STATES22 says */
const large22 = (make, long = {}, across = 236) => (root) => {
  const p = phone22(root, { page: '<div class="pg22r"><div class="rg22"></div><div class="ws22"><div class="wl22"></div></div></div>', dark: true }), { $ } = p, line = $('.wl22'), wide = $('.ws22'), Y = 300, WORDS = 707
  const ring = ringIn22($('.rg22'), make, { w: 360, h: 520, x: 180, y: Y, size: across, colour: '#fff' })
  line.innerHTML = STATES22.map(([, t], i) => `<button data-i="${i}">${t}</button>`).join(''); const words = [...line.children]; let now = 0, mids = []
  /* the line of words: what is not in the middle is quieter the further away it is */
  const m = moves22({ x: 0 }, ({ x }) => { line.style.transform = `translateX(${(Math.round((180 - x) * 2) / 2).toFixed(1)}px)`; words.forEach((e, i) => { const d = Math.abs((mids[i] ?? 0) - x); e.style.opacity = (1 - .62 * smooth19(6, 70, d) - .2 * smooth19(70, 190, d)).toFixed(3) }) })
  const go = (i, k = [.42, 1], v) => { i = clamp(i, 0, words.length - 1); words[now].removeAttribute('aria-current'); now = i; words[i].setAttribute('aria-current', 'true'); m.to({ x: mids[i] }, k, v && { x: v }); if (ring.mode !== STATES22[i][0]) ring.set(STATES22[i][0]) }
  const place = () => { mids = words.map((e) => e.offsetLeft + e.offsetWidth / 2); m.set({ x: mids[now] || 0 }) }; setTimeout(() => { place(); go(0) }, 0); document.fonts?.ready.then(place)
  /* a finger takes the line and throws it, or touches a word; or it touches the ring, which gives way */
  let from = 0; const nearest = (x) => mids.reduce((b, v, i) => (Math.abs(v - x) < Math.abs(mids[b] - x) ? i : b), 0)
  finger19(p, wide, {
    down: () => { from = m.x; m.set({ x: from }) },
    move: (_, [dx]) => { const lo = mids[0], hi = mids.at(-1), x = from - dx; m.set({ x: x < lo ? lo - rubber22(lo - x, 120) : x > hi ? hi + rubber22(x - hi, 120) : x }) },
    up: ([x], { tap, v: [vx] }) => { const at = m.x + x - 180, i = mids.findIndex((q, k) => Math.abs(q - at) < words[k].offsetWidth / 2 + 14); if (tap) go(i >= 0 ? i : now); else go(nearest(m.x + lands22(-vx, .994)), [.42, 1], -vx) },
  })
  finger19(p, $('.rg22'), { down: ([x, y]) => { const u = (x - 180) / across * 2, v = (y - Y) / across * 2; if (Math.hypot(u, v) > 1.3) return false; ring.ring.poke(u, v) } })
  for (const e of words) {
    e.addEventListener('keydown', (q) => { const d = { ArrowRight: 1, ArrowLeft: -1 }[q.key]; if (!d && q.key !== 'Enter' && q.key !== ' ') return; q.preventDefault(); q.stopPropagation(); go(d ? now + d : +e.dataset.i); if (d) words[now].focus() })
    e.addEventListener('focus', () => m.to({ x: mids[+e.dataset.i] }))
  }
  p.dev.go22 = { ring, go }
  return loop22(root, async (t) => {
    for (let i = 1; i <= words.length; i++) {
      const [k, , s] = STATES22[i - 1]; await t.wait(long[k] || s)
      if (i < words.length) await t.tap(p, clamp(180 + mids[i] - m.x, 20, 340), WORDS); else { await t.drag(p, [[110, WORDS], [330, WORDS]], .5); go(0, [.9, 1]) }
    }
  }, { first: .2, again: .1 })
}

/* ================================================================== 612, 613, 617: EVERY STATE BESIDE THE OTHERS, all alive: white on black, and the same drawing black on white */
const sheet22 = (make, long = {}, cell = 168, across = 120) => (root) => {
  const W = STATES22.length * cell, H = 232; root.innerHTML = `<div class="sh22" style="width:${W}px"><div class="dk22r" style="height:${H}px"></div><div class="lt22r" style="height:${H + 44}px"><div class="nm22r">${STATES22.map(([, t]) => `<span style="width:${cell}px">${t}</span>`).join('')}</div></div></div>`
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); c.width = W * D; c.height = 2 * H * D; c.style.cssText = `position:absolute;left:0;top:0;width:${W}px;height:${2 * H}px;pointer-events:none`; c.setAttribute('aria-hidden', 'true'); root.firstChild.append(c)
  /* what ends by itself begins again after a while: at rest first, then anew. Each has its own time, so they never all begin at once */
  const again = { done: 3.6, fail: 5.4, load: 6.6, ...long }, all = STATES22.map(([k], i) => { const r = make(k); for (let j = 0; j < 40 + i * 9; j++) r.step(1 / 60); return { r, k, x: (i + .5) * cell, at: -.3 - (i * .37) % 1.4, on: false } })
  const goes = (dt) => { for (const q of all) { q.at += dt; if (!q.on && q.at > 0) { q.on = true; q.r.set(q.k) } else if (q.on && q.at > (again[q.k] || 1e9)) { q.on = false; q.at = -1.1; q.r.set('idle') } if (q.on) feed22(q.r, q.k, q.at); q.r.step(dt) } }
  const show = () => { g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, c.width, c.height); g.setTransform(D, 0, 0, D, 0, 0); for (const { r, x } of all) { r.draw(g, x, H / 2 + 2, across, '#fff'); r.draw(g, x, H * 1.5 + 2, across, '#000') } }
  if (still) for (const q of all) q.r = stands22(make(), q.k)
  loop7(c, (t, dt) => { if (dt && !still) goes(dt * (window.slow12 || 1)); show() })
}

/* ================================================================== 614, 615, 618: SMALL, WHERE IT LIVES. Four sizes, each with a drawing of its own (LIQSIZE22, PENSIZE22, INKSIZE22) */
const TIDE22R = ['M8 43C18 29 30 28 40 41C50 54 61 54 71 41C77 33 85 31 92 36', 'M9 69C19 55 31 55 41 67C51 79 62 79 72 67C78 60 85 58 92 62'] // the sign the tile will have
const SMALL22 = {
  liquid: (s) => () => liquid22({ ...LIQSIZE22[s], ...(s === 48 && { STROKES: TIDE22R }) }),
  scribble: (s) => () => scribble22({ ...PENSIZE22[s], ...(s === 48 && { MADE: TIDE22R, WIDE: 6.2 }) }),
  ink: (s) => () => ink22({ ...INKSIZE22[s], ...(s === 48 && { pen: { MADE: TIDE22R } }) }),
}
/** Home asks whether it shall make it: her ring in the key (20). Then the tile is there and it is being made on it (48), and the word beside the camera says so (28) */
const makes22 = (root, kind) => {
  const ring = SMALL22[kind], liquid = kind === 'liquid', p = phone22(root, { page: home12(HOME12.slice(0, 7)) }), { $, L } = p, [tx, ty] = spot12(7), CAM = 14.2, AIR = 18, WORD = 20, SIGN = 14 // room beside the camera, before the word, after the ring
  const tile = document.createElement('button'), box = document.createElement('div'), word = word19(p, '', 'bw22'), dot = document.createElement('i')
  tile.className = 'zt tl22r'; tile.dataset.app = 'Tide Table'; tile.style.cssText = `left:${tx}px;top:${ty}px`; tile.innerHTML = '<span class="nm">Tide Table</span><span class="sg"><i class="r48"></i></span>'; $('.zgrid').append(tile)
  box.className = 'bx22'; box.innerHTML = '<h2>Tide Table</h2><p>The next low water at your beach, how long the sand stays dry, and the wind.</p><div><button class="k22r" data-no>Not now</button><button class="k22r b" data-yes><i class="r20"></i><span>Build</span></button></div>'; p.s.append(box)
  dot.className = 'r28'; L.inn.append(dot)
  const inKey = ringIn22($('.r20'), ring(20), { size: 20, mode: 'hand' }), onTile = ringIn22($('.r48'), ring(48), { size: 48, colour: '#000' }), atTop = ringIn22(dot, ring(28), { size: 28, colour: '#fff' }), sign = tile.querySelector('.sg'), band = [...p.s.querySelectorAll(':scope > .band > span')]
  let half = 60, run = 0, state = ''
  /* s: the question is there, b: the word beside the camera, t: the tile, g: the ring on it has gone and the sign is there */
  const m = moves22({ s: 1, b: 0, t: 0, g: 0 }, ({ s, b, t, g }) => {
    box.style.transform = `translateY(${((1 - s) * 250).toFixed(2)}px)`; box.style.visibility = s < .01 ? 'hidden' : ''; p.away(clamp(s, 0, 1))
    const q = clamp(b, 0, 1.03), wide = mix(CAM, half, q), there = smooth19(.55, 1, q); L.draw(crown19(q, half)); lies19(word, 180 - wide + WORD, 21.85, there, 'left'); stand19(dot, 180 + wide - SIGN - 14, 21.85, 1, there); band.forEach((e) => (e.style.opacity = (1 - (half > 74 ? smooth19(.2, .7, q) : 0)).toFixed(3)))
    const o = clamp(t, 0, 1.1), v = clamp(g, 0, 1), mk = sign.querySelector('.mk'); tile.style.transform = `scale(${mix(.86, 1, o).toFixed(4)})`; tile.style.opacity = clamp(o * 1.4, 0, 1).toFixed(3); tile.style.visibility = o < .01 ? 'hidden' : ''
    onTile.c.style.opacity = (1 - v).toFixed(3); if (mk) mk.style.opacity = clamp(g * 1.6, 0, 1).toFixed(3) // what the ring has become is the sign already, line for line: from here on it is Home's own
  }).fine('s', 'b', 't', 'g')
  const say = (t, mode) => { word.textContent = t; half = CAM + AIR + Math.max(wide12(t, [15, 20, 400, -.008]) + WORD, 28 + SIGN) - 1; atTop.set(mode) }, fresh = () => { sign.querySelector('.mk')?.remove(); m.set({ g: 0 }) }
  const ask = () => { const me = ++run; state = 'ask'; inKey.set('hand'); onTile.set('idle'); m.to({ s: 1 }, [.5, .92]); m.to({ b: 0, t: 0 }, [.3, 1]); setTimeout(() => me === run && fresh(), still ? 0 : 500) }
  const make = async () => {
    if (state !== 'ask') return; const me = ++run, wait = async (s) => { await rest19(s); return me === run }; state = 'makes'
    inKey.set('think'); if (!await wait(1.25)) return
    fresh(); onTile.set('build'); m.to({ s: 0 }, [.46, 1]); m.to({ t: 1 }, [.44, .84]); say('Building', 'load'); m.to({ b: 1 }, [.42, .9]); if (!await wait({ liquid: 6.6, scribble: 6, ink: 5.2 }[kind])) return
    say('Done', 'done'); m.to({ b: 1.0001 }, [.3, 1]); if (liquid) { onTile.set('done'); if (!await wait(.95)) return; onTile.set('sign'); if (!await wait(.8)) return }
    sign.insertAdjacentHTML('beforeend', `<svg class="mk" data-mk="tide" width="48" height="48" viewBox="0 0 100 100" aria-hidden="true"></svg>`); marks7(tile); m.to({ g: 1 }, [.3, 1]); state = 'made'
    if (await wait(2.2)) m.to({ b: 0 }, [.34, 1])
  }
  const no = async () => { if (state !== 'ask') return; const me = ++run; state = 'no'; m.to({ s: 0 }, [.4, 1]); await rest19(4); if (me === run) ask() }
  press12($('[data-yes]'), { tap: make }); press12($('[data-no]'), { tap: no }); homeOpens12(p); say('Building', 'idle'); ask(); p.dev.go22 = { ask, make }
  return loop22(root, async (t) => { if (state !== 'ask') { ask(); await t.wait(.8) } await t.wait(1.6); await t.tap(p, 270, 756); await t.wait(liquid ? 12.6 : 11) }, { first: .6, again: .2 })
}
/** The talk: her ring is the key of the field (24). Touched it listens, thinks, and answers aloud; touched again it stops */
const SAID22R = { you: 'Put the wind first', her: 'Done. The wind stands at the top now, with an arrow that turns with it. The tide is right under it.' }, each22 = (t) => t.split(' ').map((w) => `<span>${w}</span>`).join(' ')
const talks22 = (root, kind) => {
  const p = phone22(root, { dark: true, page: `<div class="pg22k"><p class="me" style="top:104px">Make me an app that tells me that every morning</p><p class="hers" style="top:192px">I made Tide Table. It shows the next low water for your beach, how long the sand stays dry, and the wind. It is on your Home screen.</p><p class="me new22" style="top:308px">${SAID22R.you}</p><p class="hers her22" style="top:372px">${each22(SAID22R.her)}</p></div>` }), { $, $$ } = p, field = document.createElement('div')
  field.className = 'fd22r'; field.innerHTML = `<span class="as22">Ask Violet</span><span class="di22">${each22(SAID22R.you)}</span><i class="pl22">${sg12('plus', 20)}</i><em>6.2 Sol</em><em>Medium</em><button aria-label="Talk to Violet"><i class="r24"></i></button>`; p.s.append(field)
  const key = field.querySelector('button'), ring = ringIn22($('.r24'), SMALL22[kind](24), { size: 24, colour: '#000', out: 10 }), yours = [...field.querySelectorAll('.di22 > span')], hers = [...$$('.her22 > span')], sent = $('.new22'), on = (l, v) => l.forEach((e) => e.classList.toggle('on', v)); let run = 0, busy = false
  const rest = () => { run++; busy = false; ring.set('idle'); on([...yours, ...hers, sent], false); field.classList.remove('has') }
  const talk = async () => {
    if (busy) return rest(); const me = ++run, wait = async (s) => { await rest19(s); return me === run }; busy = true; on([...hers, sent], false); if (!await wait(.2)) return
    ring.set('listen'); if (!await wait(.7)) return
    for (const [i, e] of yours.entries()) { field.classList.add('has'); e.classList.add('on'); if (!await wait([.34, .22, .4, .5][i])) return }
    if (!await wait(.7)) return; ring.set('think'); on(yours, false); field.classList.remove('has'); on([sent], true); if (!await wait(3.1)) return
    ring.set('speak'); if (!await wait(.25)) return
    for (const e of hers) { e.classList.add('on'); if (!await wait(.1 + e.textContent.length * .034)) return }
    if (await wait(.6)) { ring.set('idle'); busy = false }
  }
  press12(key, { tap: talk }); if (still) on([...hers, sent], true); p.dev.go22 = { talk, rest }
  return loop22(root, async (t) => { rest(); await t.wait(1.4); await t.tap(p, 320, 760); await t.wait(12.4) }, { first: .6, again: 1.6 })
}
const places22 = (kind) => (root) => { const [a, b] = beside22(root, 2), ends = [makes22(a, kind), talks22(b, kind)]; return () => ends.forEach((f) => f?.()) }

// from: v22/ring/field22.js v22/ring/liquid22.js v22/ring/scribble22.js v22/ring/ink22.js
;(window.ROWS22 ||= []).push(() => {
  group22("Violet's ring, anew", [
    [610, 'rg22-liquid', 'Liquid', large22(() => liquid22())],
    [611, 'rg22-scribble', 'Scribble', large22(() => scribble22({ ROLL: [3, 1.95, .9] }), { build: 5.6 })],
    [612, 'rg22-all-liquid', 'Liquid, every state', sheet22(() => liquid22()), 1512, 508],
    [613, 'rg22-all-scribble', 'Scribble, every state', sheet22(() => scribble22({ ROLL: [.8, 1.75, .62] }), { build: 5.6 }), 1512, 508],
    [614, 'rg22-small-liquid', 'Liquid, where it lives', places22('liquid'), 792],
    [615, 'rg22-small-scribble', 'Scribble, where it lives', places22('scribble'), 792],
    [616, 'rg22-ink', 'A drop that writes', large22(() => ink22(), { build: 5.8, think: 7.4 })],
    [617, 'rg22-all-ink', 'A drop that writes, every state', sheet22(() => ink22(), { build: 5.8 }), 1512, 508],
    [618, 'rg22-small-ink', 'A drop that writes, where it lives', places22('ink'), 792],
  ])
})

}
