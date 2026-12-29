// (9 Dec, the owner: the rough marker pictures on the phone "wobble too much and look too perfect, not like they do in
// the browser … don't recreate, use the exact code") Every frame of the rough marker films, rendered by Chrome from the
// design's own code, at the sizes the handset draws its pictures, kept as 8-bit coverage for the handset to lay its ink
// with.
//
//   node tools/render_marks.mjs [--origin http://localhost:4410] [--set rough] [--genres-only]
//
// --genres-only makes Music's drawings alone (pixels-112.bin) and leaves the other files as they are.
//
// What is made (JOBS below):
//   apps/lib/violet/marks/pixels-64.bin    32 logical: Home's rows (ICON_LG), the Store's and Music's rows; their
//                                          drawing (frames 1 … from − 1) is the picture at rest (a row draws
//                                          itself only on Home's first showing after the phone starts)
//   apps/lib/violet/marks/pixels-96.bin    48 logical: Home's tiles, the build's, My Violet's rows, the Arcade's games
//   system/compositor/prompt-pictures.mkp  64 logical: the prompts' picture (.sy-ask, size lg; Compass, Maps, the
//                                          pairing rune), for tools/build_faceplate_prompt.py (Display's atlas)
// The two in apps/lib/violet/marks are in the image at /etc/marks/ and read by apps/lib/violet/src/faceplate/marks.rs
// (`pixels`) when a picture of that size is first drawn; any other size is drawn from the strokes (marks.bin). The boot
// image has little room (the loader must end under the ABL's FDT at 0x44bdf000): 96 logical (a page's top) is not
// made, and the films that never stand in a row (the build's, the tree, the rune) are left out at 32.
//
// The design's dev server (Faceplate's tools/serve.mjs) must be running: the page imports /src/icons/art.js from it, so
// the markup is the one <fp-dots> plays (artFilm(name, set): the same strokes, the same feTurbulence/feDisplacementMap
// tear), in the same element (an <fp-dots> with its own styles, its <svg class="art"> showing the frame), in black
// on white at 2 device pixels a logical one, as the handset's screen is. The coverage of a pixel is 255 less its value.
//
// Format (little endian): b"MKP2", u16 films; per film: u8 name length, name, u16 side (device px of the picture's box),
// i16 x, i16 y (where the bitmap's top left lies from the box's, device px), u16 w, u16 h, u16 frames, u16 kept (the
// frames that differ; a frame the same as an earlier one is kept once), per frame u16 (which kept frame it is), u32
// length, then the kept frames' w x h coverage bytes, row by row, one after another, as one raw DEFLATE stream (a
// frame's boil is much like the last one's: one stream is a third smaller than a stream a frame).
// (28 December 2026) What this makes has the browser's torn edge, which the phone's signs have no more: run tools/smooth_signs.mjs after it.
import { spawn } from 'node:child_process';
import { writeFileSync, mkdtempSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const a = process.argv.slice(2), opt = (n, d) => { const i = a.indexOf(`--${n}`); return i >= 0 ? a[i + 1] : d; };
const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const ORIGIN = opt('origin', 'http://localhost:4410'), SET = opt('set', 'rough'), GENRES_ONLY = a.includes('--genres-only');
const NOT_IN_ROWS = ['build', 'plant', 'tree', 'bluetooth'];
const JOBS = [
  { size: 32, out: 'apps/lib/violet/marks/pixels-64.bin', skip: NOT_IN_ROWS, drawnAtRest: true },
  { size: 48, out: 'apps/lib/violet/marks/pixels-96.bin', skip: ['tree', 'bluetooth'] },
  { size: 64, out: 'system/compositor/prompt-pictures.mkp', only: ['compass', 'maps', 'bluetooth'] },
];
const SIZES = GENRES_ONLY ? [] : [...new Set(JOBS.map((j) => j.size))];
const GENRE_JOBS = [
  { size: 56, out: 'apps/lib/violet/marks/pixels-112.bin', genre: true }, // (.mx-gs: a genre's pill, faceplate 8157a77)
  // (9 Dec, night, the owner: Music's pictures "pixelated, hard-edged") the head of a genre's page and of Favourites'
  // (112), which drew the pill's 56 twice its size
  { size: 112, out: 'apps/lib/violet/marks/pixels-224.bin', genre: true },
];
const DPR = 2, PORT = 9361, CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${PORT}`, '--hide-scrollbars', '--no-first-run', '--force-color-profile=srgb', `--user-data-dir=${mkdtempSync(resolve(tmpdir(), 'render-marks-'))}`, 'about:blank'], { stdio: 'ignore' });
let tabs; for (let i = 0; i < 80; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); if (tabs.some((t) => t.type === 'page')) break; } catch { /* not up yet */ } await sleep(250); }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map();
ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const run = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) throw new Error(r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text); return r.result?.result?.value; };

await send('Page.enable'); await send('Runtime.enable');
// a page of the design's own origin (so its modules load), emptied: white, nothing else on it
await send('Page.navigate', { url: `${ORIGIN}/render-marks-blank` }); await sleep(800);
// (the page itself emptied in place: elements made in a document.open()ed page are never upgraded)
await run(`document.documentElement.innerHTML = '<head></head><body style="margin:0;background:#fff"><div id="stage"></div></body>'; 1`);
const films = await run(`(async () => { const { artFilm, ART_NAMES } = await import('/src/icons/art.js'); const out = {};
  for (const n of ART_NAMES) { const f = artFilm(n, ${JSON.stringify(SET)}); if (f && f.vb[0] === 100 && f.vb[1] === 100) out[n] = [f.frames.length, f.from || 1]; } return out; })()`);
console.log(`${Object.keys(films).length} films in ${SET}: ${Object.entries(films).map(([n, [k]]) => `${n} ${k}`).join(', ')}`);

// ---- PNG (8-bit RGB or RGBA, as Chrome writes it) to grey values
function png(buf) {
  let i = 8, w = 0, h = 0, type = 0; const idat = [];
  while (i < buf.length) { const len = buf.readUInt32BE(i), t = buf.toString('ascii', i + 4, i + 8), d = buf.subarray(i + 8, i + 8 + len);
    if (t === 'IHDR') { w = d.readUInt32BE(0); h = d.readUInt32BE(4); type = d[9]; if (d[8] !== 8) throw new Error('png depth'); }
    else if (t === 'IDAT') idat.push(d); i += 12 + len; }
  const ch = { 2: 3, 6: 4 }[type]; if (!ch) throw new Error(`png colour type ${type}`);
  const raw = zlib.inflateSync(Buffer.concat(idat)), stride = w * ch, px = Buffer.alloc(stride * h);
  for (let y = 0; y < h; y++) { const f = raw[y * (stride + 1)], src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)), row = px.subarray(y * stride, (y + 1) * stride), up = y ? px.subarray((y - 1) * stride, y * stride) : null;
    for (let x = 0; x < stride; x++) { const l = x >= ch ? row[x - ch] : 0, u = up ? up[x] : 0, ul = up && x >= ch ? up[x - ch] : 0;
      let v = src[x]; if (f === 1) v += l; else if (f === 2) v += u; else if (f === 3) v += (l + u) >> 1; else if (f === 4) { const p = l + u - ul, pa = Math.abs(p - l), pb = Math.abs(p - u), pc = Math.abs(p - ul); v += pa <= pb && pa <= pc ? l : pb <= pc ? u : ul; }
      row[x] = v & 255; } }
  const grey = new Uint8Array(w * h); for (let k = 0; k < w * h; k++) grey[k] = px[k * ch]; return { w, h, grey };
}

const entries = [];
for (const S of SIZES) {
  const M = Math.ceil(S * 0.3), cell = S + 2 * M; // room round the box: the strokes and the tear reach past it (overflow visible)
  for (const [name, [count, from]] of Object.entries(films)) {
    const W = cell * count, H = cell;
    await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: DPR, mobile: false });
    // each frame in an <fp-dots> of its own, its svg showing that frame as play() sets it (svg.innerHTML = frames[i]):
    // the element's own styles apply (9 Dec: they scale every <circle> in a picture to 0, so a picture's dots, the dice's
    // pips, the record's middle, never show in the page; drawn bare, they did here)
    await run(`(async () => { const { artFilm } = await import('/src/icons/art.js'); await import('/src/components/dots.js'); const f = artFilm(${JSON.stringify(name)}, ${JSON.stringify(SET)});
      const size = { 32: 'sm', 48: 'md', 64: 'lg', 96: 'xl' }[${S}];
      document.getElementById('stage').innerHTML = f.frames.map((m, i) => '<fp-dots theme="${SET}" name="${name}" size="' + size + '" style="position:absolute;left:' + (${M} + i * ${cell}) + 'px;top:${M}px;color:#000"></fp-dots>').join('');
      await customElements.whenDefined('fp-dots'); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const els = [...document.querySelectorAll('#stage fp-dots')];
      els.forEach((el, i) => { const svg = el.shadowRoot.querySelector('svg.art'); if (!svg || svg.getAttribute('width') !== '${S}') throw new Error('no svg.art at ${S} for ${name}'); el._stop?.(); svg.innerHTML = f.frames[i]; });
      await new Promise((r) => setTimeout(r, 400)); await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); return 1; })()`);
    const shot = await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: W, height: H, scale: 1 } });
    const img = png(Buffer.from(shot.result.data, 'base64'));
    if (img.w !== W * DPR || img.h !== H * DPR) throw new Error(`${name} ${S}: a shot of ${img.w} x ${img.h}`);
    // the frames' coverage, and the one box round what any of them covers
    const C = cell * DPR, frames = []; let x0 = C, y0 = C, x1 = -1, y1 = -1;
    for (let f = 0; f < count; f++) { const cov = new Uint8Array(C * C);
      for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { const v = 255 - img.grey[y * img.w + f * C + x]; cov[y * C + x] = v; if (v) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; } }
      frames.push(cov); }
    if (x1 < 0) { console.log(`  ${name} at ${S}: nothing drawn, left to the strokes`); continue; }
    if (x0 === 0 || y0 === 0 || x1 === C - 1 || y1 === C - 1) throw new Error(`${name} at ${S}: the drawing reaches the edge of its room`);
    const w = x1 - x0 + 1, h = y1 - y0 + 1, cut = frames.map((cov) => { const b = Buffer.alloc(w * h); for (let y = 0; y < h; y++) b.set(cov.subarray((y0 + y) * C + x0, (y0 + y) * C + x0 + w), y * w); return b; });
    entries.push({ name, side: S * DPR, ox: x0 - M * DPR, oy: y0 - M * DPR, w, h, frames: cut, from });
  }
  console.log(`  ${S} (${S * DPR} device px): ${entries.filter((e) => e.side === S * DPR).length} films`);
}
// ---- Music's genres (os/genre-sketch.js, sketchIcon): one drawing each on 64 under the turbulence filter whose seed
// steps through genreSketch.seeds seeds (an <animate> of discrete values 4, 9, 14 …): a frame a seed, the filter's own
// markup (SKETCH_FILTER) with the seed set in place of the animation, at `.mx-gs`, 56 in a genre's pill (faceplate
// 8157a77; the genre tile's 88 and the page's 112 are gone from the design, so they are not made); overflow hidden, as an inline <svg> is.
// (9 Dec, item 42) and Favourites' heart, drawn in the same hand beside them (genre-sketch.js `Favourites`)
const genres = await run(`(async () => { const { GENRES } = await import('/os/genres.js'); const { INTERACTIONS } = await import('/os/interactions.js'); return { names: [...GENRES.map((g) => g.name), 'Favourites'], seeds: INTERACTIONS.genreSketch.seeds }; })()`);
for (const job of GENRE_JOBS) {
  const S = job.size, M = 8, cell = S + 2 * M, count = genres.seeds;
  for (const name of genres.names) {
    await send('Emulation.setDeviceMetricsOverride', { width: cell * count, height: cell, deviceScaleFactor: DPR, mobile: false });
    // each frame its own filters (ids made its own), the seed set in place of the <animate>
    await run(`(async () => { const { sketchIcon, SKETCH_FILTER } = await import('/os/genre-sketch.js'); const n = ${JSON.stringify(name)};
      const still = SKETCH_FILTER.split('<animate').map((part, k) => (k ? part.slice(part.indexOf('/>') + 2) : part)).join('');
      const own = (markup, i) => markup.split('mx-rough').join('mx-rough-s' + i + 'x');
      document.getElementById('stage').innerHTML = Array.from({ length: ${count} }, (_, i) => '<div style="position:absolute;left:' + (${M} + i * ${cell}) + 'px;top:${M}px;width:${S}px;height:${S}px;color:#000">'
        + own(still.split('seed="4"').join('seed="' + (4 + i * 5) + '"'), i) + own(sketchIcon(n, ''), i).replace('<svg class=""', '<svg style="display:block;width:${S}px;height:${S}px"') + '</div>').join('');
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); return document.querySelectorAll('#stage filter').length; })()`);
    const shot = await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: cell * count, height: cell, scale: 1 } });
    const img = png(Buffer.from(shot.result.data, 'base64')), C = cell * DPR, frames = []; let x0 = C, y0 = C, x1 = -1, y1 = -1;
    for (let f = 0; f < count; f++) { const cov = new Uint8Array(C * C);
      for (let y = 0; y < C; y++) for (let x = 0; x < C; x++) { const v = 255 - img.grey[y * img.w + f * C + x]; cov[y * C + x] = v; if (v) { if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; } }
      frames.push(cov); }
    const w = x1 - x0 + 1, h = y1 - y0 + 1, cut = frames.map((cov) => { const b = Buffer.alloc(w * h); for (let y = 0; y < h; y++) b.set(cov.subarray((y0 + y) * C + x0, (y0 + y) * C + x0 + w), y * w); return b; });
    entries.push({ name, side: S * DPR, ox: x0 - M * DPR, oy: y0 - M * DPR, w, h, frames: cut, from: 1, genre: true });
  }
  console.log(`  genres at ${S} (${S * DPR} device px): ${genres.names.length} drawings, ${count} seeds`);
}
ws.close(); chrome.kill();

for (const job of [...(GENRES_ONLY ? [] : JOBS), ...GENRE_JOBS]) {
  const list = entries.filter((e) => !!e.genre === !!job.genre && e.side === job.size * DPR && (!job.only || job.only.includes(e.name)) && !(job.skip || []).includes(e.name));
  const parts = [Buffer.from('MKP2'), Buffer.from(new Uint16Array([list.length]).buffer)];
  for (const e of list) {
    // the frames that differ, each kept once (a film's rest copy, a drawing that is whole already)
    // drawnAtRest: the drawing (frames 1 … from − 1) shown as the picture at rest
    const frames = job.drawnAtRest ? e.frames.map((f, i) => (i > 0 && i < e.from ? e.frames[0] : f)) : e.frames;
    const kept = [], at = frames.map((f) => { const k = kept.findIndex((g) => Buffer.compare(g, f) === 0); if (k >= 0) return k; kept.push(f); return kept.length - 1; });
    const stream = zlib.deflateRawSync(Buffer.concat(kept), { level: 9, memLevel: 9 });
    const head = Buffer.alloc(1 + e.name.length + 14 + 2 * at.length + 4); let o = 0;
    head[o++] = e.name.length; head.write(e.name, o, 'ascii'); o += e.name.length;
    head.writeUInt16LE(e.side, o); head.writeInt16LE(e.ox, o + 2); head.writeInt16LE(e.oy, o + 4); head.writeUInt16LE(e.w, o + 6); head.writeUInt16LE(e.h, o + 8); head.writeUInt16LE(at.length, o + 10); head.writeUInt16LE(kept.length, o + 12); o += 14;
    for (const k of at) { head.writeUInt16LE(k, o); o += 2; }
    head.writeUInt32LE(stream.length, o);
    parts.push(head, stream);
  }
  const out = Buffer.concat(parts), file = resolve(ROOT, job.out); writeFileSync(file, out);
  console.log(`${job.out}: ${list.length} films at ${job.size}, ${out.length.toLocaleString('en')} bytes`);
}
