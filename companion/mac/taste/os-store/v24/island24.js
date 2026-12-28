// Version 24, second list: the island at the top as one liquid that never cuts (890 to 893).
//   const s = isle24(p)      s.says('Thinking', 'think' | 'listen' | 'speak' | 'load' | 'flower')   another word and sign: its width goes on one spring, the old word goes as the new one comes, the ring is one ring
//                            s.f the flower; s.steps(marks) what stands in it when it is open; s.m.k how far it is open, 0 to 1; s.opens(on, speed)
'use strict'
const isle24 = (p, { open = false } = {}) => {
  const L = p.L, w = words24(L.inn, 'iw24', ''), sign = words24(w, 'sg24', ''), ring = her23(p, [0, 0, 26]), f = bloom24(sign, { x: 0, y: 1, side: 25, small: true }); sign.append(ring.el); const rs = parseFloat(ring.el.style.width); ring.el.style.left = ring.el.style.top = -rs / 2 + 'px'
  const body = words24(L.inn, 'ib24', ''), S = open ? steps24(body, 66, { size: 20, gap: 16 }) : [], key = open ? her23(p, [180, 0, 44]) : null; if (key) { body.append(key.el); key.set('idle'); body.style.height = '340px'; L.clip = body } const FULL = open ? 66 + S.length * 36 + 72 : 48
  let now = null, is = '', m = null; m = moves22({ b: 0, half: 60, k: 0 }, () => m && lay()).fine('b', 'k')
  function lay() { const b = clamp(m.b, 0, 1.1), k = clamp(m.k, 0, 1.06), wide = smooth19(0, .46, k), half = mix(m.half, 226, wide), H = 48 * b + (FULL - 48) * k, hill = 30 * smooth19(.22, .95, k), r = mix(24, 46, wide)
    if (b < .02) { L.draw([]); w.style.visibility = 'hidden'; return } w.style.visibility = ''
    const at = (x) => { const u = clamp(Math.abs(x - 180) / 150, 0, 1), c = 1 - u * u * (3 - 2 * u); return H - hill + hill * c }, box = pill19(180, (H - hill) / 2 - 40, 2 * half * Math.min(1, .3 + .7 * b), H - hill + 80, r, 2.3)
    L.draw([{ ...edge19('top', () => 0, 2), k: 1 }, { ...box, k: 14 * (1 - wide) + 2, far: 14 * (1 - wide) + 2 }, k > .2 ? { ...edge19('top', at, FULL + 20), k: 4, far: 4 } : null])
    const mid = 6 + m.half / 2, o = smooth19(.6, 1, b); sign.style.transform = `translate(${mix(180 + mid, 336 - 14, wide).toFixed(2)}px, 24px)`; sign.style.opacity = o; w.querySelectorAll('span').forEach((e) => { e.style.left = mix(180 - mid - e.w / 2, 24, wide).toFixed(2) + 'px' })
    if (open) { const q = smooth19(.35, .78, k); body.style.opacity = q; body.style.visibility = q > .01 ? '' : 'hidden'; key.el.style.top = FULL - 60 - 33 + 'px'; key.el.style.opacity = q } }
  const api = { w, f, m, ring, key, S, FULL, says(word, how, lit = true) {
    if (word !== is) { const old = now; if (old) { old.classList.remove('on'); setTimeout(() => old.remove(), 260) } const e = document.createElement('span'); e.innerHTML = `<b style="font-weight:400" class="${lit ? 'sh24' : ''}">${word}</b>`; w.append(e); e.w = e.offsetWidth; now = e; is = word; e.offsetTop; e.classList.add('on'); m.to({ half: 12 + 16 + e.w + 18 }, [.42, 1]) }
    const flower = how === 'flower'; if (!flower) ring.set(how); f.el.style.opacity = flower ? 1 : 0; f.el.style.scale = 1; ring.el.style.opacity = flower ? 0 : 1; ring.el.style.scale = flower ? .3 : 1; lay() },
    comes(on = true) { m.to({ b: on ? 1 : 0 }, [.42, on ? .86 : 1]) }, opens(on, v = 0) { m.to({ k: on ? 1 : 0 }, [.46, 1], { k: v }) } }
  return api
}
const wait24 = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1)))

/* 890: Building, in balance */
const isle24build = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p); let end = false
  ;(async () => { while (!end) { s.f.set(0); s.says('Building', 'flower'); s.comes(); if (still) { s.m.set({ b: 1 }); s.f.set(.8); return } await wait24(.5); s.f.to(1, 7); await wait24(7.4); s.says('Ready', 'flower', false); await wait24(1.8); s.comes(false); await wait24(1.2) } })(); return () => { end = true } }
/* 891: from one word to the next */
const isle24words = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p), W = [['Listening', 'listen'], ['Thinking', 'think'], ['Reading', 'load'], ['Building', 'flower'], ['Connecting', 'load'], ['Speaking', 'speak']]; let end = false, i = 0
  s.comes(); (async () => { while (!end) { const [w, h] = W[i++ % W.length]; s.says(w, h); if (h === 'flower') { s.f.set(0); s.f.to(.7, 2.4) } if (still) { s.m.set({ b: 1 }); return } await wait24(2.4) } })(); return () => { end = true } }
/* 892: pulled, it is all of the edge; pushed, it is the island again. A finger has it at any moment */
const isle24open = (root) => { const p = phone23(root, { page: 'home', dark: false }), s = isle24(p, { open: true }), n = s.S.length, grab = words24(p.dev, 'gr24', ''); let on = false, from = 0
  const marks = (d) => s.S.forEach((e, i) => e.mark(i < d ? 'ok' : i === d ? 'now' : 'dot')); marks(1); s.says('Building', 'flower'); s.comes(); s.f.set(.35); if (still) { s.m.set({ b: 1, k: 1 }); marks(2) }
  const lay = () => { grab.style.height = on ? s.FULL + 'px' : '60px' }; lay(); const go = (to, v = 0) => { on = to; s.opens(to, v); lay() }
  finger19(p, grab, { slop: 5, down: () => { from = s.m.k }, move: (_, [, dy]) => { const k = from + dy / (s.FULL - 48); s.m.set({ k: k > 1 ? 1 + rubber22((k - 1) * 200, 90) / 200 : k < 0 ? 0 : k }) }, up: (_, { tap, v }) => { if (tap) return go(!on); const v1 = v[1] / (s.FULL - 48); go(s.m.k + v1 * .12 > .5, clamp(v1, -6, 6)) } })
  let d = 1; const t = still ? 0 : setInterval(() => { d = d % n + 1; marks(d); s.f.to(d / n * .96, 2) }, 3000 / (window.slow12 || 1))
  const stop = loop22(root, async (q) => { if (!on) await q.drag(p, [[180, 30], [182, 300]], .7); await q.wait(2.6); await q.drag(p, [[180, 262], [178, 14]], .6); await q.wait(1.4) }); return () => { clearInterval(t); stop() } }
/* 893: one line with her ring; it opens as one */
const line24one = (root) => {
  const { e, top } = talk24(root, { answer: 'An app that listens and tells you which bird it is. Four steps, about 6 minutes.' }), p = { s: e }, n = PLAN24.steps.length, y = top - 4, row = document.createElement('button'); row.style.cssText = `position:absolute;left:0;top:${y}px;width:360px;height:48px`; row.innerHTML = '<span style="position:absolute;left:56px;top:12px;white-space:nowrap" class="w"></span><span class="so24 c" style="position:absolute;right:44px;top:14px"></span><svg style="position:absolute;right:24px;top:18px" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="#9a9a9a" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path/></svg>'; e.append(row)
  const ring = her23(p, [34, y + 24, 25]); ring.set('build'); const room = document.createElement('div'); room.style.cssText = `position:absolute;left:0;top:${y + 48}px;width:360px;overflow:hidden;height:0`; e.append(room); const S = steps24(room, 6), H = 6 + n * 36 - 12 + 6, w = row.querySelector('.w'), c = row.querySelector('.c'), v = row.querySelector('path'); let is = false
  const m = moves22({ k: 0 }, (q) => { const k = clamp(q.k, 0, 1), d = 2.4 * (1 - 2 * k); v.setAttribute('d', `M1.200 ${6 - d}L6 ${6 + d} 10.800 ${6 - d}`); room.style.height = H * k + 'px'; room.style.opacity = clamp((k - .2) / .6, 0, 1) }).fine('k'); m.draw?.()
  row.onclick = () => { is = !is; m.to({ k: is ? 1 : 0 }, [.38, 1]) }
  const b = build24({ asks() { S.forEach((s) => s.mark('dot')); if (is) row.onclick() }, begins() {}, step(i) { S[i - 1]?.mark('ok'); S[i].mark('now'); w.innerHTML = `<span class="sh24">${PLAN24.does[i]}</span>`; c.textContent = `${i + 1} of ${n}`; if (i === 1 && !is) row.onclick(); if (i === 3 && is) row.onclick() }, done() { S.at(-1).mark('ok'); w.textContent = 'Birdsong is on Home'; c.textContent = '' } }, n); b.yes(); return () => b.stop()
}
