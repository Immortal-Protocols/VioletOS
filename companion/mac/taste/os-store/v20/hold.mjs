// What the liquid of version 19 says at some places, for the test that holds the phone's against it (apps/lib/violet/src/faceplate/branch.txt):
//   node companion/mac/taste/os-store/v20/hold.mjs > apps/lib/violet/src/faceplate/branch.txt
import { readFileSync } from 'node:fs'
const js = readFileSync(new URL('../v19/liquid19.js', import.meta.url), 'utf8').replace("'use strict'", '')
const run = new Function('clamp', 'mix', js + '\nreturn { disc19, branch19, way19, smin19, smooth19 }')
const L = run((x, a, b) => Math.min(b, Math.max(a, x)), (a, b, t) => a + (b - a) * t)
const fan = (cut) => { const body = L.disc19(180, 748, 34), R = [[[162.2, 734.9], [-0.98, -0.19], [60, 660]], [[172.7, 727.2], [-0.48, -0.88], [137, 602]], [[187.3, 727.2], [0.48, -0.88], [223, 602]], [[197.8, 734.9], [0.98, -0.19], [300, 660]]].map(([a, d, b], i) => L.branch19({ way: L.way19(a, d, b, [0.05, -1]), head: [64, 64], cut: i === 2 ? cut : 0, size: i === 3 ? 0.8 : 1 }))
  return (x, y) => { const b = body.f(x, y), near = L.smooth19(4, 70, b); let d = b; for (const e of R) { const k = e.k * (1 - near) + e.far * near, v = e.f(x, y); d = k > .01 ? L.smin19(d, v, k) : Math.min(d, v); if (e.root) d = L.smin19(d, e.root(x, y), e.rk * (1 - near) + 1) } return d } }
console.log('# cut, x, y, how far from the outline; made by companion/mac/taste/os-store/v20/hold.mjs')
let s = 7; const rnd = () => (s = (s * 16807) % 2147483647) / 2147483647
for (const cut of [0, 0.3, 0.7, 1]) { const f = fan(cut); let n = 0; while (n < 60) { const x = 20 + 320 * rnd(), y = 540 + 250 * rnd(), d = f(x, y); if (Math.abs(d) > 24 && rnd() > .1) continue; n++; console.log([cut, x.toFixed(2), y.toFixed(2), f(+x.toFixed(2), +y.toFixed(2)).toFixed(3)].join(' ')) } }
