// Made by make.py from control18.js, edge18.js, open18.js, rows18.js
'use strict'
{ const group18 = (title, list) => GROUP18('main', title, list)
// Version 18: the control center. Light and sound are lines again, a search stands over the keys, and there is room between the lines and the edge. What stands in it lies in the black from the
// first moment on: the liquid uncovers it as it comes, and one movement goes from the edge to the keys and on to Violet. Her large ring does not travel: it comes softly where it belongs.
'use strict'
const CC18 = { X: 26, W: 308, FIND: 46, KEYS: 102, KEY: 56, LINES: 168, ROW: 40, ROOM: 26, UNDER: 18, RING: 52, BIG: [278, 164] }
const LINE18 = { LINE: [16, 30], SIGN: 24, GAP: 14, FIG: 34, GIVE: 12, THIN: 3 } //   a line of 16 between its sign and its figure; held it is 30
const PILL18 = { LINE: [32, 40], SIGN: 18, GIVE: 12, THIN: 3 } //                      a line of 32 with its sign in it
/* the forms. calm, pulled: as in belly17.js. out: its own lower corners are round, not the page's. card: it stands free, 8 from the glass */
const EDGE18 = { ...TOP17, pulled: [128, 200] }
const HANG18 = { ...TOP17, calm: [16, 150], pulled: [104, 180], bows: 0, tilt: 60, round: [49.5, 49.5], out: true }
const CARD18 = { ...TOP17, calm: [0, 120], pulled: [44, 150], bows: 0, tilt: 0, round: [44, 44], out: true, card: true }

/* ------------------------------------------------------------------ the lines */
/** A line between its sign and its figure: under a finger it gets thick, and it answers at once wherever it is taken */
const line18 = (el, { icon, w = 308, h = CC18.ROW, steps = 0, get, set, fig = true }) => { const S = LINE18, x0 = S.SIGN + S.GAP, L = w - x0 - (fig ? S.FIG + S.GAP - 4 : 0)
  el.innerHTML = `<div class="zsl13b" role="slider" tabindex="0" aria-label="${icon}" style="width:${w}px;height:${h}px"><span class="sgn">${sg12(icon, S.SIGN)}</span><span class="trk13"><i></i></span><span class="fgr zn"${fig ? '' : ' hidden'}></span></div>`
  const e = el.firstChild, s = e.querySelector('.sgn'), t = e.querySelector('.trk13'), i = t.firstChild, n = e.querySelector('.fgr')
  const m = live12({ v: get(), g: 0, o: 0 }, ({ v, g, o }) => { const over = Math.max(0, o), under = Math.min(0, o), th = mix(...S.LINE, g) - S.THIN * Math.abs(o) / S.GIVE, len = L + over - under
    Object.assign(t.style, { left: x0 + under + 'px', width: len + 'px', height: th + 'px', top: h / 2 - th / 2 + 'px', borderRadius: th / 2 + 'px' }); i.style.width = `${(len * clamp(v, 0, 1)).toFixed(2)}px`
    const q = Math.round((steps ? Math.round(v * steps) / steps : v) * 100); if (n._n !== q) n.textContent = n._n = q; n.style.color = `rgb(${[154, 154, 154].map((c) => Math.round(mix(c, 236, g))).join(' ')})`; s.style.transform = `translateX(${under.toFixed(1)}px)`; n.style.transform = `translateX(${over.toFixed(1)}px)` })
  m.draw(); return drag13(el, m, { len: L, get, set, steps, give: S.GIVE }) }
/** A thicker line with its sign in it */
const pill18 = (el, { icon, w = 308, h = PILL18.LINE[0], steps = 0, get, set }) => { const S = PILL18, in_ = `${sg12(icon, S.SIGN)}<em class="zn"></em>`
  el.innerHTML = `<div class="pl18" role="slider" tabindex="0" aria-label="${icon}" style="width:${w}px;height:${h}px"><span class="trk"><b>${in_}</b><i></i><b class="ov">${in_}</b></span></div>`
  const t = el.querySelector('.trk'), i = t.querySelector('i'), ov = t.querySelector('.ov'), n = [...t.querySelectorAll('em')]
  const m = live12({ v: get(), g: 0, o: 0 }, ({ v, g, o }) => { const over = Math.max(0, o), under = Math.min(0, o), th = mix(...S.LINE, g) - S.THIN * Math.abs(o) / S.GIVE, len = w + over - under, f = len * clamp(v, 0, 1)
    Object.assign(t.style, { left: under + 'px', width: len + 'px', height: th + 'px', top: h / 2 - th / 2 + 'px', borderRadius: th / 2 + 'px' }); i.style.width = f.toFixed(2) + 'px'; ov.style.clipPath = `inset(0 ${(len - f).toFixed(2)}px 0 0)`; const q = Math.round((steps ? Math.round(v * steps) / steps : v) * 100); n.forEach((e) => { if (e._n !== q) e.textContent = e._n = q }) })
  m.draw(); return drag13(el, m, { len: w, get, set, steps, give: S.GIVE }) }
const find18 = (y) => `<button class="fd18" data-find aria-label="Search" style="left:${CC18.X}px;top:${y}px;width:${CC18.W}px">${sg12('search14', 20)}<span>Search</span></button>`
/** What stands in the black: a search, five keys, light and sound. lines: 'line', 'pill' (the sign is in it) or 'two' (beside each other) */
const stands18 = (lines) => { const C = CC18, two = lines === 'two', pill = lines === 'pill', w = two ? (C.W - 20) / 2 : C.W, step = pill ? PILL18.LINE[0] + 8 : C.ROW, y = C.LINES + (pill ? 6 : 0), at = two ? [[C.X, y], [C.X + w + 20, y]] : [[C.X, y], [C.X, y + step]]
  const box = (n, [l, t]) => `<div data-${n} style="position:absolute;left:${l}px;top:${t}px;width:${w}px"></div>`
  return { w, ends: at[1][1] + (pill ? PILL18.LINE[0] : C.ROW / 2 + LINE18.LINE[0] / 2), html: `${find18(C.FIND)}<div class="zrow5" style="position:absolute;left:${C.X}px;width:${C.W}px;top:${C.KEYS}px">${SWS13.map(([n, t]) => `<button class="zk" data-sw="${n}" aria-label="${t}" style="width:${C.KEY}px;height:${C.KEY}px"></button>`).join('')}</div>${box('sun', at[0])}${box('sound', at[1])}` } }

/* ------------------------------------------------------------------ the black */
const drop18 = { x: 180, w: 14.2, h: 36, r: 14.2, k: 22 }
/** How far down the black is at x */
const at18 = (E, b, x) => { if (b.tip <= 0) return 0; if (!E.out) return at17(E, b, x); const long = long17(E, b), base = b.tip - long, runs = Math.min(26, b.tip * .8), dry = runs * (1 - smooth16(0, 40, base)), w = mix(E.calm[1], E.pulled[1], own17(E, b)) * mix(E.first, 1, smooth16(0, E.full, b.tip)), k = b.off / 180, v = x - 180 - b.off, h = hill17(v / Math.max(40, w * (v > 0 ? 1 - E.skew * k : 1 + E.skew * k)), E.belly)
  if (E.card) return Math.max(0, base + long * h); const R = Math.min(E.round[0], base * .8) * (1 - smooth16(660, 800, b.tip)); return Math.max(0, smax16(base - (1 - h) * dry + long * h, 0, runs) - (R > 0 ? round17(Math.abs(x - 180) - (180 - R), R) : 0)) }
const cardAt18 = (E, b) => { const e = smooth16(26, 132, b.tip), f = smooth16(E.FIRST + 40, 680, b.tip); return { l: mix(mix(180 - drop18.w, 8, e), 0, f), t: mix(mix(-22, 8, e), 0, f), R: mix(mix(drop18.r, 44, e), 49.5, f) } }
const path18 = (E, b, small) => { if (!E.card) { if (!E.out) return topPath17(E, b, small); const m = small && small.w < 40 ? smooth16(4, 30, b.tip) : 0; let d = 'M-10 -10'; for (let x = -10; x <= 370; x += b.tip < 90 ? .75 : 1) { const y = at18(E, b, clamp(x, 0, 360)), s = small ? hangs16(small, x - small.x, m) : 0; d += `L${x} ${(s <= 0 || y > small.h + 20 ? Math.max(y, s) : smax16(y, s, Math.max(.01, Math.min(y, s, 14)))).toFixed(2)}` } return d + 'L370 -10Z' }
  if (b.tip < 27) return topPath17(TOP17, { ...b, tip: 0 }, { ...small, h: Math.max(36, b.tip + 10) }); const { l, t, R } = cardAt18(E, b), r = 360 - l, h = Math.max(36, b.tip), rr = Math.min(R, (r - l) / 2, (h - t) / 2), cut = (x) => round17(Math.abs(x - 180) - ((r - l) / 2 - rr), rr), up = [], down = []; const N = 120; for (let i = 0; i <= N; i++) { const q = i / N, x = l + (r - l) * (.5 - .5 * Math.cos(q * Math.PI)); up.push(`${x.toFixed(2)} ${(t + cut(x)).toFixed(2)}`); down.unshift(`${x.toFixed(2)} ${(Math.max(36, at18(E, b, x)) - cut(x)).toFixed(2)}`) } return 'M' + up.join('L') + 'L' + down.join('L') + 'Z' }
/** So far down it stands when the keys are there: room under the lines over all of their width, and her ring under them */
const first18 = (E, ends) => { const C = CC18; if (E.out) return ends + 18 + 2 * .33 * C.RING + (E.card ? 26 : 30); let t = ends + 60; while (Math.min(...[26, 40, 60, 80].map((x) => at17(E, { tip: t, off: 0, pull: 0 }, x))) < ends + C.ROOM) t += .5; return t }

/* ================================================================== THE CONTROL CENTER */
/** form: EDGE18, HANG18, CARD18. comes: 'lies' (the liquid uncovers it) or 'hangs' (it comes down with the edge). begin: 0 up, 1 the keys. word: what stands at the top is hers and flows open */
const control18 = ({ form = EDGE18, lines = 'line', comes = 'hangs', begin = 0, word = '', play } = {}) => (root) => { const C = CC18, B = BELLY16, IN = stands18(lines), E = { ...form }, FIRST = (E.FIRST = first18(form, IN.ends)), ALL = ALL17(E), p = phone12(root, home12(), { dark: false, edge: false }), host = p.dev.querySelector('.edge'), st = state12(p); st.busy = 0
  const WORD = { x: 180, w: 126, h: 43.7, r: 21.8, k: 26 }, SEAT = [72, 21.85, 30], small = word ? WORD : drop18
  host.innerHTML = '<svg viewBox="0 0 360 800" aria-hidden="true" style="position:absolute;inset:0;width:360px;height:800px;overflow:visible"><path fill="#000"/></svg><div class="zg" tabindex="-1"></div><div class="zi zd"><div class="c"></div></div>'; const path = host.querySelector('path'), g = host.querySelector('.zg'), zi = host.querySelector('.zi'), c = zi.firstElementChild
  c.innerHTML = `<div data-a style="inset:0">${IN.html}</div><svg data-rim viewBox="0 0 360 800" aria-hidden="true" style="left:0;top:0;width:360px;height:800px;overflow:visible;pointer-events:none"><path fill="none" stroke="#000"/></svg><div data-r style="left:98px;top:0;width:164px;height:164px"><i class="hl18"></i></div>${word ? `<div data-w style="inset:0"><span class="wd16" style="left:92px;top:11.85px">${word}</span><span class="ed16" style="right:71px;top:11.85px">${BARS15}</span></div>` : ''}<div class="bg18" data-big style="left:98px;top:${C.BIG[0] - 82}px;width:164px;height:164px"></div><div data-b style="inset:0"><div data-say style="position:absolute;left:28px;top:378px;width:304px"></div><div data-talk style="position:absolute;left:24px;top:682px"></div></div><div class="zg" data-foot style="left:0;width:360px;top:752px;height:48px"></div>`
  const $ = (q) => c.querySelector(q), A = $('[data-a]'), R = $('[data-r]'), P = $('[data-b]'), G = $('[data-big]'), foot = $('[data-foot]'), T = $('[data-w]'), rim = $('[data-rim] path'), band = [...p.s.querySelectorAll(':scope > .band > span')], dim = dims12(p, st), veil = document.createElement('i'); veil.className = 'zdim'; p.s.append(veil)
  const slider = lines === 'pill' ? pill18 : line18; switches12(c, p, st, () => $('.zrow5')); slider($('[data-sun]'), { icon: 'sun', w: IN.w, fig: lines !== 'two', get: () => st.sun, set: dim }); slider($('[data-sound]'), { icon: 'sound', steps: 15, w: IN.w, fig: lines !== 'two', get: () => st.sound, set: (v) => (st.sound = v) })
  const ring = ringIn16(R), large = ringIn16(G), bar = bar13(p, $('[data-talk]'), { w: 312, onmute: (q) => { large.voice = q ? null : VOICE12.you }, onstop: () => { run++; words.hush(); say('listen', VOICE12.you) }, onend: () => to(0) }), words = words13($('[data-say]'), { w: 304, kind: 'said', align: 'mid' }); let stage = 0, run = 0, poured = false, leaves = false; if (T) barsLife15(T, VOICE12.you)
  const quiet = word ? 'listen' : 'idle', say = (k, v) => { large.mode(k); large.voice = v || null; bar.set(k) }
  /* her page: the ring comes softly where it stands, then what belongs to it */
  const page = live12({ o: 0, r: 0 }, ({ o, r }) => { if (leaves) return; P.style.opacity = o.toFixed(3); P.style.visibility = o < .01 ? 'hidden' : ''; G.style.opacity = r.toFixed(3); G.style.visibility = r < .01 ? 'hidden' : ''; G.style.transform = `scale(${(.92 + .08 * r).toFixed(4)})`; G.style.filter = r > .99 ? '' : `blur(${(7 * (1 - r)).toFixed(1)}px)` })
  const base0 = at18(E, { tip: FIRST, off: 0, pull: 0 }, 40)
  const m = body17(E, (b) => { const t = b.tip, d = path18(E, b.on ? b : { ...b, tip: 0 }, small), deep = (x) => (b.on ? (E.card ? (Math.abs(x - 180) < 180 - cardAt18(E, b).l && t > 27 ? at18(E, b, x) : 0) : at18(E, b, x)) : 0); path.setAttribute('d', d); zi.style.clipPath = `path('${d}')`; rim.setAttribute('d', b.on && !E.card ? d : 'M0 0'); rim.style.strokeWidth = 14; rim.style.filter = 'blur(4px)'
    const way = clamp((t - FIRST) / (ALL - FIRST), 0, 1), goes = poured ? 0 : 1 - smooth16(.03, .26, way), o = b.on ? (comes === 'hangs' ? 1 : smooth16(26, 104, t)) * goes : 0; A.style.opacity = o.toFixed(3); A.style.visibility = o < .01 ? 'hidden' : ''; A.inert = goes < .5
    const down = comes === 'hangs' ? Math.min(0, deep(40) - base0) : -16 * (1 - smooth16(20, FIRST, t)); A.style.transform = `translateY(${down.toFixed(1)}px)`; A.style.maskImage = A.style.webkitMaskImage = down < -.5 && comes === 'hangs' ? `linear-gradient(rgb(0 0 0 / 0) ${(6 - down).toFixed(1)}px, #000 ${(46 - down).toFixed(1)}px)` : ''
    let x = 180 + (E.card ? .4 : 1) * b.off, y = t - (E.card ? 26 : C.UNDER) - .33 * C.RING, k = smooth16(58, 112, t) * (1 - smooth16(FIRST + 40, FIRST + 190, t)); if (leaves) k = 0; if (word && (poured || !b.on)) { [x, y] = SEAT; k = poured ? clamp(1 - (t - 6) / 34, 0, 1) : 1; ring.size = SEAT[2] } else ring.size = C.RING
    R.style.transform = `translate(${(x - 180).toFixed(2)}px, ${(y - 82).toFixed(2)}px)`; R.style.opacity = k.toFixed(3); R.style.visibility = k < .01 ? 'hidden' : ''
    if (leaves) { const q = smooth16(420, 800, t), y0 = -(ALL - t) / 3; P.style.opacity = q.toFixed(3); P.style.transform = G.style.transform = `translateY(${y0.toFixed(1)}px)`; G.style.opacity = smooth16(260, 780, t).toFixed(3); G.style.visibility = ''; G.style.filter = '' } else { P.style.transform = ''; const there = t > 520 && (stage === 2 || m.held); if (there !== !!page._t) { page._t = there; page.to({ r: there ? 1 : 0 }, there ? [.5, 1] : [.2, 1]) } }
    if (T) { const h = poured ? clamp(1 - (t - 6) / 34, 0, 1) : 1; T.style.opacity = h.toFixed(3); T.style.filter = h > .99 ? '' : `blur(${(5 * (1 - h)).toFixed(1)}px)` }
    veil.style.opacity = (.36 * smooth16(40, FIRST, t)).toFixed(3); band.forEach((e, i) => (e.style.opacity = (1 - Math.max(smooth16(0, 15, deep(i ? 286 : 74)), word ? 1 : 0)).toFixed(3))); Object.assign(g.style, { left: (t > 20 ? 0 : 180 - small.w - 24) + 'px', width: (t > 20 ? 360 : 2 * small.w + 48) + 'px', top: 0, height: Math.max(t > 20 ? deep(60) : 0, small.h + 6) + 'px' }); foot.style.visibility = stage === 2 ? '' : 'hidden' })
  const talk = async (on) => { const me = ++run; words.clear(); if (!on) { ring.mode(quiet); bar.set(''); return } say('listen', VOICE12.you); await sleep12(900); if (me !== run) return; await words.say('Is my tide table ready?', { every: 'voice', heard: true }); if (me !== run) return; await sleep12(400); if (me !== run) return; say('think'); await sleep12(1100); if (me !== run) return; await words.leave(); if (me !== run) return; say('speak', VOICE12.her); await words.say('Two more minutes. It draws the curve of the day now.', { every: 'voice' }); if (me === run) say('listen', VOICE12.you) }
  const to = (n, v = 0) => { const was = stage; stage = n; if (n === 2) { if (was !== 2 || !leaves) talk(true); if (leaves) m.go(ALL, B.HERS, v); else m.all(v); m.rest(() => { if (stage !== 2) return; leaves = false; P.style.transform = G.style.transform = ''; page.to({ o: 1, r: 1 }, [.34, 1]) }) } else if (n) { page.set({ o: 0 }); m.go(FIRST, B.KEYS, v) } else { if (was === 2 && !leaves) leaves = true; talk(false); m.away(v); m.rest(() => { if (stage) return; leaves = poured = false; page._t = false; page.set({ o: 0, r: 0 }); m.draw() }) } }
  /* a finger: the lowest point is under it, one to one, all the way: nothing holds it at the keys */
  const grab = (el) => el.addEventListener('pointerdown', (ev) => { if (ev.button) return; ev.stopPropagation(); const box = p.s.getBoundingClientRect(), k = box.width / 360, x = (q) => (q.clientX - box.left) / k, y = (q) => (q.clientY - box.top) / k, y0 = y(ev), t0 = m.b.tip, from = stage, up = from === 2, fresh = !from && t0 < 1; let on = false, v = 0, py = y0, tm = performance.now(); try { el.setPointerCapture(ev.pointerId) } catch {}
    const mv = (q) => { const dy = y(q) - y0, now = performance.now(); if (!on && Math.abs(dy) < 4) return; if (!on) { on = true; if (fresh) poured = !!word; if (up) { leaves = true; run++; words.hush() } } v = v * .5 + (y(q) - py) / Math.max(.004, (now - tm) / 1000) * .5; py = y(q); tm = now; const t = up ? y(q) + (ALL - y0) * (1 - smooth16(0, 260, -dy)) : fresh ? dy + (y0 + 22) * smooth16(0, 64, dy) : t0 + dy; m.hold(Math.min(t, ALL), x(q) - 180) }
    const fin = () => { for (const [n, f] of [['pointermove', mv], ['pointerup', fin], ['pointercancel', fin]]) el.removeEventListener(n, f); if (performance.now() - tm > 90) v = 0; const t = m.b.tip; if (!on) return el === g && !stage ? (word ? ((poured = true), to(2)) : to(1)) : el === hang ? to(2) : 0; if (up) return to(t < 640 || v < -480 ? 0 : 2, v); if (poured) return to(t > 60 && v > -160 ? 2 : 0, v); to(t > FIRST + 70 && v > -480 || (from === 1 && v > 480) ? 2 : fresh ? (v > 480 || (v > -480 && t > FIRST * .36) ? 1 : 0) : v > -480 && t > FIRST * .78 ? 1 : 0, v) }
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', fin); el.addEventListener('pointercancel', fin) })
  const hang = document.createElement('div'); hang.className = 'zpend on'; hang.style.cssText = 'left:42px;top:42px;width:80px;height:80px'; R.append(hang); grab(g); grab(hang); grab(foot); p.pend = hang; p.foot = foot
  /* the search: Home's own. The field stays where it is, the black goes up round it */
  const S = search18(p), findKey = $('[data-find]'); press12(findKey, { tap: () => { stage = 0; m.away(-900); S.open(() => { leaves = poured = false; m.draw() }) } })
  ring.mode(quiet); large.mode('listen'); if (word) ring.voice = VOICE12.you; page.set({ o: 0, r: 0 }); homeOpens12(p); p.dev.go12 = { p, m, to, FIRST, ALL, get stage() { return stage } }; p.dev.homeward = () => (S.on ? S.close() : stage === 2 && to(0))
  if (begin === 1) { stage = 1; m.set(FIRST) } else m.draw()
  const o = { p, $, st, to, m, g, hang, foot, FIRST, ALL, S, findKey }
  play12(root, p.dev, (w, h) => (play || (begin ? plays18.keys : plays18.all))(w, h, o), { reset: () => { S.close(true); if (stage !== begin) to(begin) }, rest: () => stage === begin && !S.on }) }

/* ------------------------------------------------------------------ the search */
const search18 = (p) => { const e = document.createElement('div'); e.className = 'hs18'; e.innerHTML = `<div class="q">Search or ask</div><div class="lb">Suggested</div><div class="rs"></div><div class="kb"></div>`; p.s.append(e); const q = e.querySelector('.q'), lb = e.querySelector('.lb'), rs = e.querySelector('.rs'), kb = e.querySelector('.kb'); const sign = (a) => tileSign18(a)
  let typed = '', on = false; const m = live12({ o: 0, k: 0 }, ({ o, k }) => { e.style.opacity = clamp(o * 2, 0, 1).toFixed(3); const q2 = clamp(o * 2 - 1, 0, 1).toFixed(3); for (const x of e.children) if (x !== kb) x.style.opacity = q2; e.style.visibility = o < .01 ? 'hidden' : ''; kb.style.transform = `translateY(${(320 * (1 - k)).toFixed(1)}px)` })
  const list = () => { const all = [...HOME12.map((a) => a[0]), 'Tide Table', 'Timer'], hit = typed ? all.filter((n) => n.toLowerCase().startsWith(typed.toLowerCase())) : all.slice(0, 4); q.textContent = typed || 'Search or ask'; q.classList.toggle('t', !!typed); lb.textContent = typed ? (hit.length ? 'Applications' : 'No application is called that') : 'Suggested'; rs.innerHTML = hit.slice(0, 4).map((n) => `<div class="rw"><i class="ic">${sign(n)}</i><span>${n}</span></div>`).join('') + (typed ? `<div class="ak">${ring16('idle')(28)}Ask Violet: ${typed}</div>` : ''); rings16(rs); marks7(rs) }
  kb.innerHTML = typeof kb9 === 'function' ? `<div class="kw11">${kb9().replace('search', 'done')}</div>` : ''; m.draw(); list()
  return { get on() { return on }, el: e, type: (s) => { typed = s; list() }, open: (done) => { on = true; typed = ''; list(); e.classList.add('on'); m.to({ o: 1 }, [.24, 1]); setTimeout(() => m.to({ k: 1 }, [.36, 1]), 60); done?.() }, close: (now) => { on = false; e.classList.remove('on'); if (now) m.set({ o: 0, k: 0 }); else { m.to({ k: 0 }, [.28, 1]); m.to({ o: 0 }, [.26, 1]) } } } }
const tileSign18 = (n) => { const a = [...HOME12, ['Tide Table', 'weather'], ['Timer', 'clock']].find((x) => x[0] === n); return a ? M7(a[1], 32) : '' }

/* ------------------------------------------------------------------ what a hand does */
const plays18 = {
  /** from the keys: a line, a key, and her key pulled down to her page; up again */
  keys: async (w, h, { hang, foot, $, FIRST }) => { await w(.5); const s = $('[data-sun]'), [x, y] = h.mid(s); await h.drag(s, [[x + 50, y], [x - 30, y]], .8, { from: [x + 20, y] }); await w(.7); await h.tap($('[data-sw="night"]')); await w(.9); await h.tap($('[data-sw="night"]')); await w(.8); await h.drag(hang, [[186, FIRST + 80], [198, FIRST + 230], [194, FIRST + 330]], .8, { from: [180, FIRST - 36] }); await w(5.6); await h.drag(foot, [[182, 690], [184, 420]], .5, { from: [180, 786] }); await w(2) },
  /** down to the keys in one go, a line, a key; on to her, and back up */
  all: async (w, h, { g, hang, foot, $, FIRST }) => { await h.drag(g, [[192, 90], [198, 200], [190, FIRST - 20]], .7, { from: [184, 16] }); await w(1.3); const s = $('[data-sun]'), [x, y] = h.mid(s); await h.drag(s, [[x + 50, y], [x - 30, y]], .8, { from: [x + 20, y] }); await w(.7); await h.tap($('[data-sw="night"]')); await w(.9); await h.tap($('[data-sw="night"]')); await w(.8); await h.drag(hang, [[186, FIRST + 80], [198, FIRST + 230], [194, FIRST + 330]], .8, { from: [180, FIRST - 36] }); await w(5.6); await h.drag(foot, [[182, 690], [184, 420]], .5, { from: [180, 786] }); await w(2) },
  /** the same way by a slow hand: everything is there as it comes */
  slow: async (w, h, { g, FIRST }) => { await h.drag(g, [[186, 80], [190, 150], [188, 230], [184, FIRST]], 2.6, { from: [182, 16] }); await w(2.2); await h.drag(g, [[186, 150], [184, 60]], .5, { from: [180, 200] }); await w(1.6) },
  /** let go early: it goes on by itself, in the same movement */
  thrown: async (w, h, { g, FIRST }) => { await h.drag(g, [[186, 70], [190, 170]], .16, { from: [182, 16] }); await w(2.4); await h.drag(g, [[186, 130], [184, 50]], .16, { from: [180, 200] }); await w(1.8) },
  /** all the way to her without a stop */
  hers: async (w, h, { g, foot }) => { await h.drag(g, [[190, 90], [200, 240], [204, 400], [198, 600]], 1, { from: [182, 16] }); await w(5.4); await h.drag(foot, [[182, 690], [190, 520], [186, 380]], .6, { from: [180, 786] }); await w(2) },
  search: async (w, h, { findKey, S }) => { await w(.9); await h.tap(findKey); await w(1.5); for (const t of ['t', 'ti', 'tim']) { S.type(t); await w(.32) } await w(2.4); S.close(); await w(1) },
  word: plays16.word,
}

// Version 18: the top edge. Her words left of the camera and her ring right of it; and how long something stays there: as long as it is of use.
'use strict'
const TOP18 = { CAM: 14.2, GAP: 18, END: 17, RING: 28, H: 43.7, GO: [.34, 1], STAYS: 3 } // room beside the camera and at both ends; what only says that something is done stays 3 seconds
const HERS18 = [['Listening', 'listen'], ['Thinking', 'think'], ['Speaking', 'speak'], ['Working', 'work']]
/** 463: the word at the left, the ring at the right; the black is as wide on both sides, and just as wide as the word needs */
const split18 = (root) => { const T = TOP18, K = [15, 20, 400, -.008], p = phone12(root, home12(), { dark: false, edge: false }), host = p.dev.querySelector('.edge')
  host.innerHTML = '<svg viewBox="0 0 360 800" aria-hidden="true" style="position:absolute;inset:0;width:360px;height:800px;overflow:visible"><path fill="#000"/></svg><div class="zi zd"><div class="c"><div data-w style="inset:0"></div><div data-r style="left:0;top:0;width:164px;height:164px"></div></div></div>'
  const path = host.querySelector('path'), zi = host.querySelector('.zi'), c = zi.firstElementChild, W = c.querySelector('[data-w]'), R = c.querySelector('[data-r]'), ring = ringIn16(R), band = [...p.s.querySelectorAll(':scope > .band > span')], mid = T.H / 2; let now = -1, run = 0
  ring.size = T.RING
  const m = live12({ w: T.CAM, h: 36, o: 0 }, ({ w, h, o }) => { const s = { x: 180, w, h, r: mix(14.2, 21.8, o), k: mix(22, 26, o) }; let d = 'M-10 -10'; for (let x = -10; x <= 370; x += 1) d += `L${x} ${hangs16(s, x - 180).toFixed(2)}`; path.setAttribute('d', d + 'L370 -10Z'); zi.style.clipPath = `path('${d}L370 -10Z')`
    W.style.opacity = R.style.opacity = clamp(o * 1.4 - .4, 0, 1).toFixed(3); R.style.transform = `translate(${(180 + w - T.END - T.RING * .33 - 5 - 82).toFixed(2)}px, ${(mid - 82).toFixed(2)}px)`; for (const e of W.children) e.style.left = (180 - w + T.END).toFixed(2) + 'px'; band.forEach((e, i) => (e.style.opacity = (1 - smooth16(i ? 74 : 78, i ? 92 : 98, w)).toFixed(3))) }); m.draw()
  const say = (i) => { now = i; if (i < 0) { ring.voice = null; return m.to({ w: T.CAM, h: 36, o: 0 }, [.30, 1]) } const [t, mode] = HERS18[i]; ring.mode(mode); ring.voice = mode === 'listen' ? VOICE12.you : mode === 'speak' ? VOICE12.her : null; for (const e of [...W.children]) { if (still) e.remove(); else e.animate([{ opacity: 1, filter: 'blur(0)' }, { opacity: 0, filter: 'blur(4px)' }], { duration: 160, fill: 'both' }).finished.then(() => e.remove(), () => {}) }
    const e = document.createElement('span'); e.className = 'wd16'; e.textContent = t; e.style.top = mid - 10 + 'px'; W.append(e); if (!still) e.animate([{ opacity: 0, filter: 'blur(5px)' }, { opacity: 1, filter: 'blur(0)' }], { duration: 260, delay: 90, fill: 'both' }); m.to({ w: T.CAM + T.GAP + wide12(t, K) + T.END, h: T.H, o: 1 }, T.GO) }
  homeOpens12(p); p.dev.go12 = { p, m, say }; play12(root, p.dev, async (w) => { const me = ++run; for (let i = 0; i < 4; i++) { say(i); await w(i ? 2.6 : 3); if (me !== run) return } say(-1); await w(1.4) }, { reset: () => { run++; say(-1) }, rest: () => now < 0 }) }
/** 465: something is copied while a timer runs: it says so for three seconds and goes; the timer is there as long as it runs */
const stays18 = (root) => { const p = homePiece15(root), e = p.edge; let left = 161, run = 0; const fig = () => `<span data-t>${clock12(left)}</span>`, timer = () => SAY15.timer({ fig: fig(), end: fig() }); loop7(p.$('.zhome'), (t, dt) => { left = left > 1 ? left - dt : 161; const x = e.card?.querySelector('[data-t]'); if (x) x.textContent = clock12(left) })
  const copied = async () => { const me = ++run; e.show({ sign: lineS('check', .8), words: ['Copied'] }); await sleep12(TOP18.STAYS * 1000); if (me === run) e.show(timer()) }; p.dev.go12 = { p, e, timer, copied }
  play12(root, p.dev, async (w) => { await w(.3); e.show(timer()); await w(2.4); copied(); await w(6.2); e.hide(); await w(1.2) }, { reset: () => { run++; e.hide() } }) }

// Version 18: an application opens out of its tile (runtime/open/app_motion.rs, the same numbers): softly, and as it was before.
'use strict'
/* place, size: how quick the window's middle and its size are (1 / s); three: its spring has three poles, so its push begins at nothing; u: so much of its speed is there at once; LAND: the last of its way is taken on a curve that ends */
const OPEN18 = { soft: { place: 29, size: 19.5, u: .05, three: true }, was: { place: 34.9, size: 20.94, three: false }, HOME: { place: 34.9, size: 20.94, three: false }, LAND: .008 }
/** How far it is `t` seconds after it set off, 0 to 1 */
const goes18 = (t, w, { three, u = 0 }) => { const s = w * t, d = Math.exp(-s) * (three ? 1 + (1 - u) * s + (1 - 2 * u) / 2 * s * s : 1 + s), e = OPEN18.LAND, far = d * (1 + 2 * e), land = far <= e ? 0 : far < 3 * e ? (far - e) ** 2 / (4 * e) : far - 2 * e; return 1 - Math.max(0, land) }
const LIST18 = [['Harbour, morning', '4:12'], ['Song for Mara', '2:39'], ['Tide table, notes', '1:04'], ['Rain on the tin roof', '6:20'], ['Boat', '0:48'], ['Monday', '3:15'], ['The old radio', '5:02'], ['Kitchen', '1:37'], ['Quay 12', '2:20'], ['Low sun', '0:33']]
/** how: 'soft' or 'was' */
const opens18 = (how) => (root) => { const O = OPEN18, S = HM12.TILE, p = phone12(root, home12(), { dark: false, edge: {} }), home = p.$('.zhome'), tile = p.$$('.zhome .zt')[6], w = document.createElement('div'); w.className = 'op18'
  w.innerHTML = `<div class="pg"><h1>Recorder</h1>${LIST18.map(([a, b]) => `<div class="rw"><span>${a}</span><i>${b}</i></div>`).join('')}</div><div class="tl">${tile.innerHTML}</div>`; p.s.append(w); marks7(w)
  const pg = w.firstChild, tl = w.lastChild, at = { x: tile.offsetLeft + S / 2, y: tile.offsetTop + S / 2, w: S, h: S }; let raf = 0, open = false, now = { ...at }
  /* what stands in it follows from its shape: the sign, then its ground, then the page */
  const draw = (q) => { now = q; const { x, y, w: a, h: b } = q, turned = clamp((a / b - .45) / .55, 0, 1), out = clamp((b - S) / (800 - S), 0, 1), [page, ground, sign] = open ? [.24, .46, .76] : [.20, .36, .55], st = turned < ground ? Math.max(-1, (turned - ground) / (ground - page)) : Math.min(1, (turned - ground) / (sign - ground)), grey = Math.round(mix(240, 255, out))
    const round = Math.min(Math.min(a, b) / 2 * .97, mix(23, 0, out) + 210 * Math.min(out, 1 - out))
    Object.assign(w.style, { visibility: out < .001 ? 'hidden' : '', left: x - a / 2 + 'px', top: y - b / 2 + 'px', width: a + 'px', height: b + 'px', borderRadius: round + 'px', background: `rgb(${grey} ${grey} ${grey})` }); pg.style.transform = `scale(${a / 360})`; pg.style.opacity = clamp(-st, 0, 1).toFixed(3); tl.style.opacity = clamp(st, 0, 1).toFixed(3); tl.style.transform = `translate(${((a - S) / 2).toFixed(1)}px, ${((b - S) / 2).toFixed(1)}px)`
    home.style.filter = out > .001 ? `blur(${(7 * out).toFixed(2)}px) brightness(${(1 - .16 * out).toFixed(3)})` : ''; tile.style.visibility = out > .001 ? 'hidden' : '' }
  const go = (on) => new Promise((ok) => { cancelAnimationFrame(raf); const from = { ...now }, to = on ? { x: 180, y: 400, w: 360, h: 800 } : at, K = on ? O[how] : O.HOME, began = performance.now(); open = on
    const f = (q) => { const t = Math.max(0, (q - began) / 1000) * (window.slow12 || 1), k = goes18(t, K.place, K), s = goes18(t, K.size, K); draw({ x: mix(from.x, to.x, k), y: mix(from.y, to.y, k), w: mix(from.w, to.w, s), h: mix(from.h, to.h, s) }); if (k < 1 || s < 1) raf = requestAnimationFrame(f); else ok() }; raf = requestAnimationFrame(f) })
  press12(tile, { tap: () => go(true) }); w.addEventListener('pointerdown', (e) => e.stopPropagation()); w.addEventListener('click', () => open && go(false)); draw(now); p.dev.go12 = { p, go }; p.dev.homeward = () => open && go(false)
  play12(root, p.dev, async (w2, h) => { await w2(.5); await h.tap(tile); await w2(1.7); go(false); await w2(1.5) }, { reset: () => open && go(false), rest: () => !open }) }

// Version 18: the control center, the top edge and Home. [number, id, name, mount, width]
'use strict'
;(window.ROWS18 ||= []).push(() => {
  group18('Control center', [
    [454, 'cc18-line', 'Lines', control18({ begin: 1 })],
    [455, 'cc18-pill', 'The sign in the line', control18({ begin: 1, lines: 'pill' })],
    [456, 'cc18-two', 'Beside each other', control18({ begin: 1, lines: 'two' })],
    [457, 'cc18-hang', 'With round corners of its own', control18({ begin: 1, form: HANG18 })],
    [458, 'cc18-card', 'A card', control18({ begin: 1, form: CARD18 })],
  ])
  group18('Pulled down', [
    [459, 'pd18-hangs', 'It comes down with the edge', control18({ play: plays18.slow })],
    [460, 'pd18-lies', 'The edge uncovers it', control18({ play: plays18.slow, comes: 'lies' })],
    [461, 'pd18-hers', 'All the way to Violet', control18({ play: plays18.hers })],
    [462, 'pd18-find', 'Search', control18({ begin: 1, play: plays18.search })],
  ])
  group18('The top edge', [
    [463, 'te18-split', 'The word left, the ring right', split18],
    [464, 'te18-ring', 'Touched: her large ring comes where it stands', control18({ word: 'Listening', play: plays18.word })],
    [465, 'te18-stays', 'What stays, and what goes', stays18],
  ])
  group18('Stores and Home', [
    [466, 'hm18-soft', 'An app opens, softly', opens18('soft')],
    [467, 'hm18-was', 'As it was', opens18('was')],
  ])
})

}
