// Version 15: Violet's small ring (333, 424). It is always the same twelve even dots on their circle. While she works no dots fly in from outside any more (small,
// that looked like a torn hat): a soft light goes round in the ring itself. The large ring of her own page stays version 11's.
'use strict'

/* ================================================================== THE NUMBERS. Shares of the ring's size, light 0 to 1, times in seconds */
const RG15 = { R: .33, DOT: .044, BLEND: 6,
  idle: { LIGHT: .88, TURN: 1 / 26 },
  think: { ROUND: 1.7, LOW: .28, OUT: .045, BIG: .28, TURN: 1 / 18 }, // a light goes round with a tail; where it is the dots stand a little further out
  work: { ROUND: 2.8, LOW: .34, BIG: .10, TURN: 1 / 30 }, //              slower, softer, half the ring wide, and no dot leaves its circle
  listen: { OUT: .24, UP: .5 }, //                                        your voice comes in at the foot and runs up both sides in half a second
  speak: { SWELL: .11, WAVE: .035 }, //                                   every word swells it
  hand: { EVERY: 2.6, KNOCK: .07 } } //                                   it waits for you: two small knocks, then still
const engine15 = (mode = 'idle') => { const M = ['idle', 'think', 'work', 'listen', 'speak', 'hand'], w = Object.fromEntries(M.map((m) => [m, +(m === mode)])); let t = 0, spin = 0; const past = new Float32Array(64); let head = 0, acc = 0, lv = 0
  return { get mode() { return mode }, set(m) { mode = M.includes(m) ? m : 'idle' }, get level() { return lv }, at: (s) => past[(head - 1 - Math.min(62, Math.round(s * 60)) + 128) % 64],
    step(dt) { t += dt; const b = 1 - Math.exp(-dt * RG15.BLEND); let turn = 0; for (const m of M) { w[m] += ((m === mode ? 1 : 0) - w[m]) * b; turn += w[m] * (RG15[m].TURN || 1 / 26) } spin += dt * turn * 6.2832; const say = mode === 'listen' ? VOICE12.you(t) : mode === 'speak' ? VOICE12.her(t) : 0; lv += (say - lv) * (1 - Math.exp(-dt * (say > lv ? 16 : 7))); acc += dt; while (acc > 1 / 60) { past[head] = lv; head = (head + 1) % 64; acc -= 1 / 60 } },
    draw(g, x, y, size) { const T = RG15.think, W = RG15.work, L = RG15.listen, S = RG15.speak, k = t % RG15.hand.EVERY, knock = w.hand * RG15.hand.KNOCK * (Math.exp(-((k - .18) ** 2) / .006) + .7 * Math.exp(-((k - .46) ** 2) / .008)), R = size * RG15.R * (1 + .022 * Math.sin(t * 1.2) + knock + w.speak * S.SWELL * lv), h1 = t / T.ROUND * 6.2832, h2 = t / W.ROUND * 6.2832
      for (let i = 0; i < 12; i++) { const a = i / 12 * 6.2832 + spin, c = Math.cos(a), s = Math.sin(a), up = Math.abs(Math.atan2(c, s)) / Math.PI, back = (((h1 - a) % 6.2832) + 6.2832) % 6.2832, tail = Math.max(Math.exp(-back / .95), Math.exp(-((6.2832 - back) ** 2) * 7)), soft = ((1 + Math.cos(h2 - a)) / 2) ** 1.6, v = past[(head - 1 - Math.round(up * L.UP * 60) + 128) % 64]
        const light = w.idle * RG15.idle.LIGHT + w.hand * .94 + w.think * (T.LOW + (1 - T.LOW) * tail) + w.work * (W.LOW + (1 - W.LOW) * soft) + w.listen * (.76 + .24 * v) + w.speak * (.8 + .2 * lv), r = R * (1 + w.think * T.OUT * tail + w.listen * L.OUT * v + w.speak * S.WAVE * Math.sin(3 * a - t * 3.1) * (.35 + lv)), d = size * RG15.DOT * (1 + w.think * T.BIG * tail + w.work * W.BIG * soft + w.listen * .22 * v + w.speak * .18 * lv)
        g.globalAlpha = clamp(light, 0, 1); g.beginPath(); g.arc(x + c * r, y + s * r, d, 0, 6.2832); g.fill() } g.globalAlpha = 1 } } }
/** Her ring as a sign. It keeps living while its mode changes: el._ring.set('think') */
const ring15 = (mode) => (s) => `<i class="rg15" data-ring="${mode}" style="width:${s}px;height:${s}px"></i>`
const rings15 = (root) => root.querySelectorAll('.rg15').forEach((el) => { if (el._ring) return; const s = parseFloat(el.style.width), e = (el._ring = engine15(el.dataset.ring)), cv = document.createElement('canvas'), g = cv.getContext('2d'), B = s * 1.5; cv.style.cssText = `position:absolute;left:${-s / 4}px;top:${-s / 4}px;width:${B}px;height:${B}px`; el.append(cv); loop7(cv, (t, dt) => { e.step(dt); const d = Math.min(3, (devicePixelRatio || 1) * 1.5), px = Math.round(B * d); if (cv.width !== px) cv.width = cv.height = px; g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, B, B); g.fillStyle = getComputedStyle(el).color; e.draw(g, B / 2, B / 2, s) }) })
