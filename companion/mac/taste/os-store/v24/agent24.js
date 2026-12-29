// Version 24: a plan in the talk, and the flower that grows while it is built (860 to 869); what else she shows of her work (870 to 879). The flower itself: v24/flower24.js; the light through a word: .sh24.
//   const f = bloom24(host, { x, y, side, small, ink, width })   the flower, its middle there: f.to(far, seconds) grows on, f.set(far), f.waits(on), f.at; it lives by itself
//   const t = talk24(root, { ask, answer })                      her page with what was asked and her answer: t.p, t.e (put things in there), t.top (where what comes next begins)
//   PLAN24                                                       the plan every piece shows: { title, minutes, steps, does }
'use strict'
const PLAN24 = { title: 'Birdsong', ask: 'I want to know which bird is singing', answer: 'An app that listens and tells you. I would build it like this:', minutes: 6, steps: ['Listen with the microphone', 'Tell one bird from another', 'Show it on a quiet page', 'Keep the birds you heard'], does: ['Listening to the room', 'Learning the birds', 'Drawing the page', 'Making a place to keep them'] }
const bloom24 = (host, { x, y, side, small = false, ink = '#fff', width, far = 0 } = {}) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.min(3, (window.devicePixelRatio || 1) * 2), S = side * 1.24
  c.width = c.height = S * D; c.className = 'fl24'; c.style.cssText = `left:${x - S / 2}px;top:${y - S / 2}px;width:${S}px;height:${S}px`; host.append(c)
  let k = far, from = far, goal = far, t0 = 0, all = 0, calm = 0, wait = false, raf = 0, last = 0, w = 0, seen = true
  const pen = width ?? (small ? clamp(1.5 + (side - 20) * .022, 1.3, 2.2) : clamp(side * .0145, 1.8, 3)), high = small ? side * .96 - pen : side * .86, foot = S / 2 + (small ? side * .48 - pen / 2 : side * .45)
  const draw = () => { g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, S, S); g.globalAlpha = 1 - calm * .5; flower24(g, k, { x: S / 2, y: foot, high, width: pen, ink, t: w, small, wind: still ? 0 : 1 - .7 * calm }); g.globalAlpha = 1 }
  const frame = (now) => { raf = 0; if (!c.isConnected && last) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; w += dt * (1 - .6 * calm); calm += ((wait ? 1 : 0) - calm) * (1 - Math.exp(-dt * 6)); if (all) { t0 += dt; const u = Math.min(1, t0 / all); k = from + (goal - from) * (u * u * (3 - 2 * u)); if (u >= 1) all = 0 } draw(); if (!still && seen) raf = requestAnimationFrame(frame) }
  const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !raf) { last = 0; raf = requestAnimationFrame(frame) } }); io.observe(c); raf = requestAnimationFrame(frame)
  return { el: c, get at() { return k }, set(v) { k = goal = v; all = 0; draw() }, to(v, s = 2) { if (still) return this.set(v); from = k; goal = v; t0 = 0; all = s }, waits(v) { wait = v } }
}
const words24 = (host, cls, html, css) => { const e = document.createElement('div'); e.className = cls; e.innerHTML = html; if (css) e.style.cssText = css; host.append(e); return e }
const talk24 = (root, { ask = PLAN24.ask, answer = PLAN24.answer, field = true } = {}) => {
  const p = phone23(root, { page: '<div class="tk24"></div>', dark: true }), e = p.s.querySelector('.tk24'); p.s.style.background = '#000'
  words24(e, 'me24', ask, 'top:64px'); const an = words24(e, 'an24 go24', answer, 'top:148px'); if (field) field23(p, { one: true, model: '6.2 Sol' })
  return { p, e, an, top: 148 + 48 + 12 }
}
const mark24 = { n: (i) => i + 1, dot: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#5c5c5c" stroke-width="1.7"><circle cx="10" cy="10" r="7.200"/></svg>', now: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#fff" stroke-width="1.7"><circle cx="10" cy="10" r="7.200" stroke="#5c5c5c"/><circle cx="10" cy="10" r="2.600" fill="#fff" stroke="none"/></svg>', ok: '<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4.600 10.600 8.400 14.200 15.600 6.200"/></svg>' }
/** The build of a plan, told to a piece: on.asks(), on.begins(), on.step(i, far), on.done(); it runs by itself when somebody says yes, and begins anew after a while */
const build24 = (on, n, { each = 2.6 } = {}) => {
  let run = 0; const sleep = (s, me) => new Promise((y, no) => setTimeout(() => (me === run ? y() : no()), s * 1000 / (window.slow12 || 1)))
  const b = { stop() { run++ }, asks() { run++; on.asks() }, async yes() { const me = ++run; try { on.begins(); await sleep(.5, me); for (let i = 0; i < n; i++) { on.step(i, (i + 1) / n, each); await sleep(each, me) } on.done(); await sleep(4.2, me); b.asks(); b.shows() } catch {} }, async shows(s = 2.4) { if (still) return; const me = run; try { await sleep(s, me); b.yes() } catch {} } }
  on.asks(); b.shows(); return b
}
const steps24 = (e, y, { gap = 12, size = 24 } = {}) => PLAN24.steps.map((s, i) => { const q = words24(e, 'st24', `<i>${mark24.n(i)}</i><span>${s}</span>`, `top:${y + i * (size + gap)}px`); q.mark = (m) => { q.firstChild.innerHTML = typeof mark24[m] === 'function' ? mark24[m](i) : mark24[m]; q.classList.toggle('ok', m === 'ok'); q.children[1].classList.toggle('sh24', m === 'now') }; return q })
const keys24 = (e, y, a, b, yes, no) => { const k = words24(e, 'ky24 go24', `<button class="g">${b}</button><button class="wh24">${a}</button>`, `top:${y}px`); k.children[1].onclick = yes; k.children[0].onclick = no || (() => {}); return k }

/* 860: the list that was asked about is the list that is worked off; the flower stands under it, where the keys were */
const ticks24 = (root) => {
  const { e, top } = talk24(root), S = steps24(e, top), n = S.length, y = top + n * 36 + 8
  const about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y}px`), f = bloom24(e, { x: 180, y: y + 98, side: 168 }), left = words24(e, 'an24 so24 go24 off', '', `top:${y + 190}px;text-align:center`)
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); about.classList.remove('off'); keys?.classList.remove('off'); left.classList.add('off') }, begins() { S.forEach((s) => s.mark('dot')); keys?.classList.add('off'); about.classList.add('off'); left.classList.remove('off') },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s); left.textContent = `About ${[5, 4, 2, 1][i]} minute${i === 3 ? '' : 's'} left` }, done() { S.at(-1).mark('ok'); f.to(1, .5); left.textContent = 'Birdsong is on Home' } }, n)
  keys = keys24(e, y + 40, 'Build it', 'Change', () => b.yes()); keys?.classList.remove('off'); return () => b.stop()
}
/* 861: flower and steps beside each other: as high as each other, each petal a step */
const beside24 = (root) => {
  const { e, top } = talk24(root), n = PLAN24.steps.length, S = steps24(e, top, { gap: 16 }), y = top + n * 40
  const f = bloom24(e, { x: 66, y: top + 71, side: 140 }), about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y + 4}px`)
  const wide = moves22({ k: 0 }, (m) => S.forEach((s) => { s.style.left = 24 + 108 * m.k + 'px'; s.style.width = 312 - 108 * m.k + 'px'; s.children[1].style.marginLeft = 32 - 8 * m.k + 'px'; s.children[1].style.fontSize = m.k > .5 ? '14px' : ''; s.children[1].style.lineHeight = '24px'; s.children[1].style.whiteSpace = 'nowrap' }))
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); wide.to({ k: 0 }, [.4, 1]); keys?.classList.remove('off'); about.textContent = `About ${PLAN24.minutes} minutes`; about.style.left = '24px' }, begins() { S.forEach((s) => s.mark('dot')); wide.to({ k: 1 }, [.45, 1]); keys?.classList.add('off'); about.textContent = '' },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s) }, done() { S.at(-1).mark('ok'); f.to(1, .5) } }, n)
  keys = keys24(e, y + 44, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}
/* 862: one line. It says what she does now; touched it opens to all of them */
const line24s = (root) => {
  const { e, top } = talk24(root, { answer: 'An app that listens and tells you which bird it is. Four steps, about 6 minutes.' }), n = PLAN24.steps.length
  const row = document.createElement('button'); row.className = 'li24 go24'; row.style.top = top - 4 + 'px'; row.innerHTML = '<span style="position:absolute;left:56px;top:20px;white-space:nowrap" class="w"></span><span class="so24 c" style="position:absolute;right:36px;top:22px"></span><svg style="position:absolute;right:14px;top:26px" width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="#9a9a9a" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4 6 8 10 4"/></svg>'; e.append(row)
  const f = bloom24(row, { x: 30, y: 32, side: 40, small: true }), w = row.querySelector('.w'), c = row.querySelector('.c'), v = row.querySelector('svg'), S = steps24(e, top + 72)
  const open = moves22({ k: 0 }, (m) => { v.style.transform = `rotate(${180 * m.k}deg)`; S.forEach((s, i) => { const k = clamp(m.k * 1.3 - i * .1, 0, 1); s.style.opacity = k; s.style.transform = `translateY(${(-14 * (1 - k)).toFixed(1)}px)` }) }); let is = false
  row.onclick = () => { is = !is; open.to({ k: is ? 1 : 0 }, [.36, 1]) }
  let keys = null
  const b = build24({ asks() { S.forEach((s) => s.mark('n')); f.set(0); row.classList.add('off'); keys?.classList.remove('off'); is = false; open.to({ k: 0 }, [.3, 1]) }, begins() { S.forEach((s) => s.mark('dot')); row.classList.remove('off'); keys?.classList.add('off'); w.textContent = ''; c.textContent = '' },
    step(i, far, s) { S[i - 1]?.mark('ok'); S[i].mark('now'); f.to(far * .98, s); w.textContent = PLAN24.does[i]; w.classList.add('sh24'); c.textContent = `${i + 1} of ${n}`; if (i === 1 && !is) row.onclick(); if (i === 3 && is) row.onclick() }, done() { S.at(-1).mark('ok'); f.to(1, .5); w.classList.remove('sh24'); w.textContent = 'Birdsong is on Home'; c.textContent = '' } }, n)
  keys = keys24(e, top + 4, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}
/* 863: only the flower and what she does now; under it a line in as many parts as there are steps */
const large24 = (root) => {
  const { e, top } = talk24(root), n = PLAN24.steps.length, S = steps24(e, top), y = top + n * 36 + 8, f = bloom24(e, { x: 180, y: 330, side: 224 })
  const says = words24(e, 't20 go24 off', '', 'position:absolute;left:24px;width:312px;top:462px;text-align:center'), W = 200, bars = [...Array(n)].map((_, i) => { const w = (W - 4 * (n - 1)) / n, a = words24(e, 'bar24 go24 off', '', `left:${80 + i * (w + 4)}px;top:512px;width:${w}px;background:#2b2b2b;overflow:hidden`), q = words24(a, '', '', 'position:absolute;inset:0;background:#fff;border-radius:2px;transform-origin:0 50%;transform:scaleX(0)'); a.q = q; return a })
  const about = words24(e, 'an24 so24 go24', `About ${PLAN24.minutes} minutes`, `top:${y}px`), hide = (v) => { S.forEach((s) => { s.classList.add('go24'); s.classList.toggle('off', v) }); [says, ...bars].forEach((q) => q.classList.toggle('off', !v)); [keys, about].forEach((q) => q?.classList.toggle('off', v)) }
  let keys = null
  const b = build24({ asks() { hide(false); f.set(0); bars.forEach((q) => { q.q.style.transition = 'none'; q.q.style.transform = 'scaleX(0)' }) }, begins() { hide(true); says.textContent = ''; f.set(0) },
    step(i, far, s) { says.innerHTML = `<span class="sh24">${PLAN24.does[i]}</span>`; f.to(far * .98, s); bars[i].q.style.transition = `transform ${s}s linear`; bars[i].q.style.transform = 'scaleX(1)' }, done() { f.to(1, .5); says.textContent = 'Birdsong is on Home' } }, n)
  keys = keys24(e, y + 40, 'Build it', 'Change', () => b.yes()); return () => b.stop()
}

/* 864: a step pushed to the left is left out: it comes back to its place and is pale there; a touch brings it back. Nothing else on the page moves */
const push24 = (root) => {
  const { p, e, top } = talk24(root), H = 36, L = PLAN24.steps.map((s, i) => ({ s, i, out: false }))
  const number = () => { let n = 0; L.forEach((q) => { q.el.firstChild.textContent = q.out ? '–' : ++n }) }, turn = (q) => { q.out = !q.out; q.m.to({ o: q.out ? .34 : 1 }, [.22, 1]); number() }
  L.forEach((q) => { q.el = words24(e, 'st24', `<i></i><span>${q.s}</span>`, `top:${top + q.i * H}px`); const hit = words24(q.el, '', '', 'position:absolute;inset:-6px -24px'); q.m = moves22({ x: 0, o: 1 }, (m) => { q.el.style.transform = `translateX(${m.x.toFixed(1)}px)`; q.el.style.opacity = m.o.toFixed(3) }).fine('o')
    finger19(p, hit, { slop: 6, down: () => {}, move: (_, [dx]) => { const x = Math.min(0, dx); q.m.set({ x: x < -72 ? -72 - (-x - 72) * .35 : x }) }, up: (_, { tap, v }) => { if (tap) { if (q.out) turn(q); return } if (q.m.x <= -72 || v[0] < -420) { if (q.out || L.filter((o) => !o.out).length > 1) turn(q) } q.m.to({ x: 0 }, [.34, 1], { x: clamp(v[0], -900, 900) }) } }) })
  number(); words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${top + 4 * H + 8}px`); keys24(e, top + 4 * H + 48, 'Build it', 'Change', () => {})
  return loop22(root, async (t) => { await t.drag(p, [[250, top + 2 * H + 12], [130, top + 2 * H + 14]], .45); await t.wait(1.8); await t.tap(p, 150, top + 2 * H + 12); await t.wait(1.2) })
}
/* 868: held it goes with the finger, and the others make room */
const hold24 = (root) => {
  const { p, e, top } = talk24(root), H = 36, L = PLAN24.steps.map((s, i) => ({ s, i })); let order = [...L]
  L.forEach((q) => { q.el = words24(e, 'st24', `<i></i><span>${q.s}</span>`, `top:${top}px`); const hit = words24(q.el, '', '', 'position:absolute;inset:-6px -24px'); q.m = moves22({ y: q.i * H, up: 0 }, (m) => { q.el.style.transform = `translateY(${m.y.toFixed(1)}px) scale(${(1 + .04 * m.up).toFixed(4)})`; q.el.style.transformOrigin = '0 50%'; q.el.style.zIndex = m.up > .01 ? 2 : ''; L.forEach((o) => { if (o !== q && o.el) o.el.style.opacity = 1 - .5 * Math.max(...L.map((r) => (r === o ? 0 : r.m?.up || 0))) }) }).fine('up')
    let held = false, hold = 0, y0 = 0
    finger19(p, hit, { slop: 4, down: () => { held = false; y0 = q.m.y; hold = setTimeout(() => { held = true; q.m.to({ up: 1 }, [.24, .8]) }, 260 / (window.slow12 || 1)) }, move: (_, [dx, dy]) => { if (!held) { if (Math.abs(dy) > 8 || Math.abs(dx) > 8) clearTimeout(hold); return } q.m.set({ y: y0 + dy }); const to = clamp(Math.round((y0 + dy) / H), 0, order.length - 1), at = order.indexOf(q); if (to !== at) { order.splice(at, 1); order.splice(to, 0, q); lay(q) } }, up: () => { clearTimeout(hold); held = false; q.m.to({ up: 0, y: order.indexOf(q) * H }, [.3, .9]) } }) })
  const lay = (but) => order.forEach((q, i) => { q.el.firstChild.textContent = i + 1; if (q !== but) q.m.to({ y: i * H }, [.32, 1]) }); lay(); words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${top + 4 * H + 8}px`); keys24(e, top + 4 * H + 48, 'Build it', 'Change', () => {})
  return loop22(root, async (t) => { await t.drag(p, [[150, top + 2 * H + 12], [152, top + 10]], .9, .34); await t.wait(1.6); order = [...L]; lay() })
}
/* 866: a touch on a step says something about it: the field takes it up */
const say24 = (root) => {
  const { p, e, top } = talk24(root), S = steps24(e, top), wr = p.s.querySelector('.wr23'), y = top + S.length * 36 + 8; words24(e, 'an24 so24', `About ${PLAN24.minutes} minutes`, `top:${y}px`); keys24(e, y + 40, 'Build it', 'Change', () => {})
  const said = ['only when it is quiet', 'and show its picture', 'in large type', 'with the place and the day'], hint = wr.querySelector('em'), sp = wr.querySelector('span'), car = wr.querySelector('i'); let run = 0
  const none = () => { run++; hint.style.opacity = 1; sp.innerHTML = ''; car.style.opacity = 0; S.forEach((s) => { s.style.opacity = '' }) }
  const takes = async (i, types) => { none(); const me = run; hint.style.opacity = 0; car.style.opacity = 1; S.forEach((s, n) => { s.style.transition = 'opacity .2s'; s.style.opacity = n === i ? 1 : .35 }); sp.innerHTML = `<span style="color:#9a9a9a">${i + 1}. </span>`; if (!types) return; for (const c of said[i]) { await new Promise((r) => setTimeout(r, 55)); if (me !== run) return; sp.append(c) } }
  S.forEach((s, i) => { s.style.touchAction = 'manipulation'; s.addEventListener('click', (q) => { q.stopPropagation(); takes(i, true) }) }); e.addEventListener('click', none)
  return loop22(root, async (t) => { t.tap(p, 160, top + 48); takes(1, true); await t.wait(3.6); none(); await t.wait(.6) })
}
/* 867: it is done: the flower was whole, and is the app; the steps say how long each took */
const done24 = (root) => {
  const { e, an } = talk24(root, { answer: '' }), took = [70, 135, 90, 40], most = Math.max(...took), f = bloom24(e, { x: 180, y: 240, side: 190 }), tile = words24(e, '', '<svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4 13c3.500 0 5-1.500 6-4 .8-2.200 2.300-3.500 4.300-3.500 1.900 0 3.200 1.300 3.200 3L20 9.700l-2.500.9c0 4.200-2.700 7.400-7 7.400H7M10.500 18v2.500M13.500 17.400v3.100"/></svg>', 'position:absolute;left:125px;top:185px;width:110px;height:110px;border-radius:30px;corner-shape:superellipse(1.4);background:#232323;display:grid;place-items:center;opacity:0;transition:opacity .34s')
  an.remove(); const says = words24(e, 't20', '', 'position:absolute;left:24px;width:312px;top:356px;text-align:center'), key = keys24(e, 400, 'Open', 'Change it', () => {}), rows = PLAN24.steps.map((s, i) => { const r = words24(e, '', `<span style="position:absolute;left:24px;white-space:nowrap">${s}</span><span class="so24" style="position:absolute;right:24px;top:2px">${took[i] >= 60 ? Math.floor(took[i] / 60) + ' min ' : ''}${took[i] % 60 ? took[i] % 60 + ' s' : ''}</span>`, `position:absolute;left:0;right:0;top:${476 + i * 44}px;height:24px`); r.bar = words24(r, 'bar24', '', `top:28px;width:${(312 * took[i] / most).toFixed(1)}px;height:2px;border-radius:1px;background:#5c5c5c;transform:scaleX(0)`); return r })
  let end = false; const w = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1)))
  ;(async () => { while (!end) { f.el.style.opacity = 1; f.set(.72); tile.style.opacity = 0; says.innerHTML = '<span class="sh24">Making a place to keep them</span>'; key.classList.add('off'); rows.forEach((r) => { r.style.transition = 'none'; r.style.opacity = 0; r.bar.style.transition = 'none'; r.bar.style.transform = 'scaleX(0)' }); if (!still) await w(1); f.to(1, 1.6); if (!still) await w(2.6); f.el.style.transition = 'opacity .34s'; f.el.style.opacity = 0; tile.style.opacity = 1; says.textContent = 'Birdsong is on Home'; key.classList.remove('off'); rows.forEach((r, i) => { r.style.transition = 'opacity .3s'; r.style.opacity = 1; r.bar.style.transition = `transform .7s cubic-bezier(.2,.7,.2,1) ${i * .06}s`; r.bar.style.transform = 'scaleX(1)' }); if (still) return; await w(5) } })(); return () => { end = true }
}
/* 870: what she reads: the code as pages, a line of light in the one she reads; what she writes gets lines */
const pages24 = (root) => {
  const { e } = talk24(root, { answer: '' }), c = document.createElement('canvas'), g = c.getContext('2d'), D = 3, W = 312, H = 128, NAMES = ['main.rs', 'listen.rs', 'birds.rs', 'page.rs', 'look.rs', 'keep.rs', 'Cargo.toml', 'sounds.rs', 'list.rs', 'names.rs', 'draw.rs', 'tests.rs'], N = NAMES.length
  c.width = W * D; c.height = H * D; c.style.cssText = `position:absolute;left:24px;top:156px;width:${W}px;height:${H}px`; e.append(c); const says = words24(e, 'an24', '', 'top:304px'), more = words24(e, 'an24 so24', '', 'top:332px')
  const lines = (i) => [...Array(7)].map((_, l) => .35 + .65 * Math.abs(Math.sin(i * 7.300 + l * 2.700))), READS = 6, WRITES = [1, 3, 5]; let t = 0, last = 0, end = false, was = ''
  const frame = (now) => { if (end) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; t += dt; const R = READS * .8, all = R + WRITES.length * 1.8 + 2.4, T = still ? all - 1 : t % all; g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, W, H); let name = '', doing = ''
    for (let i = 0; i < N; i++) { const x = (i % 6) * 53.6 + .8, y = Math.floor(i / 6) * 68 + 2, w = 42, h = 56, k = i < READS ? clamp((T - i * .8) / .8, 0, 1) : 0, wi = WRITES.indexOf(i), kw = wi < 0 ? 0 : clamp((T - R - wi * 1.8) / 1.8, 0, 1); if (k > 0 && k < 1) { name = NAMES[i]; doing = 'Reading' } if (kw > 0 && kw < 1) { name = NAMES[i]; doing = 'Writing' }
      const now1 = (k > 0 && k < 1) || (kw > 0 && kw < 1); g.beginPath(); g.roundRect(x, y, w, h, 9); g.fillStyle = kw > 0 ? '#fff' : now1 ? '#2b2b2b' : '#171717'; g.fill()
      lines(i).forEach((v, l) => { const at = (l + .5) / 7, lit = clamp((k - at) * 7 + .5, 0, 1), wr = clamp(kw * 7 - l, 0, 1), Y = y + 10 + l * 6; g.fillStyle = kw > 0 ? '#d4d4d4' : `rgb(${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)} ${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)} ${mix(52, k < 1 && k > 0 && Math.abs(k - at) < .1 ? 255 : 130, lit)})`; g.fillRect(x + 8, Y, (w - 16) * v, 1.7); if (wr > 0) { g.fillStyle = '#000'; g.fillRect(x + 8, Y, (w - 16) * v * wr, 1.7) } }) }
    const s = doing ? `<span class="sh24">${doing} ${name}</span>` : 'Written'; if (s !== was) { was = s; says.innerHTML = s; more.textContent = doing === 'Reading' ? 'Six files so far' : 'Six read, three written' } if (!still) requestAnimationFrame(frame) }
  requestAnimationFrame(frame); return () => { end = true }
}

/* 875: the liquid at the top says Building. 876: pulled down it shows the steps */
const top24 = (p) => {
  const w = words24(p.L.inn, '', '<span></span>', 'position:absolute;left:0;top:0;width:360px;height:0;color:#fff;font:400 14px/20px var(--taste-sans);letter-spacing:-.0065em'), a = w.firstChild; a.style.cssText = 'position:absolute;top:15px;left:86px;white-space:nowrap'
  const f = bloom24(w, { x: 246, y: 25, side: 28, small: true }); let wide = 52; const m = moves22({ b: 0, h: 0 }, (m) => { const W = (2 * (180 - (158 - wide) + 16)) * Math.max(.2, clamp(m.b, 0, 1.2)) * (1 - m.h) + 326 * m.h, H = 50 * m.b + 166 * m.h; p.L.draw(m.b < .01 ? [] : [{ ...edge19('top', () => 0, 1), k: 1 }, { ...pill19(180, H / 2 - 30, W, H + 60, 25 + 7 * clamp(m.h, 0, 1), 2.4), k: 12, far: 12 }]); const o = smooth19(.6, 1, m.b); a.style.opacity = o; f.el.style.opacity = o; a.style.left = mix(158 - wide, 36, m.h) + 'px'; f.el.style.translate = `${54 * m.h}px 0`; w.style.setProperty('--h', m.h) })
  return { w, a, f, m, says(t, lit = true) { a.textContent = t; a.classList.toggle('sh24', lit); wide = Math.min(72, Math.max(46, a.offsetWidth)); m.draw?.() } }
}
const build24top = (open) => (root) => {
  const p = phone23(root, { page: 'home', dark: false }), T = top24(p), n = PLAN24.steps.length, S = open ? steps24(T.w, 66, { gap: 12 }) : []; S.forEach((s) => { s.style.left = '36px'; s.style.width = '290px'; s.firstChild.style.top = '0'; s.style.fontSize = '14px'; s.style.lineHeight = '20px' })
  let end = false; const w = (s) => new Promise((r) => setTimeout(r, s * 1000 / (window.slow12 || 1))), show = (v) => S.forEach((s, i) => { s.style.transition = 'opacity .2s'; s.style.transitionDelay = v ? .1 + i * .03 + 's' : '0s'; s.style.opacity = v ? 1 : 0 })
  show(false); const word = async () => { T.says('Building'); T.f.set(0); S.forEach((s) => s.mark('dot')); T.m.to({ b: 1 }, [.42, .84]) }
  ;(async () => { while (!end) { await word(); if (still) { T.f.set(.7); return } await w(.6); for (let i = 0; i < n && !end; i++) { S[i - 1]?.mark('ok'); S[i]?.mark('now'); T.f.to((i + 1) / n * .98, 2.2); if (open && i === 1) { T.m.to({ h: 1 }, [.42, .86]); show(true) } await w(2.2) } S.at(-1)?.mark('ok'); T.f.to(1, .4); await w(1); if (open) { show(false); T.m.to({ h: 0 }, [.36, 1]); await w(.5) } T.says('Ready', false); await w(2); T.m.to({ b: 0 }, [.34, 1]); await w(1.4) } })(); return () => { end = true }
}
/* 877: the words of the top edge with that light */
const words24top = (root) => {
  const p = phone23(root, { page: 'home', dark: false }), T = top24(p), W = ['Thinking', 'Connecting', 'Reading', 'Working', 'Loading']; T.f.el.style.display = 'none'; const r = her23(p, [246, 25, 28]); T.w.append(...p.s.querySelectorAll(':scope > canvas')); r.set('think'); let end = false, i = 0
  T.m.to({ b: 1 }, [.42, .84]); (async () => { while (!end) { T.says(W[i++ % W.length]); r.set?.(['think', 'load', 'think', 'build', 'load'][(i - 1) % 5]); if (still) return; await new Promise((q) => setTimeout(q, 2600)) } })(); return () => { end = true }
}

/* 880: the flower, large; a finger from side to side goes through its growing */
const flower24s = (root) => {
  const p = phone23(root, { page: '<div class="tk24"></div>', dark: true }), e = p.s.querySelector('.tk24'), f = bloom24(e, { x: 180, y: 330, side: 288 }), W = 264, bar = words24(e, 'bar24', '', `left:48px;top:560px;width:${W}px;background:#2b2b2b`), on = words24(e, 'bar24', '', `left:48px;top:560px;width:${W}px;transform:scaleX(0)`), hit = words24(e, '', '', 'position:absolute;left:24px;right:24px;top:180px;height:420px'); let held = false, end = false, k = 0, last = 0
  const lay = () => { f.set(k); on.style.transform = `scaleX(${k.toFixed(4)})` }; finger19(p, hit, { slop: 2, down: ([x]) => { held = true; k = clamp((x - 48) / W, 0, 1); lay() }, move: ([x]) => { k = clamp((x - 48) / W, 0, 1); lay() }, up: () => { held = false } })
  let t = 0; const frame = (now) => { if (end) return; const dt = clamp((now - (last || now)) / 1000, 0, .05) * (window.slow12 || 1); last = now; if (!held) { t = k >= 1 ? t + dt : 0; k = t > 2.6 ? 0 : Math.min(1, k + dt / 11); if (t > 2.6) t = 0; lay() } if (!still) requestAnimationFrame(frame) }; if (still) { k = 1; lay() } else requestAnimationFrame(frame); return () => { end = true }
}
/* 881: as a sign: every size it has, on black and on white */
const sizes24 = (root) => {
  root.innerHTML = '<div style="position:relative;width:560px;height:260px;border-radius:40px;overflow:hidden;background:linear-gradient(#000 50%, #fff 50%)"></div>'; const e = root.firstChild; [[22, 70], [28, 150], [40, 240], [56, 340], [84, 460]].forEach(([s, x], i) => { for (const [y, ink] of [[65, '#fff'], [195, '#000']]) { const f = bloom24(e, { x, y, side: s, small: s < 60, ink }); const go = () => { if (!f.el.isConnected) return; f.set(0); f.to(1, 7); setTimeout(go, 9000) }; still ? f.set(1) : setTimeout(go, 200 + i * 120) } })
}
