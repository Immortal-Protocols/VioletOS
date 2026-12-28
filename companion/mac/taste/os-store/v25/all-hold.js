// Made by make.py from v19/liquid19.js, v19/scene19.js, v12/home.js, v22/kit22.js, v25/kit25.js, v23/kit23.js, v24/flower339.js, v24/flower24.js, v24/hold24.js
'use strict'
{ const group25 = (title, list) => GROUP25('hold', title, list), group24 = () => 0, group23 = () => 0, group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE24 = 'v24/', HERE23 = 'v23/agent/', HERE22 = 'v22/built/'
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
const moves22old = (from, draw) => {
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

// Version 25: how everything moves (the owner, 28 December: "often the settling on them is too harsh and not really smooth. smooth doesn't mean longer or less easing it means more precise and adjusted easing curves").
// moves22 has the same words as before (v22/kit22.js; here moves22old). Only its law is another:
//   - It sets off from nothing. A spring pushes hardest in its first picture (34 % of its top speed at once). Here the push itself needs a moment to build up: a third pole beside the spring's two.
//   - It is as long as it was: the spring is stiffer by so much that nine tenths of the way are done at the same moment.
//   - It comes to rest. From where a steady braking is there sooner than the law's own tail, it brakes steadily, and stands with no speed left: it neither creeps nor stops dead.
'use strict'
const LAW25 = 5.322 / 3.890
const step25 = (p, dt, near) => {
  if (p.br) { const s = Math.abs(p.s), t = s / p.br; if (t <= dt || (p.v - p.to) * p.s >= 0) { p.v = p.to; p.s = p.a = p.br = 0 } else { const d = Math.sign(p.s); p.v += d * (s * dt - p.br * dt * dt / 2); p.s = d * (s - p.br * dt) } return }
  const z = p.k[1], w = 2 * Math.PI / p.k[0] * (z >= 1 ? LAW25 : 1.28), q = w, x = p.v - p.to
  p.a += (-(q + 2 * z * w) * p.a - (w * w + 2 * z * w * q) * p.s - q * w * w * x) * dt; p.s += p.a * dt; p.v += p.s * dt
  const r = p.v - p.to; if (z >= 1 && Math.abs(r) <= near && r * p.s < 0 && Math.abs(p.s) > near) p.br = p.s * p.s / (2 * Math.abs(r))
}
const moves22 = (from, draw) => {
  const P = {}, m = { at: {} }; let raf = 0, last = 0, ends = []
  for (const k in from) { P[k] = { v: from[k], to: from[k], s: 0, a: 0, br: 0, k: [.35, 1] }; Object.defineProperty(m, k, { get: () => P[k].v, enumerable: true }); Object.defineProperty(m.at, k, { get: () => P[k].to, enumerable: true }) }
  const done = () => { const l = ends; ends = []; l.forEach((r) => r()) }
  const frame = (now) => {
    raf = 0; let left = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), moving = false; last = now
    while (left > 0) { const dt = Math.min(left, .001); left -= dt; for (const k in P) { const p = P[k]; if (p.v === p.to && !p.s && !p.a) continue; step25(p, dt, 2.5 * (p.e ? .008 : 1)) } }
    for (const k in P) { const p = P[k], e = p.e ?? 1; if (Math.abs(p.v - p.to) < .02 * e && Math.abs(p.s) < .6 * e) { p.v = p.to; p.s = p.a = p.br = 0 } else moving = true }
    draw(m); if (moving) raf = requestAnimationFrame(frame); else done()
  }
  const wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  m.fine = (...l) => { l.forEach((k) => (P[k].e = .05)); return m }
  m.to = (t, k = [.35, 1], v) => { for (const n in t) { const p = P[n]; p.to = t[n]; p.k = k; p.br = 0; if (v && v[n] !== undefined) { p.s = v[n]; p.a = 0 } if (still) { p.v = p.to; p.s = p.a = 0 } } wake(); return m }
  m.set = (t) => { for (const n in t) { const p = P[n]; p.v = p.to = t[n]; p.s = p.a = p.br = 0 } if (!raf) draw(m); return m }
  m.rests = () => (raf ? new Promise((r) => ends.push(r)) : Promise.resolve()); m.draw = () => draw(m); m.stop = () => cancelAnimationFrame(raf)
  draw(m); return m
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

// The flower that grows while Violet builds: no. 339 of the owner's own "Infinite flowers", cut into its parts. Its foot is (0, 0), up is up; it is 120 high.
const F339 = {"stem":[[-4.2,0.0],[-2.2,0.84],[-0.39,1.89],[0.21,3.98],[0.77,6.07],[1.29,8.17],[1.73,10.29],[2.08,12.43],[2.32,14.58],[2.44,16.75],[2.45,18.92],[2.4,21.08],[2.29,23.25],[2.16,25.41],[2.02,27.57],[1.88,29.73],[1.75,31.9],[1.63,34.06],[1.52,36.23],[1.41,38.39],[1.3,40.55],[1.19,42.72],[1.08,44.88],[0.97,47.05],[0.86,49.21],[0.74,51.38],[0.63,53.54],[0.51,55.7],[0.39,57.87],[0.27,60.03],[0.13,62.2],[0.0,64.36],[-0.15,66.52],[-0.33,68.68],[-0.59,70.83],[-1.4,72.8],[-1.98,74.89],[-2.59,76.97],[-3.14,79.07],[-2.6,81.0]],"heart":[[-5.0,92.2],[-3.31,92.8],[-1.45,92.68],[0.31,92.08],[1.93,91.16],[3.46,90.09],[3.96,88.31],[4.01,86.46],[3.17,84.8],[2.5,83.06],[2.02,81.26],[1.11,79.68],[-0.54,78.82],[-2.35,78.68],[-4.19,79.0],[-6.01,79.4],[-7.66,80.24],[-9.09,81.44],[-10.26,82.87],[-10.39,84.72],[-9.69,86.41],[-8.38,87.74],[-7.21,89.2],[-6.15,90.73],[-5.0,92.2]],"leaves":[[[0.2,45.2],[1.33,45.83],[2.52,46.33],[3.67,46.94],[4.72,47.73],[5.86,48.38],[7.0,48.98],[8.17,49.54],[9.35,50.07],[10.53,50.59],[11.72,51.08],[12.93,51.53],[14.14,51.93],[15.37,52.3],[16.6,52.61],[17.85,52.81],[19.11,52.77],[20.17,52.14],[19.67,50.97],[18.53,50.33],[17.38,49.74],[16.21,49.17],[15.02,48.68],[13.81,48.28],[12.58,47.92],[11.35,47.59],[10.11,47.33],[8.85,47.14],[7.59,46.98],[6.34,46.83],[5.08,46.69],[4.09,47.27]],[[0.2,38.2],[-0.99,38.03],[-2.18,37.84],[-3.3,37.41],[-4.44,36.97],[-5.61,36.68],[-6.79,36.41],[-7.96,36.15],[-9.15,35.92],[-10.34,35.72],[-11.53,35.63],[-12.74,35.69],[-13.93,35.81],[-15.12,36.0],[-16.29,36.3],[-16.99,37.34],[-15.98,37.99],[-14.85,38.45],[-13.7,38.83],[-12.51,39.04],[-11.32,39.17],[-10.12,39.24],[-8.92,39.25],[-7.72,39.15],[-6.53,38.95],[-5.34,38.74],[-4.17,38.44],[-3.16,37.72]]],"petals":[[[1.93,91.16],[3.03,93.38],[4.08,95.64],[4.86,98.0],[5.15,100.46],[5.23,102.95],[5.18,105.43],[4.87,107.9],[4.18,110.28],[3.27,112.6],[2.23,114.85],[0.82,116.9],[-1.0,118.58],[-3.11,119.86],[-5.48,120.01],[-7.78,119.08],[-9.49,117.3],[-10.73,115.15],[-11.41,112.76],[-11.64,110.29],[-11.63,107.8],[-11.57,105.32],[-11.21,102.86],[-10.51,100.48],[-9.71,98.12],[-8.79,95.82],[-7.39,93.78],[-5.83,91.89],[-6.7,89.64],[-7.6,87.4]],[[4.01,86.46],[5.89,85.33],[7.86,84.39],[9.9,85.0],[12.08,84.82],[14.26,84.84],[16.44,85.02],[18.62,85.28],[20.77,85.69],[22.88,86.24],[24.97,86.88],[27.03,87.64],[28.7,88.94],[29.65,90.91],[30.23,93.01],[29.49,95.04],[28.2,96.8],[26.5,98.18],[24.57,99.2],[22.51,99.92],[20.35,100.31],[18.17,100.4],[15.99,100.23],[13.83,99.84],[11.73,99.25],[9.66,98.52],[7.62,97.76],[5.6,96.9],[3.76,95.73],[2.2,94.2]],[[4.2,85.6],[6.06,84.84],[7.82,83.89],[9.33,82.59],[11.05,81.54],[12.77,80.51],[14.46,79.42],[16.03,78.17],[17.41,76.71],[18.56,75.06],[19.62,73.35],[20.5,71.55],[21.08,69.63],[21.5,67.66],[21.59,65.66],[21.27,63.68],[20.88,61.71],[19.78,60.03],[18.5,58.49],[16.63,58.0],[14.68,58.44],[12.78,59.1],[10.91,59.84],[9.23,60.92],[7.62,62.12],[6.13,63.47],[4.77,64.95],[3.43,66.45],[2.07,67.93],[0.4,69.0]],[[-0.54,78.82],[-0.48,76.86],[-0.42,74.91],[-0.36,72.95],[-0.32,70.99],[-0.33,69.04],[-0.7,67.17],[-2.32,66.8],[-3.43,65.18],[-4.51,63.55],[-5.72,62.01],[-7.2,60.75],[-8.82,59.65],[-10.67,59.02],[-12.59,58.6],[-14.5,58.21],[-16.44,58.43],[-18.32,58.96],[-20.08,59.8],[-21.37,61.26],[-22.24,63.0],[-22.75,64.89],[-22.88,66.84],[-22.76,68.79],[-22.53,70.74],[-21.99,72.62],[-21.0,74.3],[-19.87,75.9],[-18.82,77.55],[-18.2,79.4]],[[-7.21,89.2],[-8.58,90.79],[-10.69,91.92],[-12.81,93.02],[-15.0,94.0],[-17.22,94.89],[-19.5,95.59],[-21.84,96.11],[-24.19,96.55],[-26.56,96.89],[-28.94,96.78],[-31.25,96.19],[-33.43,95.22],[-35.44,93.92],[-37.04,92.16],[-37.69,89.88],[-37.48,87.51],[-36.65,85.27],[-35.52,83.16],[-33.34,82.2],[-31.07,81.44],[-28.77,80.78],[-26.44,80.25],[-24.08,79.87],[-21.7,79.59],[-19.32,79.38],[-16.95,79.49],[-14.87,80.64],[-12.74,81.69],[-10.4,82.2]]]}
// The small one, for the top edge: the same head over a shorter stem, two plain leaves
const SMALL339 = {"high":91.2,"full":true,"stem":[[-2.6,0.0],[0.48,3.97],[1.29,8.13],[1.49,13.79],[1.25,18.04],[0.94,23.71],[0.74,27.95],[0.46,33.62],[0.24,37.87],[-0.09,43.53],[-0.87,47.63],[-1.61,53.0]],"heart":[[-2.7,58.6],[-0.92,58.84],[0.77,58.08],[1.78,56.66],[1.38,54.9],[0.81,53.13],[-0.47,51.91],[-2.29,52.0],[-4.03,52.62],[-5.33,53.94],[-5.04,55.7],[-3.8,57.1],[-2.7,58.6]],"leaves":[[[0.4,13.0],[1.85,14.63],[3.3,16.08],[4.75,17.24],[6.2,18.04],[7.65,18.54],[9.1,18.87]],[[0.4,8.5],[-1.02,9.84],[-2.45,11.01],[-3.87,11.88],[-5.29,12.4],[-6.72,12.62],[-8.14,12.66]]],"petals":[[[2.94,62.96],[5.05,67.35],[5.81,69.66],[6.17,74.51],[5.82,79.36],[4.25,83.97],[3.23,86.17],[0.07,89.83],[-4.32,91.23],[-6.58,90.32],[-9.47,86.47],[-10.36,81.7],[-10.35,79.26],[-9.94,74.42],[-8.47,69.78],[-6.19,65.52],[-4.67,63.67],[-6.4,59.27]],[[4.98,58.35],[8.75,56.32],[10.75,56.92],[15.02,56.76],[19.3,57.19],[23.47,58.14],[25.52,58.76],[29.17,60.78],[30.67,64.77],[29.95,66.76],[27.02,69.84],[23.11,71.54],[20.99,71.92],[16.72,71.85],[12.54,70.88],[8.52,69.42],[6.54,68.58],[3.2,65.94]],[[5.16,57.51],[8.71,55.83],[10.19,54.56],[13.56,52.52],[16.76,50.23],[19.24,47.18],[20.28,45.5],[21.71,41.86],[22.21,37.97],[21.89,36.03],[20.43,32.45],[17.35,30.46],[15.43,30.89],[11.74,32.26],[8.52,34.5],[5.72,37.27],[4.41,38.74],[1.44,41.24]],[[0.52,50.86],[0.64,47.03],[0.7,45.11],[0.72,41.28],[-1.23,39.08],[-3.37,35.9],[-4.56,34.39],[-7.6,32.08],[-11.29,31.05],[-13.16,30.67],[-16.91,31.4],[-19.89,33.65],[-20.75,35.36],[-21.37,39.12],[-21.03,42.95],[-19.53,46.43],[-18.42,48.0],[-16.79,51.43]],[[-6.02,61.04],[-9.43,63.7],[-11.51,64.78],[-15.83,66.61],[-20.36,67.81],[-24.98,68.57],[-27.31,68.46],[-31.71,66.94],[-35.25,63.94],[-35.89,61.7],[-34.87,57.18],[-31.63,54.18],[-29.4,53.43],[-24.86,52.27],[-20.22,51.62],[-15.56,51.52],[-13.52,52.65],[-9.14,54.18]]]}

// The flower while Violet builds. flower24(g, k, o): draws it into a 2d context as far as k (0 to 1) says; its foot at o.x, o.y, o.high points tall. Everything is one line of o.width.
//   o.t: seconds, for the wind; o.small: at the top edge, with a short stem, small leaves and a full heart
// Order: the stem rises with the bud on its end; a leaf opens as the stem has passed it; then the petals, one after another, each from the heart out and back again.
const F24 = { STEM: [0, .40], LEAVES: [[.16, .40], [.22, .46]], BUD: [.04, .50], PETALS: [.42, 1], OVER: .30 }
const ease24 = (x) => { x = Math.min(1, Math.max(0, x)); return x * x * (3 - 2 * x) }, span24 = (k, [a, b]) => Math.min(1, Math.max(0, (k - a) / (b - a)))
const line24 = (g, p, k) => { // as much of the line as k says, its end between two points
  if (k <= 0) return null; const n = (p.length - 1) * Math.min(1, k), i = Math.floor(n), f = n - i; g.beginPath(); g.moveTo(...p[0]); for (let j = 1; j <= i; j++) g.lineTo(...p[j])
  let e = p[i]; if (i < p.length - 1) { e = [p[i][0] + (p[i + 1][0] - p[i][0]) * f, p[i][1] + (p[i + 1][1] - p[i][1]) * f]; g.lineTo(...e) } g.stroke(); return e
}
const flower24 = (g, k, { x = 0, y = 0, high = 120, width = 2, ink = '#000', t = 0, small = false, wind = 1 } = {}) => {
  const S = small ? SMALL339 : F339, H = small ? S.high : 120, s = high / H, head = S.stem[S.stem.length - 1]
  const bend = (h) => wind * (Math.sin(t * 1.1) * .022 + Math.sin(t * .47 + 1) * .014) * h * h / H, at = ([a, b]) => [x + (a + bend(Math.max(0, b))) * s, y - b * s]
  g.save(); g.lineWidth = width; g.lineCap = g.lineJoin = 'round'; g.strokeStyle = g.fillStyle = ink
  const tip = line24(g, S.stem.map(at), ease24(span24(k, F24.STEM)))
  S.leaves.forEach((l, i) => line24(g, l.map(at), ease24(span24(k, F24.LEAVES[i]))))
  if (tip) { // the bud stands on the end of the stem, wherever that is, and becomes the heart
    const b = ease24(span24(k, F24.BUD)), up = ease24(span24(k, F24.STEM)), full = at(head), r = .34 + .66 * b, dx = tip[0] - full[0], dy = tip[1] - full[1]
    if (b > 0) { g.beginPath(); S.heart.forEach((q, i) => { const c = [head[0] + (q[0] - head[0]) * r, head[1] + (q[1] - head[1]) * r], p = at(c); g[i ? 'lineTo' : 'moveTo'](p[0] + dx, p[1] + dy) }); g.closePath(); g.stroke(); if (S.full || b < 1) { g.globalAlpha = S.full ? 1 : ease24(2 - 2 * b); g.fill(); g.globalAlpha = 1 } }
  }
  const n = S.petals.length, a = F24.PETALS[0], d = (F24.PETALS[1] - a) / (n - (n - 1) * F24.OVER)
  S.petals.forEach((p, i) => { const from = a + i * d * (1 - F24.OVER); line24(g, p.map(at), ease24(span24(k, [from, from + d]))) })
  g.restore()
}

// Version 24: a tile that is held (the owner, 28 December: "773 All of them move. Then I want to not have this hold on the home widget. When on the home, widget shaking with the bottom remove and open source button. But
// don't say delete, just remove"; and later: "the humps are slightly too large", "when dragging around widgets they have a white edge around them, I don't get that").
//   885  held, a tile lifts and is in the hand; all the others move a little, and at the foot of the glass wait the trash and open source. What is let go over one goes into it; the trash keeps it for seven seconds, and stays alone for
//        that once moving is over. The tile in the hand is told from what is under it by its tone, a step darker, and one that goes under others is paler: no edge round either
// Made from v23/hold23.js (773). As on the phone: apps/open/home/src/hold.rs, board.rs and bins.rs have the same numbers.
'use strict'
signs22({
  code23: '<path d="M8.800 7.400L4.200 12l4.600 4.600M15.200 7.400l4.600 4.600-4.600 4.600"/>',
  back23: '<path d="M4.500 5v5h5"/><path d="M4.900 9.990a8 8 0 1 1 -.600 5.510"/>',
})
const APPS23 = [['Missions', 'missions'], ['Music', 'music'], ['Tide Table', 'tide'], ['Compass', 'compass'], ['Notes', 'notes'], ['Calculator', 'calculator'], ['App Store', 'store'], ['Settings', 'settings'], ['Recorder', 'recorder'], ['OS Store', 'system']]
const mark23 = (n) => APPS23.find((a) => a[0] === n)[1]
/** what can be done with an app: Tide Table is one's own, Settings and the stores stay on Home, the others are the phone's own */
const can23 = (n) => (n === 'Tide Table' ? ['open', 'bin'] : ['Settings', 'App Store', 'OS Store'].includes(n) ? [] : ['bin'])
const THINGS23 = {
  open: ['Open source', 'code23'], bin: ['Remove', 'trash'], back: ['Undo', 'back23'],
}
const item23 = (t) => { const e = document.createElement('span'), [w, s] = THINGS23[t]; e.className = 'it23'; e.dataset.t = t; e.innerHTML = sg12(s, 22) + `<span>${w}</span>`; return e }

const WAIT23 = .35

/* ================================================================== THE FOOT */
const FOOT23 = { X: [114, 246], Y: 767, UNDER: 104, NEAR: 72, COMES: [.46, 1], GOES: [.36, 1], OPENS: [.24, 1], CLOSES: [.42, .5], INTO: [.36, 1], KEEPS: 7, RESTS: .12, GIVES: [.34, 1], EACH: .025 }
/** what comes up out of the foot of the glass, `up` of it there: a hill with one in it, or (`wide` of the way) a low wide body with two, the first at x; n: how far each opens towards what is held over it */
const foot23 = (wide, x, up, n) => {
  if (up < .003) return []
  const low = FOOT23.UNDER * (1 - up), soft = smooth19(0, .3, up), one = (x, y, w, h, k) => ({ ...pill19(x, y + low, w, h), k: k * soft, far: k * soft }), a = n[0] * (1 - wide)
  const els = [Object.assign(edge19('foot', () => 0, 40), { span: 4 }), one(180, mix(782, 784.5, wide) - 8 * a, mix(86, 246 - x + 78, wide) + 12 * a, mix(88, 71, wide) + 10 * a, mix(88, 85, wide))]
  if (wide > .01) [x, 180 + 66 * wide].forEach((x, i) => { const k = i ? wide * wide : wide; els.push(one(x, 782.5 - 15 * n[i], (88 + 24 * n[i]) * k, (71 + 22 * n[i]) * k, 68 * k)) })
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

/** Home, whose tiles can be held and moved. play(t, h): what it shows by itself */
const home23 = ({ dark = false, play } = {}) => (root) => {
  const F = FOOT23, p = phone23(root, { page: grid23(), dark, pale: .24 }), L = p.L, slow = window.slow12 || 1
  let mode = 'rest', wait = 0, order = APPS23.map((a) => a[0]), hand = null, kept = null
  const later = (s, f) => setTimeout(f, s * 1000 / slow)
  L.clip = L.inn; if (dark) L.tone('#232323', 'rgb(255 255 255 / .1)')

  /* ---- the tiles (.up in the hand, .mv to another place) */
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
    raf = 0; const dt = Math.min(.05, (now - t0) / 1000) * slow; t0 = now; far = clamp(far + (mode === 'edit' ? dt : -dt) / .26, 0, 1); clock += dt
    ;[...tiles.values()].forEach((t, i) => { const a = .7 * smooth19(0, 1, far) * Math.sin(2 * Math.PI * (2.6 * (1 + .05 * Math.sin(i * 2.4)) * clock + i * .618)); t.e.style.rotate = far > 0 && t.name !== hand?.name ? a.toFixed(3) + 'deg' : '' })
    if (far > 0) raf = requestAnimationFrame(wiggles)
  }
  const wiggle = () => { if (false) { t0 = performance.now(); raf = requestAnimationFrame(wiggles) } }

  /* ---- what stands in the foot: the trash, or the way back; open source, or private again */
  const heads = [['bin', 'back'], ['open']].map((all) => { const key = document.createElement('button'); key.className = 'ky23'; key.append(...all.map(item23)); L.inn.append(key); return { key, says(t) { key.setAttribute('aria-label', THINGS23[t][0]); [...key.children].forEach((e) => e.classList.toggle('on', e.dataset.t === t)) } } })
  heads[0].says('bin'); heads[1].says('open')
  const mine = () => [...order, kept?.name].some((n) => n && can23(n).includes('open'))

  /* f: how much of the foot is there; w: how wide it is, two in it; x: where the trash is; n0, n1: how far each opens; c0, c1: whether it can take what is carried */
  const m = moves22({ f: 0, w: 1, x: F.X[0], n0: 0, n1: 0, c0: 1, c1: 1 }, (m) => {
    L.draw(foot23(clamp(m.w, 0, 1), m.x, m.f, [m.n0, m.n1]))
    heads.forEach((h, i) => {
      const x = i ? F.X[1] : m.x, n = m['n' + i], v = smooth19(.6, .98, m.f) * mix(.36, 1, m['c' + i]) * (i ? smooth19(.6, 1, m.w) : 1); h.key.style.visibility = v < .01 ? 'hidden' : ''
      h.key.style.transform = `translate(${x.toFixed(2)}px, ${(F.Y - 7 * n).toFixed(2)}px) scale(${(1 + .1 * n).toFixed(4)}) translate(-50%, -50%)`; h.key.style.opacity = v.toFixed(3)
    })
  }).fine('f', 'w', 'n0', 'n1', 'c0', 'c1')
  /** what stands in the foot from now on: the trash, and open source beside it, or not. At once if nothing of it is seen */
  const stands = (two) => { const to = { w: two ? 1 : 0, x: two ? F.X[0] : 180 }; if (m.f < .003) m.set(to); else m.to(to, [.42, 1]) }

  /* ---- all of them move */
  const edits = (on) => {
    if (on === (mode === 'edit')) return; if (!on) drop(); mode = on ? 'edit' : 'rest'; wiggle()
    if (on) { stands(mine()); m.to({ f: 1, c0: 1, c1: 1 }, F.COMES); p.edge.show({ words: ['Done'], end: sg12('check', 20), endW: 20, stay: 999, tap: () => edits(false) }) } else { p.edge.hide(); if (kept) stands(false); else m.to({ f: 0 }, F.GOES) }
  }
  const at = (q) => { let b = -1, d = F.NEAR; (mode === 'edit' ? [m.at.x ?? m.x, ...(mine() ? [F.X[1]] : [])] : [180]).forEach((x, i) => { const k = Math.hypot(q[0] - x, q[1] - F.Y); if (k < d) { d = k; b = i } }); return b }
  const may = (n, i) => (i === 0 ? can23(n).includes('bin') : can23(n).includes('open'))
  const mean = (i) => { if (hand && i !== hand.over) { hand.over = i; m.to({ n0: i === 0 ? 1 : 0, n1: i === 1 ? 1 : 0 }, F.OPENS) } }
  const take = (t, q, grab) => {
    hand = { name: t.name, t, grab: grab || [q[0] - t.m.x, q[1] - t.m.y], over: -1, last: 0, was: [...order], at: q, rests: q }; up(t, true); t.m.to({ s: 1.04 }, [.2, 1]); t.e.classList.remove('mv', 'low'); heads[0].says('bin'); m.to({ c0: may(t.name, 0) ? 1 : 0, c1: may(t.name, 1) ? 1 : 0 }, F.OPENS)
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
    if (h.over === 1) { m.to({ n1: 0 }, F.CLOSES); later(.3, () => edits(false)) } // (to its page in the App Store)
  }
  /** a tile goes into the trash, and that keeps it for seven seconds */
  const goes = async (name) => {
    const t = tiles.get(name), i = order.indexOf(name); if (i < 0) return; if (kept) clearTimeout(kept.until); up(t, true); m.to({ f: 1 }, F.COMES); if (m.f < .5) { m.to({ n0: 1 }, F.OPENS); await rest19(.16) }
    kept = { name, i, order: [...order] }; order = moved23(order, i, -1); kept.then = order.join(); t.m.to({ x: m.x - 83, y: F.Y - 73, s: .16 }, F.INTO); later(.09, () => flow('', i)); later(.2, () => { m.to({ n0: 0 }, F.CLOSES); if (kept) heads[0].says('back') }); later(.4, () => { if (!order.includes(name)) t.e.style.visibility = 'hidden' })
    kept.until = later(F.KEEPS, () => { kept = null; if (!hand) heads[0].says('bin'); if (mode === 'edit') stands(mine()); else m.to({ f: 0 }, F.GOES) })
  }
  /** out of it again: into its place, or into the hand that pulls it */
  const comes = (q) => {
    if (!kept) return; const { name, order: was, i, until, then } = kept, t = tiles.get(name); clearTimeout(until); kept = null; heads[0].says('bin'); if (then === order.join()) order = was; else order.splice(Math.min(i, order.length), 0, name)
    t.e.style.visibility = ''; up(t, true); m.to({ n0: 1 }, [.14, 1]); later(.12, () => m.to({ n0: 0 }, F.CLOSES)); if (q) { t.m.set({ x: q[0] - 83, y: q[1] - 83 }); take(t, q, [83, 83]); return flow(name, order.length) }
    const [x, y] = t.goal = spot23(order.indexOf(name)); t.m.to({ x, y, s: 1 }, [.44, 1]); flow(name, order.length); later(.5, () => hand?.t !== t && up(t, false)); if (mode !== 'edit') later(.2, () => !kept && mode !== 'edit' && m.to({ f: 0 }, F.GOES))
  }

  /* ---- fingers */
  tiles.forEach((t) => finger19(p, t.e, {
    down: (q) => { if (mode === 'edit') return; if (mode !== 'rest') return false; clearTimeout(wait); wait = later(WAIT23, () => { edits(true); take(t, q) }) },
    move: (q) => { if (mode === 'rest') return clearTimeout(wait); if (!hand) take(t, q); move(q) },
    up: (q, { v }) => { clearTimeout(wait); if (hand) drop(v) },
  }))
  finger19(p, heads[0].key, { down: () => kept && m.to({ n0: .5 }, F.OPENS), move: (q, [, dy]) => { if (hand) return move(q); if (kept && dy < -10) comes(q) }, up: (q, { tap, v }) => { m.to({ n0: 0 }, F.CLOSES); if (hand) { drop(v); if (mode !== 'edit' && !kept) m.to({ f: 0 }, F.GOES) } else if (tap && kept) comes() } })
  p.$('.zgrid').addEventListener('pointerdown', (e) => { if (e.target === e.currentTarget && mode === 'edit') edits(false) })
  p.dev.go24 = { p, m, tiles, edits, goes, comes, get mode() { return mode }, get order() { return order } }
  return still || !play ? undefined : loop22(root, (t) => play(t, { p, edits, comes }))
}

/* ================================================================== BY THEMSELVES */
/** a finger that rests at a place for a while on its way (it is led by how far it goes) */
const rests23 = ([x, y], n = 60) => [...Array(n)].map((_, i) => [x + (i % 2) * 1.6, y])
/** held, one lifts and goes to another place in the same movement; one's own is opened; held once more, one goes into the trash and comes back out of it; one goes and moving is over: the trash stays alone */
const plays885 = async (t, h) => {
  await t.drag(h.p, [[96, 480], [180, 400], [266, 300], ...rests23([266, 300])], 1.5, .8); await t.wait(1)
  await t.drag(h.p, [[96, 300], [180, 500], [246, 752]], 1, .1); await t.wait(1.8)
  await t.drag(h.p, [[96, 480], [100, 620], [114, 752]], .9, .8); await t.wait(1.8)
  await t.tap(h.p, 114, 762); await t.wait(1.2)
  await t.drag(h.p, [[96, 480], [100, 620], [114, 752]], .9, .1); await t.wait(1.2); await t.tap(h.p, 180, 30); await t.wait(1.6); await t.tap(h.p, 180, 762); await t.wait(1)
}

// from: v12/home.js v24/hold24.js
;(window.ROWS25 ||= []).push(() => group25('A tile that is held', [
  [906, 'hd25-still', 'Nothing wiggles any more', home23({ play: plays885 })],
]))

}
