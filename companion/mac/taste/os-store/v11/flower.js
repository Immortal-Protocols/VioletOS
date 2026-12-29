// Version 11: the flower that grows while Violet builds. p is the real share of the build, 0 to 1; t the time, for it never stands still.
// The maths give lines (points on a field of 100 × 100, the ground at 94), as the marker draws them; any page or phone can draw those.
'use strict'

/* ================================================================== THE NUMBERS */
const FL11 = {
  WIDTH: [5.8, 2.9], //               the marker, on the field of 100: as a sign (up to 48 points), and as a picture (from 130)
  GROUND: 94, TOP: 34, //             where it begins, and where the bloom sits
  SEED: [0, .06], STEM: [.03, .46], // each part grows in this stretch of the whole
  LEAF1: [.2, .42], LEAF2: [.33, .54], LEAVES: [.24, .44], //                   where on the stem they sit
  BUD: [.46, .66], BLOOM: [.64, .98],
  PETALS: 6, PETAL: 19, HEART: 6,
  WIND: [2.6, 4.6], //                the top goes this far aside, once in this many seconds (a second, smaller wind runs through it)
  HAND: .42, FRAMES: 3, //            the marker's own shake, and how often a second it is drawn anew
}

/* ================================================================== THE MATHS */
const flower11 = (p, t, { calm = false, size = 150 } = {}) => { const F = FL11, W0 = F.WIDTH[0] + (F.WIDTH[1] - F.WIDTH[0]) * Math.min(1, Math.max(0, (size - 48) / 82)), part = ([a, b]) => { const u = Math.min(1, Math.max(0, (p - a) / (b - a))); return u * u * (3 - 2 * u) }, lines = [], T = calm ? 0 : t, k = calm ? 0 : Math.floor(t * F.FRAMES)
  const shake = (i) => { const h = Math.sin((i + 1) * 127.1 + k * 311.7) * 43758.5453; return (h - Math.floor(h) - .5) * 2 * F.HAND }; let n = 0; const put = (pts, w = W0, closed = false, solid = false) => lines.push({ w, closed, solid, pts: pts.map(([x, y]) => [x + shake(n++), y + shake(n++)]) })
  const stem = part(F.STEM), wind = F.WIND[0] * (Math.sin(T / F.WIND[1] * 6.283) + .4 * Math.sin(T / F.WIND[1] * 17.1 + 1)), len = F.GROUND - F.TOP
  const at = (u) => { const y = F.GROUND - len * u; return [50 + 3.2 * Math.sin(u * 3.4) * (1 - .3 * u) + wind * u * u, y] }, dir = (u) => { const a = at(Math.max(0, u - .04)), b = at(u + .04), d = Math.hypot(b[0] - a[0], b[1] - a[1]); return [(b[0] - a[0]) / d, (b[1] - a[1]) / d] }
  // the line it begins as
  const seed = part(F.SEED), g = 9 * seed * (1 - .25 * part([.7, 1])); if (seed > .01) put([[50 - g, F.GROUND + .4], [50 - g * .3, F.GROUND], [50 + g * .4, F.GROUND + .2], [50 + g, F.GROUND]])
  if (stem > .01) put(Array.from({ length: 13 }, (_, i) => at(stem * i / 12)))
  const leaf = (u0, side, s, ph) => { if (s < .02 || stem < u0) return; const [x, y] = at(u0), a = -Math.PI / 2 + side * (.35 + .72 * s + .05 * Math.sin(T * 1.5 + ph)), L = 25 * s, B = 7.6 * s, c = Math.cos(a), q = Math.sin(a), pts = []; for (let i = 0; i <= 16; i++) { const v = i / 16, up = v <= .5, m = up ? v * 2 : 2 - v * 2, wide = B * Math.sin(Math.PI * m ** .82) * (up ? 1 : -1) * .95, X = L * m, bend = side * -5 * s * m * m; pts.push([x + c * X - q * wide, y + q * X + c * wide - bend * .2]) } put(pts, W0, true) }
  leaf(F.LEAVES[0], -1, part(F.LEAF1), 0); leaf(F.LEAVES[1], 1, part(F.LEAF2), 2)
  // the bud, and out of it the petals: first all of them point up, then they go round
  const bud = part(F.BUD), open = part(F.BLOOM), [hx, hy] = at(Math.max(stem, .01)), [dx, dy] = dir(Math.max(stem, .05)), tilt = Math.atan2(dy, dx); if (bud > .02) { const s = bud, cx = hx + dx * 5 * s, cy = hy + dy * 5 * s
    if (open < .02) { const pts = []; for (let i = 0; i < 18; i++) { const a = i / 18 * 6.2832, r = 8.6 * s * (1 + .5 * Math.max(0, Math.cos(a)) ** 3); pts.push([cx + Math.cos(a + tilt) * r * 1.12, cy + Math.sin(a + tilt) * r * .8]) } put(pts, W0, true, true) }
    else { const N = F.PETALS; for (const j of [...Array(N).keys()].sort((a, b) => Math.abs(b + .5 - N / 2) - Math.abs(a + .5 - N / 2))) { const o = (j + .5) / N - .5, /* those in the middle lie in front of the outer ones */ a = tilt + o * 6.2832 * open, L = (10 + (F.PETAL - 10) * open) * (1 + .03 * Math.sin(T * 1.9 + j * 1.3)), B = 3.4 + 4.2 * open, r0 = F.HEART * open * .92, pts = []; for (let i = 0; i <= 14; i++) { const v = i / 14, m = v <= .5 ? v * 2 : 2 - v * 2, wide = B * Math.sin(Math.PI * m ** 1.25 * .94) * (v <= .5 ? 1 : -1), X = r0 + L * m; pts.push([hx + dx * 5 + Math.cos(a) * X - Math.sin(a) * wide, hy + dy * 5 + Math.sin(a) * X + Math.cos(a) * wide]) } put(pts, W0, false, true) }
      const h = F.HEART * open; if (h > 1) put(Array.from({ length: 14 }, (_, i) => [hx + dx * 5 + Math.cos(i / 14 * 6.2832) * h, hy + dy * 5 + Math.sin(i / 14 * 6.2832) * h]), W0, true, true) } }
  return lines }

/* ================================================================== THE DRAWING. An svg; soft corners between the points */
const soft11 = ({ pts, closed }) => { const P = closed ? [...pts, pts[0], pts[1]] : pts, m = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], f = (v) => v.map((x) => x.toFixed(2)).join(' '); let d = closed ? 'M' + f(m(P[0], P[1])) : `M${f(P[0])}L${f(m(P[0], P[1]))}`; for (let i = 1; i < P.length - 1; i++) d += `Q${f(P[i])} ${f(m(P[i], P[i + 1]))}`; return closed ? d + 'Z' : d + `L${f(P.at(-1))}` }
const fl11 = (size, c = '') => `<svg class="fl11x ${c}" width="${size}" height="${size}" viewBox="0 0 100 100" aria-hidden="true"></svg>`
const bloom11 = (svg, p, t, calm) => { const l = flower11(p, t, { calm, size: +svg.getAttribute('width') }); while (svg.childElementCount < l.length) svg.append(document.createElementNS('http://www.w3.org/2000/svg', 'path')); [...svg.children].forEach((e, i) => { const x = l[i]; e.setAttribute('d', x ? soft11(x) : ''); if (x) { e.setAttribute('stroke-width', x.w.toFixed(2)); e.setAttribute('class', x.solid ? 'so' : '') } }) }
/** share(): the share of the build now. It goes there softly, never back */
const grows11 = (svg, share) => { let p = share(); loop7(svg, (t, dt) => { const to = share(); p += (to - p) * (1 - Math.exp(-dt * 2.6)); bloom11(svg, p, t, still) }) }
