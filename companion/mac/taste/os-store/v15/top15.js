// Version 15: what the top says (418 to 425), and deleting (429). A sign stands on the black as it is: no grey box round it anywhere. Nothing counts down.
'use strict'

/* ================================================================== WHAT IS SAID */
const barsLife15 = (c, level) => { const b = [...c.querySelectorAll('.bs15 i')]; if (b.length) loop7(b[0].parentElement, (t) => { const l = level(t); b.forEach((e, i) => (e.style.transform = `scaleY(${(.22 + .78 * l * (.5 + .5 * Math.sin(t * 7 + i * 1.9))).toFixed(3)})`)) }) }
const beat15 = (t) => .35 + .65 * Math.abs(Math.sin(t * 4.1) * Math.sin(t * 1.7))
const SAY15 = {
  timer: (o) => ({ size: 'small', sign: lineS('timer', .72), fig: '2:39', figW: 30, words: ['Tea'], end: '2:39', endW: 30, ...o }),
  music: (o) => ({ size: 'small', sign: bare15('music', 1), fig: BARS15, figW: 24.5, words: ['Tin roof'], life: (c) => barsLife15(c, beat15), ...o }),
  phones: (o) => ({ size: 'small', sign: lineS('phones', .72), fig: '80 %', ...o }),
  charge: (o) => ({ size: 'small', sign: lineS('bolt', .72), fig: '62 %', ...o }),
  done: (t, sign = () => check12(22)) => ({ size: 'small', sign, fig: t, stay: 1.7 }),
  undo: (name, sign, back) => ({ sign: bare15(sign), words: [name, 'Deleted'], bar: true, stay: CASES12.UNDO, end: { text: 'Undo', tap: (e) => { back?.(); e.show(SAY15.done('Back', bare15(sign, 1))) } } }),
  mic: (o = {}) => ({ sign: bare15('recorder', 1), words: ['Recorder wants to use the microphone'], keys: [{ text: 'Not now', tap: o.no }, { text: 'Allow', main: true, tap: o.yes }] }),
  ask: (o = {}) => ({ sign: faceS('Mara'), words: ['Send this to Mara?', 'I am on my way. Keep a chair free, it will be about nine.'], keys: [{ text: 'No' }, { text: 'Send', main: true, tap: o.send }] }),
}
const homePiece15 = (root, o = {}, apps) => { const p = phone12(root, home12(apps), { dark: false, edge: o }); homeOpens12(p); return p }

/* ================================================================== 418, 419: her word */
const words15 = (how) => (root) => { const p = homePiece15(root, { words: how }), e = p.edge, L = [HER15.listening, HER15.thinking, HER15.speaking, HER15.making], say = (i) => e.show(L[i]()); p.dev.go12 = { p, e, say }
  play12(root, p.dev, async (w) => { say(0); await w(3.4); say(1); await w(3.4); say(2); await w(3.6); say(3); await w(3); e.hide(); await w(1.4) }, { reset: () => e.hide(), rest: () => !e.now }) }

/* ================================================================== 420: two things at once, as in 339 */
const two15 = (root) => { const p = homePiece15(root), e = p.edge; let left = 161; const fig = (c = 't') => `<span data-${c}>${clock12(left)}</span>`, timer = () => SAY15.timer({ fig: fig(), end: fig() }), make = () => HER15.making({ tap: undefined }); loop7(p.$('.zhome'), (t, dt) => { left = left > 1 ? left - dt : 161; const x = e.card?.querySelector('[data-t]'); if (x) x.textContent = clock12(left) }); p.dev.go12 = { p, e, timer, make }
  play12(root, p.dev, async (w, h) => { await w(.3); e.show(timer()); await w(2.2); e.both(make()); await w(3.2); await h.tap(root.querySelector('.tw15 button')); await w(3); await h.tap(root.querySelector('.tw15 button')); await w(2.6); e.alone(); e.show(make()); await w(2); e.hide(); await w(1.2) }, { reset: () => e.hide() }) }

/* ================================================================== 421: what is only a sign and a figure */
const small15 = (root) => { const p = homePiece15(root), e = p.edge, big = { timer: () => ({ sign: lineS('timer', .72), words: ['Tea', '2:39 left'], end: { text: 'Stop' }, bar: true }), music: () => ({ sign: bare15('music'), words: ['Tin roof', 'Side A'], end: { text: 'Pause' }, bar: true }) }, L = ['timer', 'music', 'phones', 'charge'], say = (n) => e.show(SAY15[n]({ tap: big[n] ? () => { const s = big[n](); s.tap = () => say(n); s.end.tap = () => say(n); e.show(s) } : undefined })); p.dev.go12 = { p, e, say }
  play12(root, p.dev, async (w, h) => { for (const n of L) { say(n); await w(2.2); if (n === 'timer' || n === 'music') { await h.tap(e.grip); await w(2.2); await h.tap(e.grip, { dy: -20 }); await w(1.4) } } e.hide(); await w(1.3) }, { reset: () => e.hide(), rest: () => !e.now }) }

/* ================================================================== 422: undo. No line runs out; it simply goes after a while */
const undo15 = (root) => { const p = phone12(root, home12([HOME12[0], TIDE12, ...HOME12.slice(1)]), { dark: false, edge: {} }), e = p.edge, h = homeLive12(p), gone = () => { h.remove('Tide Table'); e.show(SAY15.undo('Tide Table', 'tide', () => h.put(TIDE12, 1))) }; h.onput = (t) => press12(t, { tap: () => p.goApp(t) }); homeOpens12(p); p.dev.go12 = { p, e, h, gone }
  play12(root, p.dev, async (w, hand) => { await w(.5); gone(); await w(2.8); await hand.tap(e.card?.querySelector('[data-end]')); await w(3); gone(); await w(6.2); h.put(TIDE12, 1); await w(1.2) }, { reset: () => { e.hide(); h.put(TIDE12, 1) } }) }

/* ================================================================== 423: a question */
const asks15 = (root) => { const p = phone12(root, thread12(THREAD12), { dark: false, edge: {} }), e = p.edge, T = 'I am on my way. Keep a chair free, it will be about nine.', wipe = () => { const l = p.$('.zth .ls'); while (l.children.length > 3) l.lastElementChild.remove(); [...l.children].forEach((c) => (c.style.transform = '')) }
  const mic = () => e.show(SAY15.mic({ no: () => e.hide(), yes: () => e.show({ size: 'small', sign: bare15('recorder', 1), fig: BARS15, figW: 24.5, stay: 2.6, life: (c) => barsLife15(c, VOICE12.you) }) })), send = () => e.show(SAY15.ask({ send: () => { e.show(SAY15.done('Sent')); sent12(p, T, [265, 204]) } })); p.dev.go12 = { p, e, mic, send }; presses12(root, '[data-send]', () => 0)
  play12(root, p.dev, async (w, h) => { await w(.5); mic(); await w(3); await h.tap(e.card?.querySelector('[data-key="1"]')); await w(3.4); send(); await w(3); await h.tap(e.card?.querySelector('[data-key="1"]')); await w(3.2); wipe() }, { reset: () => { e.hide(); wipe() }, rest: () => !e.now }) }

/* ================================================================== 424: Violet works. Her ring is the ring; touched, her steps */
const work15 = (root) => { const p = phone12(root, home12([['Tide Table', () => fl11(52)], ...HOME12]), { dark: false, edge: {} }), e = p.edge; let share = .3, on = true, big = false
  const at = () => Math.min(3, Math.floor(share * 4)), pc = () => `${Math.round(share * 100)} %`, left = () => { const m = Math.ceil((1 - share) * 5); return `${pc()}, ${m} ${m === 1 ? 'minute' : 'minutes'} left` }, mark = (i, old) => (i < at() ? check12(18, old) : i === at() ? DOTS12 : ''), rows = () => STEPS12.map((t, i) => `<div class="${i <= at() ? 'now' : ''}"><span class="m">${mark(i, true)}</span><span>${t}</span></div>`).join('')
  const bead = () => { big = false; e.show(HER15.making({ end: `<span data-pc>${pc()}</span>`, tap: card, pull: () => spec() })) }, card = () => e.show(spec()), stop = () => { on = false; e.show({ sign: ring15('idle'), words: ['Stopped', 'Nothing on your phone has changed.'], stay: 2.6 }) }
  const spec = () => { big = true; return { size: 'card', sign: ring15('work'), words: ['Tide Table', left()], end: { text: 'Stop', tap: stop }, more: `<div class="zst">${rows()}</div>`, moreH: 4 * CASES12.STEPS.ROW, tap: bead } }
  let was = at(); loop7(p.$('.zhome'), (t, dt) => { if (!on) return; share = Math.min(1, share + dt / 26); const c = e.card, n = c?.querySelector('[data-pc]'), l2 = c?.querySelector('[data-line2]'); if (n) n.textContent = pc(); if (l2 && big) l2.textContent = left(); if (at() !== was && c) { was = at(); c.querySelectorAll('.zst > div').forEach((x, i) => { const m = x.querySelector('.m'); if (i === was - 1) m.innerHTML = check12(18); if (i === was) { x.className = 'now'; m.innerHTML = DOTS12; come12([m]) } }) } if (share >= 1) { on = false; e.show({ size: 'small', sign: bare15('tide', 1), fig: 'Ready', stay: 3 }) } })
  grows11(p.$('.fl11x'), () => share); homeOpens12(p, { 'Tide Table': () => (share < 1 && on ? card() : p.opens.open(p.$('[data-app="Tide Table"]'), 'Tide Table')) }); const again = () => { share = .3; was = at(); on = true; bead() }; again(); p.dev.go12 = { p, e, card, bead, stop, set share(v) { share = v } }
  play12(root, p.dev, async (w, h) => { await w(1.8); await h.tap(e.grip); await w(5.4); await h.drag(e.grip, [180, 40], .4, { from: [180, 150], thrown: true }); await w(.5); bead(); await w(2); share = Math.max(share, .93); await w(5); again() }, { reset: again }) }

/* ================================================================== 425: a message; touched, one can answer */
const message15 = (root) => { const p = homePiece15(root), e = p.edge, first = () => e.show({ sign: faceS('Mara'), words: ['Mara', 'Are you still coming tonight?'], bar: true, stay: 5, tap: more, pull: () => full() }), full = () => ({ sign: faceS('Mara'), words: ['Are you still coming tonight?'], keys: [{ text: 'No' }, { text: 'Yes', main: true, tap: (x) => x.show(SAY15.done('Sent')) }] }), more = () => e.show(full()); p.dev.go12 = { p, e, first, more }
  play12(root, p.dev, async (w, h) => { await w(.4); first(); await w(2.8); await h.tap(e.grip); await w(2.6); await h.tap(e.card?.querySelector('[data-key="1"]')); await w(3.2) }, { reset: () => e.hide(), rest: () => !e.now }) }

/* ================================================================== 429: deleting. The sign stands free in the box, twice as large as before */
const ask15 = (p, o) => { const b = askBox12(p, { ...o, sign: () => `<span class="br15" style="width:64px;height:64px">${M7(o.sign, 64)}</span>` }); b.el.classList.add('dl15'); return b }
const deletes15 = (root) => { const p = phone12(root, home12(DELAPPS12), { dark: false, edge: {} }), e = p.edge, h = homeLive12(p); let last = null
  const gone = (n) => { last = [DELAPPS12.find((a) => a[0] === n), h.index(n)]; h.remove(n); e.show(SAY15.undo(n, signOf12(n), () => h.put(last[0], last[1]))) }, ask = (n) => ask15(p, { title: `Delete ${n}?`, line: lineOf12(n), sign: signOf12(n), done: () => gone(n) })
  homeOpens12(p, {}, { bind: false }); const wire = (t) => press12(t, { tap: () => p.goApp(t), hold: () => { const n = t.dataset.app; tileMenu12(p, t, [['Change with Violet', 'voice', () => p.goApp(t, '@agent')], ['Add to the store', 'share', () => p.goApp(t, '@add')], ['Delete', 'trash', () => ask(n)]]) } }); h.onput = wire; p.$$('.zt').forEach(wire); p.dev.go12 = { p, e, h, ask, gone }; const back = () => { if (last && !h.has(last[0][0])) h.put(last[0], last[1]) }
  play12(root, p.dev, async (w, hand) => { await w(.4); await hand.tap(h.tile('Music'), { hold: .62 }); await w(1); await hand.tap(root.querySelector('.ztm .zr:last-child')); await w(2); await hand.tap(root.querySelector('[data-del]')); await w(3.2); await hand.tap(e.card?.querySelector('[data-end]')); await w(2.4); back() }, { reset: () => { e.hide(); back() } }) }
