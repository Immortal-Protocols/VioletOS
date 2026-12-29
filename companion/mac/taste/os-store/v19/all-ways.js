// Made by make.py from ways19.js, rows19-ways.js
'use strict'
{ const group19 = (title, list) => GROUP19('ways', title, list)
// Version 19: six ways to branch. The same four things in each, on Home, so that only the way differs. One thumb is enough: hold her key, slide to one, let go.
'use strict'
const PICK19 = [['Talk', 'mic'], ['Write', 'write'], ['Look', 'eye19'], ['Make', 'plus']]
const K19 = { x: 180, y: 748, r: 34 }
const FAN19 = [[-1.15, 60, 660], [-.42, 137, 602], [.42, 223, 602], [1.15, 300, 660]]
const STEM19 = [[180, 740], [200, 660], [160, 590], [184, 486]], stemAt19 = (u) => cubic19(...STEM19, u)

/** Each way: at(i, g, h, c) → where the head of i is and what is drawn for it; body(m) → what they grow out of; wait: when each one sets off (s); word: where its name stands */
const WAYS19 = {
  fan: () => { const W = FAN19.map(([a, x, y]) => way19(rim19(a * .8, 22, K19), angle19(a * 1.2), [x, y], angle19(a * .12))); return { at: (i, g, h) => branch19({ way: W[i], g, head: [64, 64], size: grown19(g) * (1 + .1 * h) }), body: (m) => disc19(K19.x, K19.y, K19.r - 1.5 * m.p), wait: [.05, 0, 0, .05], word: 'over' } },
  edge: () => { const W = FAN19.map(([a, x, y]) => way19([180 + a * 44, 782], angle19(a * .95), [x, y - 6], angle19(a * .1))), hump = (m) => (x) => { const v = (x - 180) / mix(62, 104, clamp(m.e / 34, 0, 1)); return Math.max(0, (m.e + 1.6) * Math.exp(-v * v * (1 + .4 * v * v)) - 1.6) }
    return { edge: true, at: (i, g, h) => branch19({ way: W[i], g, head: [64, 64], size: grown19(g) * (1 + .1 * h), foot: 20, neck: 3.6, k: 46 }), body: (m) => Object.assign(edge19('foot', hump(m), 120), { span: 90 }), wait: [.05, 0, 0, .05], word: 'over' } },
  stem: () => { const L = [[1, 184, 440, 1, 68], [-1, 88, 640, .3, 122], [1, 272, 584, .54, 116], [-1, 92, 524, .8, 118]], lean = (i) => [L[i][0], 0]
    const W = L.map(([side, x, y, u, w], i) => (i ? way19(stemAt19(u - .1), [side * .8, -.6], [x - side * (w / 2 - 23), y], lean(i)) : way19(stemAt19(.9), [0, -1], [x, y], [0, -1])))
    const stem = (g) => limb19(part19(STEM19, g), (u) => mix(10, 3.8, (u * g) ** .7) * Math.min(1, .5 + g))
    return { leaves: L, at: (i, g, h, c, o, t = 1) => { const w = L[i][4]; g *= smooth19(L[i][3] - .04, Math.min(1, L[i][3] + .26), t); if (g < .02) return null; return i ? branch19({ way: W[i], g, head: [w, 46], size: grown19(g) * (1 + .06 * h), port: [-L[i][0] * (w / 2 - 23), 0], neck: 3, foot: 4.4, k: 30, full: .8, root: 1.6 }) : branch19({ way: W[0], g, head: [68, 68], size: grown19(g) * (1 + .1 * h), neck: 3.4, foot: 3.8, k: 6 }) }, body: (m) => { const key = disc19(K19.x, K19.y, K19.r - 1.5 * m.p); return Object.assign(m.t > .01 ? join19(30, key, stem(m.t)) : key, { span: 30 }) }, wait: [0, 0, 0, 0], word: 'in', keep: (i) => Math.min(1, L[i][3] + .26) } },
  lobes: () => { const P = [[64, 676], [140, 648], [220, 648], [296, 676]]; return { at: (i, g, h) => { const x = mix(180, P[i][0], g), y = mix(738, P[i][1] - 5 * h, g), size = grown19(g) * (1 + .09 * h); return { ...disc19(x, y, 43 * size), k: 64 * Math.min(1, .3 + g), far: 64 * Math.min(1, .3 + g), x, y, size } }, body: (m) => { const v = m.t, w = mix(68, 206, v), h = mix(68, 112, v); return pill19(180, mix(748, 725, v), w - 3 * m.p, h - 3 * m.p, h / 2) }, wait: [.02, 0, 0, .02], word: 'under' } },
  beads: () => ({ at: (i, g, h) => { const y = K19.y - 76 * (i + 1) * g, size = mix(.6, 1, smooth19(0, .9, g)) * (1 + .1 * h); return { ...disc19(180, y, 32 * size), k: 40, far: 40, x: 180, y, size } }, body: (m) => disc19(K19.x, K19.y, K19.r - 1.5 * m.p), wait: [0, 0, 0, 0], word: 'right' }),
  drops: () => { const W = FAN19.map(([a, x, y]) => way19(rim19(a * .8, 22, K19), angle19(a * 1.2), [x, y - 6], angle19(a * .12))); return { parts: true, at: (i, g, h, c, off) => { const b = branch19({ way: W[i], g, head: [64, 64], size: grown19(g) * (1 + .1 * h), cut: c }); if (c < .999) return b; const x = b.x + off[0], y = b.y + off[1]; return { ...disc19(x, y, 32 * b.size), k: LQ19.REACH, far: 14, x, y, size: b.size } }, body: (m) => disc19(K19.x, K19.y, K19.r - 1.5 * m.p), wait: [.05, 0, 0, .05], word: 'over' } },
}
/** The liquid on a dark page: white, out of a white key; or black, with a fine line round it */
const TONES19 = { white: { dark: true, ink: '#ffffff', inside: true, cls: 'wh19' }, line: { dark: true, line: '#4a4a4a', inside: true, cls: 'bl19' } }
const branches19 = (how, tone) => (root) => { const p = scene19(root, home12(), TONES19[tone]), L = p.L, F = WAYS19[how](), n = PICK19.length, key = her19(p, 32), run = { on: false, over: -1, at: 0 }
  const heads = PICK19.map(([t, s], i) => { const e = document.createElement('button'); e.className = 'hd19' + (F.leaves && i ? ' pl' : ''); e.setAttribute('aria-label', t); e.innerHTML = F.word === 'under' ? `<span class="tw19">${sg12(s, 24)}<span>${t}</span></span>` : F.leaves && i ? `<span class="lf19">${sg12(s, 20)}<span>${t}</span></span>` : sg12(s, 26); if (F.leaves) e.style.width = F.leaves[i][4] + 'px'; if (F.leaves && !i) e.style.height = '68px'; L.inn.append(e); return e }), words = PICK19.map(([t], i) => (F.word === 'over' || F.word === 'right' || (F.leaves && !i) ? word19(p, t) : null))
  const from = { o: 0, p: 0, t: 0, e: F.edge ? 8 : 0 }; for (let i = 0; i < n; i++) Object.assign(from, { ['g' + i]: 0, ['h' + i]: 0, ['c' + i]: 0, ['x' + i]: 0, ['y' + i]: 0 })
  const grip = F.edge ? Object.assign(document.createElement('div'), { className: 'hit gr19' }) : null; if (grip) { L.inn.append(grip); key.remove() }
  const m = live12(from, (m) => { const B = [...Array(n).keys()].map((i) => F.at(i, clamp(m['g' + i], 0, 1.06), m['h' + i], m['c' + i], [m['x' + i], m['y' + i]], m.t)), seen = B.filter((b, i) => b && m['g' + i] > .02), L0 = (i) => F.leaves[i][3]; L.draw([F.body(m), ...seen])
    B.forEach((b, i) => { if (!b) { heads[i].style.visibility = 'hidden'; heads[i].inert = true; if (words[i]) words[i].style.visibility = 'hidden'; return } const g = m['g' + i] * (F.leaves ? smooth19(i ? L0(i) - .04 : .8, i ? Math.min(1, L0(i) + .26) : 1, m.t) : 1), v = smooth19(.55, .95, g); stand19(heads[i], b.x, b.y, b.size * (F.leaves && i ? 1 : 1), v); heads[i].inert = g < .5; const w = words[i]; if (w) F.word === 'right' ? lies19(w, b.x + 48, b.y, smooth19(.7, 1, g), 'left') : lies19(w, b.x, b.y - 32 * b.size - 17, smooth19(.75, 1, g)) })
    stand19(key, K19.x, F.word === 'under' ? mix(748, 748, m.t) : K19.y, 1 - .04 * m.p, 1); p.away(m.o) })
  const wait = (s, f) => { const me = run.at; still || !s ? f() : setTimeout(() => me === run.at && f(), s * 1000 / (window.slow12 || 1)) }
  const over = (i) => { if (i === run.over) return; run.over = i; const t = {}; for (let j = 0; j < n; j++) t['h' + j] = j === i ? 1 : 0; m.to(t, [.22, 1]) }
  const open = () => { run.on = true; run.at++; run.over = -1; m.to({ o: 1 }, [.36, 1]); m.to({ t: 1 }, [.46, 1]); if (F.edge) m.to({ e: 36 }, [.34, 1]); for (let i = 0; i < n; i++) { m.to({ ['x' + i]: 0, ['y' + i]: 0 }, [.3, 1]); wait(F.wait[i], () => m.to({ ['g' + i]: 1 }, LQ19.GROW)); if (F.parts) wait(.36 + F.wait[i], () => m.to({ ['c' + i]: 1 }, [.24, 1])) } }
  const shut = (keep = -1) => { run.on = false; run.at++; for (let i = 0; i < n; i++) if (i !== keep) { m.to({ ['c' + i]: 0 }, [.12, 1]); m.to({ ['g' + i]: 0, ['x' + i]: 0, ['y' + i]: 0 }, LQ19.BACK) } if (keep < 0) { over(-1); m.to({ o: 0 }, [.3, 1]); m.to({ t: 0 }, LQ19.BACK); if (F.edge) m.to({ e: 8 }, [.3, 1]) } }
  /* the others flow back first; what was chosen follows, and her key says what it is now */
  const pick = (i) => { over(i); shut(i); if (F.keep) m.to({ t: F.keep(i) }, [.3, 1]); wait(.2, () => { const me = ++run.at; m.to({ ['c' + i]: 0 }, [.12, 1]); m.to({ ['g' + i]: 0 }, [.3, 1]); m.to({ t: 0 }, F.keep ? [.36, 1] : [.3, 1]); m.to({ o: 0 }, [.4, 1]); if (F.edge) m.to({ e: 8 }, [.34, 1]); over(-1); wait(.12, () => key.sign(sg12(PICK19[i][1], 28))); setTimeout(() => me === run.at && !run.on && key.sign(''), 1500 / (window.slow12 || 1)) }) }
  const near = (q) => { let b = -1, d = 58; for (let i = 0; i < n; i++) { const e = F.at(i, 1, 0, 0, [0, 0]), k = F.leaves && i ? Math.hypot(Math.max(0, Math.abs(q[0] - e.x) - 40), q[1] - e.y) : Math.hypot(q[0] - e.x, q[1] - e.y); if (k < d) { d = k; b = i } } return b }
  const hold = (el) => { let was = false; finger19(p, el, { down: () => { was = run.on; key.sign(''); m.to({ p: 1 }, [.1, 1]); if (!was && !F.edge) open() }, move: (q, d) => { if (F.edge && !run.on) { m.hold({ e: clamp(8 - d[1] * .7, 8, 44) }); if (d[1] < -34) open(); return } over(near(q)) }, up: (q, { tap }) => { m.to({ p: 0 }, [.26, 1]); if (tap) return was ? shut() : F.edge ? open() : 0; if (!run.on) return m.to({ e: 8 }, [.3, 1]); const i = near(q); i >= 0 ? pick(i) : F.edge ? 0 : shut() } }) }
  hold(grip || key); heads.forEach((e, i) => { let g0 = null; finger19(p, e, { down: () => { over(i) }, move: (q, d) => { if (F.parts) { m.hold({ ['x' + i]: d[0], ['y' + i]: d[1] }); return } over(near(q)) }, up: (q, { tap }) => { if (F.parts && !tap) { if (Math.hypot(q[0] - K19.x, q[1] - K19.y) < 74) return pick(i); over(-1); return m.to({ ['x' + i]: 0, ['y' + i]: 0 }, [.4, 1]) } const j = tap ? i : near(q); j >= 0 ? pick(j) : over(-1) } }) })
  p.s.addEventListener('pointerdown', () => run.on && shut()); p.dev.homeward = () => run.on && shut(); p.dev.go12 = { p, m, open, shut, pick, L }; if (still) open(); else m.draw()
  play19(root, p.dev, async (w, h) => { const el = grip || key, H = (i) => { const e = F.at(i, 1, 0, 0, [0, 0]); return [e.x, e.y] }; if (F.edge) await h.drag(el, [[182, 760], [180, 730]], .3, { from: [180, 792] }); else await h.tap(el); await w(1.9)
    if (F.parts) { await h.drag(heads[2], [[236, 560], [196, 690], [182, 744]], .9, { from: H(2) }); await w(2.4) } else { await h.tap(heads[1]); await w(2.4) }
    const T = F.leaves ? 2 : 3; if (F.edge) await h.drag(el, [[182, 748], [190, 700], H(2)], .7, { from: [180, 792] }); else await h.drag(el, [[186, 716], H(T)], .7, { hold: .34 }); await w(2.6) }, { reset: () => shut(), rest: () => !run.on }) }

// [number, id, name, mount, width]
'use strict'
;(window.ROWS19 ||= []).push(() => {
  group19('How it branches', [
    [500, 'lq19-fan', 'Out of her key', branches19('fan')],
    [501, 'lq19-edge', 'Out of the edge', branches19('edge')],
    [502, 'lq19-stem', 'A stem with leaves', branches19('stem')],
    [503, 'lq19-lobes', 'One body', branches19('lobes')],
    [504, 'lq19-beads', 'A string', branches19('beads')],
    [505, 'lq19-drops', 'They let go', branches19('drops')],
    [518, 'lq19-white', 'Dark page, white', branches19('fan', 'white')],
    [519, 'lq19-line', 'Dark page, a line', branches19('stem', 'line')],
  ])
})

}
