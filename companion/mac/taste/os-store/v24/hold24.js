// Version 24: a tile that is held (the owner, 28 December: "773 All of them move. Then I want to not have this hold on the home widget. When on the home, widget shaking with the bottom remove and open source button. But
// don't say delete, just remove"; and later: "the humps are slightly too large", "when dragging around widgets they have a white edge around them, I don't get that").
//   885  held, a tile lifts and is in the hand; all the others move a little, and at the foot of the glass wait the trash and open source. What is let go over one goes into it; the trash keeps it for seven seconds, and stays alone for
//        that once moving is over. The tile in the hand is told from what is under it by its tone, a step darker, and one that goes under others is paler: no edge round either
// Made from v23/hold23.js (773). As on the phone: apps/open/home/src/hold.rs, board.rs and bins.rs have the same numbers.
'use strict'
signs22({
  code23: '<path d="M8.800 7.400L4.200 12l4.600 4.600M15.200 7.400l4.600 4.600-4.600 4.600"/>',
  back23: '<path d="M4.500 5v5h5"/><path d="M4.900 9.990a8 8 0 1 1 -.600 5.510"/>',
})
const APPS23 = [['Missions', 'missions'], ['Music', 'music'], ['Tide Table', 'tide'], ['Compass', 'compass'], ['Notes', 'notes'], ['Calculator', 'calculator'], ['App Store', 'store'], ['Settings', 'settings'], ['Recorder', 'recorder'], ['OS Store', 'system']]
const mark23 = (n) => APPS23.find((a) => a[0] === n)[1]
/** what can be done with an app: Tide Table is one's own, Settings and the stores stay on Home, the others are the phone's own */
const can23 = (n) => (n === 'Tide Table' ? ['open', 'bin'] : ['Settings', 'App Store', 'OS Store'].includes(n) ? [] : ['bin'])
const THINGS23 = {
  open: ['Open source', 'code23'], bin: ['Remove', 'trash'], back: ['Undo', 'back23'],
}
const item23 = (t) => { const e = document.createElement('span'), [w, s] = THINGS23[t]; e.className = 'it23'; e.dataset.t = t; e.innerHTML = sg12(s, 22) + `<span>${w}</span>`; return e }

const WAIT23 = .35

/* ================================================================== THE FOOT */
const FOOT23 = { X: [114, 246], Y: 767, UNDER: 104, NEAR: 72, COMES: [.46, 1], GOES: [.36, 1], OPENS: [.24, 1], CLOSES: [.42, .5], INTO: [.36, 1], KEEPS: 7, RESTS: .12, GIVES: [.34, 1], EACH: .025 }
/** what comes up out of the foot of the glass, `up` of it there: a hill with one in it, or (`wide` of the way) a low wide body with two, the first at x; n: how far each opens towards what is held over it */
const foot23 = (wide, x, up, n) => {
  if (up < .003) return []
  const low = FOOT23.UNDER * (1 - up), soft = smooth19(0, .3, up), one = (x, y, w, h, k) => ({ ...pill19(x, y + low, w, h), k: k * soft, far: k * soft }), a = n[0] * (1 - wide)
  const els = [Object.assign(edge19('foot', () => 0, 40), { span: 4 }), one(180, mix(782, 784.5, wide) - 8 * a, mix(86, 246 - x + 78, wide) + 12 * a, mix(88, 71, wide) + 10 * a, mix(88, 85, wide))]
  if (wide > .01) [x, 180 + 66 * wide].forEach((x, i) => { const k = i ? wide * wide : wide; els.push(one(x, 782.5 - 15 * n[i], (88 + 24 * n[i]) * k, (71 + 22 * n[i]) * k, 68 * k)) })
  return els
}

/* ================================================================== HOME */
const spot23 = (i) => [12 + (i % 2) * 170, 48 + Math.floor(i / 2) * 170]
const grid23 = () => `<div class="zhome hm23"><div class="zgrid">${APPS23.map((a, i) => tile12(a, i)).join('')}</div></div>`
/** the order once the one at i has gone to k (or away: k < 0), so that as few as can be change their column: in its own column only those between the two move up or down by one; else every one between them moves on by one */
const moved23 = (order, i, k) => {
  const all = [...order], [n] = all.splice(i, 1), way = (l) => l.reduce((s, m, j) => { const d = order.indexOf(m) - j; return s + (d === 0 || m === n ? 0 : d % 2 ? 3 : 1) }, 0); if (k >= 0) all.splice(k, 0, n); if (k >= 0 && (k - i) % 2) return all
  const own = [...order], by = k < 0 || k > i ? 2 : -2, last = k < 0 ? order.length - 1 : k; let hole = i; for (let j = i + by; by > 0 ? j <= last : j >= last; j += by) { own[hole] = order[j]; hole = j } if (k < 0) own.splice(hole, 1); else own[hole] = n
  return way(own) <= way(all) ? own : all
}

/** Home, whose tiles can be held and moved. play(t, h): what it shows by itself */
const home23 = ({ dark = false, play } = {}) => (root) => {
  const F = FOOT23, p = phone23(root, { page: grid23(), dark, pale: .24 }), L = p.L, slow = window.slow12 || 1
  let mode = 'rest', wait = 0, order = APPS23.map((a) => a[0]), hand = null, kept = null
  const later = (s, f) => setTimeout(f, s * 1000 / slow)
  L.clip = L.inn; if (dark) L.tone('#232323', 'rgb(255 255 255 / .1)')

  /* ---- the tiles (.up in the hand, .mv to another place) */
  const tiles = new Map(); p.$$('.zgrid .zt').forEach((e, i) => {
    const [x, y] = spot23(i), t = { e, name: e.dataset.app, goal: [x, y] }; e.style.left = e.style.top = 0
    t.m = moves22({ x, y, s: 1 }, (m) => { e.style.transform = `translate(${m.x.toFixed(2)}px, ${m.y.toFixed(2)}px)${m.s === 1 ? '' : ` scale(${m.s.toFixed(4)})`}` }).fine('s'); tiles.set(t.name, t)
  })
  const up = (t, on) => t.e.classList.toggle('up', on)
  /* the list gives way one tile after the other, from the gap on; one that changes its row goes under those that stay in theirs (.low): so never more than two lie over each other */
  const flow = (but, gap = 0) => {
    const go = order.map((n, i) => [i, tiles.get(n), spot23(i)]).filter(([, t, [x, y]]) => t.name !== but && (t.goal[0] !== x || t.goal[1] !== y)).sort((a, b) => Math.abs(a[0] - gap) - Math.abs(b[0] - gap)), each = Math.min(F.EACH, .2 / go.length)
    go.forEach(([, t, [x, y]], k) => {
      t.goal = [x, y]; t.e.classList.add('mv'); t.e.classList.toggle('low', Math.abs(t.m.y - y) > 1); clearTimeout(t.off); clearTimeout(t.sets); t.sets = later(k * each, () => t.m.to({ x, y }, F.GIVES)); t.off = later(k * each + .5, () => t.e.classList.remove('mv', 'low'))
    })
  }
  /* each turns by 0.7 degrees to and fro, 2.6 times a second, in its own time */
  let raf = 0, t0 = 0, far = 0, clock = 0
  const wiggles = (now) => {
    raf = 0; const dt = Math.min(.05, (now - t0) / 1000) * slow; t0 = now; far = clamp(far + (mode === 'edit' ? dt : -dt) / .26, 0, 1); clock += dt
    ;[...tiles.values()].forEach((t, i) => { const a = .7 * smooth19(0, 1, far) * Math.sin(2 * Math.PI * (2.6 * (1 + .05 * Math.sin(i * 2.4)) * clock + i * .618)); t.e.style.rotate = far > 0 && t.name !== hand?.name ? a.toFixed(3) + 'deg' : '' })
    if (far > 0) raf = requestAnimationFrame(wiggles)
  }
  const wiggle = () => { if (!raf && !still) { t0 = performance.now(); raf = requestAnimationFrame(wiggles) } }

  /* ---- what stands in the foot: the trash, or the way back; open source, or private again */
  const heads = [['bin', 'back'], ['open']].map((all) => { const key = document.createElement('button'); key.className = 'ky23'; key.append(...all.map(item23)); L.inn.append(key); return { key, says(t) { key.setAttribute('aria-label', THINGS23[t][0]); [...key.children].forEach((e) => e.classList.toggle('on', e.dataset.t === t)) } } })
  heads[0].says('bin'); heads[1].says('open')
  const mine = () => [...order, kept?.name].some((n) => n && can23(n).includes('open'))

  /* f: how much of the foot is there; w: how wide it is, two in it; x: where the trash is; n0, n1: how far each opens; c0, c1: whether it can take what is carried */
  const m = moves22({ f: 0, w: 1, x: F.X[0], n0: 0, n1: 0, c0: 1, c1: 1 }, (m) => {
    L.draw(foot23(clamp(m.w, 0, 1), m.x, m.f, [m.n0, m.n1]))
    heads.forEach((h, i) => {
      const x = i ? F.X[1] : m.x, n = m['n' + i], v = smooth19(.6, .98, m.f) * mix(.36, 1, m['c' + i]) * (i ? smooth19(.6, 1, m.w) : 1); h.key.style.visibility = v < .01 ? 'hidden' : ''
      h.key.style.transform = `translate(${x.toFixed(2)}px, ${(F.Y - 7 * n).toFixed(2)}px) scale(${(1 + .1 * n).toFixed(4)}) translate(-50%, -50%)`; h.key.style.opacity = v.toFixed(3)
    })
  }).fine('f', 'w', 'n0', 'n1', 'c0', 'c1')
  /** what stands in the foot from now on: the trash, and open source beside it, or not. At once if nothing of it is seen */
  const stands = (two) => { const to = { w: two ? 1 : 0, x: two ? F.X[0] : 180 }; if (m.f < .003) m.set(to); else m.to(to, [.42, 1]) }

  /* ---- all of them move */
  const edits = (on) => {
    if (on === (mode === 'edit')) return; if (!on) drop(); mode = on ? 'edit' : 'rest'; wiggle()
    if (on) { stands(mine()); m.to({ f: 1, c0: 1, c1: 1 }, F.COMES); p.edge.show({ words: ['Done'], end: sg12('check', 20), endW: 20, stay: 999, tap: () => edits(false) }) } else { p.edge.hide(); if (kept) stands(false); else m.to({ f: 0 }, F.GOES) }
  }
  const at = (q) => { let b = -1, d = F.NEAR; (mode === 'edit' ? [m.at.x ?? m.x, ...(mine() ? [F.X[1]] : [])] : [180]).forEach((x, i) => { const k = Math.hypot(q[0] - x, q[1] - F.Y); if (k < d) { d = k; b = i } }); return b }
  const may = (n, i) => (i === 0 ? can23(n).includes('bin') : can23(n).includes('open'))
  const mean = (i) => { if (hand && i !== hand.over) { hand.over = i; m.to({ n0: i === 0 ? 1 : 0, n1: i === 1 ? 1 : 0 }, F.OPENS) } }
  const take = (t, q, grab) => {
    hand = { name: t.name, t, grab: grab || [q[0] - t.m.x, q[1] - t.m.y], over: -1, last: 0, was: [...order], at: q, rests: q }; up(t, true); t.m.to({ s: 1.04 }, [.2, 1]); t.e.classList.remove('mv', 'low'); heads[0].says('bin'); m.to({ c0: may(t.name, 0) ? 1 : 0, c1: may(t.name, 1) ? 1 : 0 }, F.OPENS)
  }
  const move = (q) => {
    const h = hand, i = at(q); h.at = q; h.t.m.set({ x: q[0] - h.grab[0], y: q[1] - h.grab[1] }); mean(i >= 0 && may(h.name, i) ? i : -1)
    /* near one of the two at the foot the order is what it was before: the way there moves nothing */
    if (i >= 0) { clearTimeout(h.wait); h.rests = [-99, -99]; if (order.join() !== h.was.join()) { const gap = order.indexOf(h.name); order = [...h.was]; flow(h.name, gap) } return }
    if (Math.hypot(q[0] - h.rests[0], q[1] - h.rests[1]) > 10) { h.rests = q; clearTimeout(h.wait); h.wait = later(F.RESTS, gives) }
  }
  /* the list gives way once the finger has rested over a new place, and not while it passes over the tiles */
  const gives = () => {
    const h = hand; if (!h || at(h.at) >= 0) return; const wait = h.last + 340 / slow - performance.now(); if (wait > 0) { h.wait = later(wait / 1000 * slow, gives); return }
    const c = [h.at[0] - h.grab[0] + 83, h.at[1] - h.grab[1] + 83], k = order.findIndex((n, i) => { const [a, b] = spot23(i); return i > 0 && n !== h.name && c[0] > a + 33 && c[0] < a + 133 && c[1] > b + 33 && c[1] < b + 133 }); if (k < 0) return
    const gap = order.indexOf(h.name); order = moved23(order, gap, k); h.last = performance.now(); flow(h.name, gap)
  }
  const drop = (v = [0, 0]) => {
    const h = hand; if (!h) return; hand = null; clearTimeout(h.wait); m.to({ c0: 1, c1: 1 }, F.OPENS); if (h.over === 0) return goes(h.name)
    heads[0].says(kept ? 'back' : 'bin'); const [x, y] = h.t.goal = spot23(order.indexOf(h.name)); h.t.m.to({ s: 1 }, [.2, 1]); h.t.m.to({ x, y }, [.38, 1], { x: v[0], y: v[1] }); later(.42, () => hand?.t !== h.t && up(h.t, false))
    if (h.over === 1) { m.to({ n1: 0 }, F.CLOSES); later(.3, () => edits(false)) } // (to its page in the App Store)
  }
  /** a tile goes into the trash, and that keeps it for seven seconds */
  const goes = async (name) => {
    const t = tiles.get(name), i = order.indexOf(name); if (i < 0) return; if (kept) clearTimeout(kept.until); up(t, true); m.to({ f: 1 }, F.COMES); if (m.f < .5) { m.to({ n0: 1 }, F.OPENS); await rest19(.16) }
    kept = { name, i, order: [...order] }; order = moved23(order, i, -1); kept.then = order.join(); t.m.to({ x: m.x - 83, y: F.Y - 73, s: .16 }, F.INTO); later(.09, () => flow('', i)); later(.2, () => { m.to({ n0: 0 }, F.CLOSES); if (kept) heads[0].says('back') }); later(.4, () => { if (!order.includes(name)) t.e.style.visibility = 'hidden' })
    kept.until = later(F.KEEPS, () => { kept = null; if (!hand) heads[0].says('bin'); if (mode === 'edit') stands(mine()); else m.to({ f: 0 }, F.GOES) })
  }
  /** out of it again: into its place, or into the hand that pulls it */
  const comes = (q) => {
    if (!kept) return; const { name, order: was, i, until, then } = kept, t = tiles.get(name); clearTimeout(until); kept = null; heads[0].says('bin'); if (then === order.join()) order = was; else order.splice(Math.min(i, order.length), 0, name)
    t.e.style.visibility = ''; up(t, true); m.to({ n0: 1 }, [.14, 1]); later(.12, () => m.to({ n0: 0 }, F.CLOSES)); if (q) { t.m.set({ x: q[0] - 83, y: q[1] - 83 }); take(t, q, [83, 83]); return flow(name, order.length) }
    const [x, y] = t.goal = spot23(order.indexOf(name)); t.m.to({ x, y, s: 1 }, [.44, 1]); flow(name, order.length); later(.5, () => hand?.t !== t && up(t, false)); if (mode !== 'edit') later(.2, () => !kept && mode !== 'edit' && m.to({ f: 0 }, F.GOES))
  }

  /* ---- fingers */
  tiles.forEach((t) => finger19(p, t.e, {
    down: (q) => { if (mode === 'edit') return; if (mode !== 'rest') return false; clearTimeout(wait); wait = later(WAIT23, () => { edits(true); take(t, q) }) },
    move: (q) => { if (mode === 'rest') return clearTimeout(wait); if (!hand) take(t, q); move(q) },
    up: (q, { v }) => { clearTimeout(wait); if (hand) drop(v) },
  }))
  finger19(p, heads[0].key, { down: () => kept && m.to({ n0: .5 }, F.OPENS), move: (q, [, dy]) => { if (hand) return move(q); if (kept && dy < -10) comes(q) }, up: (q, { tap, v }) => { m.to({ n0: 0 }, F.CLOSES); if (hand) { drop(v); if (mode !== 'edit' && !kept) m.to({ f: 0 }, F.GOES) } else if (tap && kept) comes() } })
  p.$('.zgrid').addEventListener('pointerdown', (e) => { if (e.target === e.currentTarget && mode === 'edit') edits(false) })
  p.dev.go24 = { p, m, tiles, edits, goes, comes, get mode() { return mode }, get order() { return order } }
  return still || !play ? undefined : loop22(root, (t) => play(t, { p, edits, comes }))
}

/* ================================================================== BY THEMSELVES */
/** a finger that rests at a place for a while on its way (it is led by how far it goes) */
const rests23 = ([x, y], n = 60) => [...Array(n)].map((_, i) => [x + (i % 2) * 1.6, y])
/** held, one lifts and goes to another place in the same movement; one's own is opened; held once more, one goes into the trash and comes back out of it; one goes and moving is over: the trash stays alone */
const plays885 = async (t, h) => {
  await t.drag(h.p, [[96, 480], [180, 400], [266, 300], ...rests23([266, 300])], 1.5, .8); await t.wait(1)
  await t.drag(h.p, [[96, 300], [180, 500], [246, 752]], 1, .1); await t.wait(1.8)
  await t.drag(h.p, [[96, 480], [100, 620], [114, 752]], .9, .8); await t.wait(1.8)
  await t.tap(h.p, 114, 762); await t.wait(1.2)
  await t.drag(h.p, [[96, 480], [100, 620], [114, 752]], .9, .1); await t.wait(1.2); await t.tap(h.p, 180, 30); await t.wait(1.6); await t.tap(h.p, 180, 762); await t.wait(1)
}
