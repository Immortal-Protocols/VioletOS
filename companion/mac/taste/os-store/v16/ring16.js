// Version 16: Violet's ring is the real one again, small in a key and large on her page: hundreds of fine grains on a circle, each on its own slow way (../ring.js, the
// Mac companion's, the same as the phone's faceplate/ring.rs). In a key one soft bright arc goes round once every 2.6 s. (Version 11 to 15: twelve even dots. "It's not the real Violet OS ring.")
'use strict'
const MODES16 = { work: 'build', ask: 'hand' }
const drawn16 = (e, g, x, y, size, colour, alpha = 1) => e.draw(g, x, y, size, colour, { alpha, fine: size <= 44 ? .8 : Math.min(1, .8 + .2 * (size - 44) / 46), grain: 2.1 - .65 * clamp((size - 48) / 42, 0, 1) })
/** Her ring in a box of 164: size and voice may change, and it lives as long as it is seen */
const ringIn16 = (host, s = 164, { points = 120 } = {}) => { const cv = document.createElement('canvas'), g = cv.getContext('2d'), e = ringEngine(points), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); cv.className = 'zrin'; cv.style.cssText = `position:absolute;left:0;top:0;width:${s}px;height:${s}px;pointer-events:none`; cv.width = cv.height = Math.round(s * D); host.prepend(cv)
  const r = { e, size: s, voice: null, mode: (m) => e.set(MODES16[m] || m) }; loop7(cv, (t, dt) => { if (r.voice) e.push(r.voice(t)); e.step(dt); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, s, s); drawn16(e, g, s / 2, s / 2, r.size, getComputedStyle(cv).color || '#fff') }); return r }
/** Her ring as a sign, `s` across: sign(html), then rings16(root) brings them to life */
const ring16 = (mode) => (s) => `<i class="rg16" data-ring="${mode}" style="width:${s}px;height:${s}px"></i>`
const rings16 = (root) => root.querySelectorAll('.rg16').forEach((el) => { if (el._r) return; el._r = ringIn16(el, parseFloat(el.style.width), { points: 90 }); el._r.mode(el.dataset.ring) })
