// Version 23: an app that is held (the owner, 27 December: "hold long should be overlaid … with our fuse-agent-like liquid smooth design … edit icon, trash icon and open source icon. Also hold long and then all widgets
// wiggling, plus maybe at the bottom a trash and an open source that you can drag it in").
//   770  the tile lets three out: its own sign gets a drop of the liquid behind it, and that opens into one body as at the thumb, over the tile and what is beside it. The finger that held slides on to one, or touches one
//   773  what its Edit opens: all tiles move a little, and at the foot of the glass wait the trash and open source. What is let go over one goes into it; the trash keeps it for seven seconds
//   771  on the tile: the tile itself turns black and has the three in it
//   772  round the finger: three drops leave it and stand round it
// 770 and 773 are one Home (home23), as on the phone: apps/open/home/src/hold.rs and bins.rs have the same numbers.
'use strict'
signs22({
  code23: '<path d="M8.800 7.400L4.200 12l4.600 4.600M15.200 7.400l4.600 4.600-4.600 4.600"/>',
  lock23: '<rect x="5.600" y="10.600" width="12.800" height="9.200" rx="3"/><path d="M8.600 10.400V8a3.400 3.400 0 0 1 6.800 0v2.400"/>',
  off23: '<circle cx="12" cy="12" r="8"/><path d="M8.400 12h7.200"/>',
  back23: '<path d="M4.500 5v5h5"/><path d="M4.900 9.990a8 8 0 1 1 -.600 5.510"/>',
  caret23: '<path d="M8.600 4.600Q12 8.200 15.400 4.600"/><path d="M12 6.400v11.200"/><path d="M8.600 19.400Q12 15.800 15.400 19.400"/><path d="M9.800 12h4.400"/>',
})
const APPS23 = [['Missions', 'missions'], ['Music', 'music'], ['Tide Table', 'tide'], ['Compass', 'compass'], ['Notes', 'notes'], ['Calculator', 'calculator'], ['App Store', 'store'], ['Settings', 'settings'], ['Recorder', 'recorder'], ['OS Store', 'system']]
const mark23 = (n) => APPS23.find((a) => a[0] === n)[1]
/** what can be done with an app: Tide Table is one's own, Settings and the stores stay on Home, the others are the phone's own */
const can23 = (n) => (n === 'Tide Table' ? ['edit', 'open', 'bin'] : ['Settings', 'App Store', 'OS Store', 'Recorder'].includes(n) ? ['edit', 'name'] : ['edit', 'off'])
const THINGS23 = {
  edit: ['Edit', 'write'], open: ['Open source', 'code23'], shut: ['Make private', 'lock23'], bin: ['Delete', 'trash'], off: ['Take off', 'off23'], name: ['Rename', 'caret23'],
  takes: ['Take off', 'trash'], back: ['Undo', 'back23'], opened: ['Open source', 'check'], shutted: ['Private', 'check'],
}
const item23 = (t) => { const e = document.createElement('span'), [w, s] = THINGS23[t]; e.className = 'it23'; e.dataset.t = t; e.innerHTML = sg12(s, 22) + `<span>${w}</span>`; return e }

/* ================================================================== THE BODY */
const HOLD23 = { WAIT: .35, COMES: [.5, 1], GOES: [.38, 1], AWAY: [.44, 1], SWELL: [.2, 1], NEAR: 58, SIGN: .7 }
/* what stands round the neck, from its middle, upwards; the body; how softly all of it runs together; so far it reaches up, down and to a side */
const BODY23 = {
  3: { heads: [[-80, -64, 45], [0, -99, 44], [80, -64, 45]], body: [0, -20, 128, 106], soft: 86, up: 145, down: 34, side: 126 },
  2: { heads: [[-54, -70, 45], [54, -70, 45]], full: [0, -76, 44], body: [0, -19, 110, 100], soft: 70, up: 124, down: 34, side: 100 },
}
/** where the body stands for a tile (its left and top) under a finger: over it where there is room, never under the finger, 8 from the glass */
const place23 = ([x, y], [, fy], n) => {
  const B = BODY23[n], mx = x + 83, my = y + 83, up = Math.min(my, fy + 16) - B.up > 52, cy = up ? Math.min(my, fy + 16) : Math.max(my, fy - 16)
  return { x: clamp(mx, 8 + B.side, 352 - B.side), y: clamp(cy, 52 + (up ? B.up : B.down), 792 - (up ? B.down : B.up)), s: up ? 1 : -1 }
}
/** the body, u of it there, out of a round at `from`; h: how much each head is meant */
const body23 = (B, at, from, u, h) => {
  const v = clamp(u, 0, 1.04), there = smooth19(.12, 1, v), r0 = 24 * smooth19(.03, .18, v), [bx, by, bw, bh] = B.body
  const X = mix(from[0], at.x, v), Y = mix(from[1], at.y, v), y = Y + at.s * by * v, w = mix(2 * r0, bw, v), t = mix(2 * r0, bh, v), k = B.soft * Math.min(1, .3 + there)
  const els = [Object.assign(pill19(X + bx * v, y, w, t, t / 2), { span: 60, k: .02, far: .02 })]
  for (const [i, [hx, hy, r]] of [...B.heads, ...(B.full ? [B.full] : [])].entries()) {
    const s = h[i] || 0
    if (there > .02) els.push({ ...disc19(mix(X, at.x + hx, there), mix(y, at.y + at.s * (hy - 5 * s), there), r * mix(.5, 1, there) * (1 + .09 * s)), k, far: k })
  }
  return els
}

/* ================================================================== THE FOOT */
const FOOT23 = { X: [[180], [108, 252]], Y: 762, UNDER: 104, NEAR: 72, COMES: [.46, 1], GOES: [.36, 1], OPENS: [.24, 1], CLOSES: [.42, .5], INTO: [.36, 1], KEEPS: 7, RESTS: .12, GIVES: [.34, 1], EACH: .025 }
/** what comes up out of the foot of the glass, `up` of it there: one low wide body with two in it, or a hill with one; n: how far each opens towards what is held over it */
const foot23 = (two, up, n) => {
  if (up < .003) return []
  const low = FOOT23.UNDER * (1 - up), soft = smooth19(0, .3, up), one = (x, y, w, h, k) => ({ ...pill19(x, y + low, w, h), k: k * soft, far: k * soft }), els = [Object.assign(edge19('foot', () => 0, 40), { span: 4 })]
  if (!two) return [...els, one(180, 778 - 9 * n[0], 100 + 14 * n[0], 96 + 12 * n[0], 104)]
  els.push(one(180, 778, 234, 84, 100)); FOOT23.X[1].forEach((x, i) => els.push(one(x, 776 - 18 * n[i], 104 + 28 * n[i], 84 + 26 * n[i], 80)))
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
/** what stands in front while a tile is held: the tile itself, clear */
const front23 = (p, name, [x, y]) => { const e = document.createElement('div'); e.className = 'up23'; e.style.transform = `translate(${x}px, ${y}px)`; e.innerHTML = `<span class="nm">${name}</span><span class="sg23">${M7(mark23(name), 48)}</span>`; p.s.append(e); life7(e); return e }
const gone23 = (...l) => l.forEach((e) => e.parentNode?.removeChild(e))

/** Home, whose tiles can be held (770) and moved (773). play(t, h): what it shows by itself */
const home23 = ({ dark = false, play } = {}) => (root) => {
  const T = HOLD23, F = FOOT23, p = phone23(root, { page: grid23(), dark, pale: .24 }), L = p.L, slow = window.slow12 || 1
  let mode = 'rest', me = null, over = -1, wait = 0, order = APPS23.map((a) => a[0]), hand = null, kept = null, two = false
  const open = new Set(), later = (s, f) => setTimeout(f, s * 1000 / slow)
  L.clip = L.inn; if (dark) L.tone('#232323', 'rgb(255 255 255 / .1)')

  /* ---- the tiles. What is on its way keeps the gap round it that all of them have between them (.up in the hand, .mv to another place) */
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
    raf = 0; const dt = Math.min(.05, (now - t0) / 1000) * slow; t0 = now; far = clamp(far + (mode === 'edit' ? dt : -dt) / .26); clock += dt
    ;[...tiles.values()].forEach((t, i) => { const a = .7 * smooth19(0, 1, far) * Math.sin(2 * Math.PI * (2.6 * (1 + .05 * Math.sin(i * 2.4)) * clock + i * .618)); t.e.style.rotate = far > 0 && t.name !== hand?.name ? a.toFixed(3) + 'deg' : '' })
    if (far > 0) raf = requestAnimationFrame(wiggles)
  }
  const wiggle = () => { if (!raf && !still) { t0 = performance.now(); raf = requestAnimationFrame(wiggles) } }

  /* ---- what stands in the foot: the trash, or the way back; open source, or private again */
  const heads = [['bin', 'takes', 'back'], ['open', 'shut', 'opened', 'shutted']].map((all) => { const key = document.createElement('button'); key.className = 'ky23'; key.append(...all.map(item23)); L.inn.append(key); return { key, says(t) { key.setAttribute('aria-label', THINGS23[t][0]); [...key.children].forEach((e) => e.classList.toggle('on', e.dataset.t === t)) } } })
  heads[0].says('bin'); heads[1].says('open')
  const xs = () => F.X[+two], mine = () => [...order, kept?.name].some((n) => n && can23(n).includes('open'))

  const m = moves22({ u: 0, o: 0, h0: 0, h1: 0, h2: 0, d: 0, f: 0, n0: 0, n1: 0, c0: 1, c1: 1 }, (m) => {
    p.away(m.o); const els = foot23(two, m.f, [m.n0, m.n1])
    heads.forEach((h, i) => {
      const x = xs()[i], n = m['n' + i], v = smooth19(.6, .98, m.f) * mix(.36, 1, m['c' + i]); h.key.style.visibility = x === undefined || v < .01 ? 'hidden' : ''; if (x === undefined) return
      h.key.style.transform = `translate(${x}px, ${(F.Y - 7 * n).toFixed(2)}px) scale(${(1 + .1 * n).toFixed(4)}) translate(-50%, -50%)`; h.key.style.opacity = v.toFixed(3)
    })
    if (me && m.u > .03) els.push(...body23(me.B, me.at, me.from, m.u, [m.h0, m.h1, m.h2]))
    L.draw(els); if (!me) return
    const { at, from, xy, sign, inkd, items, name } = me, u = m.u, x = mix(from[0], at.x, u), y = mix(from[1], at.y, u), size = ` scale(${mix(1, T.SIGN, u).toFixed(4)}) translate(-50%, -50%)`
    sign.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)${size}`; inkd.style.transform = `translate(${(x - xy[0]).toFixed(2)}px, ${(y - xy[1]).toFixed(2)}px)${size}`; name.style.opacity = at.s > 0 ? (1 - smooth19(.05, .5, u)).toFixed(3) : ''
    items.forEach((e, i) => { const v = smooth19(.55, .96, u); e.style.opacity = (v * (1 - .5 * m.d * (1 - m['h' + i]))).toFixed(3); e.style.filter = v > .98 || v < .01 ? '' : `blur(${(3 * (1 - v)).toFixed(1)}px)` })
  }).fine('u', 'o', 'h0', 'h1', 'h2', 'd', 'f', 'n0', 'n1', 'c0', 'c1')

  /* ---- 770: a tile is held */
  const say = (i) => { if (i === over) return; over = i; m.to({ h0: i === 0 ? 1 : 0, h1: i === 1 ? 1 : 0, h2: i === 2 ? 1 : 0, d: i < 0 ? 0 : 1 }, T.SWELL) }
  const near = (q) => { let b = -1, d = T.NEAR; me?.B.heads.forEach(([hx, hy], i) => { const k = Math.hypot(q[0] - me.at.x - hx, q[1] - me.at.y - me.at.s * hy); if (k < d) { d = k; b = i } }); return b }
  const opens = (t, q) => {
    const things = can23(t.name).map((k) => (k === 'open' && open.has(t.name) ? 'shut' : k)), B = BODY23[things.length], xy = [t.m.x, t.m.y], at = place23(xy, q, things.length), tile = front23(p, t.name, xy), sign = document.createElement('span')
    sign.className = 'sg23'; sign.innerHTML = M7(mark23(t.name), 48); L.inn.append(sign); life7(sign)
    const items = things.map((k, i) => { const e = item23(k), [hx, hy] = B.heads[i]; e.style.transform = `translate(${at.x + hx}px, ${at.y + at.s * hy - (at.s < 0 ? 7 : 0)}px) translate(-50%, -50%)`; L.inn.append(e); return e })
    me = { t, B, at, from: [xy[0] + 48, xy[1] + 118], xy, tile, sign, inkd: tile.lastChild, name: tile.firstChild, items, things }; mode = 'open'; t.e.style.visibility = 'hidden'; all.style.pointerEvents = 'auto'; m.to({ u: 1 }, T.COMES); m.to({ o: 1 }, T.AWAY)
  }
  /** it goes back behind the sign. quick: something else begins at once */
  const shuts = async (quick) => {
    if (mode !== 'open') return; const it = me; mode = quick ? 'rest' : 'goes'; say(-1); all.style.pointerEvents = 'none'; m.to({ u: 0 }, quick ? [.26, 1] : T.GOES); m.to({ o: 0 }, quick ? [.26, 1] : T.AWAY)
    while (me === it && (m.u > .004 || m.o > .02)) await new Promise((r) => requestAnimationFrame(r))
    if (me !== it) return; gone23(it.tile, it.sign, ...it.items); it.t.e.style.visibility = ''; me = null; if (mode === 'goes') mode = 'rest'; m.draw()
  }
  const pick = async (i) => {
    const what = me.things[i], t = me.t; say(i); await rest19(.12); if (mode !== 'open') return
    if (what === 'open' || what === 'shut') { open[what === 'open' ? 'add' : 'delete'](t.name); const e = item23(what === 'open' ? 'opened' : 'shutted'); e.style.transform = me.items[i].style.transform; me.items[i].replaceWith(e); me.items[i] = e; m.draw(); await rest19(.7); return shuts() }
    if (what === 'edit') { shuts(true); return edits(true) }
    if (what === 'bin' || what === 'off') { shuts(true); await rest19(.14); return goes(t.name) }
    shuts()
  }

  /* ---- 773: all of them move */
  const edits = (on) => {
    if (on === (mode === 'edit')) return; if (!on) drop(); mode = on ? 'edit' : 'rest'; wiggle()
    if (on) { two = !!mine(); m.to({ f: 1, c0: 1, c1: 1 }, F.COMES); p.edge.show({ words: ['Done'], end: sg12('check', 20), endW: 20, stay: 999, tap: () => edits(false) }) } else { p.edge.hide(); if (!kept) m.to({ f: 0 }, F.GOES) }
  }
  const at = (q) => { let b = -1, d = F.NEAR; xs().forEach((x, i) => { const k = Math.hypot(q[0] - x, q[1] - F.Y); if (k < d) { d = k; b = i } }); return b }
  const may = (n, i) => (i === 0 ? can23(n).some((k) => k === 'bin' || k === 'off') : can23(n).includes('open'))
  const mean = (i) => { if (hand && i !== hand.over) { hand.over = i; m.to({ n0: i === 0 ? 1 : 0, n1: i === 1 ? 1 : 0 }, F.OPENS) } }
  const take = (t, q, grab) => {
    hand = { name: t.name, t, grab: grab || [q[0] - t.m.x, q[1] - t.m.y], over: -1, last: 0, was: [...order], at: q, rests: q }; up(t, true); t.m.to({ s: 1.04 }, [.2, 1]); heads[0].says(can23(t.name).includes('off') ? 'takes' : 'bin')
    heads[1].says(open.has(t.name) ? 'shut' : 'open'); m.to({ c0: may(t.name, 0) ? 1 : 0, c1: may(t.name, 1) ? 1 : 0 }, F.OPENS)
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
    if (h.over !== 1) return heads[1].says('open'); const was = open.has(h.name); m.to({ n1: 0 }, F.CLOSES); open[was ? 'delete' : 'add'](h.name); heads[1].says(was ? 'shutted' : 'opened'); later(1.5, () => !hand && heads[1].says('open'))
  }
  /** a tile goes into the trash, and that keeps it for seven seconds */
  const goes = async (name) => {
    const t = tiles.get(name), i = order.indexOf(name); if (i < 0) return; if (mode !== 'edit' && m.f < .01) two = false; if (kept) clearTimeout(kept.until); up(t, true); m.to({ f: 1 }, F.COMES); if (m.f < .5) { m.to({ n0: 1 }, F.OPENS); await rest19(.16) }
    kept = { name, i, order: [...order] }; order = moved23(order, i, -1); kept.then = order.join(); t.m.to({ x: xs()[0] - 83, y: F.Y - 73, s: .16 }, F.INTO); later(.09, () => flow('', i)); later(.2, () => { m.to({ n0: 0 }, F.CLOSES); if (kept) heads[0].says('back') }); later(.4, () => { if (!order.includes(name)) t.e.style.visibility = 'hidden' })
    kept.until = later(F.KEEPS, () => { kept = null; heads[0].says('bin'); if (mode !== 'edit') m.to({ f: 0 }, F.GOES) })
  }
  /** out of it again: into its place, or into the hand that pulls it */
  const comes = (q) => {
    if (!kept) return; const { name, order: was, i, until, then } = kept, t = tiles.get(name); clearTimeout(until); kept = null; heads[0].says('bin'); if (then === order.join()) order = was; else order.splice(Math.min(i, order.length), 0, name)
    t.e.style.visibility = ''; up(t, true); m.to({ n0: 1 }, [.14, 1]); later(.12, () => m.to({ n0: 0 }, F.CLOSES)); if (q) { t.m.set({ x: q[0] - 83, y: q[1] - 83 }); take(t, q, [83, 83]); return flow(name, order.length) }
    const [x, y] = t.goal = spot23(order.indexOf(name)); t.m.to({ x, y, s: 1 }, [.44, 1]); flow(name, order.length); later(.5, () => hand?.t !== t && up(t, false)); if (mode !== 'edit') later(.2, () => !kept && mode !== 'edit' && m.to({ f: 0 }, F.GOES))
  }

  /* ---- fingers */
  tiles.forEach((t) => finger19(p, t.e, {
    down: (q) => { if (mode === 'edit') return; if (mode !== 'rest') return false; clearTimeout(wait); wait = later(T.WAIT, () => opens(t, q)) },
    move: (q) => { if (mode === 'open') return say(near(q)); if (mode === 'rest') return clearTimeout(wait); if (mode === 'edit') { if (!hand) take(t, q); move(q) } },
    up: (q, { tap, v }) => { clearTimeout(wait); if (mode === 'open') { const i = near(q); return !tap && i >= 0 ? pick(i) : say(-1) } if (mode === 'edit' && hand) drop(v) },
  }))
  const all = document.createElement('div'); all.className = 'tk23 hit'; all.style.pointerEvents = 'none'; L.inn.prepend(all)
  finger19(p, all, { down: (q) => say(near(q)), move: (q) => say(near(q)), up: (q) => { const i = near(q); if (i >= 0) return pick(i); say(-1); shuts() } })
  finger19(p, heads[0].key, { down: () => kept && m.to({ n0: .5 }, F.OPENS), move: (q, [, dy]) => { if (hand) return move(q); if (kept && dy < -10) comes(q) }, up: (q, { tap, v }) => { m.to({ n0: 0 }, F.CLOSES); if (hand) { drop(v); if (mode !== 'edit' && !kept) m.to({ f: 0 }, F.GOES) } else if (tap && kept) comes() } })
  p.$('.zgrid').addEventListener('pointerdown', (e) => { if (e.target === e.currentTarget && mode === 'edit') edits(false) })
  p.dev.go23 = { p, m, tiles, opens: (n, q) => opens(tiles.get(n), q), shuts, edits, goes, comes, get mode() { return mode }, get order() { return order } }
  return still || !play ? undefined : loop22(root, (t) => play(t, { p, edits, comes }))
}

/* ================================================================== TWO OTHER WAYS */
/** Home with something else that comes when a tile is held: way({ L, xy, q, name, things }) → { comes(m), lay(u, h), near(q), says(i), end() } */
const other23 = (way, plays) => (root) => {
  const T = HOLD23, p = phone23(root, { page: grid23(), pale: .24 }), L = p.L; let me = null, mode = 'rest', over = -1, wait = 0; L.clip = L.inn
  const m = moves22({ u: 0, u1: 0, u2: 0, o: 0, h0: 0, h1: 0, h2: 0 }, (m) => { p.away(m.o); if (me) me.lay([m.u, m.u1, m.u2], [m.h0, m.h1, m.h2]); else L.draw([]) }).fine('u', 'u1', 'u2', 'o', 'h0', 'h1', 'h2')
  const say = (i) => { if (i === over) return; over = i; m.to({ h0: i === 0 ? 1 : 0, h1: i === 1 ? 1 : 0, h2: i === 2 ? 1 : 0 }, T.SWELL); me?.says?.(i) }
  const opens = (e, q) => {
    const name = e.dataset.app, xy = spot23(+e.dataset.i), tile = front23(p, name, xy); tile.lastChild.style.transform = 'translate(24px, 94px)'
    me = way({ L, tile, xy, q, name, things: can23(name).length > 2 ? can23(name) : ['edit', 'name', 'off'] }); Object.assign(me, { e, tile }); mode = 'open'; e.style.visibility = 'hidden'; all.style.pointerEvents = 'auto'; m.to({ o: 1 }, T.AWAY); me.comes(m)
  }
  const shuts = async () => { if (mode !== 'open') return; mode = 'goes'; say(-1); all.style.pointerEvents = 'none'; m.to({ u: 0, u1: 0, u2: 0 }, me.BACK); m.to({ o: 0 }, T.AWAY); await m.rests(); if (mode !== 'goes') return; me.end(); gone23(me.tile); me.e.style.visibility = ''; me = null; mode = 'rest'; m.draw() }
  const pick = async (i) => { say(i); await rest19(.32); shuts() }
  p.$$('.zgrid .zt').forEach((e, i) => { const [x, y] = spot23(i); e.style.left = x + 'px'; e.style.top = y + 'px'; finger19(p, e, {
    down: (q) => { if (mode !== 'rest') return false; clearTimeout(wait); wait = setTimeout(() => opens(e, q), T.WAIT * 1000 / (window.slow12 || 1)) },
    move: (q) => (mode === 'open' ? say(me.near(q)) : mode === 'rest' && clearTimeout(wait)),
    up: (q, { tap }) => { clearTimeout(wait); if (mode !== 'open') return; const i = me.near(q); if (!tap && i >= 0) pick(i); else say(-1) },
  }) })
  const all = document.createElement('div'); all.className = 'tk23 hit'; all.style.pointerEvents = 'none'; L.inn.prepend(all); finger19(p, all, { down: (q) => say(me.near(q)), move: (q) => say(me.near(q)), up: (q) => { const i = me.near(q); i >= 0 ? pick(i) : shuts() } })
  p.dev.go23 = { p, m, opens, shuts }; return still ? undefined : loop22(root, (t) => plays(t, p))
}
const line23 = (L, t) => { const e = document.createElement('span'); e.className = 'ln24'; e.innerHTML = sg12(THINGS23[t][1], 24); L.inn.append(e); return e }

/** 771: the tile turns black from under the finger, and the three stand on it. Its name becomes the word of the one the finger is on */
const on23 = ({ L, xy: [x, y], q, name, things }) => {
  const mid = [x + 83, y + 83], at = things.map((_, i) => [x + 36 + i * 47, y + 118]), signs = things.map((t, i) => { const e = line23(L, t); e.style.transform = `translate(${at[i][0]}px, ${at[i][1]}px) translate(-50%, -50%)`; return e })
  const words = document.createElement('span'); words.className = 'wd23'; words.style.transform = `translate(${x + 24}px, ${y + 22}px)`; words.innerHTML = [name, ...things.map((t) => THINGS23[t][0])].map((w, i) => `<i class="${i ? '' : 'on'}">${w}</i>`).join(''); L.inn.append(words)
  return {
    BACK: [.3, 1], comes: (m) => m.to({ u: 1 }, [.4, 1]), says: (i) => [...words.children].forEach((e, k) => e.classList.toggle('on', k === i + 1)), end: () => gone23(words, ...signs),
    near: ([a, b]) => at.findIndex((s) => Math.abs(a - s[0]) < 22 && b > y - 12 && b < y + 178),
    lay([u], h) {
      const r = mix(8, 83, u), k = smooth19(.5, 1, u), d = Math.max(...h)
      L.draw(u > .01 ? [pill19(mix(q[0], mid[0], u), mix(q[1], mid[1], u), 2 * r, 2 * r, mix(r, 29, k), mix(2, 2.64, k))] : []); signs.forEach((e, i) => (e.style.opacity = (smooth19(.6, .98, u) * (1 - .55 * d * (1 - h[i]))).toFixed(3)))
    },
  }
}
/** 772: three drops leave the tile one after the other and stand round the finger; over the one that is meant is its word */
const ring23 = ({ L, tile, q, things }) => {
  const R = 106, n = things.length, turns = [0, 14, -14, 28, -28, 42, -42, 56, -56, 70, -70, 90, -90], put = (a) => things.map((_, i) => { const v = (a + (i - (n - 1) / 2) * 50) * Math.PI / 180; return [q[0] + R * Math.sin(v), q[1] - R * Math.cos(v)] })
  const fits = (l) => l.every(([x, y]) => x > 42 && x < 318 && y > 112), at = put(turns.find((a) => fits(put(a))) ?? 180), signs = things.map((t) => line23(L, t)), word = document.createElement('span'); word.className = 'ov23'; tile.parentNode.append(word)
  return {
    BACK: [.3, 1], end: () => gone23(word, ...signs), says: (i) => { word.classList.toggle('on', i >= 0); if (i < 0) return; word.textContent = THINGS23[things[i]][0]; const w = word.offsetWidth / 2; word.style.transform = `translate(${clamp(at[i][0], 14 + w, 346 - w)}px, ${at[i][1] - 50}px) translate(-50%, -50%)` },
    comes(m) { m.to({ u: 1 }, LQ19.GROW); [50, 95].forEach((t, i) => setTimeout(() => m.at.o && m.to({ ['u' + (i + 1)]: 1 }, LQ19.GROW), t)) },
    near: (p) => { let b = -1, d = 50; at.forEach(([x, y], i) => { const k = Math.hypot(p[0] - x, p[1] - y); if (k < d) { d = k; b = i } }); return b },
    lay(us, h) {
      const els = [Object.assign(disc19(q[0], q[1], 24 * smooth19(0, .35, us[0]) * (1 - smooth19(.45, .95, us[n - 1])) - 1), { span: 60 })], d = Math.max(...h)
      at.forEach((a, i) => {
        const g = us[i], x = mix(q[0], a[0], g), y = mix(q[1], a[1], g); if (g > .02) els.push({ ...disc19(x, y, mix(14, 32, smooth19(0, .8, g)) + 4 * h[i]), k: 26 * (1 - smooth19(.5, .9, g)) + .02, far: .02 })
        signs[i].style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) translate(-50%, -50%)`; signs[i].style.opacity = (smooth19(.6, 1, g) * (1 - .55 * d * (1 - h[i]))).toFixed(3)
      })
      L.draw(us[0] > .02 ? els : [])
    },
  }
}

/* ================================================================== BY THEMSELVES */
/** held, and on to one of the three; held once more and let go, and then a touch beside it */
const plays770 = async (t, h) => {
  await t.drag(h.p, [[92, 336], [94, 330], [128, 268], [134, 214]], 1.1, .95); await t.wait(1.6)
  await t.drag(h.p, [[262, 500], [262, 501]], .06, .75); await t.wait(1); await t.tap(h.p, 180, 720); await t.wait(.6)
}
/** a finger that rests at a place for a while on its way (it is led by how far it goes) */
const rests23 = ([x, y], n = 60) => [...Array(n)].map((_, i) => [x + (i % 2) * 1.6, y])
/** Edit; one gets another place and is taken back; one's own is opened; one goes into the trash and comes back out of it; Done */
const plays773 = async (t, h) => {
  await t.drag(h.p, [[92, 336], [94, 330], [70, 280], [54, 244]], .9, .8); await t.wait(1.1)
  await t.drag(h.p, [[96, 480], [180, 400], [266, 300], ...rests23([266, 300])], 1.5, .1); await t.wait(1)
  await t.drag(h.p, [[96, 300], [180, 500], [254, 748]], 1, .1); await t.wait(1.8)
  await t.drag(h.p, [[96, 480], [100, 620], [108, 748]], .9, .1); await t.wait(1.8)
  await t.tap(h.p, 108, 758); await t.wait(1.2); await t.tap(h.p, 180, 30); await t.wait(.8)
}
const plays771 = async (t, p) => { await t.drag(p, [[92, 322], [70, 330], [60, 334], [100, 336], [138, 336]], 1.6, .95); await t.wait(1.5) }
const plays772 = async (t, p) => { await t.drag(p, [[104, 330], [100, 312], [60, 262], [110, 236], [168, 240], [198, 268]], 1.6, 1); await t.wait(1.5) }
