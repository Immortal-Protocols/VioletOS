// node tools/chess_pieces.mjs <out-dir>: Chess's pieces as the design's browser draws them (Faceplate os/apps/chess.js,
// round 41: one line figure each on 24, roughened by feTurbulence + feDisplacementMap and traced twice), for the
// phone to show the same pixels (apps/open/chess/pieces.bin, made from these by tools/chess_pieces.py).
//
// The design's dev server must be running (npm run dev, :4410). Chess is opened in Studio (the owner's settings, as
// the owner-* scenes) and in Faceplate's own form; every figure the game shows is drawn in place at each size it
// has there: on the board, the king in each side's bar, what a side has taken (16) and the pieces a pawn may become
// in the sheet (48). Each picture is taken twice, every surface under the figures once white and once black: from
// the two the figure's own coverage and tone follow exactly (a = 1 - (white - black), premultiplied tone = black).
import { spawn } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
const out = process.argv[2] || 'build/chess-pieces';
await mkdir(out, { recursive: true });
const OWN = { form: 'studio', theme: 'studio', typeface: 'Inter', iconTheme: 'rough', icons: 'line', switchStyle: 'soft', missionsLook: 'studio', look: 'Studio', seam: 4, homeGap: 4, homePad: 12, agentForm: 'edge', motion: 'once' };
// the state tools/export-handoff.mjs starts every scene from (its `base`, typeface Inter), and over it the owner's
const BASE = { v: 19, hidden: [], theme: 'ivory', appearance: 'light', typeface: 'Inter', home: 'bento', dots: 'round', place: 'grid', join: 'dots', icons: 'dots', motion: 'once', status: true, searchBar: 'pull', agentHome: 'pull', edgeSpan: 'corners', searchMove: 'recede', switchStyle: 'ink', agentShade: 'grey', look: 'Faceplate', corner: 'system', density: 'regular', typeScale: 'small', keys: 'centre', tones: 'one', ground: 'theme', box: 'theme', presets: [], fullIcon: 'small', depth: 'deep', iconTheme: 'dots', pixelGrid: 'fine', notesIcon: 'nib', agentForm: 'edge', order: [], installed: ['community'], dismissed: [], custom: [], sizes: {}, recent: [], shown: 0, agentLook: 'bars', recKeys: 'words', target: null };
const FORMS = [['studio', { ...BASE, ...OWN }], ['faceplate', BASE]];
const PORT = 9363, CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${PORT}`, '--window-size=360,800', '--hide-scrollbars', '--no-first-run', `--user-data-dir=${process.env.TMPDIR || '/tmp'}/chess-pieces-chrome`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs; for (let i = 0; i < 60; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); break; } catch { await sleep(250); } }
if (!tabs) { chrome.kill(); throw new Error('Chrome did not start (set CHROME)'); }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result || m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const evaluate = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result?.value; };
await send('Page.enable'); await send('Runtime.enable');
// as tools/export-handoff.mjs takes the reference pictures
await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: true });
// the figures that are not on the board at the start: what a side has taken (all but a king) and what a pawn becomes
const TOOK = ['q', 'r', 'b', 'n', 'p', 'Q', 'R', 'B', 'N', 'P'], PICK = ['q', 'r', 'b', 'n', 'Q', 'R', 'B', 'N'];
const START = 'rnbqkbnrpppppppp' + '.'.repeat(32) + 'PPPPPPPPRNBQKBNR';
const SETUP = (tone) => `(() => {
  const app = document.querySelector('.os-app[data-app="chess"]'), START = ${JSON.stringify(START)};
  const markup = {}; app.querySelectorAll('.ch-board .ch-sq').forEach((s) => { const c = START[+s.dataset.i], f = s.querySelector('.ch-fig'); if (f && !markup[c]) markup[c] = f.outerHTML; });
  if (!document.getElementById('cp-style')) {
    const took = document.createElement('div'); took.className = 'ch-took'; took.id = 'cp-took'; took.style.cssText = 'position:fixed;left:32px;top:32px;padding:8px;height:32px;margin:0;z-index:50';
    took.innerHTML = ${JSON.stringify(TOOK)}.map((c) => markup[c]).join(''); app.append(took);
    const pick = document.createElement('div'); pick.className = 'ch-pick'; pick.id = 'cp-pick'; pick.style.cssText = 'position:fixed;left:12px;top:600px;width:336px;z-index:50';
    pick.innerHTML = ${JSON.stringify(PICK)}.map((c) => '<button>' + markup[c] + '</button>').join(''); app.append(pick);
    const st = document.createElement('style'); st.id = 'cp-style'; document.head.append(st);
  }
  document.getElementById('cp-style').textContent = '#cp-took .ch-fig { margin-right: 8px !important; } .ch-sq::before, .ch-sq::after { display: none !important; } .ch-sq, .ch-board, .ch-side, #cp-pick button, #cp-took { background: ${tone} !important; transition: none !important; } #cp-pick { background: ${tone}; } .ch-board, .ch-side { border-radius: 0 !important; }';
  const box = (f) => { const r = f.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; }, list = [];
  app.querySelectorAll('.ch-board .ch-sq').forEach((s) => { const f = s.querySelector('.ch-fig'); if (f) list.push({ set: 'board', piece: START[+s.dataset.i], box: box(f) }); });
  for (const [side, c] of [['1', 'K'], ['-1', 'k']]) list.push({ set: 'bar', piece: c, box: box(app.querySelector('.ch-side[data-side="' + side + '"] > .ch-fig')) });
  document.querySelectorAll('#cp-took .ch-fig').forEach((f, i) => list.push({ set: 'took', piece: ${JSON.stringify(TOOK)}[i], box: box(f) }));
  document.querySelectorAll('#cp-pick .ch-fig').forEach((f, i) => list.push({ set: 'pick', piece: ${JSON.stringify(PICK)}[i], box: box(f) }));
  return JSON.stringify(list);
})()`;
const all = [];
for (const [form, state] of FORMS) {
  const boot = await send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('faceplate-os', ${JSON.stringify(JSON.stringify(state))});` });
  await send('Page.navigate', { url: 'http://localhost:4410/os/?app=chess' });
  await sleep(2600);
  for (let t = 0, last = ''; t < 40; t++) { const now = await evaluate(`(() => { const a = document.querySelector('.os-app[data-app="chess"]'); if (!a) return ''; const b = a.getBoundingClientRect(); return b.width > 300 ? [b.x, b.y, b.width, b.height].map(Math.round).join() : ''; })()`); if (now && now === last) break; last = now; await sleep(400); }
  const shots = {};
  for (const [tone, name] of [['#ffffff', 'white'], ['#000000', 'black']]) {
    const list = JSON.parse(await evaluate(SETUP(tone)));
    await sleep(500);
    shots[name] = Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64');
    await writeFile(`${out}/${form}-${name}.png`, shots[name]);
    if (name === 'white') all.push(...list.map((e) => ({ ...e, form })));
  }
  await send('Page.removeScriptToEvaluateOnNewDocument', { identifier: boot.identifier });
}
await writeFile(`${out}/pieces.json`, JSON.stringify(all, null, 1));
console.log(`${all.length} figures in ${out}`);
ws.close(); chrome.kill();
