// The four icon sets (companion/mac/taste/os-store/sets) as the phone lays them down.
//   node tools/build_sets.mjs            apps/lib/violet/marks/set-NAME.bin, read by apps/lib/violet/src/faceplate/sets.rs
//   node tools/build_sets.mjs sheet DIR [NAME …]  each set as one HTML page of SVG, for a first look (the real pictures: sets.rs)
//   node tools/build_sets.mjs letter     set-letter.bin: the letters of the marker (sets/letter.mjs), which stand for an application without a sign of its own. No set one can wear, but packed as one
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import zlib from 'node:zlib'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..'), SETS = resolve(ROOT, 'companion/mac/taste/os-store/sets')
const kit = await import(resolve(SETS, 'kit.mjs'))
const [mode, dir, ...only] = process.argv.slice(2), names = mode === 'letter' ? [mode] : only.length ? only : ['loop', 'crayon', 'pebble', 'thread']
/** A path as a hand draws it: every point a little beside its place */
const shake = (set, d) => { const q = set.shakes; if (!q) return d; return kit.points(d, 0.08).map(({ p, closed }) => { const all = [p[0]]; for (let i = 1; i < p.length; i++) { const [a, b] = [p[i - 1], p[i]], n = Math.max(1, Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 3)); for (let k = 1; k <= n; k++) all.push([a[0] + ((b[0] - a[0]) * k) / n, a[1] + ((b[1] - a[1]) * k) / n]) } return 'M' + all.map((v) => kit.shaken(v, q.by, q.far, 7)).map((v) => `${v[0].toFixed(2)} ${v[1].toFixed(2)}`).join('L') + (closed ? 'Z' : '') }).join('') }
/** A sign as large as its set wants it, in the middle of its field */
const fitted = (set, name, sign) => { const f = set.fits; if (!f) return sign
  const all = sign.flatMap((p) => kit.points(typeof p === 'string' ? p : p.d).flatMap((r) => r.p)), xs = all.map((q) => q[0]), ys = all.map((q) => q[1]), [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
  const want = Number(Object.keys(f).find((k) => k !== 'other' && f[k].includes(name)) ?? f.other), s = (want - set.width) / Math.max(x1 - x0, y1 - y0), go = (d) => kit.move(d, 50 - (x0 + x1) / 2, 50 - (y0 + y1) / 2, s, 0, (x0 + x1) / 2, (y0 + y1) / 2)
  return sign.map((p) => (typeof p === 'string' ? go(p) : { ...p, d: go(p.d) })) }
const parts = (set, sign) => sign.filter(Boolean).map((p) => (typeof p === 'string' ? { k: 's', d: p } : p)).map((p) => ({ ...p, w: p.w ?? set.width }))

if (mode === 'sheet') {
  mkdirSync(dir, { recursive: true })
  for (const name of names) {
    const set = await import(resolve(SETS, name + '.mjs'))
    const svg = (sign, size, i) => { const all = parts(set, sign).map((p) => ({ ...p, d: shake(set, p.d) })), id = `m${i}-${size}`; let k = 0, out = '', defs = ''
      // (what is cut takes away from what was laid before it)
      for (const p of all) { const el = p.k === 'f' ? `<path d="${p.d}" ` : `<path d="${p.d}" fill="none" stroke-width="${p.w}" `; if (!p.cut) out += el + (p.k === 'f' ? 'fill="currentColor"/>' : 'stroke="currentColor"/>'); else { const m = id + '-' + k++; defs += `<mask id="${m}" maskUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="140"><rect x="-20" y="-20" width="140" height="140" fill="#fff"/>${el}${p.k === 'f' ? 'fill="#000"/>' : 'stroke="#000"/>'}</mask>`; out = `<g mask="url(#${m})">${out}</g>` } }
      return `<svg viewBox="0 0 100 100" width="${size}" height="${size}" stroke-linecap="round" stroke-linejoin="round" style="overflow:visible"><defs>${defs}</defs>${set.wax ? `<g filter="url(#wax)">${out}</g>` : out}</svg>` }
    const cell = ([n, s], i) => `<div class="c"><div class="t">${svg(s, 60, i)}</div><div class="s">${svg(s, 34, i)}${svg(s, 20, i)}</div><span>${n}</span></div>`
    const all = Object.entries(set.signs).map(([n, s]) => [n, fitted(set, n, s)])
    writeFileSync(resolve(dir, name + '.html'), `<!doctype html><meta charset=utf-8><style>body{margin:0;font:9px Inter,system-ui;background:#fff;color:#111}.g{display:grid;grid-template-columns:repeat(12,112px);gap:6px;padding:12px}.c{background:#f0f0f0;border-radius:18px;height:128px;display:flex;flex-direction:column;align-items:center;justify-content:space-between;padding:8px 0;box-sizing:border-box}.s{display:flex;gap:12px;align-items:center}span{opacity:.5}</style><svg width=0 height=0 style="position:absolute"><filter id="wax" filterUnits="userSpaceOnUse" x="-10" y="-10" width="120" height="120"><feTurbulence type="fractalNoise" baseFrequency=".13" numOctaves="2" seed="3" result="e"/><feDisplacementMap in="SourceGraphic" in2="e" scale="5" xChannelSelector="R" yChannelSelector="G" result="d"/><feTurbulence type="fractalNoise" baseFrequency=".42" numOctaves="2" seed="8"/><feColorMatrix values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 5.200 0 0 0 -1.450"/><feComposite in="d" operator="in"/></filter></svg><div class=g>${all.map(cell).join('')}</div>`)
    console.log(name, all.length, 'signs')
  }
} else {
  // MKS1: how the set is drawn, then all of its signs packed. Everything in sixteenths of a unit of the field of 100; a number that
  // follows another is what it is more or less than that, small ones in one byte.
  const u16 = (v) => { const b = Buffer.alloc(2); b.writeUInt16LE(Math.round(v)); return b }, u32 = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v); return b }
  const num = (v) => { let z = v < 0 ? -2 * v - 1 : 2 * v; const b = []; while (z > 127) { b.push((z & 127) | 128); z >>= 7 } b.push(z); return b }
  const path = (d) => { const b = []; let x = 0, y = 0; const pt = ([u, v]) => { const X = Math.round(u * 16), Y = Math.round(v * 16); b.push(...num(X - x), ...num(Y - y)); x = X; y = Y }
    for (const q of kit.segs(d)) { b.push({ M: 1, L: 2, C: 3, Z: 4 }[q[0]]); q.slice(1).forEach(pt) } b.push(0); return Buffer.from(b) }
  let all = 0
  const every = {}
  for (const name of names) {
    const set = await import(resolve(SETS, name + '.mjs')), signs = Object.entries(set.signs)
    every[name] = signs.map((q) => q[0]).sort().join(' ')
    const one = ([n, s]) => { const body = parts(set, fitted(set, n, s)).map((q) => Buffer.concat([Buffer.from([(q.k === 'f' ? 1 : 0) | (q.cut ? 2 : 0)]), u16((q.k === 'f' ? 0 : q.w) * 16), path(q.d)])); const b = Buffer.concat([Buffer.from([body.length]), ...body]); return Buffer.concat([Buffer.from([n.length]), Buffer.from(n), u16(b.length), b]) }
    const raw = Buffer.concat(signs.map(one)), packed = zlib.deflateRawSync(raw, { level: 9, memLevel: 9 }), q = set.shakes ?? { by: 0, far: 20, moves: 0 }
    const file = Buffer.concat([Buffer.from('MKS1'), Buffer.from([(set.wax ? 1 : 0) | (set.torn ? 2 : 0), Math.round((set.grade ?? 0) * 100)]), u16(q.by * 32), u16(q.far * 32), u16(q.moves * 32), u16(signs.length), u32(raw.length), u32(packed.length), packed])
    writeFileSync(resolve(ROOT, 'apps/lib/violet/marks', `set-${name}.bin`), file)
    all += file.length
    console.log(`set-${name}.bin: ${signs.length} signs, ${file.length} bytes`)
  }
  if (new Set(Object.values(every)).size > 1) { const want = every[names[0]].split(' '); for (const [n, l] of Object.entries(every)) console.error(n, 'has not', want.filter((q) => !l.split(' ').includes(q)), 'and has', l.split(' ').filter((q) => !want.includes(q))); process.exit(1) }
  console.log(`${all} bytes in all`)
}
