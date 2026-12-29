// Version 12: scribbles that move calmly (356), for every sign of the marker in the phones of this version. They used to wiggle for ever, eight or nine
// times a second, with points going twice as far.
'use strict'

/* ================================================================== THE NUMBERS */
const CALM12 = {
  STEPS: 6, //            steps a second, at most
  FAR: .5, LOUD: .35, //  no point goes farther than half a point from its place; the sign of the sound 0.35 (its lines are close together)
  LAST: 2, //             (s) then it stands still. It moves when it appears, and again when it is touched
}
const LOUD12 = /^(volume|speaker|sound|recorder|bars)$/, calms12 = new Set()
/** A frame of the drawing, every point of it moved a little by a soft field: neighbours go the same way, so no line tears */
const shaken12 = (f, k, far) => f.map(([w, d]) => { let i = 0, x = 0; return [w, d.replace(/-?\d+(\.\d+)?/g, (v) => { if (i++ % 2 === 0) { x = +v; return (x + far * .7 * Math.sin(x * .055 + k * 2.1 + 1.3)).toFixed(1) } const y = +v; return (y + far * .7 * Math.cos(y * .061 + x * .021 + k * 2.6)).toFixed(1) })] })
/** el moves for two seconds, from now on */
const stir12 = (el) => { for (const c of calms12) if (c.el === el) c.t0 = performance.now(); return el }
// every sign the old clock knows and that stands in one of these phones comes over to this one
if (!still) setInterval(() => { for (const a of boils) if (!a.el.isConnected) boils.delete(a); else if (a.el.closest('.z12:not(.wild)')) { boils.delete(a); const f = a.m.loop.at(-1), s = a.el.clientWidth || +a.el.getAttribute('width') || 48, far = (LOUD12.test(a.el.dataset.mk) ? CALM12.LOUD : CALM12.FAR) * 100 / s; a.el._calm = { f, all: [1, 2, 3, 4, 5].map((k) => shaken12(f, k, far)) }; calms12.add({ el: a.el, t0: performance.now(), k: -1 }) }
  const t = performance.now(); for (const c of calms12) { if (!c.el.isConnected) { calms12.delete(c); continue } if (!c.el._seen || window.calm7) continue; const n = Math.floor((t - c.t0) / 1000 * CALM12.STEPS), k = n >= CALM12.LAST * CALM12.STEPS ? 0 : 1 + n % 5; if (k === c.k) continue; c.k = k; const q = c.el._calm, F = k ? q.all[k - 1] : q.f, P = c.el.querySelectorAll('g > path'); if (P.length !== F.length) { calms12.delete(c); continue } F.forEach(([, d], i) => P[i].setAttribute('d', d)) } }, 1000 / CALM12.STEPS)

/* ================================================================== 356: Settings, before and now. A touch on a row, and its sign moves again */
const calm356 = (root) => { const L = [['wifi', 'Wi-Fi', 'VIOLET LAB'], ['bluetooth', 'Bluetooth', 'On'], ['bars', 'Mobile data', 'On'], ['sun', 'Display', 'Light'], ['home', 'Home screen', 'Tiles'], ['volume', 'Sound', 'Volume 40'], ['lock', 'Passcode', 'On'], ['finger', 'Fingerprint', '2 fingers']], page = () => `<div class="scroll"><div class="in pd cal">${L.map(([m, a, b]) => row2_12(m, a, b)).join('')}</div></div>`, p = phone12(root, `<h1 class="z17 tt">Settings</h1><div class="trk"><div class="wild">${page()}</div><div>${page()}</div></div><i class="zfade"></i><div class="ftp" data-pl></div>`, { dark: false, edge: {}, cls: 'cal12' }), { $, $$ } = p, [A, B] = $('.trk').children
  presses12(root, '.zr', (e) => stir12(e.querySelector('.mk')), { row: true, list: true }); const all = (h) => h.querySelectorAll('.mk').forEach(stir12), pl = places12($('[data-pl]'), ['Before', 'Now'], 1, (i) => i && all(B), (v) => { A.style.transform = `translateX(${(-360 * v).toFixed(1)}px)`; B.style.transform = `translateX(${(360 * (1 - v)).toFixed(1)}px)`; A.style.visibility = v > .999 ? 'hidden' : ''; B.style.visibility = v < .001 ? 'hidden' : '' }); p.dev.go12 = { p, pl }
  play12(root, p.dev, async (w, h) => { all(B); await w(3.2); await h.tap(B.querySelectorAll('.zr')[5], { stay: 1 }); await w(2.6); await h.tap(B.querySelectorAll('.zr')[0]); await w(2.8); await h.drag($('[data-pl]'), [96, 760], .5, { from: [262, 760] }); await w(3.4); await h.tap($('[data-pl]'), { dx: 84 }); await w(1.2) }, { reset: () => pl.go(1) }) }
