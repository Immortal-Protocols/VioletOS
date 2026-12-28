// Version 12: what the liquid says, case by case (330, 333 to 340). Each is only WHAT is to be shown; edge.js decides how.
'use strict'

/* ================================================================== THE NUMBERS */
const CASES12 = {
  STEPS: { ROW: 28, SIGN: 18, CHECK: 280 }, // a list of steps in a card: 28 a row; a check is drawn in 280 ms
  UNDO: 5.0, //          (s) so long one can take it back; the line under the words runs out evenly
  JUMP: { BY: 5, SPRING: [.34, .42] }, // it is there: the bead gives a small jump, 5 deeper, and swings once
  DONE: 1.5, //          (s) a word that only says it is done stays this long
}
/* ------------------------------------------------------------------ signs in it. A sign is a function of its size */
const ringS = (mode) => (s) => ring7(s, mode), faceS = (n) => (s) => face7(n, s), lineS = (n, k = .6) => (s) => sg12(n, s > 30 ? Math.round(s * k) : s), appS = (id) => (s) => (s > 30 ? `<span class="zapp" style="width:${s}px;height:${s}px">${M7(id, Math.round(s * .64))}</span>` : M7(id, s))
const DOTS12 = '<span class="zdots"><i></i><i></i><i></i></span>', BARS12 = '<span class="zbars">' + '<i></i>'.repeat(5) + '</span>', check12 = (s = 18, old = false) => `<svg class="zck ${old ? 'old' : ''}" width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path pathLength="1" d="M5.200 12.500l4.500 4.500L18.800 7.700"/></svg>`
/** The five bars beside "Listening", moved by a voice */
const bars12 = (box, level) => { const b = [...box.querySelectorAll('.zbars i')]; if (b.length) loop7(b[0].parentElement, (t) => { const l = level(t); b.forEach((e, i) => (e.style.transform = `scaleY(${(.18 + .82 * l * (.55 + .45 * Math.sin(t * 9 + i * 1.7))).toFixed(3)})`)) }) }
const SAY12 = {
  listening: () => ({ sign: ringS('listen'), words: ['Listening'], end: BARS12, endW: 24, life: (c) => bars12(c, (t) => .15 + .85 * Math.abs(Math.sin(t * 2.1) * Math.sin(t * 4.7))) }),
  speaking: () => ({ sign: ringS('speak'), words: ['Speaking'], end: BARS12, endW: 24, life: (c) => bars12(c, (t) => .2 + .7 * Math.abs(Math.sin(t * 6.3) * Math.sin(t * 1.9))) }),
  thinking: () => ({ sign: ringS('think'), words: ['Thinking'], end: DOTS12, endW: 20 }),
  making: (o = {}) => ({ sign: ringS('work'), words: ['Tide Table'], end: '64 %', endW: 34, ...o }),
  mara: () => ({ sign: faceS('Mara'), words: ['Mara', 'Are you still coming tonight?'], end: 'now', stay: 4.2 }),
  ask: (o = {}) => ({ sign: faceS('Mara'), words: ['Send this to Mara?', 'I am on my way. Keep a chair free, it will be about nine.'], keys: [{ text: 'No' }, { text: 'Send', main: true, tap: o.send }] }),
  mic: (o = {}) => ({ sign: appS('recorder'), words: ['Recorder wants to use the microphone'], keys: [{ text: 'Not now', tap: o.no }, { text: 'Allow', main: true, tap: o.yes }] }),
  done: (t, sign = () => check12(20)) => ({ sign, words: [t], stay: CASES12.DONE }),
}
/** 330: drop, bead, bar, card, sheet. Any one flows into any other; a touch on the shape goes on to the next */
const FIVE12 = [['drop', '<circle cx="14" cy="8" r="4.5"/>'], ['bead', '<rect x="4" y="3.5" width="20" height="9" rx="4.5"/>'], ['bar', '<rect x="1" y="2" width="26" height="12" rx="6"/>'], ['card', '<rect x="1" y="0" width="26" height="20" rx="6"/>'], ['sheet', '<rect x="1" y="-4" width="26" height="30" rx="6"/>']]
const five12 = (root) => { const key = ([k, d]) => `<button data-z="${k}" aria-label="${k}" aria-pressed="false"><svg width="28" height="24" viewBox="0 -2 28 26" fill="currentColor">${d}</svg></button>`
  const p = phone12(root, `${home12(HOME12.slice(0, 8))}<div class="z330">${FIVE12.map(key).join('')}</div>`, { dark: false, edge: { pull: () => WHAT.sheet() } }), e = p.edge, order = ['bead', 'bar', 'card', 'sheet', 'drop']
  const WHAT = { bead: () => ({ ...SAY12.making(), tap: () => go('card') }), bar: () => ({ ...SAY12.mara(), stay: 0, tap: () => go('card') }), card: SAY12.ask, sheet: () => CONTROL12.first(p) }
  const go = (k) => (k === 'drop' ? e.hide() : e.show(WHAT[k]())); presses12(root, '[data-z]', (b) => go(b.dataset.z)); let at = ''; loop7(p.s, () => { const n = e.now ? e.size : 'drop'; if (n !== at) { at = n; p.$$('[data-z]').forEach((b) => b.setAttribute('aria-pressed', b.dataset.z === n)) } })
  play12(root, p.dev, async (w, h) => { for (const k of order) { await h.tap(p.$(`[data-z="${k}"]`)); await w(k === 'drop' ? 1.2 : 1.9) } }, { reset: () => e.hide(), rest: () => !e.now }); homeOpens12(p); p.dev.go12 = { e, go, p } }

/* ================================================================== 333: Violet works. A bead; touched it is the card with her steps */
const STEPS12 = ['Reading how tides are told', 'Drawing the curve of the day', 'Writing the app', 'Trying it on a test phone']
const jump12 = (e) => { e.m.to({ g: CASES12.JUMP.BY / EDGE12.PRESS }, [.1, 1]); setTimeout(() => e.m.to({ g: 0 }, CASES12.JUMP.SPRING), 90) }
const work12 = (root) => { const p = phone12(root, home12([['Tide Table', () => fl11(52)], ...HOME12]), { dark: false, edge: {} }), e = p.edge; let share = .3, on = true, big = false
  const at = () => Math.min(3, Math.floor(share * 4)), left = () => { const m = Math.ceil((1 - share) * 5); return `${Math.round(share * 100)} %, ${m} ${m === 1 ? 'minute' : 'minutes'} left` }, mark = (i, old) => (i < at() ? check12(18, old) : i === at() ? DOTS12 : ''), rows = () => STEPS12.map((t, i) => `<div class="${i <= at() ? 'now' : ''}"><span class="m">${mark(i, true)}</span><span>${t}</span></div>`).join('')
  const bead = () => { big = false; e.show({ sign: ringS('work'), words: ['Tide Table'], end: `<span data-pc>${Math.round(share * 100)} %</span>`, endW: 34, tap: card, pull: () => cardSpec() }) }, card = () => { big = true; e.show(cardSpec()) }
  const cardSpec = () => { big = true; return { size: 'card', sign: ringS('work'), words: ['Tide Table', left()], end: { text: 'Stop', tap: stop }, more: `<div class="zst">${rows()}</div>`, moreH: 4 * CASES12.STEPS.ROW, tap: bead } }, stop = () => { on = false; e.show({ sign: ringS('idle'), words: ['Stopped', 'Nothing on your phone has changed.'], stay: 2.6 }) }
  let was = at(); loop7(p.$('.zhome'), (t, dt) => { if (!on) return; share = Math.min(1, share + dt / 26); const c = e.card, pc = c?.querySelector('[data-pc]'), l2 = c?.querySelector('[data-line2]'); if (pc) pc.textContent = Math.round(share * 100) + ' %'; if (l2 && big) l2.textContent = left(); if (at() !== was && c) { was = at(); const r = c.querySelectorAll('.zst > div'); r.forEach((x, i) => { const m = x.querySelector('.m'); if (i === was - 1) m.innerHTML = check12(18); if (i === was) { x.className = 'now'; m.innerHTML = DOTS12; come12([m]) } }) } if (share >= 1) { on = false; e.show({ sign: appS('tide'), words: ['Tide Table'], end: 'Open', endW: 34, stay: 3.4 }); jump12(e) } })
  grows11(p.$('.fl11x'), () => share); homeOpens12(p, { 'Tide Table': () => (share < 1 && on ? card() : p.opens.open(p.$('[data-app="Tide Table"]'), 'Tide Table')) }); const again = () => { share = .3; was = at(); on = true; bead() }; again(); p.dev.go12 = { p, e, card, bead, stop, set share(v) { share = v } }
  play12(root, p.dev, async (w, h) => { await w(1.6); await h.tap(e.grip); await w(5.4); await h.drag(e.grip, [180, 40], .4, { from: [180, 150], thrown: true }); await w(.5); bead(); await w(2); share = Math.max(share, .93); await w(5); again() }, { reset: again }) }

/* ================================================================== 334: a question. Violet's, before she sends something; and an app's own */
const thread12 = (msgs, field = 'Message') => `<div class="zth"><div class="hd">${face7('Mara', 52)}<span>Mara</span></div><div class="ls">${msgs.map(([t, me]) => `<div class="b ${me ? 'me' : ''}">${t}</div>`).join('')}</div><div class="in"><span class="z3">${field}</span><button class="zk w r44" data-send aria-label="Send">${sg12('up', 22)}</button></div></div>`
const THREAD12 = [['The table is for eight, by the window.'], ['I will bring the charts.', 1], ['Are you still coming tonight?']]
/** A message that is sent stands in the thread; it comes from where it was said yes to */
const sent12 = (p, t, from) => { const l = p.$('.zth .ls'), e = document.createElement('div'); e.className = 'b me'; e.textContent = t; const H0 = l.offsetHeight; l.append(e); const dh = l.offsetHeight - H0; if (still) return e; const k = scaleOf(p.s), a = e.getBoundingClientRect(), b = p.s.getBoundingClientRect(), x = from ? from[0] - ((a.left - b.left) / k + e.offsetWidth / 2) : 0, y = from ? from[1] - ((a.top - b.top) / k + e.offsetHeight / 2) : 60, m = live12({ x, y, s: from ? .3 : .9, o: 0, h: dh }, (v) => { e.style.transform = `translate(${v.x.toFixed(1)}px, ${v.y.toFixed(1)}px) scale(${v.s.toFixed(3)})`; e.style.opacity = clamp(v.o, 0, 1).toFixed(3); [...l.children].forEach((c) => c !== e && (c.style.transform = `translateY(${v.h.toFixed(1)}px)`)) }); m.draw(); m.to({ x: 0, y: 0 }, [.36, 1]); m.to({ s: 1, o: 1 }, [.42, 1]); m.to({ h: 0 }, WORDS12.LINE); return e }
const ask12 = (root) => { const p = phone12(root, thread12(THREAD12), { dark: false, edge: {} }), e = p.edge, T = 'I am on my way. Keep a chair free, it will be about nine.', wipe = () => { const l = p.$('.zth .ls'); while (l.children.length > 3) l.lastElementChild.remove(); [...l.children].forEach((c) => (c.style.transform = '')) }
  const first = () => e.show(SAY12.ask({ send: () => { e.show(SAY12.done('Sent')); sent12(p, T, [265, 204]) } })), second = () => e.show(SAY12.mic({ no: () => e.hide(), yes: () => e.show({ sign: lineS('mic'), words: ['Recorder'], end: BARS12, endW: 24, stay: 2.4, life: (c) => bars12(c, VOICE12.you) }) })); p.dev.go12 = { p, e, first, second }; presses12(root, '[data-send]', () => 0)
  play12(root, p.dev, async (w, h) => { await w(.5); first(); await w(2.7); await h.tap(e.card?.querySelector('[data-key="1"]')); await w(3.2); second(); await w(2.6); await h.tap(e.card?.querySelector('[data-key="1"]')); await w(3.4); wipe() }, { reset: () => { e.hide(); wipe() }, rest: () => !e.now }) }

/* ================================================================== 335: undo. What went can be taken back as long as the line runs */
const TIDE12 = ['Tide Table', 'tide']
const undoSpec12 = (o = {}) => ({ sign: appS('tide'), words: ['Tide Table', 'Deleted'], end: { text: 'Undo', tap: (e) => { o.back?.(); e.show(SAY12.done('It is back', appS('tide'))) } }, bar: true, stay: CASES12.UNDO, life: (c) => { const l = document.createElement('span'); l.className = 'zline3'; l.dataset.p = 'line'; l.innerHTML = '<i></i>'; const w = c.querySelector('[data-line2]'); if (w) { l.style.top = parseFloat(w.style.top) + 24 + 'px'; l.style.left = w.style.left; l.style.width = parseFloat(w.style.width) - 4 + 'px' } c.append(l); if (!still) l.firstChild.animate([{ transform: 'scaleX(1)' }, { transform: 'scaleX(0)' }], { duration: CASES12.UNDO * 1000, fill: 'forwards' }) } })
const undo12 = (root) => { const p = phone12(root, home12([HOME12[0], TIDE12, ...HOME12.slice(1)]), { dark: false, edge: {} }), e = p.edge, h = homeLive12(p), gone = () => { h.remove('Tide Table'); e.show(undoSpec12({ back: () => h.put(TIDE12, 1) })) }; h.onput = (t) => press12(t, { tap: () => p.goApp(t) }); homeOpens12(p); p.dev.go12 = { p, e, h, gone }
  play12(root, p.dev, async (w, hand) => { await w(.6); gone(); await w(2.4); await hand.tap(e.card?.querySelector('[data-end]')); await w(3); gone(); await w(6.6); h.put(TIDE12, 1); await w(1.2) }, { reset: () => { e.hide(); h.put(TIDE12, 1) } }) }

/* ================================================================== 339: two things at once. The bead parts like a drop; touched, they change places */
const clock12 = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
const two12 = (root) => { const p = phone12(root, home12(), { dark: false, edge: {} }), e = p.edge; let left = 161
  const timer = () => ({ id: 'timer', sign: lineS('timer'), words: ['Tea'], end: `<span data-t>${clock12(left)}</span>`, endW: 28 }), make = () => ({ id: 'make', sign: ringS('work'), words: ['Tide Table'], end: '64 %', endW: 34 })
  loop7(p.$('.zhome'), (t, dt) => { left = left > 1 ? left - dt : 161; const x = e.card?.querySelector('[data-t]'); if (x) x.textContent = clock12(left) }); homeOpens12(p); p.dev.go12 = { p, e, timer, make }
  play12(root, p.dev, async (w, h) => { await w(.4); e.show(timer()); await w(2.4); e.both(make()); await w(2.8); await h.tap(root.querySelector('[data-second]')); await w(2.6); await h.tap(root.querySelector('[data-second]')); await w(2.2); e.alone(); await w(1.8); e.hide(); await w(1.2) }, { reset: () => { e.alone(); e.hide() } }) }
