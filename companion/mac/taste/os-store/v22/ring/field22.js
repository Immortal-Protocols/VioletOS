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
