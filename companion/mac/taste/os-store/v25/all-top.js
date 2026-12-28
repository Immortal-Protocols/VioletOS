// Made by make.py from v19/liquid19.js, v19/scene19.js, v23/agent23.js, v22/kit22.js, v25/kit25.js, v23/kit23.js, v24/flower339.js, v24/flower24.js, v24/agent24.js, v24/island24.js, v25/top25.js
'use strict'
{ const group25 = (title, list) => GROUP25('top', title, list), group24 = () => 0, group23 = () => 0, group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE24 = 'v24/', HERE23 = 'v23/agent/', HERE22 = 'v22/built/'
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

// Version 24: a plan in the talk, and the flower that grows while it is built (860 to 869); what else she shows of her work (870 to 879). The flower itself: v24/flower24.js; the light through a word: .sh24.
//   const f = bloom24(host, { x, y, side, small, ink, width })   the flower, its middle there: f.to(far, seconds) grows on, f.set(far), f.waits(on), f.at; it lives by itself
//   const t = talk24(root, { ask, answer })                      her page with what was asked and her answer: t.p, t.e (put things in there), t.top (where what comes next begins)
//   PLAN24                                                       the plan every piece shows: { title, minutes, steps, does }
'use strict'
const PLAN24 = { title: 'Birdsong', ask: 'I want to know which bird is singing', answer: 'An app that listens and tells you. I would build it like this:', minutes: 6, steps: ['Listen with the microphone', 'Tell one bird from another', 'Show it on a quiet page', 'Keep the birds you heard'], does: ['Listening to the room', 'Learning the birds', 'Drawing the page', 'Making a place to keep them'] }
const bloom24 = (host, { x, y, side, small = false, ink = '#fff', width, far = 0 } = {}) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 2), S = side * 1.24
  c.width = c.height = S * D; c.className = 'fl24'; c.style.cssText = `left:${x - S / 2}px;top:${y - S / 2}px;width:${S}px;height:${S}px`; host.append(c)
  let k = far, from = far, goal = far, t0 = 0, all = 0, calm = 0, wait = false, raf = 0, last = 0, w = 0, seen = true
  const pen = width ?? (small ? clamp(1.5 + (side - 20) * .022, 1.3, 2.2) : clamp(side * .0145, 1.8, 3)), high = small ? side * .96 - pen : side * .86, foot = S / 2 + (small ? side * .48 - pen / 2 : side * .45)
  const draw = () => { g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, S, S); g.globalAlpha = 1 - calm * .5; flower24(g, k, { x: S / 2, y: foot, high, width: pen, ink, t: w, small, wind: still ? 0 : 1 - .7 * calm }); g.globalAlpha = 1 }
  const frame = (now) => { raf = 0; if (!c.isConnected && last) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; w += dt * (1 - .6 * calm); calm += ((wait ? 1 : 0) - calm) * (1 - Math.exp(-dt * 6)); if (all) { t0 += dt; const u = Math.min(1, t0 / all); k = from + (goal - from) * (u * u * (3 - 2 * u)); if (u >= 1) all = 0 } draw(); if (!still && seen) raf = requestAnimationFrame(frame) }
  const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !raf) { last = 0; raf = requestAnimationFrame(frame) } }); io.observe(c); raf = requestAnimationFrame(frame)
  return { el: c, get at() { return k }, set(v) { k = goal = v; all = 0; draw() }, to(v, s = 2) { if (still) return this.set(v); from = k; goal = v; t0 = 0; all = s }, waits(v) { wait = v } }
}
const words24 = (host, cls, html, css) => { const e = document.createElement('div'); e.className = cls; e.innerHTML = html; if (css) e.style.cssText = css; host.append(e); return e }
const talk24 = (root, { ask = PLAN24.ask, answer = PLAN24.answer, field = true } = {}) => {
  const p = phone23(root, { page: '<div class="tk24"></div>', dark: true }), e = p.s.querySelector('.tk24'); p.s.style.background = '#000'
  words24(e, 'me24', ask, 'top:64px'); const an = words24(e, 'an24 go24', answer, 'top:148px'); if (field) field23(p, { one: true, model: '6.2 Sol' })
  return { p, e, an, top: 148 + 48 + 12 }
}
const mark24 = { n: (i) => i + 1, dot: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#5c5c5c" stroke-width="1.7"><circle cx="10" cy="10" r="7.200"/></svg>', now: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#fff" stroke-width="1.7"><circle cx="10" cy="10" r="7.200" stroke="#5c5c5c"/><circle cx="10" cy="10" r="2.600" fill="#fff" stroke="none"/></svg>', ok: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4.600 10.600 8.400 14.200 15.600 6.200"/></svg>' }
/** The build of a plan, told to a piece: on.asks(), on.begins(), on.step(i, far), on.done(); it runs by itself when somebody says yes, and begins anew after a while */
const build24 = (on, n, { each = 2.6 } = {}) => {
  let run = 0; const sleep = (s, me) => new Promise((y, no) => setTimeout(() => (me === run ? y() : no()), s * 1000 / (window.slow12 || 1)))
  const b = { stop() { run++ }, asks() { run++; on.asks() }, async yes() { const me = ++run; try { on.begins(); await sleep(.5, me); for (let i = 0; i < n; i++) { on.step(i, (i + 1) / n, each); await sleep(each, me) } on.done(); await sleep(4.2, me); b.asks(); b.shows() } catch {} }, async shows(s = 2.4) { if (still) return; const me = run; try { await sleep(s, me); b.yes() } catch {} } }
  on.asks(); b.shows(); return b
}
const steps24 = (e, y, { gap = 12, size = 24 } = {}) => PLAN24.steps.map((s, i) => { const q = words24(e, 'st24', `<i>${mark24.n(i)}</i><span>${s}</span>`, `top:${y + i * (size + gap)}px`); q.mark = (m) => { q.firstChild.innerHTML = typeof mark24[m] === 'function' ? mark24[m](i) : mark24[m]; q.classList.toggle('ok', m === 'ok'); q.children[1].classList.toggle('sh24', m === 'now') }; return q })
const keys24 = (e, y, a, b, yes, no) => { const k = words24(e, 'ky24 go24', `<button class="g">${b}</button><button class="wh24">${a}</button>`, `top:${y}px`); k.children[1].onclick = yes; k.children[0].onclick = no || (() => {}); return k }

/* 860: the list that was asked about is the list that is worked off; the flower stands under it, where the keys were */
const ticks24 = (root) => {
  const { e, top } = talk24(root), S = steps24(e, top), n = S.length, y = top + n * 36 + 8
  const about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y}px`), f = bloom24(e, { x: 180, y: y + 98, side: 168 }), left = words24(e, 'an24 so24 go24 off', '', `top:${y + 190}px;text-align:center`)
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); about.classList.remove('off'); keys?.classList.remove('off'); left.classList.add('off') }, begins() { S.forEach((s) => s.mark('dot')); keys?.classList.add('off'); about.classList.add('off'); left.classList.remove('off') },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s); left.textContent = `About ${[5, 4, 2, 1][i]} minute${i === 3 ? '' : 's'} left` }, done() { S.at(-1).mark('ok'); f.to(1, .5); left.textContent = 'Birdsong is on Home' } }, n)
  keys = keys24(e, y + 40, 'Build it', 'Change', () => b.yes()); keys?.classList.remove('off'); return () => b.stop()
}
/* 861: flower and steps beside each other: as high as each other, each petal a step */
const beside24 = (root) => {
  const { e, top } = talk24(root), n = PLAN24.steps.length, S = steps24(e, top, { gap: 16 }), y = top + n * 40
  const f = bloom24(e, { x: 66, y: top + 71, side: 140 }), about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y + 4}px`)
  const wide = moves22({ k: 0 }, (m) => S.forEach((s) => { s.style.left = 24 + 108 * m.k + 'px'; s.style.width = 312 - 108 * m.k + 'px'; s.children[1].style.marginLeft = 32 - 8 * m.k + 'px'; s.children[1].style.fontSize = m.k > .5 ? '14px' : ''; s.children[1].style.lineHeight = '24px'; s.children[1].style.whiteSpace = 'nowrap' }))
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); wide.to({ k: 0 }, [.4, 1]); keys?.classList.remove('off'); about.textContent = `About ${PLAN24.minutes} minutes`; about.style.left = '24px' }, begins() { S.forEach((s) => s.mark('dot')); wide.to({ k: 1 }, [.45, 1]); keys?.classList.add('off'); about.textContent = '' },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s) }, done() { S.at(-1).mark('ok'); f.to(1, .5) } }, n)
  keys = keys24(e, y + 44, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}
/* 862: one line. It says what she does now; touched it opens to all of them */
const line24s = (root) => {
  const { e, top } = talk24(root, { answer: 'An app that listens and tells you which bird it is. Four steps, about 6 minutes.' }), n = PLAN24.steps.length
  const row = document.createElement('button'); row.className = 'li24 go24'; row.style.top = top - 4 + 'px'; row.innerHTML = '<span style="position:absolute;left:56px;top:20px;white-space:nowrap" class="w"></span><span class="so24 c" style="position:absolute;right:36px;top:22px"></span><svg style="position:absolute;right:14px;top:26px" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="#9a9a9a" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4 6 8 10 4"/></svg>'; e.append(row)
  const f = bloom24(row, { x: 30, y: 32, side: 40, small: true }), w = row.querySelector('.w'), c = row.querySelector('.c'), v = row.querySelector('svg'), S = steps24(e, top + 72)
  const open = moves22({ k: 0 }, (m) => { v.style.transform = `rotate(${180 * m.k}deg)`; S.forEach((s, i) => { const k = clamp(m.k * 1.3 - i * .1, 0, 1); s.style.opacity = k; s.style.transform = `translateY(${(-14 * (1 - k)).toFixed(1)}px)` }) }); let is = false
  row.onclick = () => { is = !is; open.to({ k: is ? 1 : 0 }, [.36, 1]) }
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); row.classList.add('off'); keys?.classList.remove('off'); is = false; open.to({ k: 0 }, [.3, 1]) }, begins() { S.forEach((s) => s.mark('dot')); row.classList.remove('off'); keys?.classList.add('off'); w.textContent = ''; c.textContent = '' },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s); w.textContent = PLAN24.does[i]; w.classList.add('sh24'); c.textContent = `${i + 1} of ${n}`; if (i === 1 && !is) row.onclick(); if (i === 3 && is) row.onclick() }, done() { S.at(-1).mark('ok'); f.to(1, .5); w.classList.remove('sh24'); w.textContent = 'Birdsong is on Home'; c.textContent = '' } }, n)
  keys = keys24(e, top + 4, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}
/* 863: only the flower and what she does now; under it a line in as many parts as there are steps */
const large24 = (root) => {
  const { e, top } = talk24(root), n = PLAN24.steps.length, S = steps24(e, top), y = top + n * 36 + 8, f = bloom24(e, { x: 180, y: 330, side: 224 })
  const says = words24(e, 't20 go24 off', '', 'position:absolute;left:24px;width:312px;top:462px;text-align:center'), W = 200, bars = [...Array(n)].map((_, i) => { const w = (W - 4 * (n - 1)) / n, a = words24(e, 'bar24 go24 off', '', `left:${80 + i * (w + 4)}px;top:512px;width:${w}px;background:#2b2b2b;overflow:hidden`), q = words24(a, '', '', 'position:absolute;inset:0;background:#fff;border-radius:2px;transform-origin:0 50%;transform:scaleX(0)'); a.q = q; return a })
  const about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y}px`), hide = (v) => { S.forEach((s) => { s.classList.add('go24'); s.classList.toggle('off', v) }); [says, ...bars].forEach((q) => q.classList.toggle('off', !v)); [keys, about].forEach((q) => q?.classList.toggle('off', v)) }
  let keys = null
  const b = build24({ asks() { hide(false); f.set(0); bars.forEach((q) => { q.q.style.transition = 'none'; q.q.style.transform = 'scaleX(0)' }) }, begins() { hide(true); says.textContent = ''; f.set(0) },
    step(i, far, s) { says.innerHTML = `<span class="sh24">${PLAN24.does[i]}</span>`; f.to(far * .98, s); bars[i].q.style.transition = `transform ${s}s linear`; bars[i].q.style.transform = 'scaleX(1)' }, done() { f.to(1, .5); says.textContent = 'Birdsong is on Home' } }, n)
  keys = keys24(e, y + 40, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}

/* 864: a step pushed to the left is left out: it comes back to its place and is pale there; a touch brings it back. Nothing else on the page moves */
const push24 = (root) => {
  const { p, e, top } = talk24(root), H = 36, L = PLAN24.steps.map((s, i) => ({ s, i, out: false }))
  const number = () => { let n = 0; L.forEach((q) => { q.el.firstChild.textContent = q.out ? '–' : ++n }) }, turn = (q) => { q.out = !q.out; q.m.to({ o: q.out ? .34 : 1 }, [.22, 1]); number() }
  L.forEach((q) => { q.el = words24(e, 'st24', `<i></i><span>${q.s}</span>`, `top:${top + q.i * H}px`); const hit = words24(q.el, '', '', 'position:absolute;inset:-6px -24px'); q.m = moves22({ x: 0, o: 1 }, (m) => { q.el.style.transform = `translateX(${m.x.toFixed(1)}px)`; q.el.style.opacity = m.o.toFixed(3) }).fine('o')
    finger19(p, hit, { slop: 6, down: () => {}, move: (_, [dx]) => { const x = Math.min(0, dx); q.m.set({ x: x < -72 ? -72 - (-x - 72) * .35 : x }) }, up: (_, { tap, v }) => { if (tap) { if (q.out) turn(q); return } if (q.m.x <= -72 || v[0] < -420) { if (q.out || L.filter((o) => !o.out).length > 1) turn(q) } q.m.to({ x: 0 }, [.34, 1], { x: clamp(v[0], -900, 900) }) } }) })
  number(); words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${top + 4 * H + 8}px`); keys24(e, top + 4 * H + 48, 'Build it', 'Change', () => {})
  return loop22(root, async (t) => { await t.drag(p, [[250, top + 2 * H + 12], [130, top + 2 * H + 14]], .45); await t.wait(1.8); await t.tap(p, 150, top + 2 * H + 12); await t.wait(1.2) })
}
/* 868: held it goes with the finger, and the others make room */
const hold24 = (root) => {
  const { p, e, top } = talk24(root), H = 36, L = PLAN24.steps.map((s, i) => ({ s, i })); let order = [...L]
  L.forEach((q) => { q.el = words24(e, 'st24', `<i></i><span>${q.s}</span>`, `top:${top}px`); const hit = words24(q.el, '', '', 'position:absolute;inset:-6px -24px'); q.m = moves22({ y: q.i * H, up: 0 }, (m) => { q.el.style.transform = `translateY(${m.y.toFixed(1)}px) scale(${(1 + .04 * m.up).toFixed(4)})`; q.el.style.transformOrigin = '0 50%'; q.el.style.zIndex = m.up > .01 ? 2 : ''; L.forEach((o) => { if (o !== q && o.el) o.el.style.opacity = 1 - .5 * Math.max(...L.map((r) => (r === o ? 0 : r.m?.up || 0))) }) }).fine('up')
    let held = false, hold = 0, y0 = 0
    finger19(p, hit, { slop: 4, down: () => { held = false; y0 = q.m.y; hold = setTimeout(() => { held = true; q.m.to({ up: 1 }, [.24, .8]) }, 260 / (window.slow12 || 1)) }, move: (_, [dx, dy]) => { if (!held) { if (Math.abs(dy) > 8 || Math.abs(dx) > 8) clearTimeout(hold); return } q.m.set({ y: y0 + dy }); const to = clamp(Math.round((y0 + dy) / H), 0, order.length - 1), at = order.indexOf(q); if (to !== at) { order.splice(at, 1); order.splice(to, 0, q); lay(q) } }, up: () => { clearTimeout(hold); held = false; q.m.to({ up: 0, y: order.indexOf(q) * H }, [.3, .9]) } }) })
  const lay = (but) => order.forEach((q, i) => { q.el.firstChild.textContent = i + 1; if (q !== but) q.m.to({ y: i * H }, [.32, 1]) }); lay(); words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${top + 4 * H + 8}px`); keys24(e, top + 4 * H + 48, 'Build it', 'Change', () => {})
  return loop22(root, async (t) => { await t.drag(p, [[150, top + 2 * H + 12], [152, top + 10]], .9, .34); await t.wait(1.6); order = [...L]; lay() })
}
/* 866: a touch on a step says something about it: the field takes it up */
const say24 = (root) => {
  const { p, e, top } = talk24(root), S = steps24(e, top), wr = p.s.querySelector('.wr23'), y = top + S.length * 36 + 8; words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${y}px`); keys24(e, y + 40, 'Build it', 'Change', () => {})
  const said = ['only when it is quiet', 'and show its picture', 'in large type', 'with the place and the day'], hint = wr.querySelector('em'), sp = wr.querySelector('span'), car = wr.querySelector('i'); let run = 0
  const none = () => { run++; hint.style.opacity = 1; sp.innerHTML = ''; car.style.opacity = 0; S.forEach((s) => { s.style.opacity = '' }) }
  const takes = async (i, types) => { none(); const me = run; hint.style.opacity = 0; car.style.opacity = 1; S.forEach((s, n) => { s.style.transition = 'opacity .2s'; s.style.opacity = n === i ? 1 : .35 }); sp.innerHTML = `<span style="color:#9a9a9a">${i + 1}. </span>`; if (!types) return; for (const c of said[i]) { await new Promise((r) => setTimeout(r, 55)); if (me !== run) return; sp.append(c) } }
  S.forEach((s, i) => { s.style.touchAction = 'manipulation'; s.addEventListener('click', (q) => { q.stopPropagation(); takes(i, true) }) }); e.addEventListener('click', none)
  return loop22(root, async (t) => { t.tap(p, 160, top + 48); takes(1, true); await t.wait(3.6); none(); await t.wait(.6) })
}
/* 867: it is done: the flower was whole, and is the app; the steps say how long each took */
const done24 = (root) => {
  const { e, an } = talk24(root, { answer: '' }), took = [70, 135, 90, 40], most = Math.max(...took), f = bloom24(e, { x: 180, y: 240, side: 190 }), tile = words24(e, '', '<svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 13c3.500 0 5-1.500 6-4 .8-2.200 2.300-3.500 4.300-3.500 1.900 0 3.200 1.300 3.200 3L20 9.700l-2.500.9c0 4.200-2.700 7.400-7 7.400H7M10.500 18v2.500M13.500 17.400v3.100"/></svg>', 'position:absolute;left:125px;top:185px;width:110px;height:110px;border-radius:30px;corner-shape:superellipse(1.4);background:#232323;display:grid;place-items:center;opacity:0;transition:opacity .34s')
  an.remove(); const says = words24(e, 't20', '', 'position:absolute;left:24px;width:312px;top:356px;text-align:center'), key = keys24(e, 400, 'Open', 'Change it', () => {}), rows = PLAN24.steps.map((s, i) => { const r = words24(e, '', `<span style="position:absolute;left:24px;white-space:nowrap">${s}</span><span class="so24" style="position:absolute;right:24px;top:2px">${took[i] >= 60 ? Math.floor(took[i] / 60) + ' min ' : ''}${took[i] % 60 ? took[i] % 60 + ' s' : ''}</span>`, `position:absolute;left:0;right:0;top:${476 + i * 44}px;height:24px`); r.bar = words24(r, 'bar24', '', `top:28px;width:${(312 * took[i] / most).toFixed(1)}px;height:2px;border-radius:1px;background:#5c5c5c;transform:scaleX(0)`); return r })
  let end = false; const w = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1)))
  ;(async () => { while (!end) { f.el.style.opacity = 1; f.set(.72); tile.style.opacity = 0; says.innerHTML = '<span class="sh24">Making a place to keep them</span>'; key.classList.add('off'); rows.forEach((r) => { r.style.transition = 'none'; r.style.opacity = 0; r.bar.style.transition = 'none'; r.bar.style.transform = 'scaleX(0)' }); if (!still) await w(1); f.to(1, 1.6); if (!still) await w(2.6); f.el.style.transition = 'opacity .34s'; f.el.style.opacity = 0; tile.style.opacity = 1; says.textContent = 'Birdsong is on Home'; key.classList.remove('off'); rows.forEach((r, i) => { r.style.transition = 'opacity .3s'; r.style.opacity = 1; r.bar.style.transition = `transform .7s cubic-bezier(.2,.7,.2,1) ${i * .06}s`; r.bar.style.transform = 'scaleX(1)' }); if (still) return; await w(5) } })(); return () => { end = true }
}
/* 870: what she reads: the code as pages, a line of light in the one she reads; what she writes gets lines */
const pages24 = (root) => {
  const { e } = talk24(root, { answer: '' }), c = document.createElement('canvas'), g = c.getContext('2d'), D = 3, W = 312, H = 128, NAMES = ['main.rs', 'listen.rs', 'birds.rs', 'page.rs', 'look.rs', 'keep.rs', 'Cargo.toml', 'sounds.rs', 'list.rs', 'names.rs', 'draw.rs', 'tests.rs'], N = NAMES.length
  c.width = W * D; c.height = H * D; c.style.cssText = `position:absolute;left:24px;top:156px;width:${W}px;height:${H}px`; e.append(c); const says = words24(e, 'an24', '', 'top:304px'), more = words24(e, 'an24 so24', '', 'top:332px')
  const lines = (i) => [...Array(7)].map((_, l) => .35 + .65 * Math.abs(Math.sin(i * 7.300 + l * 2.700))), READS = 6, WRITES = [1, 3, 5]; let t = 0, last = 0, end = false, was = ''
  const frame = (now) => { if (end) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; t += dt; const R = READS * .8, all = R + WRITES.length * 1.8 + 2.4, T = still ? all - 1 : t % all; g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, W, H); let name = '', doing = ''
    for (let i = 0; i < N; i++) { const x = (i % 6) * 53.6 + .8, y = Math.floor(i / 6) * 68 + 2, w = 42, h = 56, k = i < READS ? clamp((T - i * .8) / .8, 0, 1) : 0, wi = WRITES.indexOf(i), kw = wi < 0 ? 0 : clamp((T - R - wi * 1.8) / 1.8, 0, 1); if (k > 0 && k < 1) { name = NAMES[i]; doing = 'Reading' } if (kw > 0 && kw < 1) { name = NAMES[i]; doing = 'Writing' }
      const now1 = (k > 0 && k < 1) || (kw > 0 && kw < 1); g.beginPath(); g.roundRect(x, y, w, h, 9); g.fillStyle = kw > 0 ? '#fff' : now1 ? '#2b2b2b' : '#171717'; g.fill()
      lines(i).forEach((v, l) => { const at = (l + .5) / 7, lit = clamp((k - at) * 7 + .5, 0, 1), wr = clamp(kw * 7 - l, 0, 1), Y = y + 10 + l * 6; g.fillStyle = kw > 0 ? '#d4d4d4' : `rgb(${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)} ${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)} ${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)})`; g.fillRect(x + 8, Y, (w - 16) * v, 1.7); if (wr > 0) { g.fillStyle = '#000'; g.fillRect(x + 8, Y, (w - 16) * v * wr, 1.7) } }) }
    const s = doing ? `<span class="sh24">${doing} ${name}</span>` : 'Written'; if (s !== was) { was = s; says.innerHTML = s; more.textContent = doing === 'Reading' ? 'Six files so far' : 'Six read, three written' } if (!still) requestAnimationFrame(frame) }
  requestAnimationFrame(frame); return () => { end = true }
}

/* 875: the liquid at the top says Building. 876: pulled down it shows the steps */
const top24 = (p) => {
  const w = words24(p.L.inn, '', '<span></span>', 'position:absolute;left:0;top:0;width:360px;height:0;color:#fff;font:400 14px/20px var(--taste-sans);letter-spacing:-.0065em'), a = w.firstChild; a.style.cssText = 'position:absolute;top:15px;left:86px;white-space:nowrap'
  const f = bloom24(w, { x: 246, y: 25, side: 28, small: true }); let wide = 52; const m = moves22({ b: 0, h: 0 }, (m) => { const W = (2 * (180 - (158 - wide) + 16)) * Math.max(.2, clamp(m.b, 0, 1.2)) * (1 - m.h) + 326 * m.h, H = 50 * m.b + 166 * m.h; p.L.draw(m.b < .01 ? [] : [{ ...edge19('top', () => 0, 1), k: 1 }, { ...pill19(180, H / 2 - 30, W, H + 60, 25 + 7 * clamp(m.h, 0, 1), 2.4), k: 12, far: 12 }]); const o = smooth19(.6, 1, m.b); a.style.opacity = o; f.el.style.opacity = o; a.style.left = mix(158 - wide, 36, m.h) + 'px'; f.el.style.translate = `${54 * m.h}px 0`; w.style.setProperty('--h', m.h) })
  return { w, a, f, m, says(t, lit = true) { a.textContent = t; a.classList.toggle('sh24', lit); wide = Math.min(72, Math.max(46, a.offsetWidth)); m.draw?.() } }
}
const build24top = (open) => (root) => {
  const p = phone23(root, { page: 'home', dark: false }), T = top24(p), n = PLAN24.steps.length, S = open ? steps24(T.w, 66, { gap: 12 }) : []; S.forEach((s) => { s.style.left = '36px'; s.style.width = '290px'; s.firstChild.style.top = '0'; s.style.fontSize = '14px'; s.style.lineHeight = '20px' })
  let end = false; const w = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))), show = (v) => S.forEach((s, i) => { s.style.transition = 'opacity .2s'; s.style.transitionDelay = v ? .1 + i * .03 + 's' : '0s'; s.style.opacity = v ? 1 : 0 })
  show(false); const word = async () => { T.says('Building'); T.f.set(0); S.forEach((s) => s.mark('dot')); T.m.to({ b: 1 }, [.42, .84]) }
  ;(async () => { while (!end) { await word(); if (still) { T.f.set(.7); return } await w(.6); for (let i = 0; i < n && !end; i++) { S[i - 1]?.mark('ok'); S[i]?.mark('now'); T.f.to((i + 1) / n * .98, 2.2); if (open && i === 1) { T.m.to({ h: 1 }, [.42, .86]); show(true) } await w(2.2) } S.at(-1)?.mark('ok'); T.f.to(1, .4); await w(1); if (open) { show(false); T.m.to({ h: 0 }, [.36, 1]); await w(.5) } T.says('Ready', false); await w(2); T.m.to({ b: 0 }, [.34, 1]); await w(1.4) } })(); return () => { end = true }
}
/* 877: the words of the top edge with that light */
const words24top = (root) => {
  const p = phone23(root, { page: 'home', dark: false }), T = top24(p), W = ['Thinking', 'Connecting', 'Reading', 'Working', 'Loading']; T.f.el.style.display = 'none'; const r = her23(p, [246, 25, 28]); T.w.append(...p.s.querySelectorAll(':scope > canvas')); r.set('think'); let end = false, i = 0
  T.m.to({ b: 1 }, [.42, .84]); (async () => { while (!end) { T.says(W[i++ % W.length]); r.set?.(['think', 'load', 'think', 'build', 'load'][(i - 1) % 5]); if (still) return; await new Promise((q) => setTimeout(q, 2600)) } })(); return () => { end = true }
}

/* 880: the flower, large; a finger from side to side goes through its growing */
const flower24s = (root) => {
  const p = phone23(root, { page: '<div class="tk24"></div>', dark: true }), e = p.s.querySelector('.tk24'), f = bloom24(e, { x: 180, y: 330, side: 288 }), W = 264, bar = words24(e, 'bar24', '', `left:48px;top:560px;width:${W}px;background:#2b2b2b`), on = words24(e, 'bar24', '', `left:48px;top:560px;width:${W}px;transform:scaleX(0)`), hit = words24(e, '', '', 'position:absolute;left:24px;right:24px;top:180px;height:420px'); let held = false, end = false, k = 0, last = 0
  const lay = () => { f.set(k); on.style.transform = `scaleX(${k.toFixed(4)})` }; finger19(p, hit, { slop: 2, down: ([x]) => { held = true; k = clamp((x - 48) / W, 0, 1); lay() }, move: ([x]) => { k = clamp((x - 48) / W, 0, 1); lay() }, up: () => { held = false } })
  let t = 0; const frame = (now) => { if (end) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; if (!held) { t = k >= 1 ? t + dt : 0; k = t > 2.6 ? 0 : Math.min(1, k + dt / 11); if (t > 2.6) t = 0; lay() } if (!still) requestAnimationFrame(frame) }; if (still) { k = 1; lay() } else requestAnimationFrame(frame); return () => { end = true }
}
/* 881: as a sign: every size it has, on black and on white */
const sizes24 = (root) => {
  root.innerHTML = '<div style="position:relative;width:560px;height:260px;border-radius:40px;overflow:hidden;background:linear-gradient(#000 50%, #fff 50%)"></div>'; const e = root.firstChild; [[22, 70], [28, 150], [40, 240], [56, 340], [84, 460]].forEach(([s, x], i) => { for (const [y, ink] of [[65, '#fff'], [195, '#000']]) { const f = bloom24(e, { x, y, side: s, small: s < 60, ink }); const go = () => { if (!f.el.isConnected) return; f.set(0); f.to(1, 7); setTimeout(go, 9000) }; still ? f.set(1) : setTimeout(go, 200 + i * 120) } })
}

// Version 24, second list: the island at the top as one liquid that never cuts (890 to 893).
//   const s = isle24(p)      s.says('Thinking', 'think' | 'listen' | 'speak' | 'load' | 'flower')   another word and sign: its width goes on one spring, the old word goes as the new one comes, the ring is one ring
//                            s.f the flower; s.steps(marks) what stands in it when it is open; s.m.k how far it is open, 0 to 1; s.opens(on, speed)
'use strict'
const isle24 = (p, { open = false } = {}) => {
  const L = p.L, w = words24(L.inn, 'iw24', ''), sign = words24(w, 'sg24', ''), ring = her23(p, [0, 0, 26]), f = bloom24(sign, { x: 0, y: 1, side: 25, small: true }); sign.append(ring.el); const rs = parseFloat(ring.el.style.width); ring.el.style.left = ring.el.style.top = -rs / 2 + 'px'
  const body = words24(L.inn, 'ib24', ''), S = open ? steps24(body, 66, { size: 20, gap: 16 }) : [], key = open ? her23(p, [180, 0, 44]) : null; if (key) { body.append(key.el); key.set('idle'); body.style.height = '340px'; L.clip = body } const FULL = open ? 66 + S.length * 36 + 72 : 48
  let now = null, is = '', m = null; m = moves22({ b: 0, half: 60, k: 0 }, () => m && lay()).fine('b', 'k')
  function lay() { const b = clamp(m.b, 0, 1.1), k = clamp(m.k, 0, 1.06), wide = smooth19(0, .46, k), half = mix(m.half, 226, wide), H = 48 * b + (FULL - 48) * k, hill = 30 * smooth19(.22, .95, k), r = mix(24, 46, wide)
    if (b < .02) { L.draw([]); w.style.visibility = 'hidden'; return } w.style.visibility = ''
    const at = (x) => { const u = clamp(Math.abs(x - 180) / 150, 0, 1), c = 1 - u * u * (3 - 2 * u); return H - hill + hill * c }, box = pill19(180, (H - hill) / 2 - 40, 2 * half * Math.min(1, .3 + .7 * b), H - hill + 80, r, 2.3)
    L.draw([{ ...edge19('top', () => 0, 2), k: 1 }, { ...box, k: 14 * (1 - wide) + 2, far: 14 * (1 - wide) + 2 }, k > .2 ? { ...edge19('top', at, FULL + 20), k: 4, far: 4 } : null])
    const mid = 6 + m.half / 2, o = smooth19(.6, 1, b); sign.style.transform = `translate(${mix(180 + mid, 336 - 14, wide).toFixed(2)}px, 24px)`; sign.style.opacity = o; w.querySelectorAll('span').forEach((e) => { e.style.left = mix(180 - mid - e.w / 2, 24, wide).toFixed(2) + 'px' })
    if (open) { const q = smooth19(.35, .78, k); body.style.opacity = q; body.style.visibility = q > .01 ? '' : 'hidden'; key.el.style.top = FULL - 60 - 33 + 'px'; key.el.style.opacity = q } }
  const api = { w, f, m, ring, key, S, FULL, says(word, how, lit = true) {
    if (word !== is) { const old = now; if (old) { old.classList.remove('on'); setTimeout(() => old.remove(), 260) } const e = document.createElement('span'); e.innerHTML = `<b style="font-weight:400" class="${lit ? 'sh24' : ''}">${word}</b>`; w.append(e); e.w = e.offsetWidth; now = e; is = word; e.offsetTop; e.classList.add('on'); m.to({ half: 12 + 16 + e.w + 18 }, [.42, 1]) }
    const flower = how === 'flower'; if (!flower) ring.set(how); f.el.style.opacity = flower ? 1 : 0; f.el.style.scale = 1; ring.el.style.opacity = flower ? 0 : 1; ring.el.style.scale = flower ? .3 : 1; lay() },
    comes(on = true) { m.to({ b: on ? 1 : 0 }, [.42, on ? .86 : 1]) }, opens(on, v = 0) { m.to({ k: on ? 1 : 0 }, [.46, 1], { k: v }) } }
  return api
}
const wait24 = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1)))

/* 890: Building, in balance */
const isle24build = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p); let end = false
  ;(async () => { while (!end) { s.f.set(0); s.says('Building', 'flower'); s.comes(); if (still) { s.m.set({ b: 1 }); s.f.set(.8); return } await wait24(.5); s.f.to(1, 7); await wait24(7.4); s.says('Ready', 'flower', false); await wait24(1.8); s.comes(false); await wait24(1.2) } })(); return () => { end = true } }
/* 891: from one word to the next */
const isle24words = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p), W = [['Listening', 'listen'], ['Thinking', 'think'], ['Reading', 'load'], ['Building', 'flower'], ['Connecting', 'load'], ['Speaking', 'speak']]; let end = false, i = 0
  s.comes(); (async () => { while (!end) { const [w, h] = W[i++ % W.length]; s.says(w, h); if (h === 'flower') { s.f.set(0); s.f.to(.7, 2.4) } if (still) { s.m.set({ b: 1 }); return } await wait24(2.4) } })(); return () => { end = true } }
/* 892: pulled, it is all of the edge; pushed, it is the island again. A finger has it at any moment */
const isle24open = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p, { open: true }), n = s.S.length, grab = words24(p.dev, 'gr24', ''); let on = false, from = 0
  const marks = (d) => s.S.forEach((e, i) => e.mark(i < d ? 'ok' : i === d ? 'now' : 'dot')); marks(1); s.says('Building', 'flower'); s.comes(); s.f.set(.35); if (still) { s.m.set({ b: 1, k: 1 }); marks(2) }
  const lay = () => { grab.style.height = on ? s.FULL + 'px' : '60px' }; lay(); const go = (to, v = 0) => { on = to; s.opens(to, v); lay() }
  finger19(p, grab, { slop: 5, down: () => { from = s.m.k }, move: (_, [, dy]) => { const k = from + dy / (s.FULL - 48); s.m.set({ k: k > 1 ? 1 + rubber22((k - 1) * 200, 90) / 200 : k < 0 ? 0 : k }) }, up: (_, { tap, v }) => { if (tap) return go(!on); const v1 = v[1] / (s.FULL - 48); go(s.m.k + v1 * .12 > .5, clamp(v1, -6, 6)) } })
  let d = 1; const t = still ? 0 : setInterval(() => { d = d % n + 1; marks(d); s.f.to(d / n * .96, 2) }, 3000 / (window.slow12 || 1))
  const stop = loop22(root, async (q) => { if (!on) await q.drag(p, [[180, 30], [182, 300]], .7); await q.wait(2.6); await q.drag(p, [[180, 262], [178, 14]], .6); await q.wait(1.4) }); return () => { clearInterval(t); stop() } }
/* 893: one line with her ring; it opens as one */
const line24one = (root) => {
  const { e, top } = talk24(root, { answer: 'An app that listens and tells you which bird it is. Four steps, about 6 minutes.' }), p = { s: e }, n = PLAN24.steps.length, y = top - 4, row = document.createElement('button'); row.style.cssText = `position:absolute;left:0;top:${y}px;width:360px;height:48px`; row.innerHTML = '<span style="position:absolute;left:56px;top:12px;white-space:nowrap" class="w"></span><span class="so24 c" style="position:absolute;right:44px;top:14px"></span><svg style="position:absolute;right:24px;top:18px" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="#9a9a9a" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path/></svg>'; e.append(row)
  const ring = her23(p, [34, y + 24, 25]); ring.set('build'); const room = document.createElement('div'); room.style.cssText = `position:absolute;left:0;top:${y + 48}px;width:360px;overflow:hidden;height:0`; e.append(room); const S = steps24(room, 6), H = 6 + n * 36 - 12 + 6, w = row.querySelector('.w'), c = row.querySelector('.c'), v = row.querySelector('path'); let is = false
  const m = moves22({ k: 0 }, (q) => { const k = clamp(q.k, 0, 1), d = 2.4 * (1 - 2 * k); v.setAttribute('d', `M1.200 ${6 - d}L6 ${6 + d} 10.800 ${6 - d}`); room.style.height = H * k + 'px'; room.style.opacity = clamp((k - .2) / .6, 0, 1) }).fine('k'); m.draw?.()
  row.onclick = () => { is = !is; m.to({ k: is ? 1 : 0 }, [.38, 1]) }
  const b = build24({ asks() { S.forEach((s) => s.mark('dot')); if (is) row.onclick() }, begins() {}, step(i) { S[i - 1]?.mark('ok'); S[i].mark('now'); w.innerHTML = `<span class="sh24">${PLAN24.does[i]}</span>`; c.textContent = `${i + 1} of ${n}`; if (i === 1 && !is) row.onclick(); if (i === 3 && is) row.onclick() }, done() { S.at(-1).mark('ok'); w.textContent = 'Birdsong is on Home'; c.textContent = '' } }, n); b.yes(); return () => b.stop()
}

// Version 25: the island pulled down stands 8 from the glass at each side (901, 902); one movement: it gets wider and lower together, all the way, not first wide and then low. A step too long for one line has two.
// Her ring stands 28 under the last step. 903: while it builds the flower is drawn, stands, goes, and is drawn again
'use strict'
const LONG25 = 'Choose one die or two, and keep that for the next time'
const isle25 = (p, hill) => {
  const L = p.L, w = words24(L.inn, 'iw24', ''), sign = words24(w, 'sg24', ''), f = bloom24(sign, { x: 0, y: 1, side: 25, small: true }), body = words24(L.inn, 'ib24 ib25', ''), S = steps24(body, 0, { size: 20, gap: 16 }), key = her23(p, [180, 0, 40]); body.append(key.el); key.set('idle'); L.clip = body
  S[3].children[1].textContent = LONG25; let y = 64; S.forEach((s) => { s.style.top = y + 'px'; y += s.children[1].offsetHeight + 16 }); y -= 16; const RING = y + 28 + 20, FULL = RING + 20 + (hill ? 16 : 22), LOW = hill ? 22 : 0; body.style.height = FULL + 'px'; key.el.style.top = RING - 30 + 'px'
  const e = document.createElement('span'); e.innerHTML = '<b style="font-weight:400" class="sh24">Building</b>'; w.append(e); e.classList.add('on'); const word = e.offsetWidth, half0 = 12 + 16 + word + 18, mid = 6 + half0 / 2; let m = null
  m = moves22({ b: 0, k: 0 }, () => m && lay()).fine('b', 'k')
  function lay() { const b = clamp(m.b, 0, 1.1), k = clamp(m.k, 0, 1.08), u = clamp(k, 0, 1), wide = u * u * (3 - 2 * u) * .35 + u * .65, half = mix(half0, 172, wide), H = 48 * b + (FULL - LOW - 48) * k, r = mix(24, 31, u); if (b < .02) { L.draw([]); w.style.visibility = 'hidden'; return } w.style.visibility = ''
    const box = pill19(180, H / 2 - 40, 2 * half * Math.min(1, .3 + .7 * b), H + 80, r, 2.3), far = Math.min(122, half - 40), at = (x) => { const d = Math.abs(x - 180) / far; return d >= 1 ? -60 : H - 1 + (1 + LOW * smooth19(.2, 1, k)) * (1 - d * d * d * (d * (6 * d - 15) + 10)) }
    L.draw([{ ...edge19('top', () => 0, 2), k: 1 }, { ...box, k: mix(16, 10, u), far: mix(16, 10, u) }, hill && k > .2 ? { ...edge19('top', at, FULL + 20), k: 1, far: 1 } : null])
    const o = smooth19(.6, 1, b); sign.style.transform = `translate(${mix(180 + mid, 180 + half - 30, wide).toFixed(2)}px, 24px)`; sign.style.opacity = o; e.style.left = mix(180 - mid - word / 2, 180 - half + 20, wide).toFixed(2) + 'px'
    const q = smooth19(.25, .9, k); body.style.opacity = q; body.style.visibility = q > .01 ? '' : 'hidden'; body.style.transform = `translate(${(172 - half).toFixed(2)}px, ${(-10 * (1 - u)).toFixed(2)}px)`; key.el.style.translate = `${(half - 172).toFixed(2)}px 0` }
  return { S, f, m, FULL, opens: (on, v = 0) => m.to({ k: on ? 1 : 0 }, [on ? .5 : .44, 1], { k: v }) }
}
const open25 = (hill) => (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle25(p, hill), n = s.S.length, grab = words24(p.dev, 'gr24', ''); let on = false, from = 0
  const marks = (d) => s.S.forEach((e, i) => e.mark(i < d ? 'ok' : i === d ? 'now' : 'dot')); marks(1); s.f.set(.35); s.m.to({ b: 1 }, [.42, 1]); if (still) { s.m.set({ b: 1, k: 1 }); marks(2) }
  const size = () => { grab.style.height = on ? s.FULL + 'px' : '60px' }; size(); const go = (to, v = 0) => { on = to; s.opens(to, v); size() }
  finger19(p, grab, { slop: 5, down: () => { from = s.m.k }, move: (_, [, dy]) => { const k = from + dy / (s.FULL - 48); s.m.set({ k: k > 1 ? 1 + rubber22((k - 1) * 200, 90) / 200 : k < 0 ? 0 : k }) }, up: (_, { tap, v }) => { if (tap) return go(!on); const vy = v[1] / (s.FULL - 48); go(s.m.k + vy * .12 > .5, clamp(vy, -6, 6)) } })
  let d = 1; const t = still ? 0 : setInterval(() => { d = d % n + 1; marks(d); s.f.to(d / n * .96, 2) }, 3000 / (window.slow12 || 1))
  const stop = loop22(root, async (q) => { if (!on) await q.tap(p, 180, 26); await q.wait(2.6); await q.drag(p, [[180, 230], [178, 40]], .5); await q.wait(1.6); await q.drag(p, [[180, 26], [181, 220]], .6); await q.wait(2.4); await q.tap(p, 180, 26); await q.wait(1.6) }); return () => { clearInterval(t); stop?.() } }
const loop25 = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p); let end = false
  ;(async () => { s.says('Building', 'flower'); s.comes(); if (still) { s.m.set({ b: 1 }); s.f.set(1); return } await wait24(.4); while (!end) { s.f.el.style.opacity = 1; s.f.set(0); s.f.to(1, 3.2); await wait24(3.9); s.f.el.style.opacity = 0; await wait24(.34) } })(); return () => { end = true } }

// from: v23/agent23.js v24/agent24.js v24/island24.js
;(window.ROWS25 ||= []).push(() => {
  group25('The island: pulled down, and the flower', [
    [901, 'tp25-open', 'Pulled down, with a hill', open25(true)],
    [902, 'tp25-flat', 'Pulled down, one even foot', open25(false)],
    [903, 'tp25-loop', 'The flower, again and again', loop25],
  ])
})

}
