// node tools/settings_pages_design.mjs <dir> [page ...] : every page of the design's Settings in Studio (the owner's settings,
// localhost:4410) as a picture (720 × 1600) and its parts (boxes, texts, icons in logical px, handoff/screens/<scene>.json format),
// one Chrome for all of them. A page is a list of taps from the first page (data-nav ids), "root" the first page itself;
// "<page>@<scroll>" shoots it scrolled down by <scroll> points. Default: every page Settings has on the phone.
import { spawn } from 'node:child_process';
import { writeFile, mkdir } from 'node:fs/promises';
const [dir, ...want] = process.argv.slice(2);
await mkdir(dir, { recursive: true });
const PAGES = {
  root: [], type: ['studioType'], spacing: ['spacing'], cell: ['cell'], apn: ['cell', 'apn'], nettest: ['cell', 'nettest'], wifi: ['wifi'], bt: ['bt'],
  hotspot: ['hotspot'], agent: ['agent'], apps: ['apps'], look: ['look'], colours: ['colours'], display: ['display'], home: ['home'], sound: ['sound'],
  battery: ['battery'], storage: ['storage'], privacy: ['privacy'], lock: ['lock'], time: ['time'], language: ['language'], developer: ['developer'],
  about: ['about'], updates: ['updates'], link: ['link'], power: ['power'],
  // a step '!x' touches the element [data-hs="x"] (a key of handset.js): a dialog over its page
  'apps-delete': ['apps', '!appdelall'], 'power-off': ['power', '!poweroff'], 'wifi-password': ['wifi', '!net:Workshop 5G'],
};
const st = { v: 19, look: 'Studio', form: 'studio', theme: 'studio', typeface: 'Inter', iconTheme: 'rough', icons: 'line', switchStyle: 'soft', missionsLook: 'studio', seam: 4, homeGap: 4, homePad: 12, agentForm: 'edge', motion: 'once',
  hidden: ['maps', 'chess', 'meld', 'pixels'], installed: ['browser', 'camera', 'messages'] };
const PORT = 9357, CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${PORT}`, '--window-size=360,800', '--hide-scrollbars', '--no-first-run', `--user-data-dir=${process.env.TMPDIR || '/tmp'}/fp-setpages-chrome`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs; for (let i = 0; i < 80; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); break; } catch { await sleep(250); } }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result || m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) console.log('  in the page:', (r.exceptionDetails.exception?.description || r.exceptionDetails.text).split('\n')[0]); return r.result?.value; };
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: false });
await send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('faceplate-os', ${JSON.stringify(JSON.stringify(st))});` });
const M = `(() => { const parts = []; const app = document.querySelector('.os-app[data-app="settings"]'); const panes = app.querySelectorAll(':scope > .app-pane'); const root = panes.length ? panes[panes.length - 1] : app.querySelector(':scope > fp-screen');
 const R = (r) => ({ x: +r.x.toFixed(2), y: +r.y.toFixed(2), w: +r.width.toFixed(2), h: +r.height.toFixed(2) });
 const walk = (n, op) => { if (!n) return; if (n.nodeType === 1) { const cs = getComputedStyle(n); if (cs.display === 'none' || cs.visibility === 'hidden') return; op *= +cs.opacity; const r = n.getBoundingClientRect();
   if (r.width && r.height && r.bottom > 0 && r.top < 800 && r.right > 0 && r.left < 360) { const bg = cs.backgroundColor; if (bg && bg !== 'rgba(0, 0, 0, 0)' && !(r.width >= 360 && r.height >= 800)) parts.push({ kind: 'box', part: n.tagName.toLowerCase() + (typeof n.className === 'string' && n.className ? '.' + n.className.split(' ')[0] : ''), ...R(r), radius: parseFloat(cs.borderTopLeftRadius) || 0, fill: bg, opacity: op });
   if (n.tagName === 'svg' && r.width < 100) parts.push({ kind: 'icon', name: n.closest('[icon]')?.getAttribute('icon') || n.parentNode?.host?.getAttribute?.('name') || 'svg', ...R(r), color: cs.color, opacity: op }); }
   if (n.shadowRoot) walk(n.shadowRoot, op); }
  if (n.nodeType === 3 && n.textContent.trim()) { const rg = document.createRange(); rg.selectNodeContents(n); const r = rg.getBoundingClientRect(); const cs = getComputedStyle(n.parentElement); if (r.width && r.top < 800 && r.bottom > 0) parts.push({ kind: 'text', text: n.textContent.trim(), ...R(r), size: parseFloat(cs.fontSize), line: parseFloat(cs.lineHeight) || 0, weight: +cs.fontWeight, color: cs.color, opacity: op }); }
  for (const c of (n.nodeType === 1 && n.tagName === 'SLOT' ? n.assignedNodes() : n.childNodes || [])) walk(c, op); };
 walk(root, 1); const seen = new Set(); return JSON.stringify(parts.filter((p) => { const k = [p.kind, p.text || p.part || p.name, p.x, p.y, p.w, p.h, p.fill || p.color].join('|'); return !seen.has(k) && seen.add(k); })); })()`;
const settle = (js) => `import('/src/index.js').then((m) => { m.motion.reduce = true; try { ${js}; } finally { setTimeout(() => { m.motion.reduce = undefined; }, 60); } })`;
const list = want.length ? want : Object.keys(PAGES);
for (const name of list) {
  const [page, scroll] = name.split('@');
  const taps = PAGES[page]; if (!taps) { console.log(name, 'unknown'); continue; }
  await send('Page.navigate', { url: 'http://localhost:4410/os/?frame=1&app=settings' }); await sleep(2600);
  for (const t of taps) { await ev(settle(t.startsWith('!') ? `[...document.querySelectorAll('.os-app [data-hs="${t.slice(1)}"]')].pop().click()` : `[...document.querySelectorAll('.os-app fp-row[data-nav="${t}"]')].pop().click()`)); await sleep(1400); }
  if (scroll) { await ev(`(() => { const app = document.querySelector('.os-app[data-app="settings"]'); const panes = app.querySelectorAll(':scope > .app-pane'); const s = panes.length ? panes[panes.length - 1].querySelector('fp-screen') : app.querySelector(':scope > fp-screen'); const sc = s.shadowRoot.querySelector('.scroll, [part~="display"]') ; (sc || s).scrollTop = ${+scroll}; return !!sc; })()`); await sleep(900); }
  const parts = JSON.parse(await ev(M));
  await writeFile(`${dir}/${name}.json`, JSON.stringify({ scene: name, about: `the design's Settings in Studio: ${taps.join(' › ') || 'the first page'}${scroll ? ` scrolled ${scroll}` : ''}`, screen: { width: 360, height: 800, scale: 2 }, parts }, null, 1));
  const shot = await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: 360, height: 800, scale: 1 } }); await writeFile(`${dir}/${name}.png`, Buffer.from(shot.data, 'base64'));
  console.log(name, parts.length, 'parts');
}
ws.close(); chrome.kill();
