// Version 9: the volume, with weight. As the phone has it, number for number (apps/open/topedge: Slide in edge.rs, slider in draw.rs,
// tug in liquid.rs). The slider lies 45 in and 42 down, 270 wide and 56 high; the black it hangs in is 149 to each side and 112 deep.
'use strict'
P7.minus = '<path d="M5 12h14"/>'; P7.mute = '<path d="M4.500 9.800v4.400h3l4.500 3.700V6.100L7.500 9.800z"/>'
K7.weight = () => ({ g: G7.slide, html: `<div class="vw9" role="slider" tabindex="0" aria-label="Volume" aria-valuemin="0" aria-valuemax="100"><i class="tk"></i><i class="fl"></i><span>${I7('sound', 20, 1.7)}</span><span>${I7('mute', 20, 1.7)}</span><b></b></div>` })
// response and damping: the fill, the finger on it, pulled past an end, running ahead
const VS9 = { share: [.28, .9, .0008], held: [.32, .72, .004], over: [.34, .4, .04], lean: [.26, .42, .05] }, STEPS9 = 15, LEN9 = 270 - 56
const rubber9 = (x, room) => (x * room * .55) / (room + .55 * Math.abs(x))
const swing9 = (m, [resp, damp, near], dt) => { const w = (2 * Math.PI) / resp, d = m.v - m.to, a = w * damp, e = Math.exp(-a * dt), b = w * Math.sqrt(1 - damp * damp), c = (m.s + a * d) / b, S = Math.sin(b * dt), C = Math.cos(b * dt), x = d * C + c * S, v = (c * b - a * d) * C - (a * c + d * b) * S
  m.v = m.to + x * e; m.s = v * e; if (Math.abs(m.v - m.to) < near && Math.abs(m.s) < near * 10) { m.v = m.to; m.s = 0 } }
const weight9 = (root) => { root.adoptedStyleSheets = [sheet7]; root.innerHTML = `<div class="vol9">${dev7(shotBg('music') + '<i class="bgtop"></i>')}<i class="sk9"></i><i class="sk9 lo"></i><div class="vk9"><button aria-label="Louder">${I7('plus', 24)}</button><button aria-label="Quieter">${I7('minus', 24)}</button></div></div>`
  const dev = root.querySelector('.dev'), sides = [...root.querySelectorAll('.sk9')], keys = [...root.querySelectorAll('.vk9 button')]; life7(root); const top = (dev.top = top7(dev, { kind: 'weight' })), M = {}; for (const n in VS9) M[n] = { v: 0, to: 0, s: 0 }
  let was = M.share.v = M.share.to = 6 / STEPS9, finger = null, el = null, parts = [], raf = 0, last = 0, tug = 0
  const moving = (m) => m.v !== m.to || m.s !== 0
  const paint = () => { const v = clamp(M.share.v, 0, 1), h = M.held.v, o = M.over.v, gw = 270 * .018 * h, gh = 56 * .05 * h, thin = Math.min(Math.abs(o) * .24, 5), bx = -gw / 2 + Math.min(o, 0), by = thin / 2 - gh / 2, bw = 270 + gw + Math.abs(o), bh = 56 + gh - thin
    const full = clamp(48 + (bw - 56) * v + M.lean.v - Math.min(o, 0) * .5, bh - 8, bw - 8), [tk, fl, on, off, b] = parts, put = (e, x, y, w, hh) => { e.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)`; if (w !== undefined) { e.style.width = w.toFixed(2) + 'px'; e.style.height = hh.toFixed(2) + 'px' } }
    put(tk, bx, by, bw, bh); put(fl, bx + 4, by + 4, full, bh - 8); const mid = by + (bh - 20) / 2; put(on, bx + 18, mid); put(off, bx + 18, mid); on.style.opacity = v < .01 ? 0 : 1; off.style.opacity = v < .01 ? 1 : 0
    const behind = bw - (4 + full) >= 46, n = Math.round(v * 100); b.textContent = n; b.classList.toggle('in', !behind); b.style.transform = `translate(${(behind ? bx + bw - 20 : bx + 4 + full - 18).toFixed(2)}px, ${Math.round(mid)}px) translateX(-100%)`; el.setAttribute('aria-valuenow', n)
    // the black goes along on the side it is pulled to, the other stays
    if (o !== tug) { tug = o; top.l.set({ x: 180 + o / 2, w: G7.slide.w + Math.abs(o) / 2 }) } }
  const frame = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034); last = now; for (const n of ['share', 'held', 'over']) if (moving(M[n])) swing9(M[n], VS9[n], dt)
    const run = ((M.share.v - was) * 220 / dt) * .011; was = M.share.v; M.lean.to = still || Math.abs(run) < .3 ? 0 : clamp(run, -7, 7); if (moving(M.lean)) swing9(M.lean, VS9.lean, dt); if (still) for (const n of ['share', 'held', 'over']) { M[n].v = M[n].to; M[n].s = 0 }
    paint(); if (finger || Object.values(M).some(moving)) raf = requestAnimationFrame(frame) }
  const wake = () => { if (!el.isConnected) take(); if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const down = () => { finger = { from: M.share.v }; M.held.to = 1; wake() }, drag = (dx) => { const all = finger.from + dx / LEN9, want = clamp(all, 0, 1); M.share.v = M.share.to = want; M.share.s = 0; M.over.v = M.over.to = still ? 0 : rubber9((all - want) * LEN9, 9); M.over.s = 0 }
  const up = (to) => { finger = null; M.held.to = 0; M.over.to = 0; M.share.to = Math.round(clamp(to ?? M.share.v, 0, 1) * STEPS9) / STEPS9; wake() }
  // a key: one step. At the end there is none, and all of it gives a little
  const key = (d) => { if (finger) return false; if (top.kind !== 'weight' && !top.open) { top.show('weight'); take() } const n = Math.round(M.share.to * STEPS9) + d, end = n < 0 || n > STEPS9; if (!end) M.share.to = n / STEPS9; else if (Math.abs(M.share.v - M.share.to) < .001 && !still) { M.over.to = 0; M.over.s = d * 210 } wake(); return !end }
  const take = () => { el = root.querySelector('.card7:not(.gone) .vw9') || el; if (el._w) return; el._w = 1; parts = [...el.children]; paint()
    el.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); const k = scaleOf(el); let x0 = e.clientX, moved = false, v = 0, px = e.clientX, t = performance.now(); try { el.setPointerCapture(e.pointerId) } catch {} down(); const f = finger
      const mv = (m) => { let dx = (m.clientX - x0) / k; const now = performance.now(); if (!moved) { if (Math.abs(dx) < 2) return; moved = true; x0 = m.clientX - clamp(dx, -1, 1) * k; dx = clamp(dx, -1, 1) } v = v * .5 + ((m.clientX - px) / k / Math.max(.004, (now - t) / 1000)) * .5; px = m.clientX; t = now; if (finger === f) drag(dx) }
      const end = (u) => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', end); el.removeEventListener('pointercancel', end); if (finger !== f) return; if (performance.now() - t > 90) v = 0; up(moved ? M.share.v + (v / LEN9) * .06 : ((u.clientX - el.getBoundingClientRect().left) / k - 28) / LEN9) }
      el.addEventListener('pointermove', mv); el.addEventListener('pointerup', end); el.addEventListener('pointercancel', end) })
    el.addEventListener('keydown', (e) => { const d = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); key(d) } }) }
  keys.forEach((b, i) => { const d = i ? -1 : 1; let held = 0; const off = () => { clearTimeout(held); sides[i].classList.remove('tch') }
    b.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); sides[i].classList.add('tch'); key(d); const more = () => { if (key(d)) held = setTimeout(more, 80) }; held = setTimeout(more, 380); addEventListener('pointerup', off, { once: true, capture: true }) }); b.addEventListener('click', (e) => { if (!e.detail) key(d) }) })
  take(); dev.vol9 = { key, down, drag, up, M }
  // by itself: three presses, then a pull past the end and let go, a press at the end, and all the way back down with the key held
  const tap = (at, i) => [at, () => { press9(keys[i]); press9(sides[i]); key(i ? -1 : 1) }], hand = many9({ d: 0 }, ({ d }) => finger && drag(d))
  play9(root, dev, [tap(1.8, 0), tap(2.04, 0), tap(2.28, 0), [3.9, () => { down(); hand.set({ d: 0 }); hand.to({ d: (1 - M.share.v) * LEN9 + 44 }, .8) }], [5.1, () => finger && up()], tap(6.8, 0), ...Array.from({ length: 9 }, (_, i) => tap(8.4 + i * .085, 1)), [11.2]], () => !finger && Math.round(M.share.to * STEPS9) === 6 && !top.open) }
