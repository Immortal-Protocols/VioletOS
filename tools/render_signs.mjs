// The OS Store's signs, rendered by Chrome from the design's own code (companion/mac/taste/os-store: marks.js, marks-more.js,
// scribbles.js and the torn edge of v6.html's `paint`) at the sizes the phone draws them, as tools/render_marks.mjs does for
// the design's own pictures and in the same format (MKP2, described there).
//
//   node tools/render_signs.mjs
//
//   apps/lib/violet/marks/signs-76.bin    38 logical: a row of a store, a phone without a picture; its movement only, and the
//       design's own pictures of applications with them
//   apps/lib/violet/marks/signs-120.bin   60 logical: a category's tile, whole films
//   apps/lib/violet/marks/signs-64.bin, signs-96.bin    the store's own sign on Home (32 in a row, 48 on a tile), at rest first,
//       as Home plays every picture (marks.rs `at`)

//   apps/lib/violet/marks/signs-52.bin    26 logical: the star one gives, as its line and filled; the same edge, frame for frame
//   apps/lib/violet/marks/signs-56.bin    28 logical: a sign in a key (the clock that is turned back, in Time Machine's; those of the kinds beside it); whole films
//
//   node tools/render_signs.mjs add NAME
//
//   signs-76.bin with that one sign more, or that one anew, and so in every other of these files that has it; all the others stay the pixels they are (another Chrome draws
//       every one a little otherwise)
//
//   node tools/render_signs.mjs home NAME
//
//   one of the design's own pictures of an application anew, from marks.js or marks-more.js, where it is changed there: all of its frames in pixels-64.bin and pixels-96.bin
//       (Home, and a row of 32), and its lines in marks.bin, for every other size. All the others stay the bytes they are
//
//   node tools/render_signs.mjs settings
//
//   apps/open/settings/signs-68.bin       34 logical: a row of Settings, and nothing else of the above; with the drawings of versions
//       10, 11 and 22 of the canvas (apps/open/settings/src/signs.rs reads it)
//   apps/open/settings/finger-336.bin     168 logical: the finger that is filled while a fingerprint is added
//
// apps/lib/violet/src/faceplate/marks.rs reads each beside the design's own file of that size.
// (28 December 2026) What this makes has the browser's torn edge, which the phone's signs have no more: run tools/smooth_signs.mjs after it.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import zlib from 'node:zlib'
import { hash, noise } from '../companion/mac/taste/os-store/sets/kit.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..'), TASTE = resolve(ROOT, 'companion/mac/taste/os-store')
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', DPR = 2
const TILES = ['look', 'motion', 'gesture', 'smile', 'dots', 'volume', 'system', 'time', 'arcade', 'calculator', 'music', 'myviolet'], KEYS = ['time', 'four', 'kinds', 'look', 'motion', 'gesture', 'smile', 'dots', 'system']
// (the design's plant stands still here: under its own name the phone knows the one that grows)
const CALLED = { plant: 'sprout' }, ADD = process.argv[2] === 'add' ? process.argv[3] : '', HOME = process.argv[2] === 'home' ? process.argv[3] : ''
const SETTINGS = process.argv[2] === 'settings', ROWS = ['wifi', 'bluetooth', 'bars', 'relay', 'vpn', 'sun', 'home', 'volume', 'model', 'lock', 'finger', 'key', 'shield', 'cable', 'four', 'battery', 'drive', 'update', 'clock', 'info', 'hotspot', 'plane', 'place', 'mic', 'camera', 'globe', 'keyboard', 'mouse', 'headphones', 'loudspeaker']
const JOBS = SETTINGS ? [{ size: 34, out: '../../../open/settings/signs-68.bin', names: ROWS, boil: true }, { size: 168, out: '../../../open/settings/finger-336.bin', names: ['finger'], boil: true }] : ADD ? [{ size: 38, out: 'signs-76.bin', names: [ADD], boil: true }, ...(TILES.includes(ADD) ? [{ size: 60, out: 'signs-120.bin', names: [ADD] }] : []), ...(KEYS.includes(ADD) ? [{ size: 28, out: 'signs-56.bin', names: [ADD] }] : [])] : HOME ? [{ size: 32, out: 'pixels-64.bin', names: [HOME], own: true }, { size: 48, out: 'pixels-96.bin', names: [HOME], own: true }] : [
  { size: 38, out: 'signs-76.bin', names: null, boil: true },
  { size: 60, out: 'signs-120.bin', names: TILES },
  { size: 32, out: 'signs-64.bin', names: ['system'], as: { system: 'osstore' } },
  { size: 48, out: 'signs-96.bin', names: ['system'], as: { system: 'osstore' } },

  { size: 26, out: 'signs-52.bin', names: ['star', 'starred'], boil: true },
  { size: 28, out: 'signs-56.bin', names: KEYS },
]
const page = readFileSync(resolve(TASTE, 'v6.html'), 'utf8')
const take = (from, to) => { const i = page.indexOf(from); if (i < 0) throw new Error('v6.html has no ' + from); return page.slice(i, page.indexOf(to, i)) }
const source = ['marks.js', 'marks-more.js', 'scribbles.js', ...(SETTINGS ? ['v10/marks.js', 'v11/signs.js', 'v22/settings/signs.js'] : [])].map((f) => readFileSync(resolve(TASTE, f), 'utf8')).join('\n') + '\n'
  + take('const paint = ', '\n') + `
  // A sign holds still but for a little: it draws itself as it stands in the end, and then every point of it goes a little way from its
  // place and back, never as far as half a point on the glass, the loud one less (the owner, 25 December: "some wiggle too fast and
  // too strong, like the sound on the sound settings"). What stands close together goes together, so no gap opens or closes. Three
  // frames of that; how fast they follow is shop/parts.rs \`boils\`.
  const hash = ${hash}, noise = ${noise}
  const FAR = { volume: .25 }, far = (name) => FAR[name] ?? .45
  const read = (d) => d.split('M').slice(1).map((r) => r.replace(/L/g, ' ').trim().split(/\\s+/).map(Number).reduce((a, v, i) => (i % 2 ? a.at(-1).push(v) : a.push([v]), a), []))
  const write = (runs) => runs.filter((r) => r.length).map((r) => 'M' + r.map((q) => q.map((v) => v.toFixed(2)).join(' ')).join('L')).join('')
  const still = (name) => film(name).loop.at(name === 'plant' ? -1 : 0) // (the plant's film is how it grows)
  const moved = (name, size, k) => { const most = (.7 * far(name) * 100) / size; return still(name).map(([w, d]) => [w, write(read(d).map((r) => r.map(([a, b]) => [a + most * noise(a / 24 + 40, b / 24 + 40, 20 + 2 * k), b + most * noise(a / 24 + 40, b / 24 + 40, 21 + 2 * k)])))]) }
  const drawn = (name, share) => still(name).map(([w, d]) => { const runs = read(d); let left = Math.ceil(runs.reduce((a, r) => a + r.length, 0) * share); return [w, write(runs.map((r) => { const part = r.slice(0, Math.max(0, left)); left -= r.length; return part }))] })
  const frames = (name, size, boil, home, own) => { if (own) return { from: MARKS[name].draw.length, all: [...MARKS[name].draw, ...MARKS[name].loop] }; if (name === 'starred') return frames('star', size, boil, home); const loop = [still(name), moved(name, size, 1), moved(name, size, 2)], draw = [.12, .28, .44, .6, .76, .9, 1].map((q) => drawn(name, q)); return boil ? { from: 1, all: loop } : home ? { from: 1 + draw.length, all: [loop[0], ...draw, ...loop] } : { from: draw.length, all: [...draw, ...loop] } }
  Object.assign(window, { paint, frames, names: [...Object.keys(SCRIBBLES), ...Object.keys(MARKS)] }); 1`

const profile = mkdtempSync(resolve(tmpdir(), 'render-signs-'))
const chrome = spawn(CHROME, ['--headless=new', '--remote-debugging-port=0', '--hide-scrollbars', '--no-first-run', '--force-color-profile=srgb', `--user-data-dir=${profile}`, 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
const url = await new Promise((r) => { let b = ''; chrome.stderr.on('data', (x) => { b += x; const m = b.match(/ws:\/\/\S+/); if (m) r(m[0]) }) })
const ws = new WebSocket(url); await new Promise((r) => (ws.onopen = r))
let id = 0, session; const waiting = new Map()
ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id) } }
const send = (method, params = {}) => new Promise((r) => { const i = ++id; waiting.set(i, r); ws.send(JSON.stringify({ id: i, method, params, sessionId: session })) })
const run = async (expression) => { const r = (await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result; if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value }
const { targetId } = (await send('Target.createTarget', { url: 'about:blank' })).result
session = (await send('Target.attachToTarget', { targetId, flatten: true })).result.sessionId
await send('Runtime.enable')
await run(`document.body.style.cssText = 'margin:0;background:#fff'; document.body.innerHTML = '<div id="stage"></div>'; ${source}`)

function grey(buf) { // an 8-bit PNG, as Chrome writes it, to one value a pixel
  let i = 8, w = 0, h = 0, type = 0; const idat = []
  while (i < buf.length) { const len = buf.readUInt32BE(i), t = buf.toString('ascii', i + 4, i + 8), d = buf.subarray(i + 8, i + 8 + len); if (t === 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); type = d[9] } else if (t === 'IDAT') idat.push(d); i += 12 + len }
  const ch = { 2: 3, 6: 4 }[type], raw = zlib.inflateSync(Buffer.concat(idat)), stride = w * ch, px = Buffer.alloc(stride * h)
  for (let y = 0; y < h; y++) { const f = raw[y * (stride + 1)]; for (let x = 0; x < stride; x++) { const l = x >= ch ? px[y * stride + x - ch] : 0, u = y ? px[(y - 1) * stride + x] : 0, ul = y && x >= ch ? px[(y - 1) * stride + x - ch] : 0; let v = raw[y * (stride + 1) + 1 + x]; if (f === 1) v += l; else if (f === 2) v += u; else if (f === 3) v += (l + u) >> 1; else if (f === 4) { const p = l + u - ul, a = Math.abs(p - l), b = Math.abs(p - u), c = Math.abs(p - ul); v += a <= b && a <= c ? l : b <= c ? u : ul } px[y * stride + x] = v & 255 } }
  return { w, h, at: (x, y) => px[y * stride + x * ch] }
}
const u16 = (v) => { const b = Buffer.alloc(2); b.writeUInt16LE(v & 65535); return b }, u32 = (v) => { const b = Buffer.alloc(4); b.writeUInt32LE(v); return b }

/** The films of a file but for the one called `name`, each as its bytes */
function others(buf, name) {
  const out = []; let i = 6
  for (let n = buf.readUInt16LE(4); n--;) { const from = i, label = buf.toString('utf8', i + 1, i + 1 + buf[i]); i += 1 + buf[i] + 10; const count = buf.readUInt16LE(i); i += 4 + 2 * count; i += 4 + buf.readUInt32LE(i); if (label !== name) out.push(buf.subarray(from, i)) }
  if (i !== buf.length) throw new Error('that is not a file of signs')
  return out
}

for (const job of JOBS) {
  const S = job.size, M = Math.ceil(S * .3), cell = S + 2 * M, C = cell * DPR, films = []
  for (const name of job.names || await run('names')) {
    const { from, count } = await run(`(() => { const f = frames(${JSON.stringify(name)}, ${job.size}, ${!!job.boil}, ${!!job.as}, ${!!job.own}); const st = document.getElementById('stage'); st.innerHTML = f.all.map((_, i) => '<svg viewBox="0 0 100 100" width="${S}" height="${S}" style="position:absolute;left:' + (${M} + (i % 12) * ${cell}) + 'px;top:' + (${M} + Math.floor(i / 12) * ${cell}) + 'px;overflow:visible;fill:${name === 'starred' ? '#000' : 'none'};stroke:#000;stroke-linecap:round;stroke-linejoin:round"></svg>').join(''); [...st.children].forEach((el, i) => { paint(el, f.all[i]); el.innerHTML = el.innerHTML.split('torn').join('torn' + i) }); return { from: f.from, count: f.all.length } })()`)
    const W = cell * Math.min(12, count), H = cell * Math.ceil(count / 12)
    await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: DPR, mobile: false })
    await run('new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(1))))')
    const img = grey(Buffer.from((await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: W, height: H, scale: 1 } })).result.data, 'base64'))
    let x0 = C, y0 = C, x1 = -1, y1 = -1; const cut = (f, x, y) => 255 - img.at((f % 12) * C + x, Math.floor(f / 12) * C + y)
    for (let f = 0; f < count; f++) for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) if (cut(f, x, y)) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y) }
    if (x1 < 0 || !x0 || !y0 || x1 === C - 1 || y1 === C - 1) throw new Error(`${name} at ${S}: nothing drawn, or it reaches the edge of its room`)
    const w = x1 - x0 + 1, h = y1 - y0 + 1, kept = [], table = []
    for (let f = 0; f < count; f++) { const b = Buffer.alloc(w * h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) b[y * w + x] = cut(f, x0 + x, y0 + y); let k = kept.findIndex((o) => o.equals(b)); if (k < 0) k = kept.push(b) - 1; table.push(k) }
    const stream = zlib.deflateRawSync(Buffer.concat(kept), { level: 9, memLevel: 9 }), label = Buffer.from(job.as?.[name] || job.size === 38 && CALLED[name] || name)
    films.push(Buffer.concat([Buffer.from([label.length]), label, u16(S * DPR), u16(x0 - M * DPR), u16(y0 - M * DPR), u16(w), u16(h), u16(count), u16(kept.length), ...table.map(u16), u32(stream.length), stream]))
    void from
  }
  const file = resolve(ROOT, 'apps/lib/violet/marks', job.out)
  if ((ADD || HOME) && existsSync(file)) films.unshift(...others(readFileSync(file), job.size === 38 && CALLED[ADD || HOME] || ADD || HOME))
  const all = Buffer.concat([Buffer.from('MKP2'), u16(films.length), ...films])
  writeFileSync(file, all)
  console.log(`${job.out}: ${films.length} films, ${all.length} bytes`)
}
if (HOME) {
  // (MRK2, as tools/import_faceplate.py `marks` writes it: each point a step from the last, in halves of a unit)
  const file = resolve(ROOT, 'apps/lib/violet/marks/marks.bin'), buf = readFileSync(file), out = [buf.subarray(0, 6)]
  const film = JSON.parse(await run(`JSON.stringify([...MARKS[${JSON.stringify(HOME)}].draw, ...MARKS[${JSON.stringify(HOME)}].loop])`)), q = (v) => Math.max(0, Math.min(255, Math.round((v + 14) * 2)))
  const line = (w, run_) => { const b = [Math.round(w * 10), run_.length & 255, run_.length >> 8]; let last; for (const p of run_.map((v) => v.map(q))) { if (!last) b.push(...p); else { const d = [p[0] - last[0], p[1] - last[1]]; if (d.every((v) => v > -128 && v < 128)) b.push(...d.map((v) => v & 255)); else b.push(0x80, 0, ...p) } last = p } return Buffer.from(b) }
  const lines = (d) => d.split('M').slice(1).map((r) => r.split('L').map((v) => v.trim().split(/\s+/).map(Number)))
  let i = 6, found = 0
  for (let n = buf.readUInt16LE(4); n--;) {
    const from = i, name = buf.toString('utf8', i + 1, i + 1 + buf[i]); i += 1 + buf[i] + 4; const count = buf.readUInt16LE(i), head = buf.subarray(from, i); i += 2
    for (let f = 0; f < count; f++) { const strokes = buf.readUInt16LE(i), dots = buf.readUInt16LE(i + 2); i += 4; for (let s = 0; s < strokes; s++) { const pts = buf.readUInt16LE(i + 1); i += 3 + (pts ? 2 : 0); for (let k = 1; k < pts; k++) i += buf[i] === 0x80 ? 4 : 2 } i += 4 * dots }
    if (name !== HOME) { out.push(buf.subarray(from, i)); continue }
    if (count !== film.length) throw new Error(`${name} has ${count} frames on the phone, and ${film.length} here`)
    found++
    out.push(head, u16(film.length), ...film.flatMap((parts) => { const all = parts.flatMap(([w, d]) => lines(d).map((r) => line(w, r))); return [u16(all.length), u16(0), ...all] }))
  }
  if (i !== buf.length || !found) throw new Error('marks.bin: ' + (found ? 'that is not its end' : 'there is no ' + HOME))
  writeFileSync(file, Buffer.concat(out))
  console.log(`marks.bin: ${HOME} anew, ${Buffer.concat(out).length} bytes`)
}
ws.close(); chrome.kill(); setTimeout(() => { rmSync(profile, { recursive: true, force: true }); process.exit(0) }, 400)
