// Made by make.py from v19/liquid19.js, v19/scene19.js, v22/settings/signs.js, v22/kit22.js, v23/kit23.js, v23/settings23.js
'use strict'
{ const group23 = (title, list) => GROUP23('settings', title, list), group22 = () => 0, group21 = () => 0, group20 = () => 0, HERE23 = 'v23/settings/', HERE22 = 'v22/built/'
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

// Settings, version 23 (850 to 855): a page is rows under quiet words, and what there is to know or to do about one thing is on its own page. One Settings that works, opened at the page a piece shows:
// set23('wifi', { s: { … }, dark, loop }).
// A page is a list of pieces, each with a key (PAGES23). Nothing unfolds: what is new gets its light where it will stand, what is gone gets pale where it stood, what stays is carried to its new place, over the others where
// it passes them. What says something else than before changes where it stands: first the old words go, then the new ones come. On the phone the same is apps/open/settings (sheet.rs, leaf.rs, carry.rs, faceplate/places.rs).
'use strict'
const ST23 = {
  TOP: 112, ROW: 64, TWO: 80, SEAM: 4, GAP: 32, UNDER: 12, //                                   where a page begins; a row, one with two lines; between rows, between groups, under a word over them
  GOES: [.40, 1], COMES: [.32, 1], LEAVES: [.18, 1], SAYS: [.20, 1], PAGE: [.42, 1], KNOB: [.26, .84], // a row goes to its place; comes; leaves; says something else; a page; a switch
  DARK: [12, 40], ROOM: [40, 58], //                                                           a row that passes others is dark from so far on, and until so near its place; words come into a box that is so high
}
signs22({ search23: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="M15.600 15.600L20 20"/>', lock23: '<rect x="5.500" y="10.800" width="13" height="9.200" rx="2.600"/><path d="M8.600 10.600V8.200a3.400 3.400 0 0 1 6.800 0v2.400"/>' })
/** How well a network is received, 1 to 3: a dot and two arcs, what is missing is pale */
const air23 = (n) => `<svg class="zsv" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.100" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="17.600" r="1.700" fill="currentColor" stroke="none"/><path opacity="${n > 1 ? 1 : .22}" d="M7.200 13.700a7 7 0 0 1 9.600 0"/><path opacity="${n > 2 ? 1 : .22}" d="M4 10.200a11.600 11.600 0 0 1 16 0"/></svg>`
const esc23 = (t) => String(t).replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;')), ring23 = (s, mode) => `<i class="rg23" data-mode="${mode}" style="width:${s}px;height:${s}px"></i>`
/** Cities: their land, and how many hours they are ahead of the phone's own */
const CITY23 = [['Berlin', 'Germany', 9], ['Berkeley', 'California', 0], ['Bergen', 'Norway', 9], ['Bern', 'Switzerland', 9], ['Beijing', 'China', 16], ['Beirut', 'Lebanon', 10], ['San Francisco', 'California', 0], ['London', 'United Kingdom', 8], ['New York', 'New York', 3], ['Tokyo', 'Japan', 17]]
/** The keyboard: only its keys */
const kbd23 = (go) => { const k = (c) => `<span data-a="key:${c}">${c}</span>`
  return `<div class="kb kb23">${['qwertyuiop', 'asdfghjkl'].map((r) => `<div>${[...r].map(k).join('')}</div>`).join('')}<div><span class="g">${I7('up', 20)}</span>${[...'zxcvbnm'].map(k).join('')}<span class="g" data-a="key:back">${I7('left', 20)}</span></div><div><span class="n">123</span><span class="sp" data-a="key:space"></span><span class="go" data-a="key:go">${go}</span></div></div>` }
/** Springs by name. One loop, which sleeps when all of them rest */
const springs23 = (draw) => {
  const P = new Map(); let raf = 0, last = 0, end = false
  const frame = (now) => { raf = 0; if (end) return; const t = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), n = Math.ceil(t / .004), dt = t / n; let on = false; last = now
    for (const q of P.values()) { if (q.v === q.to && !q.s) continue; const w = 2 * Math.PI / q.k[0], z = q.k[1]; for (let i = 0; i < n; i++) { q.s += (-w * w * (q.v - q.to) - 2 * z * w * q.s) * dt; q.v += q.s * dt } if (Math.abs(q.v - q.to) < q.e && Math.abs(q.s) < q.e * 16) { q.v = q.to; q.s = 0 } else on = true }
    draw(); if (on) wake() }
  const wake = () => { if (!raf && !end) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const at = (id, from = 0, e = .05) => { let q = P.get(id); if (!q) P.set(id, (q = { v: from, to: from, s: 0, k: ST23.GOES, e })); return q }
  return { at, v: (id, from) => at(id, from).v, to: (id, to, k = ST23.GOES, v) => { const q = at(id, to); q.k = k; q.to = to; if (v !== undefined) q.s = v; if (still) { q.v = to; q.s = 0 } wake() }, set: (id, v) => { const q = at(id, v); q.v = q.to = v; q.s = 0; wake() }, drop: (id) => P.delete(id), wake, stop: () => { end = true; cancelAnimationFrame(raf) } }
}
/** The day from noon to noon: the way of the sun, and the bowl of the night under the horizon, filled with the light where that is on */
const sky23 = (el, s, sp) => { const W = 344, noon = 12.12, line = 54, at = (x) => 8 + 44 * (1 - Math.cos(((x / W * 24 + 12 - noon) / 12) * Math.PI)), sky = at((16.05 - 12) / 24 * W), svg = el.querySelector('svg'), q = (c) => svg.querySelector(c), n0 = sp.v('n0') * W, n1 = sp.v('n1') * W, t = clamp(sp.v('nt'), 0, 1), own = clamp(sp.v('no'), 0, 1), warm = clamp(sp.v('swarm', s.warm), 0, 1)
  let d = ''; for (let i = 0; i <= 86; i++) d += `${i ? 'L' : 'M'}${i * 4} ${at(i * 4).toFixed(2)}`; if (!svg._d) { svg._d = 1; q('.w').setAttribute('d', d) } const pts = []; for (let x = n0; x <= n1 + .01; x += Math.min(4, Math.max(.5, n1 - x || 4))) { pts.push(`${x.toFixed(1)} ${Math.max(sky, at(x)).toFixed(2)}`); if (x === n1) break } q('.f').setAttribute('d', pts.length > 1 ? `M${n0.toFixed(1)} ${sky}L${pts.join('L')}L${n1.toFixed(1)} ${sky}Z` : ''); const L = [[255, 238, 226], [255, 210, 167], [255, 161, 72]], k = warm * 2, i = k < 1 ? 0 : 1, c = L[i].map((v, j) => Math.round(mix(v, L[i + 1][j], k - i))); q('.f').setAttribute('fill', `rgb(${c})`); q('.f').style.opacity = t.toFixed(3); q('.h').setAttribute('d', `M0 ${sky.toFixed(2)}H344`)
  const now = (14.03 - 12) / 24 * W; for (const e of ['.o', '.n']) { q(e).setAttribute('cx', now); q(e).setAttribute('cy', at(now)) } svg.querySelectorAll('.e').forEach((e, j) => { e.setAttribute('transform', `translate(${[n0, n1][j].toFixed(1)} ${sky.toFixed(1)}) scale(${own.toFixed(3)})`) }); const [f, u] = s.when === 2 ? [`${s.hours[0]}:00`, `${s.hours[1]}:00`] : ['16:03', '8:12']; el.querySelectorAll('u').forEach((e, j) => { e.textContent = [f, u][j]; e.style.opacity = t.toFixed(3); e.style.transform = `translateX(${clamp([n0, n1][j], j ? 94 : 40, j ? W - 40 : W - 96).toFixed(1)}px) translateX(-50%)` }) }
const ar23 = '<svg class="ar23" width="6" height="10" viewBox="0 0 6 10" fill="none" stroke="currentColor" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M.9 .8 5.100 5 .9 9.200"/></svg>'

/** What this phone is like when a piece begins. A network: its name, how well it is received (1 to 3), whether it needs a password, whether that is saved */
const STATE23 = () => ({
  wifi: 1, net: 'VIOLET LAB', joins: '', nets: [['VIOLET LAB', 3, 1, 1], ['VIOLET HOME', 3, 1, 1], ['GUEST WIFI', 2, 0, 0], ['STUDIO 4', 2, 1, 0]], test: '', typed: '', shown: 0, relay: 0, code: 0,
  mac: 1, see: 0, hear: 1, cam: 1, side: 1, swipe: 1, model: 'GPT-6.2 Sol', think: .5, dark: 0, bright: .72, night: 0, warm: .45, when: 1, hours: [22, 7], calm: 0, all: 1, city: 'San Francisco', q: '',
})

/* ------------------------------------------------------------------ pieces. says: what stands in it, part by part; what differs from before changes in its place */
const lb23 = (k, text, busy) => ({ k: 'l:' + k, t: 'label', h: 20, html: '<span data-p="name"></span>', says: { name: text }, busy })
const gap23 = (k) => ({ k: 'g:' + k, t: 'gap', h: 0, html: '', says: {} })
/** A row: its name; at its end what it is now (value), a sign (end), the small arrow if there is a page behind it (to). a: what a touch does; sw: a switch ends it, and where it also has a page the arrow is behind the name */
const row23 = (k, name, { line, value, end = '', to, a, sw, act } = {}) => { const does = to ? 'go:' + to : a || (sw && 'tg:' + sw), two = line !== undefined
  return { k: 'r:' + k, t: 'row', h: two ? ST23.TWO : ST23.ROW, does, html: `<${does ? 'button' : 'div'} class="rw23" ${does ? `data-a="${does}"` : ''}><span class="wd23"><b data-p="name"></b>${two ? '<em data-p="line"></em>' : ''}</span><span class="en23" data-p="end"></span></${does ? 'button' : 'div'}>${sw ? `<${to ? `button aria-label="${name}" data-a="tg:${sw}"` : 'i'} class="sw23" data-sw="${sw}"><i></i></${to ? 'button' : 'i'}>` : ''}`,
    says: { name: esc23(name) + (to && sw ? ar23 : ''), ...(two ? { line: esc23(line) } : {}), end: `${value !== undefined ? `<span class="vl23">${esc23(value)}</span>` : ''}${end}${to && !sw ? ar23 : ''}` } } }
const slide23 = (key, name, o = {}) => ({ k: 's:' + key, t: 'row', h: ST23.ROW, cls: 'sl23', slider: { key, steps: 0, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}><span>${name}</span><b></b>${c === 'b' ? '<i></i>' : ''}</div>`).join(''), says: {} })
const pick23 = (key, words) => ({ k: 'c:' + key, t: 'row', h: ST23.ROW, cls: 'ch23', choice: { key, n: words.length }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}>${words.map((w) => `<span>${w}</span>`).join('')}</div>`).join(''), says: {} })
const time23s = (s, by) => { const h = (18 + by) % 24; return `${s.all ? h : (h + 11) % 12 + 1}:02` }

/* ------------------------------------------------------------------ the pages: ({ s, w }) => { name, list } */
const PAGES23 = {
  wifi: ({ s }) => { const [n, on] = [s.joins || s.net, s.wifi], of = (x) => s.nets.find((q) => q[0] === x)
    return { name: 'Wi-Fi', list: [row23('wifi', 'Wi-Fi', { sw: 'wifi' }),
      ...(!on ? [] : [...(n ? [lb23('here', s.joins ? 'Connecting' : 'Connected'), row23('n:' + n, n, s.joins ? { end: `<i class="bz23">${ring23(24, 'load')}</i>` } : { end: air23(of(n)[1]), to: 'net' })] : []),
        lb23('near', 'Networks'), ...s.nets.filter((q) => q[0] !== n).map(([x, air, lock, saved]) => row23('n:' + x, x, { value: saved ? 'Saved' : undefined, end: (lock && !saved ? `<i class="lk23">${sg12('lock23', 20)}</i>` : '') + air23(air), a: lock && !saved ? 'go:join:' + x : 'join:' + x })),
        lb23('ways', 'Other ways to be online'), row23('iphone', 'Your iPhone\u2019s internet', { value: s.relay ? 'Waiting' : 'Off', to: 'iphone' })])] } },
  net: ({ s }) => ({ name: s.net, list: [row23('air', 'Signal', { value: 'Strong' }), ...[['IP address', '192.168.1.24'], ['Router', '192.168.1.1'], ['DNS', '192.168.1.1'], ['Wi-Fi address', '02:1A:2B:3C:4D:5E']].map(([n, v]) => row23(n, n, { value: v, a: 'copy:r:' + n })),
    row23('test', 'Test the connection', { a: 'test', ...(s.test === 'run' ? { end: `<i class="bz23">${ring23(24, 'load')}</i>` } : s.test ? { value: s.test } : {}) }), gap23('f'), row23('forget', 'Forget this network', { a: 'ask:forget' })] }),
  join: ({ s, w }) => ({ name: w.arg, keys: 'join', wait: s.typed.length < 8, list: [lb23('pw', 'Password'), { k: 'field', t: 'row', h: 64, cls: 'fd23', html: '<span class="ty23" data-p="typed"></span><button class="pl23" data-a="tg:shown" data-p="show"></button>', now: 1, says: { typed: `${s.shown ? esc23(s.typed) : '\u2022'.repeat(s.typed.length)}<u></u>`, show: s.shown ? 'Hide' : 'Show' } },
    ...(s.typed.length < 8 ? [{ k: 'n:8', t: 'note', h: 20, html: 'At least 8 characters.', says: {} }] : [])] }),
  iphone: ({ s }) => ({ name: 'Your iPhone\u2019s internet', list: [row23('relay', 'Go online through my iPhone', { sw: 'relay' }), { k: 'code', t: 'row', h: 148, cls: 'cd23', html: '<b data-p="code"></b><em>Open Violet Relay on your<br>iPhone and type this code there.</em>', says: { code: ['3FA9 4C0B 17DE', '8D21 E07A 5CF4'][s.code % 2] } }, ...(s.relay ? [] : [row23('new', 'New code', { a: 'code' })])] }),
  violet: ({ s }) => ({ name: 'Violet', list: [row23('mac', s.mac ? 'MacBook Pro' : 'Pair a Mac', s.mac ? { value: 'Connected', to: 'mac' } : { a: 'tg:mac' }), lb23('may', 'She may'), row23('see', 'See the screen without asking', { sw: 'see' }), row23('hear', 'Listen through the microphone', { sw: 'hear' }), row23('cam', 'Look through the camera', { sw: 'cam' }),
    lb23('call', 'Call her'), row23('side', 'Hold the side key', { sw: 'side' }), row23('swipe', 'Swipe in from the right edge', { sw: 'swipe' }), ...(s.mac ? [gap23('m'), row23('model', 'Model', { value: s.model, to: 'model' })] : [])] }),
  mac: () => ({ name: 'MacBook Pro', list: [row23('pair', 'Pair another Mac', { a: 'none' }), gap23('u'), row23('unpair', 'Unpair this Mac', { a: 'ask:unpair' })] }),
  model: ({ s }) => ({ name: 'Model', list: [...['Violet', 'GPT-6.2 Sol', 'GPT-6.1 Terra'].map((n) => row23(n, n, { a: 'set:model:' + n, end: s.model === n ? sg12('check', 20) : '' })), ...(s.model === 'Violet' ? [] : [gap23('t'), slide23('think', 'Thinking', { steps: 2, words: ['Low', 'Medium', 'High'] })])] }),
  display: ({ s }) => ({ name: 'Display', list: [{ k: 'day', t: 'row', h: 128, cls: 'dy23', html: [['Light', 'sun', 0], ['Dark', 'moon', 1]].map(([n, m, v]) => `<button class="${v ? 'dk' : ''}" data-a="turn:${v}">${M7(m, 34)}<span>${n}</span><i class="ck23" data-on="${v}">${sg12('check', 20)}</i></button>`).join(''), says: {} }, slide23('bright', 'Brightness'), gap23('n'),
    row23('night', 'Night light', { line: [undefined, 'From 16:03 to 8:12', `From ${s.hours[0]}:00 to ${s.hours[1]}:00`][s.when], sw: 'night', to: 'night' }), row23('calm', 'Reduce motion', { sw: 'calm' })] }),
  night: ({ s }) => ({ name: 'Night light', list: [row23('night', 'Night light', { sw: 'night' }), slide23('warm', 'Warmth'), lb23('when', 'When'), pick23('when', ['By hand', 'With the sun', 'Hours']),
    ...(s.when ? [{ k: 'sky', t: 'row', h: 176, cls: 'sk23', sky: 1, says: {}, html: '<svg viewBox="0 0 344 156" width="344" height="156" fill="none" stroke-linecap="round"><path class="f"/><path class="h" d="M0 0H344"/><path class="w"/><circle class="o" r="10"/><circle class="n" r="6"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/></svg><u></u><u></u>' }] : [])] }),
  time: ({ s }) => { const by = CITY23.find((c) => c[0] === s.city)?.[2] || 0
    return { name: 'Date and time', list: [{ k: 'now', t: 'figure', h: 88, html: '<b class="fig23" data-p="now"></b><em data-p="day"></em>', says: { now: time23(time23s(s, by)), day: `${by > 5 ? 'Monday 28' : 'Sunday 27'} December` } }, row23('all', '24-hour time', { sw: 'all' }), row23('city', 'City', { value: s.city, to: 'city' })] } },
  /** A city is typed: what begins so stands over the field, the best nearest to the thumb */
  city: ({ s }) => ({ name: '', keys: 'done', low: 496, field: s.q, hint: 'Type a city', list: !s.q ? [] : CITY23.filter((c) => c[0].toLowerCase().startsWith(s.q.toLowerCase())).slice(0, 4).reverse().map(([n, l, h]) => row23('c:' + n, n, { line: l, value: time23s(s, h), a: 'city:' + n })) }),
}
const ACT23 = {
  tg: (a, k) => a.ch({ [k]: a.s[k] ? 0 : 1 }), set: (a, k, v) => a.ch({ [k]: v }), go: (a, id, arg) => { a.s.typed = ''; a.s.q = ''; a.go(id, arg) }, code: (a) => a.ch({ code: a.s.code + 1 }), city: (a, n) => { a.ch({ city: n }); a.back() },
  join: (a, n) => { a.ch({ joins: n, test: '' }); a.later(1.5, () => a.s.joins === n && a.ch({ joins: '', net: n, nets: a.s.nets.map((q) => (q[0] === n ? [...q.slice(0, 3), q[2]] : q)) })) },
  test: (a) => { if (a.s.test === 'run') return; a.ch({ test: 'run' }); a.later(1.7, () => a.s.test === 'run' && a.ch({ test: '48 Mbps, 22 ms' })) },
}
const ASKS23 = {
  forget: ['Forget VIOLET LAB?', 'You need the password to join it again.', 'Forget', (a) => { a.back(); a.ch({ net: '', test: '', nets: a.s.nets.map((n) => (n[0] === a.s.net ? [...n.slice(0, 3), 0] : n)) }) }],
  unpair: ['Unpair this Mac?', 'Violet stops working until you pair one again.', 'Unpair', (a) => { a.back(); a.ch({ mac: 0 }) }],
}

/** Which of these places (in their new order) are passed by what else moves: all but the longest run that keeps its order. Those go over the others */
const past23 = (was) => { const n = was.length, best = Array(n).fill(1), from = Array(n).fill(-1); let end = 0; for (let i = 0; i < n; i++) { for (let j = 0; j < i; j++) if (was[j] < was[i] && best[j] + 1 >= best[i]) { best[i] = best[j] + 1; from[i] = j } if (best[i] >= best[end]) end = i } const keep = new Set(); for (let i = end; n && i >= 0; i = from[i]) keep.add(i); return was.map((_, i) => !keep.has(i)) }

/* ------------------------------------------------------------------ Settings on a phone */
const set23 = (at, o = {}) => (root) => {
  const p = phone23(root, { page: '<div class="st23"><div class="un23s"></div></div>', dark: !!o.dark }), host = p.s.querySelector('.st23'), pages = host.firstChild, s = Object.assign(STATE23(), { dark: o.dark ? 1 : 0 }, structuredClone(o.s || {})), views = [], timers = new Set()
  let n = 0, ends = false, hole = null, asked = null; const sp = springs23(() => draw())
  const a = { s, p, get w() { return views.findLast((w) => !w.gone) },
    ch: (d) => { Object.assign(s, d); render(); return a }, later: (t, f) => { const i = setTimeout(() => { timers.delete(i); if (!ends) f() }, still ? 0 : t * 1000 / (window.slow12 || 1)); timers.add(i) },
    go: (id, arg = '') => { const w = view(id, arg); views.push(w); fill(w); sp.set('x' + w.id, 360); sp.to('x' + w.id, 0, ST23.PAGE) },
    back: (v) => { const w = a.w; if (views.filter((q) => !q.gone).length < 2) return; w.gone = true; w.el.inert = true; sp.to('x' + w.id, 420, ST23.PAGE, v); render() },
    turn: (v, from) => { if (s.dark === v) return; const was = p.s.cloneNode(true), cs = [...p.s.querySelectorAll('canvas')]; [...was.querySelectorAll('canvas')].forEach((c, i) => { c.width = cs[i].width; c.height = cs[i].height; if (c.width && c.height) c.getContext('2d').drawImage(cs[i], 0, 0) }); hole?.el.remove(); was.inert = true; was.classList.add('was23'); p.s.after(was); hole = { el: was, at: from || [180, 200] }; sp.set('hole', 0); s.dark = v; wear(); render(); sp.to('hole', 1, [.62, 1]) },
    key: (c) => { const w = a.w, f = w.page === 'join' ? 'typed' : 'q', was = s[f]; if (c === 'back') return a.ch({ [f]: was.slice(0, -1) }); if (c === 'go') { if (w.page === 'join') { if (s.typed.length > 7) { a.back(); ACT23.join(a, w.arg) } } else a.back(); return } if (was.length < 22) a.ch({ [f]: was + (c === 'space' ? ' ' : c) }) },
    /** What is copied: a light runs through it, once */
    copy: (k) => { const e = a.w.kids.get(k)?.el.querySelector('.vl23'); if (!e || still) return; e.classList.remove('cp23'); void e.offsetWidth; e.classList.add('cp23') },
    ask: (k) => { const [name, line, yes, then] = ASKS23[k], e = document.createElement('div'); e.className = 'as23'; e.innerHTML = `<h2>${name}</h2><p>${line}</p><span><button data-no>Cancel</button><button data-yes>${yes}</button></span>`; asked?.remove(); host.append(e); asked = e; e.tabIndex = -1; sp.set('ask', 0); sp.to('ask', 1, [.36, 1]); const off = (did) => { if (asked !== e || e.inert) return; e.inert = true; sp.to('ask', 0, [.30, 1]); if (did) then(a) }
      for (const [q, f] of [['[data-no]', () => off()], ['[data-yes]', () => off(true)]]) { const b = e.querySelector(q); finger19(p, b, { down: () => b.classList.add('dn23'), up: () => { b.classList.remove('dn23'); f() } }); b.addEventListener('click', (x) => x.detail === 0 && f()) } a.no = () => off() },
    mid: (k, q) => { let e = k[0] === '[' ? host.querySelector(k) : a.w?.kids.get(k)?.el; if (e && q) e = e.querySelector(q); if (!e) return null; const b = p.s.getBoundingClientRect(), r = e.getBoundingClientRect(), z = b.width / 360; return [(r.left + r.width / 2 - b.left) / z, (r.top + r.height / 2 - b.top) / z] } }
  const wear = () => { p.dev.classList.remove('dk', 'zdk', 'zlight'); for (const [c, on] of [['dk', s.dark], ['zdk', s.dark], ['zlight', !s.dark]]) p.s.classList.toggle(c, !!on); lines23(p.s) } // (only the glass: a picture of how it was lies beside it)

  /* ---- a page, and what stands on it now */
  const view = (id, arg) => { const el = document.createElement('div'), find = id === 'city'; el.className = 'pg23'; el.innerHTML = `<div class="in23"><h1></h1></div>${find ? `<div class="sf23">${sg12('search23', 20)}<span class="ty23"></span><button data-a="none" aria-label="Clear">${sg12('x', 20)}</button></div>` : ''}<button class="rd23 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>`
    pages.append(el); const w = { id: ++n, page: id, arg, el, in: el.firstChild, kids: new Map(), order: [], fresh: true }; touch(w); return w }
  const places = (list, low) => { let y = ST23.TOP, was = ''; const at_ = new Map(); for (const q of list) { if (q.t === 'gap') { y += ST23.GAP - (was ? ST23.SEAM : 0); was = 'gap'; continue } if (was) y += q.t === 'label' ? ST23.GAP : was === 'gap' ? 0 : was === 'label' || q.t === 'note' ? ST23.UNDER : was === 'figure' ? ST23.GAP : ST23.SEAM; if (was === 'gap') y += ST23.SEAM; at_.set(q.k, y); y += q.h; was = q.t } if (low) for (const k of at_.keys()) at_.set(k, at_.get(k) + low - y); return at_ }
  const rings = (el) => el.querySelectorAll('.rg23').forEach((e) => { if (e._r) return; const size = parseFloat(e.style.width), m = 24; e._r = ringIn16(e, size + m); e._r.size = size * .93; e._r.mode(e.dataset.mode); e.firstChild.style.margin = `${-m / 2}px` })
  /* what a part says: the old words lie over the new ones until they are gone; what both begin with stays as it is */
  const say = (e, part, now, at_once) => { const box = e.el.querySelector(`[data-p="${part}"]`), was = e.says[part]; if (was === now || !box) return; e.says[part] = now; const id = 'y' + e.id + part
    if (at_once || still || was === undefined) { box.innerHTML = `<span class="on23">${now}</span>`; rings(box); return }
    let i = 0; if (!/[<&]/.test(was + now) && part !== 'end') while (i < was.length && was[i] === now[i]) i++
    const old = box.querySelector('.on23'), left = clamp(sp.v(id, 0), 0, 1), gone = box.querySelector('.ow23')
    if (left > .5 && gone) old.remove(); else { gone?.remove(); old.className = 'ow23'; if (i) old.innerHTML = `<s>${was.slice(0, i)}</s><u>${was.slice(i)}</u>`; sp.at(id, 1, .002); sp.set(id, 1 - left) }
    box.insertAdjacentHTML('afterbegin', `<span class="on23">${i ? `${now.slice(0, i)}<u>${now.slice(i)}</u>` : now}</span>`); rings(box); sp.to(id, 0, ST23.SAYS) }
  const fill = (w) => { const spec = PAGES23[w.page]({ s, w }), list = spec.list, at_ = places(list, spec.low), quiet = w.fresh || still || views.at(-1) !== w /* (what changes under a page that slides is so at once) */, put = list.filter((q) => q.t !== 'gap'), seen = new Set(put.map((q) => q.k)); w.in.firstChild.textContent = spec.name
    if (spec.keys && !w.kb) { w.el.insertAdjacentHTML('beforeend', kbd23(spec.keys)); w.kb = w.el.lastElementChild } w.kb?.querySelector('.go').classList.toggle('pa23', !!spec.wait); if (spec.field !== undefined) w.el.querySelector('.sf23 .ty23').innerHTML = `${esc23(spec.field)}<u></u>${spec.field ? '' : `<em>${spec.hint}</em>`}`
    const stay = put.filter((q) => w.kids.has(q.k) && !w.kids.get(q.k).leaves), over = past23(stay.map((q) => sp.at('y' + w.kids.get(q.k).id).v))
    for (const q of put) { let e = w.kids.get(q.k); const y = at_.get(q.k), again = e?.leaves, comes = !e || again
      if (!e) { const el = document.createElement('div'); e = { el, id: w.id + q.k, says: {} }; w.kids.set(q.k, e); w.in.append(el); el.innerHTML = q.html; e.html = q.html; el.className = `pc23 p-${q.t} ${q.cls || ''}`; el.style.height = q.h + 'px'; marks7(el); sp.set('y' + e.id, y); sp.at('t' + e.id, 0, .002); for (const k in q.says) say(e, k, q.says[k], true) }
      else { if (e.html !== q.html) { const b = e.el.querySelector('.rw23'), t = document.createElement('div'); t.innerHTML = q.html; const c = t.querySelector('.rw23'); if (b && c && t.children.length === e.el.children.length && !b.querySelector('em') === !c.querySelector('em')) { b.dataset.a = c.dataset.a || ''; if (!c.dataset.a) delete b.dataset.a } else { e.el.innerHTML = q.html; e.says = {}; marks7(e.el) } e.html = q.html } for (const k in q.says) say(e, k, q.says[k], q.now || quiet) }
      e.q = q; e.leaves = false; e.el.inert = false; if (over[stay.indexOf(q)] && q.t === 'row') e.past = sp.at('y' + e.id).v
      if (again || quiet) { sp.set('y' + e.id, y) } else sp.to('y' + e.id, y, ST23.GOES); quiet ? sp.set('t' + e.id, 1) : sp.to('t' + e.id, 1, ST23.COMES); state(e, quiet, comes) }
    for (const [k, e] of w.kids) if (!seen.has(k) && !e.leaves) { e.leaves = true; e.el.inert = true; sp.set('y' + e.id, sp.v('y' + e.id)); quiet ? sp.set('t' + e.id, 0) : sp.to('t' + e.id, 0, ST23.LEAVES) }
    w.fresh = false; draw() }
  const render = () => { for (const w of views) if (!w.gone) fill(w) }
  const state = (e, now, comes) => { const go = (id, v, k, eps) => { sp.at(id, v, eps); now ? sp.set(id, v) : sp.at(id).to !== v && sp.to(id, v, k) }, { slider: r, choice: c } = e.q
    e.el.querySelectorAll('[data-sw]').forEach((x) => { const k = x.dataset.sw; go('k' + k, s[k] ? 1 : 0, ST23.KNOB, .002); const b = x.closest('button') || x; b.setAttribute('role', 'switch'); b.setAttribute('aria-checked', !!s[k]) })
    if (r && !e.held) go('s' + r.key, s[r.key], [.34, .78], .0006); if (c && !e.held) for (const [i, k] of [[0, 'l'], [1, 'r']]) { const id = k + c.key, to = s[c.key] + i, ahead = (to > sp.v(id, to)) === !!i; go(id, to, ahead ? [.26, .86] : [.40, .88], .002) }
    if (e.q.sky) { const [f, t] = s.when === 2 ? s.hours : [16.05, 8.2], pl = (h) => ((h + 12) % 24) / 24; if (comes) now = true; go('n0', pl(f), [.46, .82], .0004); go('n1', pl(t), [.46, .82], .0004); sp.set('nt', 1); go('no', s.when === 2 ? 1 : 0, ST23.COMES, .002) } e.el.querySelectorAll('[data-on]').forEach((x) => (x.style.opacity = +x.dataset.on === s.dark ? 1 : 0)) }

  /* ---- how it looks at this moment */
  const lay = (w) => { const all = [...w.kids.values()], stays = all.filter((e) => !e.leaves && sp.v('t' + e.id) >= 1 && e.q.t !== 'note')
    w.in.style.transform = `translateY(${sp.v('o' + w.id, 0).toFixed(2)}px)`; if (w.kb) w.kb.style.transform = ''
    for (const [k, e] of w.kids) { const t = clamp(sp.v('t' + e.id), 0, 1), y = sp.v('y' + e.id), to = sp.at('y' + e.id).to, box = e.q.t === 'row', st = e.el.style
      if (e.leaves && t < .004) { e.el.remove(); w.kids.delete(k); for (const c of 'yt') sp.drop(c + e.id); continue }
      if (e.past !== undefined && y === to) e.past = undefined
      const d = e.past === undefined ? 0 : Math.min(1, Math.abs(y - e.past) / ST23.DARK[0], Math.abs(y - to) / ST23.DARK[1])
      /* a box that comes where others still are is as high as they leave it room, with its corners; its words come when there is some for them */
      const free = box && t < 1 && !e.leaves ? Math.min(e.q.h, ...stays.filter((q) => sp.at('y' + q.id).to > to).map((q) => sp.v('y' + q.id) - ST23.SEAM - y)) : e.q.h, tight = free < e.q.h - .01
      st.transform = `translateY(${y.toFixed(3)}px)`; st.height = Math.max(0, free).toFixed(2) + 'px'; st.opacity = (free < 2 ? 0 : tight ? Math.min(1, t * 2.5) : t).toFixed(3); st.zIndex = e.leaves ? 0 : t < 1 ? 1 : e.past === undefined ? 2 : 3; st.setProperty('--dark', d.toFixed(3)); e.tight = tight
      for (const c of e.el.children) c.style.opacity = tight ? (t * smooth19(...ST23.ROOM, free)).toFixed(3) : ''
      for (const part in e.says) { const id = 'y' + e.id + part, o_ = e.el.querySelector(`[data-p="${part}"] > .ow23`); if (!o_) continue; const left = clamp(sp.v(id, 0), 0, 1), on = o_.parentNode.querySelector('.on23'), i = on.querySelector('u'), [f, g] = [clamp(2 * left - 1, 0, 1).toFixed(3), clamp(1 - 2 * left, 0, 1).toFixed(3)]; o_.style.opacity = f; (i || on).style.opacity = g; if (!left) { o_.remove(); if (i) on.textContent = on.textContent; on.style.opacity = '' } }
      look(e.el, e.q) } }
  const look = (el, q) => { el.querySelectorAll('[data-sw]').forEach((x) => x.style.setProperty('--v', clamp(sp.v('k' + x.dataset.sw), -.1, 1.1).toFixed(3))); const { slider: r, choice: c } = q
    if (r) { const v = sp.v('s' + r.key), x = 20 + v * 324, h = sp.v('g' + r.key), gl = sp.v('x0' + r.key), gr = sp.v('x1' + r.key), thin = (Math.abs(gl) + Math.abs(gr)) * .8, to = clamp(sp.at('s' + r.key).to, 0, 1), say_ = r.words ? r.words[Math.round(clamp(v, 0, 1) * r.steps)] : Math.round(to * 100); el.style.setProperty('--x', `${clamp(x, 6, 344).toFixed(2)}px`); el.style.left = 8 - h - Math.abs(gl) + 'px'; el.style.width = 344 + 2 * h + Math.abs(gl) + Math.abs(gr) + 'px'; el.style.setProperty('--t', `${(h - thin / 2).toFixed(2)}px`); el.style.setProperty('--gx', (h + Math.abs(gl) / 2).toFixed(2) + 'px'); el.style.setProperty('--gy', (h + Math.abs(gr) / 2).toFixed(2) + 'px')
      const l = el.querySelectorAll('b'); l.forEach((b) => (b.textContent = say_)); el.querySelector('.b > i').style.opacity = smooth19(3, 7, Math.min(x - 11 - (24 + el.querySelector('span').offsetWidth), 344 - 24 - l[0].offsetWidth - (x - 8))) }
    if (c) { const w = 344 / c.n, l = clamp(sp.v('l' + c.key), 0, c.n) * w, r1 = clamp(sp.v('r' + c.key), 0, c.n) * w; el.style.setProperty('--l', l.toFixed(2) + 'px'); el.style.setProperty('--r', (344 - r1).toFixed(2) + 'px') }
    if (q.sky) sky23(el, s, { v: (k, f) => (k === 'swarm' ? sp.v('swarm', s.warm) : sp.v(k, f)) }) }
  const draw = () => { for (const w of [...views]) { if (w.gone && sp.v('x' + w.id) >= 360) { w.el.remove(); views.splice(views.indexOf(w), 1); sp.drop('x' + w.id); continue } lay(w) }
    views.forEach((w, i) => { const x = clamp(sp.v('x' + w.id, 0), 0, 361), over = views[i + 1], u = over ? 1 - clamp(sp.v('x' + over.id), 0, 360) / 360 : 0; w.el.style.transform = `translateX(${(x - 108 * u).toFixed(2)}px)`; w.el.style.setProperty('--dim', (.1 * u).toFixed(3)); w.el.classList.toggle('wy23', x > 0); w.el.style.visibility = u > .9999 ? 'hidden' : '' })
    if (hole) { const g = sp.v('hole'), [x, y] = hole.at, r = (Math.hypot(Math.max(x, 360 - x), Math.max(y, 800 - y)) + 8) * g; if (g > .998) { hole.el.remove(); hole = null } else hole.el.style.clipPath = `path(evenodd, "M0 0H360V800H0Z M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z")` }
    if (asked) { const k = clamp(sp.v('ask'), 0, 1); asked.style.transform = `translateY(${((1 - k) * 232).toFixed(2)}px)`; pages.style.filter = k > .002 ? `blur(${(14 * k).toFixed(2)}px) brightness(${(1 - .1 * k).toFixed(3)})` : ''; if (!k && asked.inert) { asked.remove(); asked = null } } }

  /* ---- a finger: it presses, pulls something on the page, or takes the page back */
  const touch = (w) => { const P = (q) => { const b = p.s.getBoundingClientRect(), z = b.width / 360; return [(q.clientX - b.left) / z, (q.clientY - b.top) / z] }
    w.el.addEventListener('pointerdown', (e) => { if (e.button || w.gone) return; e.stopPropagation(); if (asked) { if (!asked.inert) a.no(); return } const from = P(e), b = e.target.closest('[data-a]'), kid = [...w.kids.values()].find((k) => k.el.contains(e.target)), pull = kid?.q.slider || kid?.q.choice, r = kid?.q.slider; let way = '', lx = [[performance.now(), ...from]], start = 0; try { w.el.setPointerCapture(e.pointerId) } catch {} b?.classList.add('dn23')
      const end = kid?.q.sky && s.when === 2 ? [0, 1].map((i) => [Math.abs(from[0] - 8 - sp.v('n' + i) * 344), i]).sort((x, y) => x[0] - y[0])[0] : null, night = end && end[0] < 30 ? end[1] : -1, own = () => (r ? sp.v('s' + r.key) : s[pull.key])
      if (r) sp.to('g' + r.key, 1, [.3, .8])
      const mv = (q) => { const c = P(q), dx = c[0] - from[0], dy = c[1] - from[1]; lx.push([performance.now(), ...c]); if (lx.length > 6) lx.shift()
        if (!way && Math.hypot(dx, dy) > 6) { const across = Math.abs(dx) > Math.abs(dy); way = night >= 0 && across ? 'night' : pull && across ? 'pull' : !across ? 'list' : views.filter((v) => !v.gone).length > 1 && dx > 0 ? 'back' : 'none'; b?.classList.remove('dn23'); if (way !== 'pull' && r) sp.to('g' + r.key, 0, [.3, .8]); if (way === 'pull') { kid.held = true; from[0] += Math.sign(dx) * 6; start = own() } }
        if (way === 'night') { const o_ = sp.at('n' + (1 - night)).to, v = clamp((c[0] - 8) / 344, night ? o_ + .1 : 0, night ? 1 : o_ - .1), h = Math.round(v * 24 + 12) % 24; sp.set('n' + night, v); if (s.hours[night] !== h) s.hours = s.hours.map((x, i) => (i === night ? h : x)) }
        if (way === 'list') sp.set('o' + w.id, Math.sign(dy) * rubber22(Math.abs(dy), 800, .4))
        if (way === 'back') sp.set('x' + w.id, Math.max(0, dx - 6))
        if (way === 'pull' && r) { const all = start + (c[0] - from[0]) / 324, v = clamp(all, 0, 1); sp.set('s' + r.key, v); sp.set('x0' + r.key, all < 0 ? rubber22(-all * 324, 14, .3) : 0); sp.set('x1' + r.key, all > 1 ? rubber22((all - 1) * 324, 14, .3) : 0); if (r.key === 'warm') s.warm = v }
        if (way === 'pull' && !r) { const l = clamp(start + (c[0] - from[0]) / (344 / pull.n), 0, pull.n - 1); sp.set('l' + pull.key, l); sp.set('r' + pull.key, l + 1) } }
      const up = (q) => { for (const [t, f] of [['pointermove', mv], ['pointerup', up], ['pointercancel', up]]) w.el.removeEventListener(t, f); setTimeout(() => b?.classList.remove('dn23'), 60); const z = lx[0], c = P(q), t = (performance.now() - z[0]) / 1000, v = t > .004 && performance.now() - lx.at(-1)[0] < 90 ? [(c[0] - z[1]) / t, (c[1] - z[2]) / t] : [0, 0], step = (x) => (r.steps ? Math.round(x * r.steps) / r.steps : x)
        if (r) { sp.to('g' + r.key, 0, [.3, .8]); sp.to('x0' + r.key, 0, [.38, .55]); sp.to('x1' + r.key, 0, [.38, .55]) }
        if (way === 'list') sp.to('o' + w.id, 0, [.42, 1], v[1] * .3)
        else if (way === 'back') { const x = sp.v('x' + w.id); x + lands22(v[0], .998) > 180 ? a.back(v[0]) : sp.to('x' + w.id, 0, ST23.PAGE, v[0]) }
        else if (way === 'night') { sp.to('n' + night, ((s.hours[night] + 12) % 24) / 24, [.18, .8]); render() }
        else if (way === 'pull') { kid.held = false; if (r) { const k = step(clamp(sp.v('s' + r.key) + clamp(lands22(v[0], .99) / 324, -.12, .12), 0, 1)); s[r.key] = k; sp.to('s' + r.key, k, [.34, .72], clamp(v[0], -500, 500) / 324) } else s[pull.key] = Math.round(sp.v('l' + pull.key)); render() }
        else if (!way && q.type !== 'pointercancel') { if (r) { const k = step(clamp((c[0] - 18) / 324, 0, 1)); s[r.key] = k; sp.to('s' + r.key, k, [.34, .72]); render() } else if (kid?.q.choice) a.ch({ [pull.key]: Math.min(pull.n - 1, Math.floor((c[0] - 8) / (344 / pull.n))) }); else if (b) does(b.dataset.a, c) } }
      w.el.addEventListener('pointermove', mv); w.el.addEventListener('pointerup', up); w.el.addEventListener('pointercancel', up) })
    w.el.addEventListener('click', (e) => { const b = e.detail === 0 && e.target.closest('[data-a]'); if (b) does(b.dataset.a) }) }
  const does = (what, from) => { const [f, ...l] = what.split(':'); if (f === 'copy') return a.copy(l.join(':')); if (f === 'none') return a.ch({ q: '' }); if (f === 'turn') return a.turn(+l[0], from); if (f in a && f !== 'ch') return a[f](...l); ACT23[f]?.(a, ...l) }

  if (o.under) views.push(view(o.under, '')); views.push(view(at, o.arg || '')); wear(); render()
  const does_ = LOOP23[o.loop ?? at], stop = does_ ? loop22(root, async (t) => { t.on = async (k, q) => { const m = a.mid(k, q); if (m) await t.tap(p, ...m) }; t.slide = (k, from, to, s_ = .7) => { const y = a.mid(k)[1]; return t.drag(p, [[18 + 324 * from, y], [18 + 324 * to, y]], s_) }; await does_(t, a, p) }, o.pace) : null
  root.host._a23 = a; return () => { ends = true; stop?.(); sp.stop(); timers.forEach(clearTimeout) }
}

/* ------------------------------------------------------------------ what a piece shows by itself */
const home23 = (t, p) => t.drag(p, [[70, 700], [322, 706]], .40) // the page back, with a finger
const LOOP23 = {
  wifi: async (t, a, p) => { await t.on('r:n:VIOLET LAB'); await t.wait(1.7); await home23(t, p); await t.wait(1.1); await t.on('r:n:VIOLET HOME'); await t.wait(3); await t.on('r:wifi', '.sw23'); await t.wait(1.3); await t.on('r:wifi', '.sw23'); await t.wait(1.6); await t.on('r:n:VIOLET LAB'); await t.wait(2.4) },
  net: async (t, a, p) => { await t.on('r:IP address'); await t.wait(1.3); await t.on('r:test'); await t.wait(3); await t.on('r:forget'); await t.wait(1.7); await t.on('[data-no]'); await t.wait(1.2); a.ch({ test: '' }) },
  violet: async (t, a, p) => { await t.on('r:mac'); await t.wait(1.4); await home23(t, p); await t.wait(1); await t.on('r:model'); await t.wait(1.2); await t.slide('s:think', .5, 1.01, .7); await t.wait(1); await t.slide('s:think', 1, .5, .6); await t.wait(1); await home23(t, p); await t.wait(.9) },
  display: async (t, a, p) => { await t.on('day', '.dk'); await t.wait(1.8); await t.slide('s:bright', .72, .3, .8); await t.wait(.5); await t.slide('s:bright', .3, .72, .8); await t.wait(.8); await t.on('r:night', '.sw23'); await t.wait(1.1); await t.on('r:night', '.sw23'); await t.wait(1); await t.on('day', 'button:not(.dk)'); await t.wait(1) },
  night: async (t, a, p) => { await t.on('r:night', '.sw23'); await t.wait(1); await t.slide('s:warm', .45, .95, .9); await t.wait(.8); const y = a.mid('c:when')[1]; await t.tap(p, 295, y); await t.wait(1.7); await t.tap(p, 65, y); await t.wait(1.4); await t.tap(p, 180, y); await t.wait(1); await t.slide('s:warm', .95, .45, .8); await t.wait(.6); await t.on('r:night', '.sw23'); await t.wait(.6) },
  time: async (t, a, p) => { await t.on('r:all', '.sw23'); await t.wait(1.3); await t.on('r:all', '.sw23'); await t.wait(1.1); await t.on('r:city'); await t.wait(1.1); for (const c of 'ber') { await t.on(`[data-a="key:${c}"]`); await t.wait(.32) } await t.wait(.9); await t.on('r:c:Berlin'); await t.wait(2.4); a.ch({ city: 'San Francisco' }); await t.wait(.6) },
}
/** The other pages, each on a phone, `across` beside each other: pictures out of the phone's own code (settings/NAME.webp) */
const sheet23 = (across, all) => (root) => { const roots = beside22(root, all.length); root.firstChild.style.cssText = `display:flex;flex-wrap:wrap;gap:24px;width:${across * 384 + (across - 1) * 24}px`
  roots.forEach((r, i) => { const [file, name] = all[i]; phone23(r, { page: `<img src="${HERE23}${file}.webp" width="360" height="800" alt="${name}" draggable="false" style="position:absolute;inset:0;width:360px;height:800px">` }) }) }

// from: v22/settings/signs.js
;(window.ROWS23 ||= []).push(() => {
  group23('Settings', [
    [850, 'se23-wifi', 'Wi-Fi', set23('wifi')],
    [851, 'se23-net', 'A network', set23('net', { under: 'wifi' })],
    [852, 'se23-violet', 'Violet', set23('violet')],
    [853, 'se23-display', 'Display', set23('display')],
    [854, 'se23-night', 'Night light', set23('night', { under: 'display' })],
    [855, 'se23-time', 'Date and time', set23('time')],
    [856, 'se23-others', 'The other pages', sheet23(8, [['bluetooth', 'Bluetooth'], ['mobile', 'Mobile data'], ['pin', 'A SIM card that is locked'], ['iphone', 'Your iPhone\u2019s internet'], ['sound', 'Sound'], ['home', 'Home screen'], ['lock', 'Lock'], ['finger', 'A finger'],
      ['apps', 'Apps'], ['app', 'An app'], ['location', 'Location'], ['shield', 'Violet Shield'], ['battery', 'Battery'], ['storage', 'Storage'], ['system', 'System'], ['developers', 'For developers']]), 3240, 1672],
  ])
})

}
