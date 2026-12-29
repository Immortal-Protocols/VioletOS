// Made by make.py from v19/liquid19.js, v19/scene19.js, v22/settings/signs.js, v22/kit22.js, v22/settings22.js
'use strict'
{ const group22 = (title, list) => GROUP22('settings', title, list), group21 = () => 0, group20 = () => 0, HERE22 = 'v22/settings/'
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

// Signs of Settings in the marker's hand, version 22: what an app may use, and what is near. Drawn as those of version 11 (v11/signs.js): 6.6 wide on 100.
// The phone has them as pixels: node tools/render_signs.mjs settings
'use strict'
Object.assign(window.SCRIBBLES, {
  // where one is
  place: ['M50 91C33 71 21 55 21 39A29 29 0 1 1 79 39C79 55 67 71 50 91Z', 'M61 39A11 11 0 1 1 39 39A11 11 0 1 1 61 38.500'],
  mic: ['M37 26C37 16 42 10 50 10C58 10 63 16 63 26L62.500 45C62 54 58 59 50 59C42 59 37 54 37 45Z', 'M21 44C21 62 32 74 50 74C68 74 79 62 79 44.500', 'M50 75L50 91'],
  camera: ['M11 34C11 28 15 25 20 25L32 25L39 15L61 15.500L68 25L80 25C86 25 89 28 89 34L88.500 73C88 80 85 83 79 83L21 83C15 83 12 80 12 74Z', 'M66 54A16 16 0 1 1 34 54A16 16 0 1 1 66 53'],
  globe: ['M90 50A40 40 0 1 1 10 50A40 40 0 1 1 90 49', 'M12 50L88 50.500', 'M50 11C65 22 69 36 69 50C69 64 65 78 50 89', 'M50 11C35 22 31 36 31 50C31 64 35 78 50 89'],
  headphones: ['M15 60L15 51C15 30 30 14 50 14C70 14 85 30 85 51L85 60', 'M15 58L31 58L31 85L23 85C17 85 15 82 15 77Z', 'M85 58L69 58L69 85L77 85C83 85 85 82 85 77Z'],
  loudspeaker: ['M31 9L69 9.500C76 9.500 79 12 79 19L78.500 82C78.500 88 75 91 69 91L31 90.500C25 90.500 21 88 21 82L21.500 18C21.500 12 25 9 31 9Z', 'M57 29A7 7 0 1 1 43 29A7 7 0 1 1 57 28.500', 'M67 62A17 17 0 1 1 33 62A17 17 0 1 1 67 61'],
  mouse: ['M50 10C67 10 77 22 77 38L76.500 62C76 79 66 90 50 90C34 90 24 79 24 62L23 38C23 22 33 10 50 10Z', 'M50 27L50 41'],
})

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

// Settings (670 to 699). One Settings that works, opened at the page a piece shows: set22('wifi', { s: { … }, dark, loop }).
// A page is a list of pieces, each with a key (PAGES22). What a touch changes goes over by itself: a box that opens gets higher and all under it goes along with its edge; what is new comes, what is not there any more goes.
// Measures: docs/design/os-store/v22.md; what is in Settings and why: docs/design/os-store/settings.md. On the phone the same is apps/open/settings (sheet.rs, leaf.rs, faceplate/places.rs).
'use strict'
const ST22 = {
  TOP: 112, ROW: 64, TWO: 80, KEY: 63, HEAD: 84, //  where a page begins; a row, one with two lines, a key; the head of a box that holds something
  OPEN: [.42, 1], COME: [.30, 1], KNOB: [.26, .84], PAGE: [.42, 1], TURN: [.62, 1], //   a box opens; something comes or goes; a switch; a page comes; light turns into dark
  UNDER: { gap: { box: 32, key: 32 }, label: { label: 32, box: 12, note: 12 }, box: { label: 32, box: 4, note: 12, key: 8, figure: 24 }, note: { label: 32, box: 24, note: 8, key: 24 }, figure: { label: 32, box: 32, note: 12, key: 32 }, scene: { label: 36, box: 36, key: 36 }, key: { key: 8, note: 12, label: 32, box: 4 } },
}
signs22({
  search22: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="M15.600 15.600L20 20"/>', arrow22: '<path d="M6.500 9.700L12 15.200l5.500-5.500"/>', lock22: '<rect x="5.500" y="10.800" width="13" height="9.200" rx="2.600"/><path d="M8.600 10.600V8.200a3.400 3.400 0 0 1 6.800 0v2.400"/>',
})
/** How well a network is received, 1 to 3: a dot and two arcs, what is missing is pale */
const air22 = (n) => `<svg class="zsv" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.100" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="17.600" r="1.700" fill="currentColor" stroke="none"/><path opacity="${n > 1 ? 1 : .22}" d="M7.200 13.700a7 7 0 0 1 9.600 0"/><path opacity="${n > 2 ? 1 : .22}" d="M4 10.200a11.600 11.600 0 0 1 16 0"/></svg>`
const esc22 = (t) => String(t).replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;'))

/** What this phone is like when a piece begins */
const STATE22 = () => ({
  wifi: 1, net: 'VIOLET LAB', nets: [['VIOLET LAB', 3, 1, 1], ['VIOLET HOME', 3, 1, 1], ['GUEST WIFI', 3, 0, 0], ['STUDIO 4', 2, 1, 0], ['Harbour House', 1, 1, 0]], facts: 0, test: '', joining: '', looks: 0, typed: '', shown: 0,
  bt: 1, dev: [['Keyboard', 'keyboard'], ['Headphones', 'headphones']], near: [['Living room', 'loudspeaker'], ['Mouse', 'mouse']], pairing: '', dopen: '', data: 1, sim: 'ready', pin: '', cap: 1, relay: 0, vpn: 0,
  dark: 0, bright: .72, night: 0, warm: .45, when: 1, hours: [22, 7], calm: 0, sound: 6 / 15, shake: 1, home: 0, field: 0, key: 0,
  mac: 1, see: 0, hear: 1, cam: 1, side: 1, swipe: 1, model: 'GPT-6.2 Sol', think: 1, pass: 1, finger: 1, fp: ['Right thumb', 'Left thumb'], fopen: -1, felt: -1, cable: 0,
  uses: { Location: { Compass: 1, Maps: 1 }, Microphone: { Recorder: 1, Violet: 1 }, Camera: { Violet: 1 }, Internet: { Violet: 1, 'App Store': 1, Music: 1, Rounds: 1 } }, uopen: '', shield: 0, how: 1, stopped: '', away: { Maps: 1, Notes: 1 },
  charge: 62, plug: 0, part: 'Apps', gone: {}, update: 23, up: '', share: 0, city: 'San Francisco', all: 1, q: '', apn: 0, ip: 0, seam: .25, low: 0, open: '',
})
const APPS22s = [['Tide Table', 'tide', 21.3, ''], ['Rounds', 'myviolet', 12.1, 'Internet'], ['Arcade', 'arcade', .9, ''], ['Calculator', 'calculator', .7, ''], ['Chess', 'chess', .8, ''], ['Compass', 'compass', .8, 'Location'], ['Maps', 'maps', 1, 'Location'], ['Music', 'music', 1.6, 'Internet'], ['Notes', 'notes', .9, ''], ['Recorder', 'recorder', .7, 'Microphone']]

/* ------------------------------------------------------------------ springs, by name. One loop, which sleeps when all of them rest */
const springs22 = (draw) => {
  const P = new Map(); let raf = 0, last = 0, end = false
  const frame = (now) => { raf = 0; if (end) return; const t = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), n = Math.ceil(t / .004), dt = t / n; let on = false; last = now
    for (const q of P.values()) { if (q.v === q.to && !q.s) continue; const w = 2 * Math.PI / q.k[0], z = q.k[1]; for (let i = 0; i < n; i++) { q.s += (-w * w * (q.v - q.to) - 2 * z * w * q.s) * dt; q.v += q.s * dt } if (Math.abs(q.v - q.to) < q.e && Math.abs(q.s) < q.e * 16) { q.v = q.to; q.s = 0 } else on = true }
    draw(); if (on) wake() }
  const wake = () => { if (!raf && !end) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const at = (id, from = 0, e = .05) => { let q = P.get(id); if (!q) P.set(id, (q = { v: from, to: from, s: 0, k: ST22.OPEN, e })); return q }
  return { at, v: (id, from) => at(id, from).v, to: (id, to, k = ST22.OPEN, v) => { const q = at(id, to); q.k = k; q.to = to; if (v !== undefined) q.s = v; if (still) { q.v = to; q.s = 0 } wake() }, set: (id, v) => { const q = at(id, v); q.v = q.to = v; q.s = 0; wake() }, drop: (id) => P.delete(id), wake, stop: () => { end = true; cancelAnimationFrame(raf) } }
}

/* ------------------------------------------------------------------ pieces */
const label22 = (text, end = '') => ({ k: 'l:' + text, t: 'label', h: 20, html: `<span>${text}</span>${end}` })
const gap22 = (k) => ({ k: 'g:' + k, t: 'gap', h: 0, html: '' })
const note22 = (k, text, lines = 1, c = '') => ({ k: 'n:' + k, t: 'note', h: 20 * lines, cls: c, html: `<span>${text}</span>` })
const sw22 = (key, a, name) => `<button class="sw22" data-sw="${key}" data-a="${a || 'tg:' + key}" role="switch" aria-label="${name || key}"><i></i></button>`
const ring22 = (s, mode = 'idle') => `<i class="rg22" data-mode="${mode}" style="width:${s}px;height:${s}px"></i>`
const mark22 = (n, s = 34) => (n === 'ring' ? ring22(s) : n ? M7(n, s) : '')
const pill22 = (word, a, more = '') => `<button class="pl22" data-a="${a}">${word}${more}</button>`
const check22 = (on) => `<i class="ck22" style="opacity:${on ? 1 : 0}">${sg12('check', 20)}</i>`
/** A row: its sign, its name, what it is now under it or at the right; end: what stands at its end. a: what a touch does; sw: it is a switch */
const row22 = (k, name, { sign, line, value, end = '', a, sw, on, cls = '', h } = {}) => { const two = line !== undefined, tag = a || sw ? 'button' : 'div'
  return { k: 'r:' + k, t: 'box', h: h || (two ? ST22.TWO : ST22.ROW), cls: cls, html: `<${tag} class="rw22${two ? ' tw22' : h === 80 ? ' ta22' : ''}" ${a || sw ? `data-a="${a || 'tg:' + sw}"` : ''} ${sw ? `role="switch" aria-checked="${!!on}"` : ''}>${sign ? `<span class="mk22">${mark22(sign)}</span>` : ''}<span class="wd22"><b>${esc22(name)}</b>${two ? `<em>${esc22(line)}</em>` : ''}</span>${value !== undefined ? `<span class="vl22">${esc22(value)}</span>` : ''}${sw ? `<i class="sw22" data-sw="${sw}"><i></i></i>` : end}</${tag}>` } }
/** The box of the one thing a page is about: its sign, its name large, what it is now, its switch; under it what can be done with it; and what opens under that */
const head22 = (k, { sign, name, line, sw, a, keys, more = '', high = 0, open }) => ({ k: 'h:' + k, t: 'box', h: ST22.HEAD + (keys ? 48 : 0) + (open ? high : 0), cls: 'hd22s', html: `<span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span>${sw ? sw22(sw, a, name) : ''}${keys ? `<span class="ks22">${keys}</span>` : ''}${more ? `<div class="mo22" style="top:${ST22.HEAD + (keys ? 48 : 0)}px">${more}</div>` : ''}` })
const slider22 = (key, name, o = {}) => ({ k: 's:' + key, t: 'box', h: 64, cls: 'sl22', slider: { key, steps: 0, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}><span>${name}</span><b></b>${c === 'b' ? '<i></i>' : ''}</div>`).join('') })
const choice22 = (key, words, o = {}) => ({ k: 'c:' + key, t: 'box', h: 64, cls: 'ch22', choice: { key, n: words.length, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}>${words.map((w) => `<span>${w}</span>`).join('')}</div>`).join('') })
const key22 = (word, a, { black, ring, half, k } = {}) => ({ k: 'k:' + (k || word), t: 'key', h: ST22.KEY, half, cls: `ky22 ${black ? 'bl22' : ''} ${half ? half + 'f22' : ''}`, html: `<button data-a="${a}">${ring ? ring22(26, 'hand') : ''}<span>${word}</span></button>` })
const fact22 = (l) => l.map(([a, b]) => `<p><span>${a}</span><b>${b}</b></p>`).join('')

/* ------------------------------------------------------------------ the pages. Each: (a) => { name, list, foot } */
const PAGES22 = {}
const says22 = {
  wifi: (s) => (!s.wifi ? 'Off' : s.net || 'Not connected'), bt: (s) => (s.bt === 2 ? 'Not built yet' : !s.bt ? 'Off' : s.dev.length ? many22(s.dev.length, 'device') : 'On'), data: (s) => (s.sim === 'none' ? 'No SIM card' : s.sim === 'pin' ? 'The SIM card asks for its PIN' : s.data ? 'Violet Mobile' : 'Off'),
  display: (s) => (s.dark ? 'Dark' : 'Light') + (s.night ? ', night light on' : s.when ? ', night light from 16:03' : ''), sound: (s) => (s.sound ? Math.round(s.sound * 100) + '%' : 'Silent'), home: (s) => (s.home ? 'List' : 'Tiles'), violet: (s) => (s.mac ? 'MacBook Pro, ' + s.model : 'No Mac'),
  lock: (s) => (!s.pass ? 'No passcode' : s.fp.length && s.finger ? `Passcode and ${many22(s.fp.length, 'finger')}` : 'Passcode'), apps: (s) => many22(APPS22s.filter((x) => !s.gone[x[0]]).length, 'app') + (away22(s).length ? `, ${away22(s).length} not on Home` : ''),
  battery: (s) => `${s.charge}%, ` + (s.plug ? 'charging' : 'about 12 hours'), storage: (s) => (s.low ? '62.8 GB of 64 GB' : '26 GB of 64 GB'), system: (s) => (s.update ? 'Violet 22' : 'Violet 23, up to date'),
}
const many22 = (n, what) => `${n} ${what}${n === 1 ? '' : 's'}`, away22 = (s) => APPS22s.filter((x) => s.away[x[0]] && !s.gone[x[0]])
const GROUPS22 = [
  ['Connections', [['wifi', 'Wi-Fi', 'wifi'], ['bt', 'Bluetooth', 'bluetooth'], ['data', 'Mobile data', 'bars']]],
  ['Display and sound', [['display', 'Display', 'sun'], ['sound', 'Sound', 'volume'], ['home', 'Home screen', 'home']]],
  ['Violet', [['violet', 'Violet', 'ring']]],
  ['Lock and privacy', [['lock', 'Lock', 'lock'], ['apps', 'Apps', 'four']]],
  ['Phone', [['battery', 'Battery', 'battery'], ['storage', 'Storage', 'drive'], ['system', 'System', 'info']]],
]
/** What matters now, the most urgent first, two at the most: [key, sign, name, line, word, what the word does] */
const now22 = (s) => [
  s.stopped && ['stopped', 'shield', `${s.stopped} was stopped`, 'It broke a rule', 'Look', 'go:apps'],
  s.low && ['low', 'drive', 'Only 1.2 GB left', 'Photos may not fit', 'Make room', 'go:storage'],
  !s.net && !(s.data && s.sim === 'ready') && ['offline', 'wifi', 'Not online', s.wifi ? 'No network is joined' : 'Wi-Fi is off', s.wifi ? 'Choose' : 'Turn on', s.wifi ? 'go:wifi' : 'do:online'],
  s.vpn && ['vpn', 'vpn', 'The VPN is on', 'All goes through it', 'Turn off', 'tg:vpn'],
  s.update && ['update', 'update', `Violet ${s.update} is ready`, 'It restarts once', 'Install', 'go:update'],
].filter(Boolean).slice(0, 2)
PAGES22.root = ({ s }) => ({ name: 'Settings', foot: 92, list: [
  ...now22(s).map(([k, sign, name, line, word, a]) => row22('now-' + k, name, { sign, line, a, cls: 'nw22', end: `<span class="pl22">${word}</span>` })),
  ...GROUPS22.flatMap(([g, l]) => [label22(g), ...l.map(([id, name, sign]) => row22(id, name, { sign, line: says22[id](s), a: 'go:' + id, cls: {}[id] || '' }))]),
] })

const busy22 = (on) => (on ? ring22(24, 'load') : '')
PAGES22.wifi = ({ s }) => { const near = s.nets.filter((n) => n[0] !== s.net)
  return { name: 'Wi-Fi', list: [
    !s.wifi ? head22('wifi', { sign: 'wifi', name: 'Wi-Fi', line: 'Off', sw: 'wifi' }) : s.net ? head22('wifi', { sign: 'wifi', name: s.net, line: s.test === 'run' ? 'Testing' : s.test || 'Connected, strong signal', sw: 'wifi', open: s.facts, high: 160, keys: pill22('Details', 'tg:facts', `<i class="ar22 ${s.facts ? 'tu22' : ''}">${sg12('arrow22', 16)}</i>`) + pill22(s.test === 'run' ? busy22(1) : 'Test', 'do:test') + pill22('Forget', 'ask:forget'), more: fact22([['IP address', '192.168.1.24'], ['Router', '192.168.1.1'], ['DNS', '192.168.1.1'], ['Wi-Fi address', '02:1A:2B:3C:4D:5E']]) }) : head22('wifi', { sign: 'wifi', name: 'Not connected', line: 'Choose a network', sw: 'wifi' }),
    ...(s.wifi ? [label22('Networks', busy22(s.looks)), ...near.map(([n, air, lock, known]) => row22('net-' + n, n, { a: lock && !known ? 'net:' + n : 'join:' + n, value: known && s.joining !== n ? 'Saved' : undefined, end: s.joining === n ? busy22(1) : `<span class="en22">${lock && !known ? sg12('lock22', 18, false, 1.7) : ''}${air22(air)}</span>` }))] : []),
    label22('Other ways to be online'), row22('relay', 'Your iPhone\u2019s internet', { value: s.relay ? 'Waiting' : 'Off', a: 'go:relay' }), row22('vpn', 'VPN', { value: s.vpn ? 'On' : 'Off', a: 'do:none' }),
  ] } }
PAGES22.join = ({ s, w }) => ({ name: w.net, keys: 'join', list: [label22('Password'), { k: 'f:pw', t: 'box', h: 64, cls: 'fd22', html: `<span class="ty22">${s.shown ? esc22(s.typed) : '\u2022'.repeat(s.typed.length)}<u></u></span>${pill22(s.shown ? 'Hide' : 'Show', 'tg:shown')}` }, note22('pw', s.typed.length < 8 ? 'At least 8 characters.' : '')] })

PAGES22.display = ({ s }) => ({ name: 'Display', list: [
  { k: 'day', t: 'box', h: 128, cls: 'dy22', html: [['Light', 'sun', 0], ['Dark', 'moon', 1]].map(([n, m, v]) => `<button class="${v ? 'dk' : ''}" data-a="turn:${v}" aria-pressed="${s.dark === v}">${M7(m, 34)}<span>${n}</span><i class="ck22" data-on="${v}">${sg12('check', 20)}</i></button>`).join('') },
  slider22('bright', 'Brightness'),
  gap22('n'), { k: 'sky', t: 'box', h: 236, cls: 'sk22', sky: 1, html: `<span class="wd22"><b>Night light</b><em>${s.night ? 'On until 8:12' : ['By hand', 'From 16:03 to 8:12', `From ${s.hours[0]}:00 to ${s.hours[1]}:00`][s.when]}</em></span>${sw22('night')}<svg viewBox="0 0 344 156" width="344" height="156" fill="none" stroke-linecap="round"><path class="f"/><path class="h" d="M0 0H344"/><path class="w"/><circle class="o" r="10"/><circle class="n" r="6"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/></svg><u></u><u></u>` },
  slider22('warm', 'Warmth'), choice22('when', ['By hand', 'With the sun', 'Hours']),
  label22('Motion'), row22('calm', 'Reduce motion', { line: 'Things change without moving', sw: 'calm', on: s.calm }),
] })

const calls22 = (s) => [label22('Call her'), row22('side', 'Hold the side key', { sw: 'side', on: s.side }), row22('swipe', 'Swipe in from the right edge', { sw: 'swipe', on: s.swipe })]
PAGES22.violet = ({ s }) => ({ name: 'Violet', list: !s.mac ? [head22('mac', { sign: 'ring', name: 'No Mac', line: 'She works on your Mac' }), key22('Pair a Mac', 'tg:mac', { black: 1 }), ...calls22(s)] : [
  head22('mac', { sign: 'ring', name: 'MacBook Pro', line: 'Connected', keys: pill22('Pair another', 'do:none') + pill22('Unpair', 'ask:unpair') }),
  label22('She may'), row22('see', 'See the screen without asking', { sw: 'see', on: s.see }), row22('hear', 'Listen through the microphone', { sw: 'hear', on: s.hear }), row22('cam', 'Look through the camera', { sw: 'cam', on: s.cam }), ...calls22(s),
  label22('Who answers'), ...[['Violet', 'on your Mac'], ['GPT-6.2 Sol', ''], ['GPT-6.1 Terra', '']].map(([m, v]) => row22('m-' + m, m, { value: v, a: 'set:model:' + m, end: check22(s.model === m) })), ...(s.model === 'Violet' ? [] : [label22('How long she thinks'), choice22('think', ['Short', 'Medium', 'Long'])]),
] })

/** What the one that was touched is, in a box under them */
const under22 = (k, { sign, name, line, h, more }) => ({ k, t: 'box', h: 80 + h, cls: 'us22', html: `<div class="rw22 tw22"><span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span></div><div class="mo22" style="top:80px">${more}</div>` })
PAGES22.lock = ({ s }) => ({ name: 'Lock', list: [
  row22('pass', 'Passcode', { line: s.pass ? 'Asked for when the phone wakes' : 'Anyone can open this phone', sw: 'pass', on: s.pass }), ...(s.pass ? [row22('change', 'Change passcode', { a: 'do:none' })] : []),
  label22('Fingers'), { k: 'fp', t: 'box', h: s.fp.length > 2 ? 276 : 136, cls: 'fp22', html: [...s.fp.map((n, i) => `<button data-fp="${i}" data-a="finger:${i}" class="${s.felt === i ? 'fe22' : s.fopen === i ? 'on22' : ''}">${M7('finger', 56)}<span>${esc22(n)}</span></button>`), s.fp.length < 5 ? `<button data-fp="add" data-a="go:add">${sg12('plus', 24)}<span>Add</span></button>` : ''].join('') },
  ...(s.fopen >= 0 ? [under22('fo' + s.fopen, { sign: 'finger', name: s.fp[s.fopen], line: 'Opens the phone', h: 48, more: keys22(pill22('Rename', 'do:none'), pill22('Remove', 'do:unfinger')) })] : []),
  row22('finger', 'Open the phone with a finger', { sw: 'finger', on: s.finger && s.pass }), note22('fp', s.fp.length ? 'Touch the side key to see which one it is.' : 'Up to five fingers. They never leave this phone.'),
  label22('Cable'), row22('cable', 'A computer may use this phone', { line: s.cable ? 'While it is unlocked and on the cable' : 'Now the cable only charges', sw: 'cable', on: s.cable }),
] })

PAGES22.add = ({ s }) => ({ name: 'Add a finger', list: [
  { k: 'fin', t: 'scene', h: 168 + 32 + 44, cls: 'no22 ad22', html: `<span>${M7('finger', 168)}${M7('finger', 168)}</span><b>${s.share >= 100 ? 'Added' : s.share ? 'Again' : 'Touch the side key'}</b><em>${s.share >= 100 ? 'Which finger is it?' : s.share ? 'Lift your finger, then touch it once more.' : 'Rest your finger on it, do not press.'}</em>` },
  ...(s.share >= 100 ? [['Right thumb', 'l'], ['Right index', 'r'], ['Left thumb', 'l'], ['Left index', 'r']].map(([n, half]) => key22(n, 'called:' + n, { half })).concat(key22('Another name', 'do:none')) : []),
] })
const CAP22 = { Location: 'place', Microphone: 'mic', Camera: 'camera', Internet: 'globe' }, MAY22 = { Location: 'Know where you are', Microphone: 'Hear you', Camera: 'See through the camera', Internet: 'Go online' }
const HOW22 = [['Only tell my Mac', 'Nothing is stopped'], ['Stop it', 'If I added it, until I let it run again'], ['Stop any app', 'Also those that came with the phone']]
/** A row that opens in place: under it what `more` has, `high` more */
const opens22 = (k, name, line, { sign, on, a, more, high, value, pill }) => ({ k, t: 'box', h: 80 + (on ? high : 0), cls: 'us22', html: `<div class="rw22 tw22" data-a="${a}" role="button" tabindex="0" aria-expanded="${!!on}"><span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span>${pill || `${value ? `<span class="vl22">${value}</span>` : ''}<i class="ar22 ${on ? 'tu22' : ''}">${sg12('arrow22', 20)}</i>`}</div><div class="mo22" style="top:80px">${more}</div>` })
const may22 = (cap, n, word, v) => `<button class="ap22" data-a="may:${cap}:${n}" role="switch" aria-checked="${!!v}"><span>${word}</span><i class="sw22" data-sw="may:${cap}:${n}"><i></i></i></button>`
const keys22 = (...l) => `<span class="ks22 in">${l.join('')}</span>`
const size22 = (mb) => (mb < 1 ? `${mb * 1000} KB` : `${mb} MB`), mine22 = (n) => n === 'Rounds' || n === 'Tide Table', onhome22 = (n, on) => `<button class="ap22" data-a="onhome:${n}" role="switch" aria-checked="${!!on}"><span>On Home</span><i class="sw22" data-sw="onhome:${n}"><i></i></i></button>`
const app22 = (s, [n, m, mb]) => { const caps = Object.entries(s.uses).filter(([, l]) => n in l), can = caps.filter(([, l]) => l[n]).map(([c]) => c.toLowerCase()).join(', '); return opens22('a:' + n, n, can.replace(/^./, (c) => c.toUpperCase()) || (caps.length ? 'May use nothing' : 'Needs nothing'), { sign: m, on: s.open === n, a: `tgl:open:${n}`, value: size22(mb), pill: s.away[n] ? pill22('Put on Home', 'onhome:' + n) : '', high: caps.length * 52 + 52 + 48, more: onhome22(n, !s.away[n]) + caps.map(([c, l]) => may22(c, n, MAY22[c], l[n])).join('') + keys22(pill22('Open', 'do:none'), mine22(n) ? pill22('Delete', 'ask:delete') : '') }) }
/** Everything somebody asked for, as half rows; and who it is under the one that is open */
const uses22 = (s) => [label22('What they may use'), { k: 'uses', t: 'box', h: 164, cls: 'ti22', html: Object.entries(s.uses).map(([cap, l]) => { const n = Object.values(l).filter(Boolean).length; return `<button data-a="tgl:uopen:${cap}" data-cap="${cap}" class="${s.uopen === cap ? 'on22' : ''}" aria-expanded="${s.uopen === cap}"><span class="mk22">${mark22(CAP22[cap])}</span><b>${cap}</b><em>${n ? many22(n, 'app') : 'None'}</em></button>` }).join('') },
  ...(s.uopen ? [under22('u:' + s.uopen, { sign: CAP22[s.uopen], name: s.uopen, line: s.uopen === 'Internet' ? 'May go online' : 'May use it', h: Object.keys(s.uses[s.uopen]).length * 52 + 8, more: Object.entries(s.uses[s.uopen]).map(([n, v]) => may22(s.uopen, n, n, v)).join('') })] : [])]
PAGES22.apps = ({ s }) => { const there = (l) => l.filter((x) => !s.gone[x[0]] && !s.away[x[0]]).map((x) => app22(s, x)), away = away22(s); return { name: 'Apps', list: [
  ...(s.stopped ? [label22('Stopped'), row22('st', s.stopped, { sign: 'myviolet', line: 'It broke a rule', end: pill22('Let it run', 'do:release') })] : []),
  ...(away.length ? [label22('Not on Home'), ...away.map((x) => app22(s, x))] : []), ...uses22(s),
  label22('Yours'), ...there(APPS22s.slice(0, 2)), label22('Came with the phone'), ...there(APPS22s.slice(2)),
  label22('Violet Shield'), row22('shield', 'My Mac watches what apps do', { sw: 'shield', on: s.shield }), ...(s.shield ? [label22('When an app breaks a rule'), ...HOW22.map(([n, l], i) => row22('how' + i, n, { line: l, a: 'set:how:' + i, end: check22(s.how === i) }))] : []),
] } }

/* ---- the other connections */
const dev22 = (s, [n, m]) => opens22('d:' + n, n, m === 'keyboard' || m === 'mouse' ? 'Connects by itself' : 'Paired', { sign: m, on: s.dopen === n, a: `tgl:dopen:${n}`, high: 48, more: keys22(pill22('Forget', 'undev:' + n)) })
PAGES22.bt = ({ s }) => ({ name: 'Bluetooth', list: [
  label22('Yours'), ...(s.dev.length ? s.dev.map((d) => dev22(s, d)) : [row22('nodev', 'Nothing yet', { line: 'Choose what is near, below' })]),
  label22('Near', busy22(1)), ...s.near.map(([n, m]) => row22('n:' + n, n, { sign: m, h: 80, end: s.pairing === n ? busy22(1) : pill22('Pair', 'pair:' + n) })),
] })
PAGES22.nobt = () => ({ name: 'Bluetooth', list: [{ k: 'none', t: 'scene', h: 72 + 16 + 44, cls: 'no22', html: `${ring22(72)}<b>Not built yet</b><em>Violet can build it for this phone.</em>` }, key22('Build with Violet', 'do:none', { black: 1, ring: 1 })] })
/** Figures to type on, three in a line */
const pad22 = (ok) => ({ k: 'pad', t: 'box', h: 268, cls: 'pd22', html: [...'123456789', 'back', '0', 'go'].map((c, i) => `<button data-a="key:${c}" class="${c === 'go' ? `go22 ${ok ? 'ok22' : ''}` : ''}" style="left:${i % 3 * 116}px;top:${Math.floor(i / 3) * 68}px" ${c === 'back' ? 'aria-label="Back"' : ''}>${c === 'back' ? sg12('left', 20) : c === 'go' ? 'Open' : c}</button>`).join('') })
PAGES22.data = ({ s }) => ({ name: 'Mobile data', list: [
  s.sim === 'none' ? head22('data', { sign: 'bars', name: 'No SIM card', line: 'Put one in to go online with it' }) : s.sim === 'pin' ? head22('data', { sign: 'bars', name: 'The SIM card is locked', line: 'Its PIN opens it' })
    : head22('data', { sign: 'bars', name: s.data ? 'Violet Mobile' : 'Mobile data', line: !s.data ? 'Off' : s.sim === 'away' ? 'Abroad: data can cost more' : `${s.net ? 'Ready' : 'In use'}, good signal`, sw: 'data' }),
  ...(s.sim === 'pin' ? [{ k: 'f:pin', t: 'box', h: 64, cls: 'fd22', html: `<span class="ty22">${s.pin ? '\u2022'.repeat(s.pin.length) : '<em style="margin:0">PIN</em>'}</span>` }, note22('pin', 'After three wrong ones the card is blocked.'), pad22(s.pin.length > 3)]
    : [...(s.data && s.sim === 'ready' ? [row22('test', 'Test the connection', { value: s.test === 'run' ? '' : s.test ? '48 Mbps, 22 ms' : '', a: 'do:test', end: s.test === 'run' ? busy22(1) : '' })] : []), row22('cap', 'Stop at 100 MB a day', { line: 'Then it waits until midnight', sw: 'cap', on: s.cap }), note22('call', 'Data only. This phone cannot call, text or reach 911.', 2)]),
] })
PAGES22.relay = ({ s }) => ({ name: 'Your iPhone\u2019s internet', list: [
  row22('on', 'Go online through my iPhone', { sw: 'relay', on: s.relay }),
  { k: 'code', t: 'box', h: 148, cls: 'cd22', html: `<b>3FA9 4C0B 17DE</b><em>${s.relay ? 'Waiting for your iPhone' : 'Open Violet Relay on your iPhone<br>and type this code there.'}</em>${s.relay ? busy22(1) : ''}` }, ...(s.relay ? [note22('how', 'Open Violet Relay on your iPhone and type this code there.', 2)] : [row22('new', 'New code', { a: 'do:none' })]),
] })

/* ---- sound, Home, the phone */
PAGES22.sound = ({ s }) => ({ name: 'Sound', list: [slider22('sound', 'Volume', { steps: 15 }), row22('shake', 'Vibration', { line: 'A small tap when you press', sw: 'shake', on: s.shake })] })
/** Home as it is with what is chosen: its tiles or its list, a field over them, her key at the foot */
const mini22 = (s, list) => { const f = s.field ? 18 : 0, h = Math.floor((124 - f - 8) / 3 * 2) / 2; return `<svg viewBox="0 0 122 124" width="122" height="124">${s.field ? '<rect class="q" width="122" height="14" rx="7"/>' : ''}${list ? [0, 1, 2, 3, 4, 5].slice(0, s.field ? 5 : 6).map((i) => `<rect class="t" y="${f + i * 21.5}" width="122" height="17.5" rx="6"/>`).join('') : [0, 1, 2, 3, 4, 5].map((i) => `<rect class="t" x="${i % 2 * 63}" y="${f + Math.floor(i / 2) * (h + 4)}" width="59" height="${h}" rx="8"/>`).join('')}${[, '<rect class="v" x="41" y="106" width="40" height="14" rx="7"/>', '<circle class="v" cx="109" cy="111" r="9"/>', '<rect class="v" x="4" y="104" width="114" height="16" rx="8"/>'][s.key] || ''}</svg>` }
PAGES22.home = ({ s }) => ({ name: 'Home screen', list: [
  { k: 'mini', t: 'box', h: 204, cls: 'mi22', html: ['Tiles', 'List'].map((n, i) => `<button data-a="set:home:${i}" aria-pressed="${s.home === i}">${mini22(s, i)}<span>${n}</span>${check22(s.home === i)}</button>`).join('') },
  row22('field', 'Search field', { sw: 'field', on: s.field }), label22('Violet\u2019s key'), choice22('key', ['None', 'Middle', 'Right', 'Wide']), label22('More'), row22('away', 'Apps on Home', { value: away22(s).length ? `${away22(s).length} not there` : 'All', a: 'go:apps' }), row22('looks', 'Icons and looks', { value: 'OS Store', a: 'do:none' }),
] })
PAGES22.battery = ({ s }) => ({ name: 'Battery', list: [
  { k: 'lvl', t: 'box', h: 148, cls: 'bt22', html: ['a', 'b'].map((c) => `<div class="${c}"><b>${s.charge}<i>%</i></b></div>`).join('') },
  { k: 'say', t: 'figure', h: 44, cls: 'sy22', html: `<b>${s.plug ? 'Full at 15:40' : 'About 12 hours left'}</b><em>${s.plug ? 'It charges' : 'Until about 2:00'}</em>` },
  row22('used', 'What used it', { value: 'My Violet', a: 'do:none' }),
] })
const PARTS22 = [['Files', 24.8, '24.8 GB', 'Photos, notes, recordings and what else your apps keep.'], ['System', 1.2, '1.2 GB', 'Violet twice: the one that runs, and the one it can go back to.'], ['Apps', .04, '41 MB', '']]
PAGES22.storage = ({ s }) => { const by = APPS22s.filter((x) => !s.gone[x[0]]).slice().sort((a, b) => b[2] - a[2]); return { name: 'Storage', list: [
  { k: 'used', t: 'figure', h: 114, cls: 'fg22', html: `<b>${s.low ? '62.8' : '26'}<i> GB</i></b><strong>used of 64 GB</strong><em>${s.low ? '1.2' : '38'} GB free</em>` },
  { k: 'bar', t: 'box', h: 64, cls: 'br22', html: PARTS22.map(([n, , mb]) => `<button data-part="${n}" data-a="set:part:${n}" aria-pressed="${s.part === n}"><span>${n}</span><b>${mb}</b></button>`).join('') },
  ...(s.part === 'Apps' ? by.map((x) => opens22('b:' + x[0], x[0], mine22(x[0]) ? 'You added it' : 'Came with the phone', { sign: x[1], value: size22(x[2]), on: s.dopen === x[0], a: `tgl:dopen:${x[0]}`, high: 48, more: keys22(pill22('Open', 'do:none'), mine22(x[0]) ? pill22('Delete', 'ask:delete') : '') })) : [note22('pt', PARTS22.find((x) => x[0] === s.part)[3], 2), ...(s.part === 'Files' ? [row22('whose', 'Whose they are', { value: 'My Violet', a: 'do:none' })] : [])]),
] } }
PAGES22.system = ({ s }) => ({ name: 'System', list: [
  { k: 'ver', t: 'figure', h: 88, cls: 'fg22 ve22', html: `<b>Violet ${s.update ? 22 : 23}</b><em>Moto G Play</em>` },
  ...(s.update ? [key22('Install Violet 23', 'go:update', { black: 1 }), gap22('t')] : [row22('update', 'Software update', { value: 'Up to date', a: 'do:none' })]), row22('time', 'Date and time', { value: s.city + ', ' + (s.all ? '18:02' : '6:02 pm'), a: 'go:time' }),
  gap22('k'), key22('Restart', 'ask:restart', { half: 'l' }), key22('Power off', 'ask:off', { half: 'r' }),
] })
/** Violet's dots put the phone together: pictures of the phone's own code (settings/made.webp), as far as it is */
PAGES22.update = ({ s }) => ({ name: 'Software update', list: [
  { k: 'made', t: 'scene', h: 168 + 32 + 64, cls: 'no22 up22', html: `<span><canvas width="360" height="360"></canvas></span><b>Installing Violet 23</b><em class="pc">${Math.round(s.share)}%</em><em style="margin:0">You can use the phone meanwhile.</em>` },
] })
const CITY22 = [['Berlin', 'Germany', 9], ['Berkeley', 'California', 0], ['Bergen', 'Norway', 9], ['Bern', 'Switzerland', 9], ['Beijing', 'China', 16], ['Beirut', 'Lebanon', 10], ['San Francisco', 'California', 0], ['London', 'United Kingdom', 8], ['New York', 'New York', 3], ['Tokyo', 'Japan', 17]]
const hour22 = (s, by) => { const h = (18 + by) % 24; return (s.all ? h : (h + 11) % 12 + 1) + ':02' }
PAGES22.time = ({ s }) => { const by = CITY22.find((c) => c[0] === s.city)?.[2] || 0; return { name: 'Date and time', list: [
  { k: 'now', t: 'figure', h: 88, cls: 'fg22', html: `<b>${hour22(s, by)}</b><em>${by > 5 ? 'Monday 28' : 'Sunday 27'} December</em>` },
  row22('all', '24-hour time', { sw: 'all', on: s.all }), label22('City'), row22('city', s.city, { value: CITY22.find((c) => c[0] === s.city)?.[1], a: 'go:city' }),
] } }
/** A city is typed: what begins so stands over the field, the best nearest to the thumb */
PAGES22.city = ({ s }) => ({ name: '', keys: 'done', low: 496, field: s.q || '', hint: 'Type a city', list: !s.q ? [] : CITY22.filter((c) => c[0].toLowerCase().startsWith(s.q.toLowerCase())).slice(0, 4).reverse().map(([n, l, h]) => row22('c:' + n, n, { line: l, value: hour22(s, h), a: 'city:' + n })) })
PAGES22.dev = ({ s }) => ({ name: 'For developers', list: [...[['System', [['Version', '22'], ['Kernel', 'seL4'], ['Phone', 'Moto G Play'], ['Relay', 'relay.violet']]], ['Wi-Fi', [['Signal', '-52 dBm'], ['Channel', '149, 5745 MHz'], ['Access point', 'F0:9F:C2:01:02:03'], ['Key exchange', 'PSK'], ['Link', 'Wi-Fi 5, 1 stream, 80 MHz']]], ['Mobile data', [['Signal', '-84 dBm'], ['SIM card', 'Ready, \u20261234'], ['Address', '192.0.0.4']]], ['Fingerprint', [['Sensor', '0x1520'], ['Stored', '2 of 5, 1 KB'], ['Secure storage', 'Ready']]], ['Battery', [['Current', '-182 mA'], ['Temperature', '29 \u00b0C']]]].flatMap(([g, l]) => [label22(g), { k: 'x:' + g, t: 'box', h: l.length * 36 + 16, cls: 'dv22', html: fact22(l) }]),
  label22('Access point'), ...['Automatic', 'fast.t-mobile.com', 'wholesale'].map((n, i) => row22('apn' + i, n, { a: 'set:apn:' + i, end: check22(s.apn === i) })), label22('IP version'), choice22('ip', ['IPv6', 'Both', 'IPv4']), label22('Look'), slider22('seam', 'Spacing in apps', { steps: 4 })] })
/** What is found stands over the field, the best nearest to the thumb */
const FIND22 = [['dark light appearance black theme', () => row22('q-dark', 'Dark', { line: 'Display', a: 'turnto', end: '<i class="sw22" data-sw="dark"><i></i></i>' })], ['notes write app home missing', (s) => row22('q-notes', 'Notes', { sign: 'notes', line: s.away.Notes ? 'Not on Home' : 'On Home', ...(s.away.Notes ? { end: pill22('Put on Home', 'onhome:Notes') } : {}), a: 'do:none' })], ['brightness light screen', () => slider22('bright', 'Brightness')], ['volume sound loud', () => slider22('sound', 'Volume', { steps: 15 })], ['night light warm evening', () => row22('q-night', 'Night light', { line: 'Display', sw: 'night' })], ['data mobile sim cellular', () => row22('q-data', 'Mobile data', { line: 'Connections', a: 'go:data' })], ['date time clock city', () => row22('q-time', 'Date and time', { line: 'System', a: 'go:time' })], ['wi-fi wifi internet network', () => row22('q-wifi', 'Wi-Fi', { line: 'Connections', a: 'go:wifi' })]]
PAGES22.search = ({ s }) => { const hits = s.q ? FIND22.filter(([w]) => w.split(' ').some((x) => x.startsWith(s.q.toLowerCase()))).slice(0, 4).reverse().map((h) => h[1](s)) : []; return { name: '', keys: 'search', low: 496, field: s.q || '', hint: 'Search settings', list: s.q && !hits.length ? [{ k: 'none', t: 'figure', h: 44, cls: 'no22', html: `<b>Nothing found for \u201c${esc22(s.q)}\u201d</b><em>Violet can add it.</em>` }, key22('Add it with Violet', 'do:none', { black: 1, ring: 1 })] : hits } }

/* ---- the first page in two other ways */
/** 671: five boxes, all of them on one glass; touched, a box opens and has its settings in it */
PAGES22.five = ({ s }) => ({ name: 'Settings', foot: 92, list: GROUPS22.map(([g, l]) => { const on = s.open === g, line = { Connections: `${says22.wifi(s)}, ${s.data ? 'mobile data on' : 'mobile data off'}`, 'Display and sound': `${s.dark ? 'Dark' : 'Light'}, ${Math.round(s.bright * 100)} bright, ${Math.round(s.sound * 100)} loud`, Violet: says22.violet(s), 'Lock and privacy': says22.lock(s), Phone: `${s.charge}%, ${says22.storage(s)}, Violet 22` }[g]
  return { k: 'g:' + g, t: 'box', h: 126 + (on ? l.length * 64 - 54 : 0), cls: 'gr22', html: `<button data-a="tgl:open:${g}" aria-expanded="${on}"><b>${g}</b><em class="${on ? 'of22' : ''}">${line}</em><span class="${on ? 'of22' : ''}">${l.map((x) => mark22(x[2], 28)).join('')}</span><i class="ar22 ${on ? 'tu22' : ''}">${sg12('arrow22', 20)}</i></button><div class="mo22" style="top:64px">${l.map(([id, n, m]) => `<button class="rw22" data-a="go:${id}"><span class="mk22">${mark22(m)}</span><span class="wd22"><b>${n}</b></span><span class="vl22">${esc22(says22[id](s))}</span></button>`).join('')}</div>` } }) })
/** 672: the phone tells how it is; every black word leads to what it says, light and dark turn right there */
PAGES22.told = ({ s }) => { const w = (t, a) => `<span role="button" tabindex="0" data-a="${a}">${t}</span>`; return { name: 'Settings', foot: 92, list: [
  { k: 'told', t: 'figure', h: 560, cls: 'td22', html: `<p>You are on ${w(s.net || 'no network', 'go:wifi')}, and ${w(s.data ? 'mobile data' : 'no mobile data', 'go:data')} is there when it ends.</p><p>The page is ${w(s.dark ? 'dark' : 'light', 'turnto')}, at ${w(Math.round(s.bright * 100), 'go:display')}. The sound is at ${w(Math.round(s.sound * 100), 'go:sound')}.</p><p>${w('Violet', 'go:violet')} thinks on your MacBook Pro.</p><p>It opens with your ${w('thumbs', 'go:lock')}. ${w('Two apps', 'go:apps')} know where you are.</p><p>${w(s.charge + '%', 'go:battery')} lasts until two in the morning, ${w('38 GB', 'go:storage')} are free, and ${w('Violet 23', 'go:system')} is ready.</p>` },
] } }

/* ------------------------------------------------------------------ what a touch does, beside going somewhere and throwing a switch */
const ACT22 = {
  tg: (a, k) => a.ch({ [k]: a.s[k] ? 0 : 1 }), tgl: (a, k, v) => a.ch({ [k]: a.s[k] === v ? '' : v }), set: (a, k, v) => a.ch({ [k]: isNaN(+v) ? v : +v }), go: (a, id) => a.go(id), net: (a, n) => { a.s.typed = ''; a.go('join', n) },
  may: (a, c, n) => { const u = structuredClone(a.s.uses); u[c][n] = u[c][n] ? 0 : 1; a.ch({ uses: u }) }, turn: (a, v, e) => a.turn(+v), finger: (a, i) => a.ch({ fopen: a.s.fopen === +i ? -1 : +i }), called: (a, n) => { a.s.fp = [...a.s.fp, n]; a.s.share = 0; a.back() },
  onhome: (a, n) => a.ch({ away: { ...a.s.away, [n]: a.s.away[n] ? 0 : 1 } }),
  join: (a, n) => { a.ch({ joining: n }); a.later(1.3, () => { if (a.s.joining === n) a.ch({ joining: '', net: n, facts: 0, test: '', nets: a.s.nets.map((q) => (q[0] === n ? [...q.slice(0, 3), 1] : q)) }) }) },
  undev: (a, n) => a.ch({ dev: a.s.dev.filter((d) => d[0] !== n), near: [...a.s.near, a.s.dev.find((d) => d[0] === n)], dopen: '' }), pair: (a, n) => { a.ch({ pairing: n }); a.later(1.4, () => a.ch({ pairing: '', dev: [...a.s.dev, a.s.near.find((d) => d[0] === n)], near: a.s.near.filter((d) => d[0] !== n) })) },
  city: (a, n) => { a.s.q = ''; a.ch({ city: n }); a.back() }, turnto: (a, _, e) => a.turn(a.s.dark ? 0 : 1, e), key: (a, c) => a.key(c),
  ask: (a, k) => a.ask(k), do: (a, k) => DO22[k]?.(a),
}
const DO22 = {
  online: (a) => a.ch({ wifi: 1, net: 'VIOLET LAB' }), release: (a) => a.ch({ stopped: '' }), unfinger: (a) => a.ch({ fp: a.s.fp.filter((_, i) => i !== a.s.fopen), fopen: -1 }),
  test: (a) => { a.ch({ test: 'run' }); a.later(1.6, () => a.ch({ test: '48 Mbps, 22 ms' })) },
}
const ASKS22 = { forget: ['Forget VIOLET LAB?', 'You need the password to join it again.', 'Forget', (a) => a.ch({ net: '', facts: 0, nets: a.s.nets.map((n) => (n[0] === a.s.net ? [...n.slice(0, 3), 0] : n)) })], unpair: ['Unpair this Mac?', 'Violet stops working until you pair one again.', 'Unpair', (a) => a.ch({ mac: 0 })], delete: ['Delete Rounds?', 'What you saved in it goes with it.', 'Delete', (a) => a.ch({ gone: { ...a.s.gone, Rounds: 1 }, open: '', dopen: '' })], restart: ['Restart?', 'It takes about a minute.', 'Restart', () => 0], off: ['Power off?', 'The side key turns it on again.', 'Power off', () => 0] }

/** The keyboard: only its keys */
const kbd22 = (go) => { const k = (c) => `<span data-a="key:${c}">${c}</span>`
  return `<div class="kb kb22">${['qwertyuiop', 'asdfghjkl'].map((r) => `<div>${[...r].map(k).join('')}</div>`).join('')}<div><span class="g">${I7('up', 20)}</span>${[...'zxcvbnm'].map(k).join('')}<span class="g" data-a="key:back">${I7('left', 20)}</span></div><div><span class="n">123</span><span class="sp" data-a="key:space"></span><span class="go" data-a="key:go">${go}</span></div></div>` }

/* ------------------------------------------------------------------ Settings on a phone */
const set22 = (at = 'root', o = {}) => (root) => {
  const p = phone22(root, { page: '<div class="st22"></div>', dark: !!o.dark }), host = p.s.querySelector('.st22'), s = Object.assign(STATE22(), { dark: o.dark ? 1 : 0 }, structuredClone(o.s || {})), views = [], timers = new Set()
  p.dev.classList.add('se22'); let n = 0, ends = false, hole = null, asked = null
  const near = (v) => Math.round(v * 2) / 2, sp = springs22(() => draw())
  const a = { s, p, root, get w() { return views.at(-1) },
    ch: (d) => { Object.assign(s, d); render(); return a }, later: (t, f) => { const i = setTimeout(() => { timers.delete(i); if (!ends) f() }, still ? 0 : t * 1000 / (window.slow12 || 1)); timers.add(i) },
    go: (id, net = '') => { if (!PAGES22[id]) return; const w = view(id, net); views.push(w); fill(w); sp.set('x' + w.id, 360); sp.to('x' + w.id, 0, ST22.PAGE) }, back: (v) => { const w = views.at(-1); if (views.length < 2 || w.gone) return; w.gone = true; w.el.inert = true; sp.to('x' + w.id, 360, ST22.PAGE, v); views.at(-2) && fill(views.at(-2)) },
    turn: (v, from) => { if (s.dark === v) return; const b = from || a.mid('day', v ? '.dk' : ':not(.dk)') || [180, 200]; const was = p.s.cloneNode(true), cs = [...p.s.querySelectorAll('canvas')]; [...was.querySelectorAll('canvas')].forEach((c, i) => { c.width = cs[i].width; c.height = cs[i].height; if (c.width && c.height) c.getContext('2d').drawImage(cs[i], 0, 0) }); hole?.el.remove(); was.inert = true; was.classList.add('was22'); p.s.after(was); hole = { el: was, at: b }; sp.set('hole', 0); s.dark = v; wear(); render(); sp.to('hole', 1, ST22.TURN) },
    key: (c) => { const w = a.w, f = w.page === 'join' ? 'typed' : w.page === 'data' ? 'pin' : 'q', was = s[f]; if (c === 'back') return a.ch({ [f]: was.slice(0, -1) }); if (c === 'go') return w.page === 'join' ? (s.typed.length > 7 && (a.back(), ACT22.join(a, w.net))) : w.page === 'data' ? s.pin.length > 3 && a.ch({ sim: 'ready', pin: '' }) : w.page === 'city' ? (a.ch({ q: '' }), a.back()) : 0; if (was.length < 24) a.ch({ [f]: was + (c === 'space' ? ' ' : c) }) },
    ask: (k) => { const [name, line, yes, then] = ASKS22[k], e = document.createElement('div'); e.className = 'as22'; e.innerHTML = `<i></i><div><h2>${name}</h2><p>${line}</p><span><button data-no>Cancel</button><button data-yes>${yes}</button></span></div>`; asked?.e.remove(); host.append(e); asked = { e }; sp.set('ask', 0); sp.to('ask', 1, [.38, .92]); const off = (did) => { sp.to('ask', 0, [.26, 1]); a.later(.22, () => { e.remove(); if (asked?.e === e) asked = null }); if (did) then(a) }; finger19(p, e.querySelector('[data-no]'), { up: () => off() }); finger19(p, e.querySelector('[data-yes]'), { up: () => off(true) }) },
    /** Where the middle of a piece, or of something in it, stands on the glass now */
    mid: (k, q) => { const w = views.findLast((v) => !v.gone), e = w?.kids.get(k)?.el; let t = null; if (e) t = q ? e.querySelector(q) : e; else if (k[0] === '[') t = host.querySelector(k); if (!t) return null; const b = p.s.getBoundingClientRect(), r = t.getBoundingClientRect(), z = b.width / 360; return [(r.left + r.width / 2 - b.left) / z, (r.top + r.height / 2 - b.top) / z] },
    scroll: (to, t = .9) => new Promise((r) => { const w = a.w, from = w.off, t0 = performance.now(), f = (now) => { const u = clamp((now - t0) / 1000 / t * (window.slow12 || 1), 0, 1); w.off = mix(from, clamp(to, 0, most(w)), u * u * (3 - 2 * u)); draw(); u < 1 && !ends ? requestAnimationFrame(f) : r() }; if (still) { w.off = to; draw(); return r() } requestAnimationFrame(f) }) }
  const wear = () => { p.dev.classList.remove('dk', 'zdk', 'zlight'); for (const [c, on] of [['dk', s.dark], ['zdk', s.dark], ['zlight', !s.dark]]) p.s.classList.toggle(c, !!on) } // (only the glass: a picture of how it was lies beside it)
  const most = (w) => Math.max(0, w.high - 800)

  /* a page: what scrolls, the soft edges over it, its keys over them */
  const view = (id, net) => { const el = document.createElement('div'), root_ = ['root', 'five', 'told'].includes(id), find = id === 'search' || id === 'city'; el.className = 'pg22'; el.innerHTML = `<div class="in22"><h1></h1></div>${['h', 'f'].map((c) => `<div class="eg22 ${c}">${'<i><i></i></i>'.repeat(3)}<i></i></div>`).join('')}${root_ ? `<button class="rd22 fs" data-a="go:search" aria-label="Search">${sg12('search22', 20)}</button><button class="add22" data-a="do:add">${ring22(26, 'hand')}<span>Add a setting</span></button>` : find ? `<div class="sf22">${sg12('search22', 20)}<span class="ty22"></span><button data-a="back" aria-label="Close">${sg12('x', 20)}</button></div>${id === 'city' ? `<button class="rd22 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>` : ''}` : `<button class="rd22 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>`}`; el.style.setProperty('--bar', root_ ? '692px' : '760px')
    host.append(el); const w = { id: ++n, page: id, net, el, in: el.firstChild, kids: new Map(), order: [], twins: new Map(), off: 0, v: 0, high: 800, fresh: true }; touch(w); return w }
  const fill = (w) => { a.w_ = w; const spec = PAGES22[w.page]({ s, w }), was = w.order, seen = new Set(); w.in.firstChild.textContent = spec.name; w.foot = spec.foot ?? 48; w.low = spec.low; w.bar = w.page === 'root' || w.page === 'five' || w.page === 'told' ? 692 : 760; if ((w.kb?.dataset.k || '') !== (spec.keys || '')) { w.kb?.remove(); w.kb = null; if (spec.keys) { w.el.insertAdjacentHTML('beforeend', kbd22(spec.keys)); w.kb = w.el.lastElementChild; w.kb.dataset.k = spec.keys; sp.set('kb' + w.id, w.fresh ? 1 : 0); sp.to('kb' + w.id, 1, [.38, 1]) } } w.kb?.querySelector('.go').classList.toggle('pa22', (w.page === 'join' && s.typed.length < 8) ); if (spec.field !== undefined) w.el.querySelector('.sf22 .ty22').innerHTML = `${esc22(spec.field)}<u></u>${spec.field ? '' : `<em>${spec.hint}</em>`}`; let before = null
    const list = spec.list.filter(Boolean); list.forEach((q) => { const id = w.id + q.k; seen.add(q.k); let e = w.kids.get(q.k); const f = ST22.UNDER[before?.t]?.[q.t] ?? 0; q.gap = before?.half && q.half ? 0 : f
      if (!e) { const el = document.createElement('div'); el.className = 'pc22'; w.in.append(el); e = { el, html: '' }; w.kids.set(q.k, e); if (w.fresh) { sp.set('t' + id, 1); sp.set('h' + id, q.h) } else { sp.at('t' + id, 0, .002); sp.set('h' + id, q.h) } }
      Object.assign(e, { q, id, leaves: false }); if (e.html !== q.html) { e.html = q.html; e.el.innerHTML = q.html; marks7(e.el); rings(e.el) } e.el.className = `pc22 p-${q.t} ${q.cls || ''}`; sp.at('t' + id, 1, .002); sp.at('h' + id, q.h); if (w.fresh) return (before = q); sp.to('t' + id, 1, ST22.COME); sp.to('h' + id, q.h, ST22.OPEN); before = q })
    const order = list.map((q) => q.k); was.forEach((k, i) => { if (seen.has(k)) return; const e = w.kids.get(k); if (!e.leaves) { e.leaves = true; e.el.inert = true; sp.to('t' + e.id, 0, ST22.COME) } let j = i - 1; while (j >= 0 && !order.includes(was[j])) j--; order.splice(j < 0 ? 0 : order.indexOf(was[j]) + 1, 0, k) }); w.order = order
    for (const e of w.kids.values()) if (!e.leaves) state(w, e, w.fresh); w.fresh = false; draw() }
  const render = () => { for (const w of views) if (!w.gone) fill(w) }
  const val = (k) => { const [m, c, x] = k.split(':'); return m === 'may' ? s.uses[c][x] : m === 'onhome' ? !s.away[c] : k === 'finger' ? s.finger && s.pass : s[k] }
  const state = (w, e, now) => { const go = (id, v, k, eps) => { sp.at(id, v, eps); now ? sp.set(id, v) : sp.at(id).to !== v && sp.to(id, v, k) }
    e.el.querySelectorAll('[data-sw]').forEach((x) => { const k = x.dataset.sw; go('k' + k, val(k) ? 1 : 0, ST22.KNOB, .002); if (x.getAttribute('role') === 'switch') x.setAttribute('aria-checked', !!val(k)) })
    const { slider: r, choice: c } = e.q; if (r && !e.held) go('s' + r.key, s[r.key], [.34, .78], .0006); if (c && !e.held) { const v = s[c.key]; for (const [i, k] of [[0, 'l'], [1, 'r']]) { const id = k + c.key, to = v + i, ahead = (to > sp.v(id, to)) === !!i; go(id, to, ahead ? [.26, .86] : [.40, .88], .002) } }
    if (e.q.k === 'bar') PARTS22.forEach((x) => go('p' + x[0], s.part === x[0] ? 1 : 0, [.36, .92], .002)); if (e.q.k === 'fin') go('fill', s.share, [.5, 1], .05); if (e.q.k === 'made') go('made', s.share, [.5, 1], .05); if (e.q.k === 'lvl') go('lvl', s.charge, [.6, 1], .02); e.el.querySelectorAll('.lv').forEach(() => 0)
    if (e.q.sky) { const [f, t] = s.when === 2 ? s.hours : [16.05, 8.2], pl = (h) => ((h + 12) % 24) / 24; go('n0', pl(f), [.46, .82], .0004); go('n1', pl(t), [.46, .82], .0004); go('nt', s.when ? 1 : 0, ST22.COME, .002); go('no', s.when === 2 ? 1 : 0, ST22.COME, .002) } e.el.querySelectorAll('.dy22 [data-on], [data-on]').forEach((x) => (x.style.opacity = +x.dataset.on === s.dark ? 1 : 0)) }
  const rings = (el) => el.querySelectorAll('.rg22').forEach((e) => { if (e._r) return; const size = parseFloat(e.style.width), m = 24; e._r = ringIn16(e, size + m); e._r.size = size * .93; e._r.mode(e.dataset.mode); e.firstChild.style.margin = `${-m / 2}px` })

  /* ---- how it looks at this moment */
  const lay = (w) => { let y = ST22.TOP, k0 = false; if (w.low) { let all = 0, one = false; for (const k of w.order) { const e = w.kids.get(k), t = clamp(sp.v('t' + e.id), 0, 1); all += (sp.v('h' + e.id) + (one ? e.q.gap : 0)) * t; one = true } y = w.low - all } if (w.kb) w.kb.style.transform = `translateY(${((1 - sp.v('kb' + w.id, 1)) * 260).toFixed(1)}px)`; for (const k of w.order) { const e = w.kids.get(k), t = clamp(sp.v('t' + e.id), 0, 1); if (e.leaves && t < .01) { e.el.remove(); w.kids.delete(k); w.order = w.order.filter((x) => x !== k); sp.drop('t' + e.id); sp.drop('h' + e.id); continue }
      const h = sp.v('h' + e.id); if (e.q.half !== 'r') y += (k0 ? e.q.gap : e.q.t === 'scene' && !w.low ? (e.q.k === 'none' ? 172 : 88) : 0) * t; else y -= h; k0 = true; e.y = y; e.h = h; e.el.style.transform = `translateY(${near(y)}px)`; e.el.style.height = near(h * (e.q.t === 'box' ? t : 1)) + 'px'; e.el.style.opacity = t > .995 ? '' : smooth19(.15, 1, t).toFixed(3); y += h * t; look(e.el, e.q) }
    w.high = w.low ? 800 : y + w.foot; const M = most(w), off = w.off; w.in.style.transform = `translateY(${-near(off)}px)`
    for (const [i, c, gone, from, to] of [[1, 'h', off, 0, 128], [2, 'f', M - off, w.bar, 800]]) { const eg = w.el.children[i], v = smooth19(0, 16, gone); eg.style.opacity = v.toFixed(3); for (const k of w.kids.keys()) { const e = w.kids.get(k), id = c + k, there = v > 0 && e.y - off < to && e.y - off + e.h > from; let tw = w.twins.get(id); if (!there) { if (tw) { tw.el.forEach((x) => x.remove()); w.twins.delete(id) } continue }
        if (tw?.html !== e.html) { tw?.el.forEach((x) => x.remove()); tw = { html: e.html, el: [0, 1, 2].map((n_) => { const x = e.el.cloneNode(true), cs = e.el.querySelectorAll('canvas'); x.querySelectorAll('canvas').forEach((q, j) => { q.width = cs[j].width; q.height = cs[j].height; if (q.width) q.getContext('2d').drawImage(cs[j], 0, 0) }); eg.children[n_].firstChild.append(x); return x }) }; w.twins.set(id, tw) }
        for (const x of tw.el) { x.style.cssText = e.el.style.cssText; x.className = e.el.className; x.style.transform = `translateY(${near(e.y - off - (c === 'f' ? w.bar : 0))}px)`; look(x, e.q) } } } for (const [id, tw] of w.twins) if (!w.kids.has(id.slice(1))) { tw.el.forEach((x) => x.remove()); w.twins.delete(id) } }
  const look = (el, q) => { el.querySelectorAll('[data-sw]').forEach((x) => x.style.setProperty('--v', clamp(sp.v('k' + x.dataset.sw), -.1, 1.1).toFixed(3))); const { slider: r, choice: c, sky } = q
    if (r) { const v = sp.v('s' + r.key), way = 324, x = 20 + v * way, h = sp.v('g' + r.key), gl = sp.v('x0' + r.key), gr = sp.v('x1' + r.key), thin = (Math.abs(gl) + Math.abs(gr)) * .8; el.style.setProperty('--x', `${clamp(x, 6, 344).toFixed(2)}px`); el.style.left = 8 - h - Math.abs(gl) + 'px'; el.style.width = 344 + 2 * h + Math.abs(gl) + Math.abs(gr) + 'px'; el.style.setProperty('--t', `${(h - thin / 2).toFixed(2)}px`); el.style.setProperty('--gx', (h + Math.abs(gl)).toFixed(2) + 'px'); const say = Math.round(clamp(sp.at('s' + r.key).to, 0, 1) * 100); el.querySelectorAll('b').forEach((b) => (b.textContent = say)); el.querySelector('i').style.opacity = smooth19(3, 7, Math.min(x - 11 - (24 + el.querySelector('span').offsetWidth), v > .9 ? 344 - 24 - 24 - (x - 8) : 9)) * (x > 343 ? 0 : 1) }
    if (c) { const w = 344 / c.n, l = clamp(sp.v('l' + c.key), 0, c.n) * w, r1 = clamp(sp.v('r' + c.key), 0, c.n) * w; el.style.setProperty('--l', l.toFixed(2) + 'px'); el.style.setProperty('--r', (344 - r1).toFixed(2) + 'px') }
    if (sky) sky22(el, s, sp)
    if (q.k === 'fin') el.style.setProperty('--f', `${clamp(100 - sp.v('fill', s.share), 0, 100).toFixed(1)}%`)
    if (q.k === 'made') made22(el, sp.v('made', s.share) / 100)
    if (q.k === 'bar') { const all = PARTS22.reduce((n_, x) => n_ + x[1], 0), W = 336 - 0; let left = 0; const ws = PARTS22.map((x) => Math.max(mix({ System: 82 }[x[0]] || 66, { System: 138 }[x[0]] || 124, sp.v('p' + x[0], s.part === x[0] ? 1 : 0)), x[1] / all * W)), over = (ws.reduce((m, x) => m + x, 0) - W), big = ws.indexOf(Math.max(...ws)); ws[big] -= over; el.querySelectorAll('button').forEach((b, i) => { const on = clamp(sp.v('p' + PARTS22[i][0]), 0, 1); b.style.left = left.toFixed(1) + 'px'; b.style.width = ws[i].toFixed(1) + 'px'; b.style.setProperty('--v', on.toFixed(3)); b.style.setProperty('--w', smooth19(104, 122, ws[i]).toFixed(3)); left += ws[i] + 4 }) }
    if (q.cls?.startsWith('gr22')) el.style.setProperty('--o', smooth19(0, 60, parseFloat(el.style.height) - 126).toFixed(3))
    if (q.k === 'lvl') el.style.setProperty('--x', (sp.v('lvl', s.charge) * 3.44).toFixed(1) + 'px') }
  const draw = () => { const top = views.at(-1); for (const w of [...views]) { const x = sp.v('x' + w.id, 0); if (w.gone && x > 358) { w.el.remove(); views.splice(views.indexOf(w), 1); sp.drop('x' + w.id); continue } lay(w) }
    views.forEach((w, i) => { const x = sp.v('x' + w.id, 0), over = views[i + 1], ox = over ? clamp(sp.v('x' + over.id), 0, 360) : 360, u = 1 - ox / 360; w.el.style.transform = `translateX(${near(clamp(x, 0, 361) - 108 * u)}px)`; w.el.style.setProperty('--dim', (.1 * u).toFixed(3)); w.el.classList.toggle('wy22', x > .3); w.el.style.visibility = u > .999 ? 'hidden' : '' })
    if (hole) { const g = sp.v('hole'), [x, y] = hole.at, R = Math.hypot(Math.max(x, 360 - x), Math.max(y, 800 - y)) + 8, r = R * g; if (g > .998) { hole.el.remove(); hole = null } else hole.el.style.clipPath = `path(evenodd, "M0 0H360V800H0Z M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z")` }
    if (asked) { const u = sp.v('ask'); asked.e.firstChild.style.opacity = clamp(u, 0, 1); asked.e.lastChild.style.transform = `translateY(${((1 - u) * 240).toFixed(1)}px)` } }

  /* ---- a finger: it presses, pulls the page, pulls something on it, or takes the page back */
  const touch = (w) => { let raf = 0, last = 0; const P = (q) => { const b = p.s.getBoundingClientRect(), z = b.width / 360; return [(q.clientX - b.left) / z, (q.clientY - b.top) / z] }
    const glide = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1), M = most(w), over = w.off < 0 ? w.off : w.off > M ? w.off - M : 0; last = now; if (over) { const q = 2 * Math.PI / .42; for (let i = 0; i < 8; i++) { const o_ = w.off < 0 ? w.off : Math.max(0, w.off - M); w.v += (-q * q * o_ - 2 * q * w.v) * dt / 8; w.off += w.v * dt / 8 } if (Math.abs(over) < .3 && Math.abs(w.v) < 8) { w.off = w.off < M / 2 ? 0 : M; w.v = 0 } } else { w.off += w.v * dt; w.v *= .998 ** (dt * 1000); if (Math.abs(w.v) < 6) w.v = 0 } draw(); if ((w.v || w.off < 0 || w.off > M) && !ends) raf = requestAnimationFrame(glide) }
    const roll = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(glide) } }
    w.el.addEventListener('pointerdown', (e) => { if (e.button || w.gone) return; const from = P(e), caught = Math.abs(w.v) > 40, off0 = w.off, b = caught ? null : e.target.closest('[data-a]'), kid = [...w.kids.values()].find((k) => k.el.contains(e.target)), pull = kid?.q.slider || kid?.q.choice; let way = '', lx = [[performance.now(), ...from]], start = 0; w.v = 0; cancelAnimationFrame(raf); raf = 0; try { w.el.setPointerCapture(e.pointerId) } catch {} b?.classList.add('dn22')
      const end = !caught && kid?.q.sky && s.when === 2 ? [0, 1].map((i) => [Math.abs(from[0] - 8 - sp.v('n' + i) * 344), i]).sort((x, y) => x[0] - y[0])[0] : null, night = end && end[0] < 30 && Math.abs(from[1] - (kid.y - w.off + 80 + 27)) < 34 ? end[1] : -1
      if (kid?.q.slider) { start = sp.at('s' + pull.key).to; sp.to('g' + pull.key, 1, [.3, .8]) }
      const mv = (q) => { const c = P(q), dx = c[0] - from[0], dy = c[1] - from[1]; lx.push([performance.now(), ...c]); if (lx.length > 6) lx.shift(); if (!way && Math.hypot(dx, dy) > 6) { way = night >= 0 && Math.abs(dx) > Math.abs(dy) ? 'night' : pull && Math.abs(dx) > Math.abs(dy) ? 'pull' : Math.abs(dy) >= Math.abs(dx) ? 'list' : views.length > 1 && dx > 0 ? 'back' : 'none'; b?.classList.remove('dn22'); if (way !== 'pull' && kid?.q.slider) sp.to('g' + pull.key, 0, [.3, .8]); if (way === 'pull') { kid.held = true; from[0] += Math.sign(dx) * 6; start = kid.q.slider ? sp.v('s' + pull.key) : s[pull.key] } }
        if (way === 'night') { const o_ = sp.at('n' + (1 - night)).to, v = clamp((c[0] - 8) / 344, night ? o_ + .1 : 0, night ? 1 : o_ - .1), h = Math.round(v * 24 + 12) % 24; sp.set('n' + night, v); if (s.hours[night] !== h) { s.hours = s.hours.map((x, i) => (i === night ? h : x)) } sky22(kid.el, s, sp) }
        if (way === 'list') { const M = most(w), o_ = off0 - dy; w.off = o_ < 0 ? -rubber22(-o_, 800) : o_ > M ? M + rubber22(o_ - M, 800) : o_; draw() }
        if (way === 'back') { sp.set('x' + w.id, Math.max(0, dx - 6)); draw() }
        if (way === 'pull' && kid.q.slider) { const all = start + (c[0] - from[0]) / 324, v = clamp(all, 0, 1), k = pull.steps ? Math.round(v * pull.steps) / pull.steps : v; pull.steps ? sp.to('s' + pull.key, k, [.12, 1]) : sp.set('s' + pull.key, v); sp.set('x0' + pull.key, all < 0 ? rubber22(-all * 324, 14, .3) : 0); sp.set('x1' + pull.key, all > 1 ? rubber22((all - 1) * 324, 14, .3) : 0); s[pull.key] = k }
        if (way === 'pull' && kid.q.choice) { const n_ = pull.n, l = clamp(start + (c[0] - from[0]) / (344 / n_), 0, n_ - 1); sp.set('l' + pull.key, l); sp.set('r' + pull.key, l + 1); s[pull.key] = Math.round(l) } }
      const up = (q) => { for (const [t, f] of [['pointermove', mv], ['pointerup', up], ['pointercancel', up]]) w.el.removeEventListener(t, f); setTimeout(() => b?.classList.remove('dn22'), 60); const z = lx[0], c = P(q), t = (performance.now() - z[0]) / 1000, v = t > .004 && performance.now() - lx.at(-1)[0] < 90 ? [(c[0] - z[1]) / t, (c[1] - z[2]) / t] : [0, 0]
        if (kid?.q.slider) { sp.to('g' + pull.key, 0, [.3, .8]); sp.to('x0' + pull.key, 0, [.38, .55]); sp.to('x1' + pull.key, 0, [.38, .55]) }
        if (way === 'list') { w.v = -v[1]; roll() } else if (way === 'back') { const x = sp.v('x' + w.id); x + lands22(v[0], .998) > 180 ? a.back(v[0]) : sp.to('x' + w.id, 0, ST22.PAGE, v[0]) }
        else if (way === 'night') { sp.to('n' + night, ((s.hours[night] + 12) % 24) / 24, [.18, .8]); render() }
        else if (way === 'pull') { kid.held = false; if (kid.q.slider) { const by = clamp(lands22(v[0], .99) / 324, -.12, .12), n_ = clamp(s[pull.key] + by, 0, 1), k = pull.steps ? Math.round(n_ * pull.steps) / pull.steps : n_; s[pull.key] = k; sp.to('s' + pull.key, k, [.34, .72], pull.steps ? undefined : clamp(v[0], -500, 500) / 324) } render() }
        else if (!way && q.type !== 'pointercancel') { if (kid?.q.slider) { const v_ = clamp((c[0] - 8 - 10) / 324, 0, 1), k = pull.steps ? Math.round(v_ * pull.steps) / pull.steps : v_; s[pull.key] = k; sp.to('s' + pull.key, k, [.34, .72]); render() } else if (kid?.q.choice) a.ch({ [pull.key]: Math.min(pull.n - 1, Math.floor((c[0] - 8) / (344 / pull.n))) }); else if (b) does(b.dataset.a, c) } }
      w.el.addEventListener('pointermove', mv); w.el.addEventListener('pointerup', up); w.el.addEventListener('pointercancel', up); e.stopPropagation() })
    w.el.addEventListener('click', (e) => { const b = e.detail === 0 && e.target.closest('[data-a]'); if (b) does(b.dataset.a) })
    w.el.addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey) return; const M = most(w), n_ = clamp(w.off + e.deltaY / (p.s.getBoundingClientRect().width / 360), 0, M); if (n_ === w.off) return; e.preventDefault(); e.stopPropagation(); w.v = 0; w.off = n_; draw() }, { passive: false }) }
  const does = (what, from) => { const [f, ...l] = what.split(':'); if (f === 'back') return a.back(); if (f === 'turn') return a.turn(+l[0], from); if (f === 'turnto') return a.turn(s.dark ? 0 : 1, from); ACT22[f]?.(a, ...l) }

  views.push(view('root', '')); if (at !== 'root') { fill(views[0]); const w = view(at, o.net || ''); views.push(w) } render(); if (o.off) { views.at(-1).off = o.off; draw() } wear(); rings(host); marks7(host)
  const does_ = LOOP22[o.loop ?? at], stop = does_ ? loop22(root, async (t) => { t.on = async (k, q, s_) => { const m = a.mid(k, q); if (m) await t.tap(p, ...m, s_) }; await does_(t, a, p) }, o.pace) : null
  root.host._a22 = a; return () => { ends = true; stop?.(); sp.stop(); timers.forEach(clearTimeout) }
}
/* ------------------------------------------------------------------ what a piece shows by itself: t.on(key, part) touches a piece, t.wait, t.drag(p, way, s) */
const over22 = (a, k, q, dx, dy = 0) => { const m = a.mid(k, q); return m ? [m, [m[0] + dx, m[1] + dy]] : [[180, 400], [180, 400]] }
const leave22 = async (t, p) => { await t.drag(p, [[60, 420], [330, 428]], .42) }
const type22 = async (t, a, text, each = .16) => { for (const c of text) { await t.on(`[data-a="key:${c}"]`); await t.wait(each) } }
const LOOP22 = {
  root: async (t, a, p) => { await t.wait(.6); await a.scroll(420, 1.6); await t.wait(1.1); await a.scroll(0, 1.2); await t.wait(.5); await t.on('r:display'); await t.wait(1.6); await leave22(t, p); await t.wait(1) },
  five: async (t, a) => { await t.on('g:Connections', 'button'); await t.wait(1.8); await t.on('g:Display and sound', 'button'); await t.wait(1.8); await t.on('g:Display and sound', 'button'); await t.wait(.8) },
  told: async (t, a, p) => { await t.on('told', '[data-a="turnto"]'); await t.wait(1.8); await t.on('told', '[data-a="turnto"]'); await t.wait(1.4); await t.on('told', '[data-a="go:wifi"]'); await t.wait(1.5); await leave22(t, p); await t.wait(.6) },
  wifi: async (t, a) => { await t.on('h:wifi', '[data-a="tg:facts"]'); await t.wait(1.7); await t.on('h:wifi', '[data-a="tg:facts"]'); await t.wait(.7); await t.on('h:wifi', '[data-a="do:test"]'); await t.wait(3); await t.on('r:net-GUEST WIFI'); await t.wait(3.2); a.ch({ net: 'VIOLET LAB', test: '' }) },
  join: async (t, a) => { await type22(t, a, 'lab'); await t.wait(.4); await t.on('f:pw', '.pl22'); await t.wait(1.4); await t.on('f:pw', '.pl22'); await t.wait(.8); a.ch({ typed: 'violet' }) },
  bt: async (t, a) => { await t.on('n:Living room', '.pl22') ; await t.on('r:n:Living room', '.pl22'); await t.wait(3); await t.on('d:Keyboard'); await t.wait(1.8); await t.on('d:Keyboard', '.rw22'); await t.wait(.8); a.ch({ dev: a.s.dev.slice(0, 2), near: [['Living room', 'loudspeaker'], ['Mouse', 'mouse']] }) },
  data: async (t, a) => { await t.on('r:test'); await t.wait(3.4); await t.on('h:data', '.sw22'); await t.wait(1.6); await t.on('h:data', '.sw22'); await t.wait(1); a.ch({ test: '' }) },
  pin: async (t, a) => { await type22(t, a, '34'); await t.wait(.3); await t.on('[data-a="key:go"]'); await t.wait(2.6); a.ch({ sim: 'pin', pin: '12' }) },
  relay: async (t, a) => { await t.on('r:on'); await t.wait(2.8); await t.on('r:on'); await t.wait(1) },
  display: async (t, a, p) => { await t.on('day', '.dk'); await t.wait(1.7); await t.drag(p, over22(a, 's:bright', null, -96), .7); await t.wait(.7); await t.drag(p, over22(a, 's:bright', null, 60), .3); await t.wait(1); await t.on('day', 'button:not(.dk)'); await t.wait(1.6); await t.on('sky', '.sw22'); await t.wait(1.2); await t.on('sky', '.sw22'); a.ch({ bright: .72 }) },
  night: async (t, a, p) => { await t.drag(p, over22(a, 's:warm', null, 110), .8); await t.wait(1); const m = a.mid('sky'); await t.drag(p, [[8 + 10 / 24 * 344, m[1] + 6], [8 + 7 / 24 * 344, m[1] + 8]], .8); await t.wait(1.2); const c = a.mid('c:when'); await t.tap(p, 180, c[1]); await t.wait(1.8); await t.tap(p, 290, c[1]); await t.wait(1); a.ch({ warm: .45, hours: [22, 7] }) },
  sound: async (t, a, p) => { await t.drag(p, over22(a, 's:sound', null, 120), .7); await t.wait(1); await t.drag(p, over22(a, 's:sound', null, -90), .25); await t.wait(1.2); await t.on('r:shake'); await t.wait(1); await t.on('r:shake'); a.ch({ sound: 6 / 15 }) },
  home: async (t, a, p) => { await t.on('mini', 'button:last-child'); await t.wait(1.2); await t.on('r:field'); await t.wait(1.2); const c = a.mid('c:key'); for (const x of [222, 308, 52]) { await t.tap(p, x, c[1]); await t.wait(1) } await t.on('mini', 'button'); await t.wait(.6); await t.on('r:field'); await t.tap(p, 138, c[1]) },
  violet: async (t, a, p) => { await t.on('r:see'); await t.wait(1.2); await t.on('r:see'); await t.wait(.6); await a.scroll(300, 1.1); await t.wait(.6); await t.on('r:m-GPT-6.1 Terra'); await t.wait(1); await t.on('r:m-Violet'); await t.wait(1.4); await t.on('r:m-GPT-6.2 Sol'); await t.wait(1.2); await a.scroll(0, 1) },
  lock: async (t, a, p) => { await t.tap(p, 364, 300, .5); a.ch({ felt: 0 }); await t.wait(1.5); a.ch({ felt: -1 }); await t.wait(.7); await t.on('fp', '[data-fp="1"]'); await t.wait(1.8); await t.on('fp', '[data-fp="1"]'); await t.wait(1); await t.on('r:pass'); await t.wait(1.5); await t.on('r:pass'); await t.wait(.6) },
  apps: async (t, a) => { await t.on('a:Notes', '.pl22'); await t.wait(1.6); await t.on('uses', '[data-cap="Microphone"]'); await t.wait(1.2); await t.on('u:Microphone', '.ap22'); await t.wait(1.1); await t.on('u:Microphone', '.ap22'); await t.wait(.6); await t.on('uses', '[data-cap="Microphone"]'); await t.wait(.7); await a.scroll(260, .9); await t.on('a:Rounds', '.rw22'); await t.wait(2); await t.on('a:Rounds', '.rw22'); await t.wait(.6); await a.scroll(0, .9); a.ch({ away: { Maps: 1, Notes: 1 } }) },
  shield: async (t, a) => { await t.on('r:st', '.pl22'); await t.wait(1.2); await a.scroll(9999, 1.6); await t.wait(.6); await t.on('r:how2'); await t.wait(1.2); await t.on('r:how1'); await t.wait(1); await a.scroll(0, 1.2); a.ch({ stopped: 'Rounds' }) },
  battery: async (t, a) => { await t.wait(1); a.ch({ plug: 1, charge: 63 }); for (let i = 64; i < 74; i++) { await t.wait(.35); a.ch({ charge: i }) } await t.wait(1.2); a.ch({ plug: 0, charge: 62 }) },
  storage: async (t, a) => { await t.on('bar', '[data-part="Files"]'); await t.wait(1.6); await t.on('bar', '[data-part="System"]'); await t.wait(1.6); await t.on('bar', '[data-part="Apps"]'); await t.wait(1.2); await t.on('b:Rounds', '.rw22'); await t.wait(1); await t.on('b:Rounds', '.ks22 .pl22:last-child'); await t.wait(1.4); await t.on('[data-yes]'); await t.wait(1.8); a.ch({ gone: {} }) },
  system: async (t, a, p) => { a.s.share = 0; await t.on('k:Install Violet 23'); await t.wait(.8); for (let i = 1; i <= 25; i++) { a.ch({ share: i * 4 }); await t.wait(.12) } await t.wait(.7); a.ch({ update: 0 }); await leave22(t, p); await t.wait(1.8); a.ch({ update: 23 }) },
  update: async (t, a) => { for (let i = 0; i <= 50; i++) { a.ch({ share: i * 2 }); await t.wait(.14) } await t.wait(.8); a.ch({ share: 0 }) },
  time: async (t, a) => { await t.on('r:city'); await t.wait(.9); await type22(t, a, 'ber'); await t.wait(1); await t.on('r:c:Berlin'); await t.wait(2); await t.on('r:all'); await t.wait(1.2); await t.on('r:all'); await t.wait(.6); a.ch({ city: 'San Francisco' }) },
  city: async (t, a) => { await type22(t, a, 'l'); await t.wait(1); a.ch({ q: 'be' }); await t.wait(.8); await type22(t, a, 'r'); await t.wait(1.6) },
  add: async (t, a, p) => { a.ch({ share: 0 }); await t.wait(.6); for (let i = 1; i <= 8; i++) { await t.tap(p, 364, 300, .3); a.ch({ share: i * 12.5 }); await t.wait(.35) } await t.wait(1.6) },
  now: async (t, a) => { await t.on('r:now-offline', '.pl22'); await t.wait(1.2); a.ch({ net: '', wifi: 0 }); await t.wait(.4) },
  dev: async (t, a) => { await a.scroll(9999, 2.4); await t.wait(1.2); await a.scroll(0, 1.4) },
  search: async (t, a) => { await type22(t, a, 'rk'); await t.wait(.8); await t.on('r:q-dark'); await t.wait(1.8); await t.on('r:q-dark'); await t.wait(1.2); a.ch({ q: '' }); await t.wait(.8); await type22(t, a, 'note'); await t.wait(.8); await t.on('r:q-notes', '.pl22'); await t.wait(1.4); a.ch({ q: 'da', away: { Maps: 1, Notes: 1 } }) },
}
/** How far the phone is put together, 0 to 1: a picture of the phone's own for every hundredth (settings/made.webp, ten across) */
const MADE22 = new Image(); MADE22.src = HERE22 + 'made.webp'
const made22 = (el, share) => { const c = el.querySelector('canvas'), i = clamp(Math.round(share * 99), 0, 99); if (!c || c._i === i) return; const put = () => { const g = c.getContext('2d'); g.clearRect(0, 0, 360, 360); g.drawImage(MADE22, i % 10 * 360, Math.floor(i / 10) * 360, 360, 360, 0, 0, 360, 360) }; c._i = i; MADE22.complete ? put() : MADE22.addEventListener('load', put, { once: true }) }
/** The day from noon to noon: the way of the sun, the bowl of the night under the horizon, filled with the light where that is on */
const sky22 = (el, s, sp) => { const W = 344, noon = 12.12, line = 54, at = (x) => 8 + 44 * (1 - Math.cos(((x / W * 24 + 12 - noon) / 12) * Math.PI)), sky = at((16.05 - 12) / 24 * W), svg = el.querySelector('svg'), q = (c) => svg.querySelector(c), n0 = sp.v('n0') * W, n1 = sp.v('n1') * W, t = clamp(sp.v('nt'), 0, 1), own = clamp(sp.v('no'), 0, 1), warm = clamp(sp.v('swarm', s.warm), 0, 1)
  let d = ''; for (let i = 0; i <= 86; i++) d += `${i ? 'L' : 'M'}${i * 4} ${at(i * 4).toFixed(2)}`; if (!svg._d) { svg._d = 1; q('.w').setAttribute('d', d) } const pts = []; for (let x = n0; x <= n1 + .01; x += Math.min(4, Math.max(.5, n1 - x || 4))) { pts.push(`${x.toFixed(1)} ${Math.max(sky, at(x)).toFixed(2)}`); if (x === n1) break } q('.f').setAttribute('d', pts.length > 1 ? `M${n0.toFixed(1)} ${sky}L${pts.join('L')}L${n1.toFixed(1)} ${sky}Z` : ''); const L = [[255, 238, 226], [255, 210, 167], [255, 161, 72]], k = warm * 2, i = k < 1 ? 0 : 1, c = L[i].map((v, j) => Math.round(mix(v, L[i + 1][j], k - i))); q('.f').setAttribute('fill', `rgb(${c})`); q('.f').style.opacity = t.toFixed(3); q('.h').setAttribute('d', `M0 ${sky.toFixed(2)}H344`)
  const now = (14.03 - 12) / 24 * W; for (const e of ['.o', '.n']) { q(e).setAttribute('cx', now); q(e).setAttribute('cy', at(now)) } svg.querySelectorAll('.e').forEach((e, j) => { e.setAttribute('transform', `translate(${[n0, n1][j].toFixed(1)} ${sky.toFixed(1)}) scale(${own.toFixed(3)})`) }); const [f, u] = s.when === 2 ? [`${s.hours[0]}:00`, `${s.hours[1]}:00`] : ['16:03', '8:12']; el.querySelectorAll('u').forEach((e, j) => { e.textContent = [f, u][j]; e.style.opacity = t.toFixed(3); e.style.transform = `translateX(${clamp([n0, n1][j], j ? 94 : 40, j ? W - 40 : W - 96).toFixed(1)}px) translateX(-50%)` }) }

// from: v22/settings/signs.js
;(window.ROWS22 ||= []).push(() => {
  group22('Settings: the first page', [
    [670, 'se22-rows', 'Twelve rows, what matters first', set22('root')],
    [671, 'se22-five', 'Five that open', set22('five')],
    [672, 'se22-told', 'The phone tells', set22('told')],
    [697, 'se22-now', 'When something is the matter', set22('root', { dark: 1, s: { net: '', wifi: 0, data: 0, low: 1, update: 0 }, loop: 'now' })],
  ])
  group22('Settings: connections', [
    [673, 'se22-wifi', 'Wi-Fi', set22('wifi')],
    [674, 'se22-join', 'A password', set22('join', { net: 'VIOLET HOME', s: { typed: 'violet' } })],
    [675, 'se22-bt', 'Bluetooth', set22('bt')],
    [676, 'se22-nobt', 'Bluetooth, not built yet', set22('nobt')],
    [677, 'se22-data', 'Mobile data', set22('data')],
    [678, 'se22-pin', 'A SIM card that is locked', set22('data', { s: { sim: 'pin', pin: '12' }, loop: 'pin' })],
    [679, 'se22-relay', 'Your iPhone', set22('relay')],
  ])
  group22('Settings: display and sound', [
    [680, 'se22-display', 'Display', set22('display')],
    [681, 'se22-night', 'Display, dark, own hours', set22('display', { dark: 1, s: { when: 2, night: 1 }, loop: 'night' })],
    [682, 'se22-sound', 'Sound', set22('sound')],
    [683, 'se22-home', 'Home screen', set22('home', { s: { key: 1, field: 1 } })],
  ])
  group22('Settings: Violet and what is locked', [
    [684, 'se22-violet', 'Violet', set22('violet')],
    [699, 'se22-nomac', 'Violet, without a Mac', set22('violet', { s: { mac: 0 }, loop: '' })],
    [685, 'se22-lock', 'Lock', set22('lock')],
    [686, 'se22-add', 'A new finger', set22('add')],
    [687, 'se22-apps', 'Apps', set22('apps')],
    [688, 'se22-shield', 'Apps, one was stopped', set22('apps', { s: { shield: 1, stopped: 'Rounds', open: '' }, loop: 'shield' })],
  ])
  group22('Settings: the phone', [
    [689, 'se22-battery', 'Battery', set22('battery')],
    [690, 'se22-storage', 'Storage', set22('storage')],
    [691, 'se22-system', 'System', set22('system')],
    [692, 'se22-update', 'A new version', set22('update', { s: { share: 42 } })],
    [693, 'se22-time', 'Date and time', set22('time')],
    [694, 'se22-dev', 'For developers', set22('dev')],
    [695, 'se22-search', 'Search', set22('search', { s: { q: 'da' } })],
    [696, 'se22-none', 'Nothing found', set22('search', { s: { q: 'sand' }, loop: '' })],
    [698, 'se22-city', 'A city is typed', set22('city', { s: { q: 'ber' } })],
  ])
})

}
