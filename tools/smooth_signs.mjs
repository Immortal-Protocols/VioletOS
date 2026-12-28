// The marker's signs with a sure line. (28 December 2026, the owner: "these rough marker sketch icons: I like hand-drawn icons, scribbly, but these just have too much rough edges that make them feel cheap".) The same drawings, every
// frame of them, drawn again from the lines they are made of: what the hand did stays (where a line goes, how it wobbles, where it runs past itself), and what a filter did to it is gone (a browser's turbulence tore its edge, and a
// second thin line beside the first left notches). A line is one stroke of a round pen, its ends round, its width going a twentieth up and down over a hand's width.
//
//   node tools/smooth_signs.mjs [--again] [--out DIR]
//
// It takes the names, their order, their sizes and how many frames each has from the files as they are, and writes them anew, in the same format (MKP2, tools/render_marks.mjs):
//   apps/lib/violet/marks/pixels-{64,96}.bin              the applications' signs: lines from marks.bin, which is written anew as well, for every other size
//   system/compositor/prompt-pictures.mkp                 the three of them a question of the system shows (then tools/build_faceplate_prompt.py)
//   apps/lib/violet/marks/pixels-{112,224}.bin            Music's genres: lines from companion/mac/taste/os-store/genres.json (the design's own, os/genre-sketch.js)
//   apps/lib/violet/marks/signs-{52,56,64,76,96,120}.bin  the stores' signs: marks.js, marks-more.js and scribbles.js of the canvas, as tools/render_signs.mjs takes them
//   apps/open/settings/signs-68.bin, finger-336.bin       Settings'; apps/open/myviolet/signs-56.bin (three frames of four signs, zlib)
// No browser is needed. --again: the second, thin line stays, smooth as well (934 of the canvas). --out: somewhere else, for a look.
// A sign that is new comes through tools/render_signs.mjs as before; then this, once.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'
import zlib from 'node:zlib'
import { noise } from '../companion/mac/taste/os-store/sets/kit.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..'), TASTE = resolve(ROOT, 'companion/mac/taste/os-store'), MARKS = 'apps/lib/violet/marks/'
const AGAIN = process.argv.includes('--again'), OUT = process.argv.includes('--out') ? resolve(process.argv[process.argv.indexOf('--out') + 1]) : ROOT
const LEVELS = 5 // an edge in so many steps: one does not see that at 320 dots an inch, and the files stay as small as they were (all 256 take three times the room)
const SOFT = 3.2, CORNER = 0.8, WIDTH = 0.05 // how far along it a line is evened (of the field of 100), what is a corner (rad), how much its width goes up and down

// ---------------------------------------------------------------- lines
/** An SVG path as runs of points, close to each other */
function runs(d) {
  const t = d.match(/[a-zA-Z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/g), out = []; let i = 0, c = '', x = 0, y = 0, sx = 0, sy = 0, run = null, hx = 0, hy = 0
  const n = () => Number(t[i++]), to = (px, py) => { run.push([px, py]); x = px; y = py }
  const cubic = (a, b, e, f, g, h) => { const x0 = x, y0 = y; for (let k = 1; k <= 24; k++) { const u = k / 24, v = 1 - u; run.push([v ** 3 * x0 + 3 * v * v * u * a + 3 * v * u * u * e + u ** 3 * g, v ** 3 * y0 + 3 * v * v * u * b + 3 * v * u * u * f + u ** 3 * h]) } x = g; y = h; hx = e; hy = f }
  while (i < t.length) {
    if (/[a-zA-Z]/.test(t[i])) c = t[i++]
    const r = c === c.toLowerCase(), ox = r ? x : 0, oy = r ? y : 0
    switch (c.toUpperCase()) {
      case 'M': x = ox + n(); y = oy + n(); sx = x; sy = y; run = [[x, y]]; out.push(run); c = r ? 'l' : 'L'; break
      case 'L': to(ox + n(), oy + n()); break
      case 'H': to(ox + n(), y); break
      case 'V': to(x, oy + n()); break
      case 'C': cubic(ox + n(), oy + n(), ox + n(), oy + n(), ox + n(), oy + n()); break
      case 'S': cubic(2 * x - hx, 2 * y - hy, ox + n(), oy + n(), ox + n(), oy + n()); break
      case 'Z': to(sx, sy); run = [[x, y]]; out.push(run); break
      case 'A': { // (SVG 1.1, F.6.5)
        let rx = Math.abs(n()), ry = Math.abs(n()); const turn = n() * Math.PI / 180, large = n(), sweep = n(), ex = ox + n(), ey = oy + n(), co = Math.cos(turn), si = Math.sin(turn), dx = (x - ex) / 2, dy = (y - ey) / 2, a = co * dx + si * dy, b = co * dy - si * dx, big = a * a / rx / rx + b * b / ry / ry
        if (big > 1) { rx *= Math.sqrt(big); ry *= Math.sqrt(big) }
        const q = Math.sqrt(Math.max(0, (rx * rx * ry * ry - rx * rx * b * b - ry * ry * a * a) / (rx * rx * b * b + ry * ry * a * a))) * (large === sweep ? -1 : 1), cx = q * rx * b / ry, cy = -q * ry * a / rx, mx = co * cx - si * cy + (x + ex) / 2, my = si * cx + co * cy + (y + ey) / 2
        const from = Math.atan2((b - cy) / ry, (a - cx) / rx); let by = Math.atan2((-b - cy) / ry, (-a - cx) / rx) - from
        if (sweep && by < 0) by += 2 * Math.PI; if (!sweep && by > 0) by -= 2 * Math.PI
        for (let k = 1; k <= 48; k++) { const u = from + by * k / 48; run.push([mx + co * rx * Math.cos(u) - si * ry * Math.sin(u), my + si * rx * Math.cos(u) + co * ry * Math.sin(u)]) } x = ex; y = ey; break }
      default: throw new Error(`a path with ${c}`)
    }
  }
  return out.filter((p) => p.length > 1 || out.length === 1)
}
/** The same with a point every `step` of its way, at least two */
function even(p, step) {
  const at = [0]; for (let i = 1; i < p.length; i++) at.push(at[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]))
  const long = at.at(-1), n = Math.max(1, Math.round(long / step)), out = []
  for (let k = 0, i = 0; k <= n; k++) { const s = long * k / n; while (i < p.length - 2 && at[i + 1] < s) i++; const d = at[i + 1] - at[i] || 1, u = Math.min(1, Math.max(0, (s - at[i]) / d)); out.push(p.length < 2 ? p[0] : [p[i][0] + (p[i + 1][0] - p[i][0]) * u, p[i][1] + (p[i + 1][1] - p[i][1]) * u]) }
  return out
}
/** What the hand meant: the line evened over a short way, but for its corners, where it turns at once; those and its ends stay where they are */
function sure(p) {
  if (p.length < 2) return [p]
  const q = even(p, 1), n = q.length, R = 4, bend = q.map((_, i) => { const a = q[Math.max(0, i - R)], b = q[Math.min(n - 1, i + R)], c = q[i]; if (i < 2 || i > n - 3) return 0; const t = Math.atan2(b[1] - c[1], b[0] - c[0]) - Math.atan2(c[1] - a[1], c[0] - a[0]); return Math.abs(Math.atan2(Math.sin(t), Math.cos(t))) })
  const cuts = [0]; for (let i = 1; i < n - 1; i++) if (bend[i] > CORNER && bend[i] >= Math.max(...bend.slice(Math.max(0, i - R), i + R + 1)) && i - cuts.at(-1) >= R) cuts.push(i); cuts.push(n - 1)
  return cuts.slice(1).map((to, k) => {
    const s = q.slice(cuts[k], to + 1), m = s.length - 1, soft = Math.min(SOFT, m / 5)
    const at = (i) => i < 0 ? [2 * s[0][0] - s[Math.min(m, -i)][0], 2 * s[0][1] - s[Math.min(m, -i)][1]] : i > m ? [2 * s[m][0] - s[Math.max(0, 2 * m - i)][0], 2 * s[m][1] - s[Math.max(0, 2 * m - i)][1]] : s[i]
    if (soft < 0.4) return s
    return s.map((_, i) => { let x = 0, y = 0, w = 0; for (let j = -Math.ceil(3 * soft); j <= 3 * soft; j++) { const g = Math.exp(-j * j / 2 / soft / soft), [a, b] = at(i + j); x += a * g; y += b * g; w += g } return [x / w, y / w] })
  })
}
/** A drawing as strokes of the pen: [points, width] each, its thin second line only for whoever wants that */
const strokes = (parts) => { const most = Math.max(...parts.map((p) => p[0])); return parts.filter(([w]) => AGAIN || w > most / 2).flatMap(([w, all]) => all.map((p) => [sure(p).flatMap((s, i) => i ? s.slice(1) : s), w])) }

/** What it covers in a box of `side` pixels, `room` round it: 0 to 255 a pixel. `field`: how wide the drawing's own is */
function cover(drawing, side, room, fill, field = 100) {
  const n = side + 2 * room, k = side / field, far = new Float32Array(n * n).fill(1e9)
  drawing.forEach(([p, w], own) => {
    const q = p.map(([x, y], i) => [x * k + room, y * k + room, w / 2 * k * (1 + WIDTH * noise(i / 17 + own * 9.7, 3.3, 5))])
    for (let i = 0; i < Math.max(1, q.length - 1); i++) {
      const [ax, ay, ar] = q[i], [bx, by, br] = q[Math.min(i + 1, q.length - 1)], dx = bx - ax, dy = by - ay, l = dx * dx + dy * dy || 1e-9, r = Math.max(ar, br) + 1.5
      for (let y = Math.max(0, Math.floor(Math.min(ay, by) - r)); y <= Math.min(n - 1, Math.max(ay, by) + r); y++) for (let x = Math.max(0, Math.floor(Math.min(ax, bx) - r)); x <= Math.min(n - 1, Math.max(ax, bx) + r); x++) {
        const u = Math.min(1, Math.max(0, ((x + .5 - ax) * dx + (y + .5 - ay) * dy) / l)), d = Math.hypot(x + .5 - ax - u * dx, y + .5 - ay - u * dy) - ar - (br - ar) * u
        if (d < far[y * n + x]) far[y * n + x] = d
      }
    }
    if (fill) for (let y = 0; y < n; y++) { const cuts = []; q.forEach((a, i) => { const b = q[(i + 1) % q.length]; if ((a[1] <= y + .5) !== (b[1] <= y + .5)) cuts.push(a[0] + (y + .5 - a[1]) / (b[1] - a[1]) * (b[0] - a[0])) }); cuts.sort((a, b) => a - b); for (let c = 0; c + 1 < cuts.length; c += 2) for (let x = Math.ceil(cuts[c] - .5); x < cuts[c + 1] - .5; x++) far[y * n + x] = -9 }
  })
  return Buffer.from(far.map((d) => Math.round(255 / LEVELS * Math.round(LEVELS * Math.min(1, Math.max(0, .5 - d))))))
}

// ---------------------------------------------------------------- files
const u16 = (v) => { const b = Buffer.alloc(2); b.writeUInt16LE(v & 65535); return b }, u32 = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v); return b }
const read = (p) => readFileSync(resolve(ROOT, p)), write = (p, b) => { const f = resolve(OUT, p); mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, b) }
/** [name, side, how many frames] of each film of a file, in its order */
function films(buf) {
  const out = []; let i = 6
  for (let n = buf.readUInt16LE(4); n--;) { const name = buf.toString('utf8', i + 1, i + 1 + buf[i]); i += 1 + buf[i]; const side = buf.readUInt16LE(i), count = buf.readUInt16LE(i + 10); i += 14 + 2 * count; i += 4 + buf.readUInt32LE(i); out.push([name, side, count]) }
  if (i !== buf.length) throw new Error('that is not a file of signs')
  return out
}
function film(name, side, frames) {
  const room = Math.ceil(side * .3), n = side + 2 * room, kept = [], table = []; let x0 = n, y0 = n, x1 = -1, y1 = -1
  for (const f of frames) f.forEach((v, i) => { if (v) { const x = i % n, y = (i - x) / n; x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y) } })
  if (x1 < 0 || !x0 || !y0 || x1 === n - 1 || y1 === n - 1) throw new Error(`${name} at ${side}: nothing drawn, or it reaches the edge of its room`)
  const w = x1 - x0 + 1, h = y1 - y0 + 1
  for (const f of frames) { const b = Buffer.concat(Array.from({ length: h }, (_, y) => f.subarray((y0 + y) * n + x0, (y0 + y) * n + x0 + w))); let k = kept.findIndex((o) => o.equals(b)); if (k < 0) k = kept.push(b) - 1; table.push(k) }
  const stream = zlib.deflateRawSync(Buffer.concat(kept), { level: 9, memLevel: 9 }), label = Buffer.from(name)
  return Buffer.concat([Buffer.from([label.length]), label, u16(side), u16(x0 - room), u16(y0 - room), u16(w), u16(h), u16(frames.length), u16(kept.length), ...table.map(u16), u32(stream.length), stream])
}
/** A file drawn anew: `of` (name, side) has its frames, each a drawing */
function anew(path, of) {
  const was = read(path), all = films(was).map(([name, side, count]) => { const f = of(name, side, count); if (f.length !== count) throw new Error(`${name} of ${path}: ${count} frames, and ${f.length} here`); return film(name, side, f) })
  const buf = Buffer.concat([Buffer.from('MKP2'), u16(all.length), ...all]); write(path, buf); console.log(`${path}: ${all.length} films, ${was.length} bytes and now ${buf.length}`)
}

// ---- the applications' signs: marks.bin (MRK2), its lines evened
const marks = {}, order = []
{
  const d = read(MARKS + 'marks.bin'), from = (v) => v / 2 - 14; let i = 6
  for (let n = d.readUInt16LE(4); n--;) {
    const name = d.toString('utf8', i + 1, i + 1 + d[i]); i += 1 + d[i]; const head = d.subarray(i, i + 4), count = d.readUInt16LE(i + 4), first = d.readUInt16LE(i + 1), frames = []; i += 6
    for (let f = 0; f < count; f++) { const s = d.readUInt16LE(i), dots = d.readUInt16LE(i + 2), by = new Map(); i += 4
      for (let k = 0; k < s; k++) { const w = d[i] / 10, pts = d.readUInt16LE(i + 1), p = []; i += 3; if (pts) { let x = d[i], y = d[i + 1]; i += 2; p.push([from(x), from(y)]); for (let j = 1; j < pts; j++) { if (d[i] === 0x80) { x = d[i + 2]; y = d[i + 3]; i += 4 } else { x = (x + d[i]) & 255; y = (y + d[i + 1]) & 255; i += 2 } p.push([from(x), from(y)]) } if (!by.has(w)) by.set(w, []); by.get(w).push(p) } }
      i += 4 * dots; frames.push([...by]) }
    marks[name] = { head, first, frames }; order.push(name)
  }
  // (evened once, the file has no thin second lines any more: then they are taken as they are, or each run would even them further)
  const raw = order.some((name) => marks[name].frames.some((f) => f.some(([w]) => w < 3)))
  if (!raw && AGAIN) throw new Error('--again wants marks.bin as it was drawn: git show a868b0ae:apps/lib/violet/marks/marks.bin')
  for (const name of order) marks[name].frames = marks[name].frames.map((f) => raw ? strokes(f) : f.flatMap(([w, all]) => all.map((p) => [even(p, 1), w])))
}
const drawn = (drawing, side, fill, field) => cover(drawing, side, Math.ceil(side * .3), fill, field)
const own = (name, side) => { const m = marks[name]; const at = side === 64 ? (f, i) => i > 0 && i < m.first ? m.frames[0] : f : (f) => f; return m.frames.map(at).map((f) => drawn(f, side)) }
anew(MARKS + 'pixels-64.bin', own)
anew(MARKS + 'pixels-96.bin', own)
anew('system/compositor/prompt-pictures.mkp', own)
{ // (the lines themselves, for every other size: a point every three of the field, in halves; at a corner two)
  const q = (v) => Math.max(0, Math.min(255, Math.round((v + 14) * 2))), thin = ([p, w]) => { const out = []; sure(p).forEach((s) => out.push(...even(s, 3).map((c) => c.map(q)))); const b = [Math.round(w * 10), out.length & 255, out.length >> 8, ...out[0]]; for (let i = 1; i < out.length; i++) { const e = [out[i][0] - out[i - 1][0], out[i][1] - out[i - 1][1]]; if (e.every((v) => v > -128 && v < 128)) b.push(...e.map((v) => v & 255)); else b.push(0x80, 0, ...out[i]) } return Buffer.from(b) }
  const was = read(MARKS + 'marks.bin'), buf = Buffer.concat([Buffer.from('MRK2'), u16(order.length), ...order.flatMap((name) => { const m = marks[name], l = Buffer.from(name); return [Buffer.from([l.length]), l, m.head, u16(m.frames.length), ...m.frames.flatMap((f) => [u16(f.length), u16(0), ...f.map(thin)])] })])
  write(MARKS + 'marks.bin', buf); console.log(`${MARKS}marks.bin: ${order.length} films, ${was.length} bytes and now ${buf.length}`)
}

// ---- the stores' and Settings' signs: the canvas's own drawings. Those of scribbles.js it shook at every fourth place (film()), which evened is a dented line: here the whole of a stroke wavers, slowly, as a hand does
const page = { Object, Math, console, Array, String }
page.window = page
vm.createContext(page)
for (const f of ['marks.js', 'marks-more.js', 'scribbles.js', 'v10/marks.js', 'v11/signs.js', 'v22/settings/signs.js']) vm.runInContext(readFileSync(resolve(TASTE, f), 'utf8').replaceAll("'use strict'", ''), page)
vm.runInContext(readFileSync(resolve(TASTE, 'v13/hub.js'), 'utf8').split('\n').find((l) => l.includes('laptop:')), page)
const FAR = { volume: .25 }, CALLED = { sprout: 'plant', osstore: 'system', starred: 'star' } // (as tools/render_signs.mjs has them)
const parts = (all) => all.map(([w, d]) => [w, runs(d)])
const waver = (p, seed, by, far) => p.map(([x, y]) => [x + by * noise(x / far + 7, y / far + 7, seed), y + by * noise(x / far + 7, y / far + 7, seed + 1)])
const still = (name) => page.MARKS[name] ? strokes(parts(page.MARKS[name].loop.at(name === 'plant' ? -1 : 0))) : strokes([[6.6, page.SCRIBBLES[name].flatMap(runs).map((p, k) => waver(even(p, 1), 11 + 2 * k + name.length, 1.5, 30))]])
const moved = (all, name, side, k) => { const most = 1.4 * (FAR[name] ?? .45) * 100 / side; return all.map(([p, w]) => [p.map(([a, b]) => [a + most * noise(a / 24 + 40, b / 24 + 40, 20 + 2 * k), b + most * noise(a / 24 + 40, b / 24 + 40, 21 + 2 * k)]), w]) }
const share = (all, q) => { let left = Math.ceil(all.reduce((a, [p]) => a + p.length, 0) * q); return all.map(([p, w]) => { const s = p.slice(0, Math.max(0, left)); left -= p.length; return [s, w] }).filter(([p]) => p.length) }
const sign = (called, side, count) => {
  const name = CALLED[called] ?? called, all = still(name), loop = [all, moved(all, name, side, 1), moved(all, name, side, 2)], draw = [.12, .28, .44, .6, .76, .9, 1].map((q) => share(all, q))
  return (count === 3 ? loop : count === 10 ? [...draw, ...loop] : [loop[0], ...draw, ...loop]).map((d) => drawn(d, side, called === 'starred'))
}
for (const side of [52, 56, 64, 76, 96, 120]) anew(`${MARKS}signs-${side}.bin`, sign)
anew('apps/open/settings/signs-68.bin', sign)
anew('apps/open/settings/finger-336.bin', sign)
{ // (My Violet's four: one byte a pixel, no room round them)
  const side = 56, room = 17, n = side + 2 * room, cut = (b) => Buffer.concat(Array.from({ length: side }, (_, y) => b.subarray((y + room) * n + room, (y + room) * n + room + side)))
  const was = read('apps/open/myviolet/signs-56.bin'), buf = zlib.deflateSync(Buffer.concat(['battery', 'drive', 'model', 'laptop'].flatMap((name) => sign(name, side, 3).map(cut))), { level: 9 })
  write('apps/open/myviolet/signs-56.bin', buf); console.log(`apps/open/myviolet/signs-56.bin: ${was.length} bytes and now ${buf.length}`)
}

// ---- Music's genres: one drawing each on 64, 3.2 wide; the hand's wobble, another one in each of its frames
const genres = JSON.parse(readFileSync(resolve(TASTE, 'genres.json'), 'utf8'))
const genre = (name, side, count) => { const all = strokes([[3.2, runs(genres[name]).map((p, k) => waver(even(p, .7), 31 + 2 * k, 1, 20))]]); return Array.from({ length: count }, (_, k) => drawn(all.map(([p, w]) => [p.map(([a, b]) => [a + .35 * noise(a / 16, b / 16, 40 + 2 * k), b + .35 * noise(a / 16, b / 16, 41 + 2 * k)]), w]), side, false, 64)) }
anew(MARKS + 'pixels-112.bin', genre)
anew(MARKS + 'pixels-224.bin', genre)
