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
