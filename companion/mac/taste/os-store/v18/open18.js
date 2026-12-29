// Version 18: an application opens out of its tile (runtime/open/app_motion.rs, the same numbers): softly, and as it was before.
'use strict'
/* place, size: how quick the window's middle and its size are (1 / s); three: its spring has three poles, so its push begins at nothing; u: so much of its speed is there at once; LAND: the last of its way is taken on a curve that ends */
const OPEN18 = { soft: { place: 29, size: 19.5, u: .05, three: true }, was: { place: 34.9, size: 20.94, three: false }, HOME: { place: 34.9, size: 20.94, three: false }, LAND: .008 }
/** How far it is `t` seconds after it set off, 0 to 1 */
const goes18 = (t, w, { three, u = 0 }) => { const s = w * t, d = Math.exp(-s) * (three ? 1 + (1 - u) * s + (1 - 2 * u) / 2 * s * s : 1 + s), e = OPEN18.LAND, far = d * (1 + 2 * e), land = far <= e ? 0 : far < 3 * e ? (far - e) ** 2 / (4 * e) : far - 2 * e; return 1 - Math.max(0, land) }
const LIST18 = [['Harbour, morning', '4:12'], ['Song for Mara', '2:39'], ['Tide table, notes', '1:04'], ['Rain on the tin roof', '6:20'], ['Boat', '0:48'], ['Monday', '3:15'], ['The old radio', '5:02'], ['Kitchen', '1:37'], ['Quay 12', '2:20'], ['Low sun', '0:33']]
/** how: 'soft' or 'was' */
const opens18 = (how) => (root) => { const O = OPEN18, S = HM12.TILE, p = phone12(root, home12(), { dark: false, edge: {} }), home = p.$('.zhome'), tile = p.$$('.zhome .zt')[6], w = document.createElement('div'); w.className = 'op18'
  w.innerHTML = `<div class="pg"><h1>Recorder</h1>${LIST18.map(([a, b]) => `<div class="rw"><span>${a}</span><i>${b}</i></div>`).join('')}</div><div class="tl">${tile.innerHTML}</div>`; p.s.append(w); marks7(w)
  const pg = w.firstChild, tl = w.lastChild, at = { x: tile.offsetLeft + S / 2, y: tile.offsetTop + S / 2, w: S, h: S }; let raf = 0, open = false, now = { ...at }
  /* what stands in it follows from its shape: the sign, then its ground, then the page */
  const draw = (q) => { now = q; const { x, y, w: a, h: b } = q, turned = clamp((a / b - .45) / .55, 0, 1), out = clamp((b - S) / (800 - S), 0, 1), [page, ground, sign] = open ? [.24, .46, .76] : [.20, .36, .55], st = turned < ground ? Math.max(-1, (turned - ground) / (ground - page)) : Math.min(1, (turned - ground) / (sign - ground)), grey = Math.round(mix(240, 255, out))
    const round = Math.min(Math.min(a, b) / 2 * .97, mix(23, 0, out) + 210 * Math.min(out, 1 - out))
    Object.assign(w.style, { visibility: out < .001 ? 'hidden' : '', left: x - a / 2 + 'px', top: y - b / 2 + 'px', width: a + 'px', height: b + 'px', borderRadius: round + 'px', background: `rgb(${grey} ${grey} ${grey})` }); pg.style.transform = `scale(${a / 360})`; pg.style.opacity = clamp(-st, 0, 1).toFixed(3); tl.style.opacity = clamp(st, 0, 1).toFixed(3); tl.style.transform = `translate(${((a - S) / 2).toFixed(1)}px, ${((b - S) / 2).toFixed(1)}px)`
    home.style.filter = out > .001 ? `blur(${(7 * out).toFixed(2)}px) brightness(${(1 - .16 * out).toFixed(3)})` : ''; tile.style.visibility = out > .001 ? 'hidden' : '' }
  const go = (on) => new Promise((ok) => { cancelAnimationFrame(raf); const from = { ...now }, to = on ? { x: 180, y: 400, w: 360, h: 800 } : at, K = on ? O[how] : O.HOME, began = performance.now(); open = on
    const f = (q) => { const t = Math.max(0, (q - began) / 1000) * (window.slow12 || 1), k = goes18(t, K.place, K), s = goes18(t, K.size, K); draw({ x: mix(from.x, to.x, k), y: mix(from.y, to.y, k), w: mix(from.w, to.w, s), h: mix(from.h, to.h, s) }); if (k < 1 || s < 1) raf = requestAnimationFrame(f); else ok() }; raf = requestAnimationFrame(f) })
  press12(tile, { tap: () => go(true) }); w.addEventListener('pointerdown', (e) => e.stopPropagation()); w.addEventListener('click', () => open && go(false)); draw(now); p.dev.go12 = { p, go }; p.dev.homeward = () => open && go(false)
  play12(root, p.dev, async (w2, h) => { await w2(.5); await h.tap(tile); await w2(1.7); go(false); await w2(1.5) }, { reset: () => open && go(false), rest: () => !open }) }
