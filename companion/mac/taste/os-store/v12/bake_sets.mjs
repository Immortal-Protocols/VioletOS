// Version 12: the icon sets, as they are drawn for the phone (../sets/NAME.mjs, one file for each), copied into this version so that it stays as it is.
//   node companion/mac/taste/os-store/v12/bake_sets.mjs        writes sets.js beside this file
// How a sign is brought to its size and gets the hand's small wrongness: `shake` and `fitted` as in tools/build_sets.mjs, which makes the phone's files.
import { existsSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
const HERE = dirname(fileURLToPath(import.meta.url)), SETS = resolve(HERE, '../sets'), kit = await import(resolve(SETS, 'kit.mjs')), out = {}, from = []
const shake = (set, d) => { const q = set.shakes; if (!q) return d; return kit.points(d, 0.08).map(({ p, closed }) => { const all = [p[0]]; for (let i = 1; i < p.length; i++) { const [a, b] = [p[i - 1], p[i]], n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 3)); for (let k = 1; k <= n; k++) all.push([a[0] + ((b[0] - a[0]) * k) / n, a[1] + ((b[1] - a[1]) * k) / n]) } return 'M' + all.map((v) => kit.shaken(v, q.by, q.far, 7)).map((v) => `${v[0].toFixed(1)} ${v[1].toFixed(1)}`).join('L') + (closed ? 'Z' : '') }).join('') }
const fitted = (set, name, sign) => { const f = set.fits; if (!f) return sign
  const all = sign.flatMap((p) => kit.points(typeof p === 'string' ? p : p.d).flatMap((r) => r.p)), xs = all.map((q) => q[0]), ys = all.map((q) => q[1]), [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const want = Number(Object.keys(f).find((k) => k !== 'other' && f[k].includes(name)) ?? f.other), s = (want - set.width) / Math.max(x1 - x0, y1 - y0), go = (d) => kit.move(d, 50 - (x0 + x1) / 2, 50 - (y0 + y1) / 2, s, 0, (x0 + x1) / 2, (y0 + y1) / 2)
  return sign.map((p) => (typeof p === 'string' ? go(p) : { ...p, d: go(p.d) })) }
for (const name of ['loop', 'crayon', 'pebble', 'thread']) {
  const file = resolve(SETS, name + '.mjs'); if (!existsSync(file)) continue
  const set = await import(file), signs = {}; if (Object.keys(set.signs).length < 60) { console.log(name + ': not finished yet, left out'); continue }
  for (const [n, parts] of Object.entries(set.signs)) signs[n] = fitted(set, n, parts.filter(Boolean)).map((p) => (typeof p === 'string' ? ['s', shake(set, p)] : [p.k, shake(set, p.d), p.w ?? 0, p.cut ? 1 : 0])).map((p) => { while (p.length > 2 && !p.at(-1)) p.pop(); return p })
  out[name] = { width: set.width, ...(set.wax ? { wax: 1 } : {}), ...(set.grade ? { grade: set.grade } : {}), signs }; from.push(`${name}: ${Object.keys(signs).length} signs`)
}
writeFileSync(resolve(HERE, 'sets.js'), `// Written by bake_sets.mjs from ../sets. ${from.join(', ')}.\n// A sign is a list of parts on a field of 100, laid down one after the other: [kind (s a line, f a shape), path, width (0: the set's own), 1 if it takes away].\n'use strict'\nconst SETS12 = ${JSON.stringify(out)}\n`)
console.log(from.join('\n'))
