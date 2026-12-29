// Version 25: the island pulled down stands 8 from the glass at each side (901, 902); one movement: it gets wider and lower together, all the way, not first wide and then low. A step too long for one line has two.
// Her ring stands 28 under the last step. 903: while it builds the flower is drawn, stands, goes, and is drawn again
'use strict'
const LONG25 = 'Choose one die or two, and keep that for the next time'
const isle25 = (p, hill) => {
  const L = p.L, w = words24(L.inn, 'iw24', ''), sign = words24(w, 'sg24', ''), f = bloom24(sign, { x: 0, y: 1, side: 25, small: true }), body = words24(L.inn, 'ib24 ib25', ''), S = steps24(body, 0, { size: 20, gap: 16 }), key = her23(p, [180, 0, 40]); body.append(key.el); key.set('idle'); L.clip = body
  S[3].children[1].textContent = LONG25; let y = 64; S.forEach((s) => { s.style.top = y + 'px'; y += s.children[1].offsetHeight + 16 }); y -= 16; const RING = y + 28 + 20, FULL = RING + 20 + (hill ? 16 : 22), LOW = hill ? 22 : 0; body.style.height = FULL + 'px'; key.el.style.top = RING - 30 + 'px'
  const e = document.createElement('span'); e.innerHTML = '<b style="font-weight:400" class="sh24">Building</b>'; w.append(e); e.classList.add('on'); const word = e.offsetWidth, half0 = 12 + 16 + word + 18, mid = 6 + half0 / 2; let m = null
  m = moves22({ b: 0, k: 0 }, () => m && lay()).fine('b', 'k')
  function lay() { const b = clamp(m.b, 0, 1.1), k = clamp(m.k, 0, 1.08), u = clamp(k, 0, 1), wide = u * u * (3 - 2 * u) * .35 + u * .65, half = mix(half0, 172, wide), H = 48 * b + (FULL - LOW - 48) * k, r = mix(24, 31, u); if (b < .02) { L.draw([]); w.style.visibility = 'hidden'; return } w.style.visibility = ''
    const box = pill19(180, H / 2 - 40, 2 * half * Math.min(1, .3 + .7 * b), H + 80, r, 2.3), far = Math.min(122, half - 40), at = (x) => { const d = Math.abs(x - 180) / far; return d >= 1 ? -60 : H - 1 + (1 + LOW * smooth19(.2, 1, k)) * (1 - d * d * d * (d * (6 * d - 15) + 10)) }
    L.draw([{ ...edge19('top', () => 0, 2), k: 1 }, { ...box, k: mix(16, 10, u), far: mix(16, 10, u) }, hill && k > .2 ? { ...edge19('top', at, FULL + 20), k: 1, far: 1 } : null])
    const o = smooth19(.6, 1, b); sign.style.transform = `translate(${mix(180 + mid, 180 + half - 30, wide).toFixed(2)}px, 24px)`; sign.style.opacity = o; e.style.left = mix(180 - mid - word / 2, 180 - half + 20, wide).toFixed(2) + 'px'
    const q = smooth19(.25, .9, k); body.style.opacity = q; body.style.visibility = q > .01 ? '' : 'hidden'; body.style.transform = `translate(${(172 - half).toFixed(2)}px, ${(-10 * (1 - u)).toFixed(2)}px)`; key.el.style.translate = `${(half - 172).toFixed(2)}px 0` }
  return { S, f, m, FULL, opens: (on, v = 0) => m.to({ k: on ? 1 : 0 }, [on ? .5 : .44, 1], { k: v }) }
}
const open25 = (hill) => (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle25(p, hill), n = s.S.length, grab = words24(p.dev, 'gr24', ''); let on = false, from = 0
  const marks = (d) => s.S.forEach((e, i) => e.mark(i < d ? 'ok' : i === d ? 'now' : 'dot')); marks(1); s.f.set(.35); s.m.to({ b: 1 }, [.42, 1]); if (still) { s.m.set({ b: 1, k: 1 }); marks(2) }
  const size = () => { grab.style.height = on ? s.FULL + 'px' : '60px' }; size(); const go = (to, v = 0) => { on = to; s.opens(to, v); size() }
  finger19(p, grab, { slop: 5, down: () => { from = s.m.k }, move: (_, [, dy]) => { const k = from + dy / (s.FULL - 48); s.m.set({ k: k > 1 ? 1 + rubber22((k - 1) * 200, 90) / 200 : k < 0 ? 0 : k }) }, up: (_, { tap, v }) => { if (tap) return go(!on); const vy = v[1] / (s.FULL - 48); go(s.m.k + vy * .12 > .5, clamp(vy, -6, 6)) } })
  let d = 1; const t = still ? 0 : setInterval(() => { d = d % n + 1; marks(d); s.f.to(d / n * .96, 2) }, 3000 / (window.slow12 || 1))
  const stop = loop22(root, async (q) => { if (!on) await q.tap(p, 180, 26); await q.wait(2.6); await q.drag(p, [[180, 230], [178, 40]], .5); await q.wait(1.6); await q.drag(p, [[180, 26], [181, 220]], .6); await q.wait(2.4); await q.tap(p, 180, 26); await q.wait(1.6) }); return () => { clearInterval(t); stop?.() } }
const loop25 = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p); let end = false
  ;(async () => { s.says('Building', 'flower'); s.comes(); if (still) { s.m.set({ b: 1 }); s.f.set(1); return } await wait24(.4); while (!end) { s.f.el.style.opacity = 1; s.f.set(0); s.f.to(1, 3.2); await wait24(3.9); s.f.el.style.opacity = 0; await wait24(.34) } })(); return () => { end = true } }
