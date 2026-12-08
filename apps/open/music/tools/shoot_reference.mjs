// The reference pictures of Music in Studio that handoff/screens does not have (the tape, the player,
// the mini player, a genre, the end of the genres, the line held), shot from the design's dev server
// (http://localhost:4410) the way tools/export-handoff.mjs shoots the owner-* scenes, with the owner's
// settings. Writes <out>/handoff/screens/<scene>.png/.json and copies the existing references in, so
// tools/faceplate_host.py can compare with FACEPLATE=<out>.
//   node apps/open/music/tools/shoot_reference.mjs build/faceplate-reference-music [--only a,b]
import { spawn } from 'node:child_process';
import { writeFile, mkdir, readFile, readdir, copyFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { tmpdir } from 'node:os';
const OUT = resolve(process.argv[2] || 'build/faceplate-reference-music'), screens = resolve(OUT, 'handoff/screens');
const arg = (n, d) => { const i = process.argv.indexOf(`--${n}`); return i > 0 ? process.argv[i + 1] : d; };
const FROM = resolve(process.env.HOME, 'Documents/Codex/2026-12-01/there-is-a-moto-g-play/work/pr148-clone/build/faceplate-reference-current/handoff/screens');
const ORIGIN = 'http://localhost:4410', PORT = 9361, CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
await mkdir(screens, { recursive: true });
const owner = JSON.parse(await readFile(resolve(FROM, 'owner-music.json'), 'utf8')).settings;
const click = (sel, i = 0) => `document.querySelectorAll(${JSON.stringify(sel)})[${i}].click()`;
const last = (sel) => `[...document.querySelectorAll(${JSON.stringify(sel)})].pop().click()`;
const tapes = click('.mx-seg [data-mxplace=Tapes]'), tape = click('[data-mxtape]');
// the player held at a moment: paused, wound to 3.75 s (VIOLET_MUSIC_HOLD of the native scenes)
const hold = `(() => { const b = [...document.querySelectorAll('.mxp [data-play]')].pop(); b.click(); })()`;
const down = (x, up = false) => `(() => { const el = [...document.querySelectorAll('[data-scale]')].pop(), r = el.getBoundingClientRect(), o = (x) => ({ bubbles: true, composed: true, pointerId: 31, isPrimary: true, button: 0, clientX: x, clientY: r.y + 11 }); el.dispatchEvent(new PointerEvent('pointerdown', o(r.left + ${x}))); ${up ? "window.dispatchEvent(new PointerEvent('pointerup', o(r.left + " + x + ')));' : ''} })()`;
const scenes = [
  { name: 'owner-music-end', steps: [[`document.querySelector('.mx-scroll').scrollTop = 99999`, 800]], about: 'Music in Studio: the end of the genres, Make a mixtape' },
  { name: 'owner-music-genre', steps: [[click('[data-mxgenre]', 8), 1200]], about: 'Music in Studio: a genre (Lo-Fi Hip-Hop)' },
  { name: 'owner-music-tape', steps: [[tapes, 600], [tape, 1200]], about: 'Music in Studio: a tape, Play, its tracks' },
  { name: 'owner-music-player', steps: [[tapes, 600], [tape, 1000], [last('[data-playall]'), 1600], [hold, 300], [`document.querySelector('.mx') && 0`, 1400]], about: 'Music in Studio: the player, paused' },
  { name: 'owner-music-scrub', steps: [[tapes, 600], [tape, 1000], [last('[data-playall]'), 1600], [hold, 300], [down(120), 900]], about: 'Music in Studio: the tape line held' },
  { name: 'owner-music-mini', steps: [[tapes, 600], [tape, 1000], [last('[data-playall]'), 1600], [hold, 300], [last('[data-close]'), 900], [last('[data-back]'), 1200]], about: 'Music in Studio: Tapes with the mini player' },
];
const DUMP = `(() => {
  const root = document.getElementById('screen'), R = root.getBoundingClientRect(), out = [];
  const box = (r) => ({ x: +(r.left - R.left).toFixed(2), y: +(r.top - R.top).toFixed(2), w: +r.width.toFixed(2), h: +r.height.toFixed(2) });
  const seen = (r) => r.width > 0 && r.height > 0 && r.right > R.left && r.left < R.right && r.bottom > R.top && r.top < R.bottom;
  const kids = (n) => (n.shadowRoot ? [...n.shadowRoot.childNodes] : n.tagName === 'SLOT' ? (n.assignedNodes({ flatten: true }).length ? n.assignedNodes({ flatten: true }) : [...n.childNodes]) : [...n.childNodes]);
  const walk = (n, opacity) => {
    if (n.nodeType === 3) {
      const t = n.textContent.replace(/\\s+/g, ' ').trim(); if (!t) return;
      const range = document.createRange(); range.selectNodeContents(n); const r = range.getBoundingClientRect(); if (!seen(r)) return;
      // text handed into a part through a slot takes its colour and type from the part, not from the page around it
      const cs = getComputedStyle(n.assignedSlot || n.parentElement);
      out.push({ kind: 'text', text: cs.textTransform === 'uppercase' ? t.toUpperCase() : cs.textTransform === 'lowercase' ? t.toLowerCase() : t, ...box(r), family: cs.fontFamily.split(',')[0].replace(/['"]/g, ''), size: parseFloat(cs.fontSize), weight: +cs.fontWeight, line: parseFloat(cs.lineHeight), tracking: cs.letterSpacing === 'normal' ? 0 : parseFloat(cs.letterSpacing), color: cs.color, opacity });
      return;
    }
    if (n.nodeType !== 1 || n.tagName === 'STYLE' || n.tagName === 'SCRIPT') return;
    const cs = getComputedStyle(n); if (cs.display === 'none' || cs.visibility === 'hidden') return;
    const o = opacity * parseFloat(cs.opacity || 1); if (o < 0.02) return;
    // only what can be seen: not Home behind an open application, not a screen behind the pane that covers it
    if (n.classList.contains('os-home') && root.querySelector('.os-app:not([hidden])')) return;
    if (n.classList.contains('os-agentwin') && (n.style.clipPath || 'none') !== 'none') { const cp = /inset\\(([^)]*)\\)/.exec(n.style.clipPath); if (cp) { const [edges, round = ''] = cp[1].split('round'), e = edges.trim().split(/\\s+/).map(parseFloat), four = (a) => (a.length === 1 ? [a[0], a[0], a[0], a[0]] : a.length === 2 ? [a[0], a[1], a[0], a[1]] : a.length === 3 ? [a[0], a[1], a[2], a[1]] : a), [t, r, b, l] = four(e), rad = four(round.trim().split(/\\s+/).filter(Boolean).map(parseFloat)); out.push({ kind: 'box', part: 'agent-plate', x: l, y: t, w: +(R.width - l - r).toFixed(2), h: +(R.height - t - b).toFixed(2), radius: rad[2] || 0, radii: rad, fill: cs.backgroundColor, opacity: o }); } for (const k of n.querySelectorAll('.ag-isle')) walk(k, o); return; }
    if (n.hasAttribute?.('hidden')) return;
    if (n.classList.contains('os-edit') && cs.display === 'none') return;
    if (n.classList.contains('os-cover') || n.classList.contains('os-edge')) return;
    if (n.classList.contains('os-app')) { const panes = n.querySelectorAll(':scope > .app-pane'); if (panes.length) { walk(panes[panes.length - 1], o); return; } }
    const r = n.getBoundingClientRect(), tag = n.tagName.toLowerCase();
    if (tag === 'fp-dots') {
      const svg = n.shadowRoot.querySelector('svg'), cols = +svg.dataset.cols, count = +svg.dataset.rows, rects = [...svg.querySelectorAll('rect')], rows = [];
      for (let y = 0; y < count; y++) rows.push(rects.slice(y * cols, (y + 1) * cols).map((d) => (d.hasAttribute('data-on') ? '#' : '.')).join(''));
      if (seen(r)) out.push({ kind: 'dots', name: n.getAttribute('name') || n.getAttribute('text') || '', ...box(svg.getBoundingClientRect()), cols, rows, color: getComputedStyle(svg).color, ghost: n.hasAttribute('ghost'), opacity: o });
      return;
    }
    if (tag === 'fp-voice') {
      const variant = n.getAttribute('variant') || 'bars', bars = [...n.shadowRoot.querySelectorAll('.bars i')].map((b) => box(b.getBoundingClientRect())).filter((b) => b.h > 0), fill = n.shadowRoot.querySelector('.gauge b, .edge b, .lamp');
      if (seen(r)) out.push({ kind: 'voice', variant, mode: n.getAttribute('mode') || 'idle', ...box(r), color: cs.color, bars: variant === 'bars' ? bars : undefined, wave: variant === 'wave' ? n.shadowRoot.querySelector('.wave path')?.getAttribute('d') : undefined, fill: fill ? box(fill.getBoundingClientRect()) : undefined, opacity: o });
      return;
    }
    if (tag === 'fp-icon') { if (seen(r)) out.push({ kind: 'icon', name: n.getAttribute('name'), ...box(r), color: cs.color, opacity: o }); return; }
    if (tag === 'canvas') { if (seen(r)) out.push({ kind: 'canvas', what: n.getAttribute('aria-label') || n.className || 'drawing', ...box(r), opacity: o }); return; }
    if (tag === 'svg') return;
    const bg = cs.backgroundColor;
    if (seen(r) && bg && !/rgba\\(0, 0, 0, 0\\)|transparent/.test(bg)) out.push({ kind: 'box', part: tag.startsWith('fp-') ? tag : (n.getRootNode().host?.tagName.toLowerCase() || tag) + (n.className && typeof n.className === 'string' ? '.' + n.className.split(' ')[0] : ''), ...box(r), radius: parseFloat(cs.borderTopLeftRadius) || 0, fill: bg, opacity: o });
    for (const k of kids(n)) walk(k, o);
  };
  walk(root, 1);
  return JSON.stringify(out);
})()`;


const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${PORT}`, '--window-size=360,800', '--hide-scrollbars', '--autoplay-policy=no-user-gesture-required', '--no-first-run', `--user-data-dir=${resolve(tmpdir(), 'faceplate-music-ref-chrome')}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs; for (let i = 0; i < 60; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); break; } catch { await sleep(250); } }
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r));
let id = 0; const pending = new Map(), problems = [];
ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.method === 'Runtime.exceptionThrown') problems.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result || m); pending.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await send('Page.enable'); await send('Runtime.enable');
await send('Emulation.setFocusEmulationEnabled', { enabled: true });
await send('Emulation.setDeviceMetricsOverride', { width: 360, height: 800, deviceScaleFactor: 2, mobile: true });
const ONLY = arg('only', '').split(',').filter(Boolean);
const index = JSON.parse(await readFile(resolve(FROM, 'index.json'), 'utf8'));
for (const f of await readdir(FROM)) if (f !== 'index.json') await copyFile(resolve(FROM, f), resolve(screens, f));
for (const s of scenes) {
  if (ONLY.length && !ONLY.includes(s.name)) continue;
  const boot = await send('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('faceplate-os', ${JSON.stringify(JSON.stringify(owner))}); if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = () => Promise.reject(new Error('no microphone'));` });
  await send('Page.navigate', { url: `${ORIGIN}/os/?app=music` });
  await sleep(2600);
  for (const [js, wait] of s.steps) { const r = await send('Runtime.evaluate', { expression: js, awaitPromise: true, userGesture: true }); if (r.exceptionDetails) problems.push(`${s.name}: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`); await sleep(wait); }
  const shot = await send('Page.captureScreenshot', { format: 'png' });
  await writeFile(resolve(screens, `${s.name}.png`), Buffer.from(shot.data, 'base64'));
  const dump = await send('Runtime.evaluate', { expression: DUMP, returnByValue: true });
  const parts = JSON.parse(dump.result?.value || '[]');
  await writeFile(resolve(screens, `${s.name}.json`), JSON.stringify({ scene: s.name, about: s.about, screen: { width: 360, height: 800, scale: 2 }, settings: owner, parts }, null, 1));
  index.scenes = index.scenes.filter((e) => e.scene !== s.name).concat([{ scene: s.name, about: s.about, picture: `${s.name}.png`, parts: `${s.name}.json`, count: parts.length, settings: owner, application: 'music' }]);
  await send('Page.removeScriptToEvaluateOnNewDocument', { identifier: boot.identifier });
  console.log(`scene ${s.name}: ${parts.length} parts`);
}
await writeFile(resolve(screens, 'index.json'), JSON.stringify(index, null, 1));
ws.close(); chrome.kill();
if (problems.length) { console.log(`${problems.length} problem(s):`); for (const p of new Set(problems)) console.log('  ' + String(p).split('\n')[0]); }
