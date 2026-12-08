// node reference.mjs <dir> <scene> [--do js]... : the design's Settings (Studio, the owner's settings) as a reference
// picture (720 × 1600) and its parts (handoff/screens/<scene>.json format: boxes, texts, icons in logical px)
import { spawn } from 'node:child_process';
import { writeFile } from 'node:fs/promises';
const a = process.argv.slice(2), dir = a[0], scene = a[1], all = (n) => a.flatMap((v, i) => (v === `--${n}` ? [a[i + 1]] : []));
const st = { v: 18, look: 'Studio', form: 'studio', theme: 'studio', typeface: 'Inter', iconTheme: 'rough', icons: 'line', switchStyle: 'soft', missionsLook: 'studio', seam: 4, homeGap: 4, homePad: 12, agentForm: 'edge' };
const PORT = 9355, CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${PORT}`, '--window-size=360,800', '--hide-scrollbars', '--no-first-run', `--user-data-dir=${process.env.TMPDIR || '/tmp'}/fp-ref-chrome`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs; for (let i = 0; i < 60; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); break; } catch { await sleep(250); } }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(); ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result || m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: false });
await send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('faceplate-os', ${JSON.stringify(JSON.stringify(st))});` });
await send('Page.navigate', { url: 'http://localhost:4410/os/?frame=1&app=settings' }); await sleep(2800);
for (const s of all('do')) { const r = await send('Runtime.evaluate', { expression: s, awaitPromise: true }); if (r.exceptionDetails) console.log('in the page:', r.exceptionDetails.exception?.description || r.exceptionDetails.text); await sleep(1200); }
const M = `(() => { const parts = []; const app = document.querySelector('.os-app[data-app="settings"]'); const panes = app.querySelectorAll(':scope > .app-pane'); const root = panes.length ? panes[panes.length - 1] : app.querySelector(':scope > fp-screen');
 const R = (r) => ({ x: +r.x.toFixed(2), y: +r.y.toFixed(2), w: +r.width.toFixed(2), h: +r.height.toFixed(2) });
 const walk = (n, op) => { if (!n) return; if (n.nodeType === 1) { const cs = getComputedStyle(n); if (cs.display === 'none' || cs.visibility === 'hidden') return; op *= +cs.opacity; const r = n.getBoundingClientRect();
   if (r.width && r.height && r.bottom > 0 && r.top < 800 && r.right > 0 && r.left < 360) { const bg = cs.backgroundColor; if (bg && bg !== 'rgba(0, 0, 0, 0)' && !(r.width >= 360 && r.height >= 800)) parts.push({ kind: 'box', part: n.tagName.toLowerCase() + (typeof n.className === 'string' && n.className ? '.' + n.className.split(' ')[0] : ''), ...R(r), radius: parseFloat(cs.borderTopLeftRadius) || 0, fill: bg, opacity: op });
   if (n.tagName === 'svg' && r.width < 100) parts.push({ kind: 'icon', name: n.closest('[icon]')?.getAttribute('icon') || n.parentNode?.host?.getAttribute?.('name') || 'svg', ...R(r), color: cs.color, opacity: op }); }
   if (n.shadowRoot) walk(n.shadowRoot, op); }
  if (n.nodeType === 3 && n.textContent.trim()) { const rg = document.createRange(); rg.selectNodeContents(n); const r = rg.getBoundingClientRect(); const cs = getComputedStyle(n.parentElement); if (r.width && r.top < 800 && r.bottom > 0) parts.push({ kind: 'text', text: n.textContent.trim(), ...R(r), size: parseFloat(cs.fontSize), weight: +cs.fontWeight, color: cs.color, opacity: op }); }
  for (const c of (n.nodeType === 1 && n.tagName === 'SLOT' ? n.assignedNodes() : n.childNodes || [])) walk(c, op); };
 walk(root, 1); const seen = new Set(); return JSON.stringify(parts.filter((p) => { const k = [p.kind, p.text || p.part || p.name, p.x, p.y, p.w, p.h, p.fill || p.color].join('|'); return !seen.has(k) && seen.add(k); })); })()`;
const r = await send('Runtime.evaluate', { expression: M, returnByValue: true });
if (!r.result || r.result.type !== 'string') { console.log(JSON.stringify(r).slice(0, 400)); }
const parts = JSON.parse(r.result.value);
await writeFile(`${dir}/${scene}.json`, JSON.stringify({ scene, about: `the design's Settings in Studio (${all('do').join(' ; ')})`, screen: { width: 360, height: 800, scale: 2 }, parts }, null, 1));
const shot = await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width: 360, height: 800, scale: 1 } }); await writeFile(`${dir}/${scene}.png`, Buffer.from(shot.data, 'base64'));
console.log(scene, parts.length, 'parts'); ws.close(); chrome.kill();
