// The four icon sets of version 12 (351 Loop, 352 Crayon, 353 Pebble, 354 Thread) are drawn in files beside this one, on a field of
// 100 like all of Violet's signs. This is what they are drawn with. The phone has them as the same lines and shapes, not as pixels:
//   node tools/build_sets.mjs            apps/lib/violet/marks/set-*.bin (apps/lib/violet/src/faceplate/sets.rs lays them down)
//   node tools/build_sets.mjs sheet DIR  every sign of every set, light and dark, to be looked at
//
// A sign is a list of parts, laid down one after the other:
//   'M…'            a line of the set's width, its ends round
//   dot(x, y, r)    a point
//   fill('M…')      a shape
//   cut('M…', w)    a line that takes away what lies under it; cutf('M…') a shape that does
//   thick('M…', w)  a line of another width
const rad = (a) => (a * Math.PI) / 180, n = (v) => +v.toFixed(2)
export const at = (cx, cy, r, a) => [cx + r * Math.cos(rad(a)), cy + r * Math.sin(rad(a))]

// ---- parts
export const dot = (x, y, r) => ({ k: 'f', d: circle(x, y, r ?? DOT.r) })
export const DOT = { r: 5 }
export const fill = (d) => ({ k: 'f', d })
export const cut = (d, w) => ({ k: 's', d, w, cut: true })
export const cutf = (d) => ({ k: 'f', d, cut: true })
export const thick = (d, w) => ({ k: 's', d, w })

// ---- lines (degrees run clockwise from the right)
export const line = (...p) => 'M' + p.reduce((o, v, i) => o + (i ? (i % 2 ? ' ' : 'L') : '') + n(v), '')
export const arc = (cx, cy, r, a, b) => { const p = at(cx, cy, r, a), q = at(cx, cy, r, b); return `M${n(p[0])} ${n(p[1])}A${r} ${r} 0 ${Math.abs(b - a) > 180 ? 1 : 0} ${b > a ? 1 : 0} ${n(q[0])} ${n(q[1])}` }
/** A circle; with `gap` degrees left open at `a` */
export const circle = (cx, cy, r) => `M${n(cx + r)} ${n(cy)}A${r} ${r} 0 1 1 ${n(cx - r)} ${n(cy)}A${r} ${r} 0 1 1 ${n(cx + r)} ${n(cy)}Z`
export const open = (cx, cy, r, a, gap) => { const p = at(cx, cy, r, a + gap / 2), m = at(cx, cy, r, a + 180), q = at(cx, cy, r, a - gap / 2); return `M${n(p[0])} ${n(p[1])}A${r} ${r} 0 0 1 ${n(m[0])} ${n(m[1])}A${r} ${r} 0 0 1 ${n(q[0])} ${n(q[1])}` }
/** A soft square: its left, top, width, height and corner */
export const box = (x, y, w, h, r) => { r = Math.min(r, w / 2, h / 2); return `M${n(x + r)} ${n(y)}H${n(x + w - r)}A${r} ${r} 0 0 1 ${n(x + w)} ${n(y + r)}V${n(y + h - r)}A${r} ${r} 0 0 1 ${n(x + w - r)} ${n(y + h)}H${n(x + r)}A${r} ${r} 0 0 1 ${n(x)} ${n(y + h - r)}V${n(y + r)}A${r} ${r} 0 0 1 ${n(x + r)} ${n(y)}Z` }
/** A capsule from one point to another, `w` wide */
export const cap = (x0, y0, x1, y1, w) => { const a = (Math.atan2(y1 - y0, x1 - x0) * 180) / Math.PI, r = w / 2, [ax, ay] = at(x0, y0, r, a + 90), [bx, by] = at(x0, y0, r, a - 90), [cx, cy] = at(x1, y1, r, a - 90), [dx, dy] = at(x1, y1, r, a + 90); return `M${n(ax)} ${n(ay)}A${r} ${r} 0 0 1 ${n(bx)} ${n(by)}L${n(cx)} ${n(cy)}A${r} ${r} 0 0 1 ${n(dx)} ${n(dy)}Z` }
/** Corners `p` ([x, y] …) joined by straight lines, each corner round by `r`; closed or not */
export const soft = (p, r, closed) => {
  const N = p.length, len = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]), to = (a, b, d) => { const l = len(a, b); return [a[0] + ((b[0] - a[0]) * d) / l, a[1] + ((b[1] - a[1]) * d) / l] }
  let d = ''
  for (let i = 0; i < N; i++) {
    const a = p[(i + N - 1) % N], b = p[i], c = p[(i + 1) % N], R = b[2] ?? r
    if (!closed && (i === 0 || i === N - 1)) { d += `${i ? 'L' : 'M'}${n(b[0])} ${n(b[1])}`; continue }
    const u = [a[0] - b[0], a[1] - b[1]], v = [c[0] - b[0], c[1] - b[1]], cos = (u[0] * v[0] + u[1] * v[1]) / (len(a, b) * len(b, c)), half = Math.acos(Math.max(-1, Math.min(1, cos))) / 2
    const back = Math.min(R / Math.tan(half), len(a, b) / 2, len(b, c) / 2), rr = back * Math.tan(half), s = to(b, a, back), e = to(b, c, back), sweep = u[0] * v[1] - u[1] * v[0] < 0 ? 1 : 0
    d += `${i || !closed ? 'L' : 'M'}${n(s[0])} ${n(s[1])}A${n(rr)} ${n(rr)} 0 0 ${sweep} ${n(e[0])} ${n(e[1])}`
  }
  return d + (closed ? 'Z' : '')
}
/** Points of a star */
export const star = (cx, cy, R, r, turn = -90, k = 5) => Array.from({ length: 2 * k }, (_, i) => at(cx, cy, i % 2 ? r : R, turn + (i * 180) / k))
/** The same drawing somewhere else */
export const move = (d, dx, dy, s = 1, a = 0, ox = 50, oy = 50) => out(segs(d).map((q) => q.map((v) => (Array.isArray(v) ? (() => { const x = (v[0] - ox) * s, y = (v[1] - oy) * s, c = Math.cos(rad(a)), t = Math.sin(rad(a)); return [ox + dx + x * c - y * t, oy + dy + x * t + y * c] })() : v))))

// ---- a path as M, L, C and Z
const out = (list) => list.map((q) => q[0] + q.slice(1).map((p) => `${n(p[0])} ${n(p[1])}`).join(' ')).join('')
export function segs(d) {
  const tok = d.match(/[a-zA-Z]|-?\d*\.?\d+(?:e-?\d+)?/g), res = []; let i = 0, cmd = '', p = [0, 0], from = [0, 0], last = null
  const num = () => +tok[i++], pt = (rel) => { const x = num(), y = num(); return rel ? [p[0] + x, p[1] + y] : [x, y] }
  while (i < tok.length) {
    if (/[a-zA-Z]/.test(tok[i])) cmd = tok[i++]
    const rel = cmd === cmd.toLowerCase(), C = cmd.toUpperCase(); let ctrl = null
    if (C === 'M') { p = from = pt(rel); res.push(['M', p]); cmd = rel ? 'l' : 'L' }
    else if (C === 'L') { p = pt(rel); res.push(['L', p]) }
    else if (C === 'H') { const x = num(); p = [rel ? p[0] + x : x, p[1]]; res.push(['L', p]) }
    else if (C === 'V') { const y = num(); p = [p[0], rel ? p[1] + y : y]; res.push(['L', p]) }
    else if (C === 'C') { const a = pt(rel), b = pt(rel), e = pt(rel); res.push(['C', a, b, e]); p = e; ctrl = b }
    else if (C === 'S') { const a = last ? [2 * p[0] - last[0], 2 * p[1] - last[1]] : p, b = pt(rel), e = pt(rel); res.push(['C', a, b, e]); p = e; ctrl = b }
    else if (C === 'Q') { const c = pt(rel), e = pt(rel), m = (a, b) => [a[0] + ((b[0] - a[0]) * 2) / 3, a[1] + ((b[1] - a[1]) * 2) / 3]; res.push(['C', m(p, c), m(e, c), e]); p = e }
    else if (C === 'A') { const rx = num(), ry = num(), rot = num(), big = num(), sweep = num(), e = pt(rel); for (const c of curve(p, rx, ry, rot, big, sweep, e)) res.push(['C', ...c]); p = e }
    else if (C === 'Z') { res.push(['Z']); p = from }
    else throw new Error('what is ' + cmd + ' in ' + d)
    last = ctrl
  }
  return res
}
function curve([x0, y0], rx, ry, rot, big, sweep, [x1, y1]) {
  if (!rx || !ry || (x0 === x1 && y0 === y1)) return [[[x0, y0], [x1, y1], [x1, y1]]]
  const c = Math.cos(rad(rot)), s = Math.sin(rad(rot)), dx = (x0 - x1) / 2, dy = (y0 - y1) / 2, px = c * dx + s * dy, py = c * dy - s * dx
  const l = px ** 2 / rx ** 2 + py ** 2 / ry ** 2; if (l > 1) { rx *= Math.sqrt(l); ry *= Math.sqrt(l) }
  const k = (big === sweep ? -1 : 1) * Math.sqrt(Math.max(0, (rx ** 2 * ry ** 2 - rx ** 2 * py ** 2 - ry ** 2 * px ** 2) / (rx ** 2 * py ** 2 + ry ** 2 * px ** 2)))
  const qx = (k * rx * py) / ry, qy = (-k * ry * px) / rx, cx = c * qx - s * qy + (x0 + x1) / 2, cy = s * qx + c * qy + (y0 + y1) / 2
  const an = (ux, uy) => Math.atan2(uy, ux), a0 = an((px - qx) / rx, (py - qy) / ry); let da = an((-px - qx) / rx, (-py - qy) / ry) - a0
  if (sweep && da < 0) da += 2 * Math.PI; if (!sweep && da > 0) da -= 2 * Math.PI
  const N = Math.max(1, Math.ceil(Math.abs(da) / (Math.PI / 2) - 1e-6)), t = (4 / 3) * Math.tan(da / N / 4), P = (u, v) => [cx + c * rx * u - s * ry * v, cy + s * rx * u + c * ry * v]
  return Array.from({ length: N }, (_, i) => { const a = a0 + (da * i) / N, b = a + da / N; return [P(Math.cos(a) - t * Math.sin(a), Math.sin(a) + t * Math.cos(a)), P(Math.cos(b) + t * Math.sin(b), Math.sin(b) - t * Math.cos(b)), i === N - 1 ? [x1, y1] : P(Math.cos(b), Math.sin(b))] })
}
/** A path as points not farther from it than `tol` */
export function points(d, tol = 0.1) {
  const runs = []; let run = null
  for (const q of segs(d)) {
    if (q[0] === 'M') runs.push((run = { p: [q[1]], closed: false }))
    else if (q[0] === 'L') run.p.push(q[1])
    else if (q[0] === 'Z') { run.closed = true; const a = run.p[0], b = run.p.at(-1); if (Math.hypot(a[0] - b[0], a[1] - b[1]) > 0.01) run.p.push(a) }
    else { const [a, b, c, e] = [run.p.at(-1), ...q.slice(1)], bend = Math.max(Math.hypot(a[0] - 2 * b[0] + c[0], a[1] - 2 * b[1] + c[1]), Math.hypot(b[0] - 2 * c[0] + e[0], b[1] - 2 * c[1] + e[1])), N = Math.max(1, Math.ceil(Math.sqrt((0.75 * bend) / tol)))
      for (let i = 1; i <= N; i++) { const t = i / N, u = 1 - t, f = (k) => u ** 3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t ** 3 * e[k]; run.p.push([f(0), f(1)]) } }
  }
  return runs
}

// ---- a hand's own line (Loop, Crayon)
/** One line through `list`, never leaving the paper. [x, y] is passed in a bend; [x, y, 'c'] is a corner, a little round; [x, y, 'o'] a corner
 *  where the line goes a little too far, turns the long way round and crosses itself; [x, y, 'l'] and 'r' a small loop on the way, to
 *  the left or the right of it. `R`: how large the loops are; a fourth value in a node says it for that one. */
export const hand = (list, R = 5.5, closed = false) => {
  const P = list.map((q) => [...q]), N = P.length, prev = (i) => (closed ? P[(i + N - 1) % N] : P[i - 1]), next = (i) => (closed ? P[(i + 1) % N] : P[i + 1])
  const unit = (a, b) => { const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; return [(b[0] - a[0]) / l, (b[1] - a[1]) / l] }, turn = (u, v) => Math.atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1])
  // a sharp turn has its loop inside: the corner that is given is how far it reaches
  P.forEach((p, i) => { const a = prev(i), b = next(i); if (p[2] !== 'o' || !a || !b) return; const u = unit(a, p), v = unit(p, b), t = Math.abs(turn(u, v)); if (t < 2.1) return; const r = Math.min(p[3] ?? R, 5), D = r / Math.sin((Math.PI - t) / 2) + r, d = unit([0, 0], [u[0] - v[0], u[1] - v[1]]), max = Math.min(Math.hypot(a[0] - p[0], a[1] - p[1]), Math.hypot(b[0] - p[0], b[1] - p[1])) * 0.72, far = Math.min(D, max); p[0] -= d[0] * far; p[1] -= d[1] * far; p[3] = (r * far) / D })
  const tan = (i) => { const a = prev(i) ?? P[i], b = next(i) ?? P[i], l = Math.min(Math.hypot(P[i][0] - a[0], P[i][1] - a[1]) || 1e9, Math.hypot(b[0] - P[i][0], b[1] - P[i][1]) || 1e9), u = unit(a, b); return [u, l] }
  let d = '', at0 = null; const go = (q) => { d += (d ? 'L' : 'M') + `${n(q[0])} ${n(q[1])}`; at0 = q }
  const end = [] // where each node is left from, and which way
  for (let i = 0; i < N + (closed ? 1 : 0); i++) {
    const k = i % N, p = P[k], a = prev(k), b = next(k), kind = p[2], r = p[3] ?? R
    let into = [p[0], p[1]], dirIn, outAt = [p[0], p[1]], dirOut, mid = ''
    if (kind === 'c' && a && b) { const u = unit(a, p), v = unit(p, b), t = Math.abs(turn(u, v)), back = Math.min(t > 2.2 ? 1 : 3 * Math.tan(t / 2) + 1, Math.hypot(a[0] - p[0], a[1] - p[1]) / 2.2, Math.hypot(b[0] - p[0], b[1] - p[1]) / 2.2); into = [p[0] - u[0] * back, p[1] - u[1] * back]; outAt = [p[0] + v[0] * back, p[1] + v[1] * back]; dirIn = u; dirOut = v; mid = `Q${n(p[0])} ${n(p[1])} ${n(outAt[0])} ${n(outAt[1])}` }
    else if (kind === 'o' && a && b) { const u = unit(a, p), v = unit(p, b), t = turn(u, v), far = r * Math.tan(Math.abs(t) / 2); into = [p[0] + u[0] * far, p[1] + u[1] * far]; outAt = [p[0] - v[0] * far, p[1] - v[1] * far]; dirIn = u; dirOut = v; mid = `A${n(r)} ${n(r)} 0 1 ${t > 0 ? 0 : 1} ${n(outAt[0])} ${n(outAt[1])}` }
    else if ((kind === 'l' || kind === 'r') && a && b) { const u = tan(k)[0], s = kind === 'r' ? 1 : -1, c = [p[0] - u[1] * r * s, p[1] + u[0] * r * s], o = [2 * c[0] - p[0], 2 * c[1] - p[1]], w = s > 0 ? 1 : 0; dirIn = dirOut = u; mid = `A${n(r)} ${n(r)} 0 1 ${w} ${n(o[0])} ${n(o[1])}A${n(r)} ${n(r)} 0 1 ${w} ${n(p[0])} ${n(p[1])}` }
    else if (kind === 'c' || kind === 'o') { dirIn = a ? unit(a, p) : null; dirOut = b ? unit(p, b) : null }
    else { const u = tan(k)[0]; dirIn = dirOut = u }
    if (i === 0) { if (closed) go(outAt); else go(into) } else {
      const q = end[i - 1], L = Math.hypot(into[0] - q.at[0], into[1] - q.at[1]) / 3, s = q.dir ?? unit(q.at, into), e = dirIn ?? unit(q.at, into)
      d += `C${n(q.at[0] + s[0] * L)} ${n(q.at[1] + s[1] * L)} ${n(into[0] - e[0] * L)} ${n(into[1] - e[1] * L)} ${n(into[0])} ${n(into[1])}`
      if (i < N) d += mid; else if (closed) d += mid + 'Z'
    }
    if (i === 0 && !closed) d += mid
    end.push({ at: outAt, dir: dirOut })
  }
  void at0
  return d
}
/** Nodes round a circle, from `a` to `b` degrees */
export const round = (cx, cy, r, a, b, ry = r) => { const k = Math.max(2, Math.ceil(Math.abs(b - a) / 45)); return Array.from({ length: k + 1 }, (_, i) => { const t = a + ((b - a) * i) / k; return [cx + r * Math.cos(rad(t)), cy + ry * Math.sin(rad(t))] }) }
export const spiral = (cx, cy, r0, r1, a, b) => { const k = Math.max(3, Math.ceil(Math.abs(b - a) / 40)); return Array.from({ length: k + 1 }, (_, i) => { const u = i / k, t = a + (b - a) * u, r = r0 + (r1 - r0) * u; return [cx + r * Math.cos(rad(t)), cy + r * Math.sin(rad(t))] }) }

// ---- the hand is not a machine: every point stands a little beside its place (the same sums as in sets.rs)
export const hash = (x, y, s) => { let h = (Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(s, 1274126177)) | 0; h = Math.imul(h ^ (h >>> 13), 1103515245); return ((h ^ (h >>> 16)) >>> 0) / 4294967296 }
export const noise = (x, y, s) => { const X = Math.floor(x), Y = Math.floor(y), e = (t) => t * t * (3 - 2 * t), u = e(x - X), v = e(y - Y), l = (a, b, t) => a + (b - a) * t; return 2 * l(l(hash(X, Y, s), hash(X + 1, Y, s), u), l(hash(X, Y + 1, s), hash(X + 1, Y + 1, s), u), v) - 1 }
export const shaken = ([x, y], by, far, seed) => [x + by * noise(x / far + 40, y / far + 40, seed), y + by * noise(x / far + 40, y / far + 40, seed + 1)]
