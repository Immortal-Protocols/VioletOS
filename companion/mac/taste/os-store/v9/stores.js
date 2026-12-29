// Version 9: the App Store after the owner's notes on 159 to 163. One phone, made once and laid out in seven ways:
//   thumb9: the categories at the thumb, the glass beside them; the key at the top left opens what is on the phone
//   three9: Store, Installed, Leaderboard at the foot. The first page as 160 with words only ('bar', 'free': the glass opens
//           at the top left), or as 161 with two in a row, always ('twos', 'rows', 'ones', 'all')
// Everything that moves hangs on springs that do not swing (many9), so any touch turns it round where it is.
'use strict'

/* ------------------------------------------------------------------ what moves it */
// several values on springs, critically damped and solved exactly, and one drawing for all of them. to(): go there, set(): be there
const many9 = (from, draw, resp = .35) => { const P = {}, m = {}; let raf = 0, last = 0
  for (const n in from) { P[n] = { v: from[n], to: from[n], s: 0, r: resp }; Object.defineProperty(m, n, { get: () => P[n].v }) }
  const f = (now) => { raf = 0; const dt = clamp((now - last) / 1000 || .016, .001, .034); last = now; let busy = false
    for (const n in P) { const p = P[n]; if (p.v === p.to && !p.s) continue; const w = (2 * Math.PI) / p.r, a = p.v - p.to, c = p.s + w * a, e = Math.exp(-w * dt); p.v = p.to + (a + c * dt) * e; p.s = (p.s - w * c * dt) * e; if (Math.abs(p.v - p.to) < .0006 && Math.abs(p.s) < .02) { p.v = p.to; p.s = 0 } else busy = true }
    draw(m); if (busy) raf = requestAnimationFrame(f) }
  m.set = (t) => { for (const n in t) { P[n].v = P[n].to = t[n]; P[n].s = 0 } draw(m) }
  m.to = (t, r = resp, v0) => { if (still) return m.set(t); for (const n in t) { P[n].to = t[n]; P[n].r = r; if (v0 !== undefined) P[n].s = v0 } if (!raf) { last = performance.now(); raf = requestAnimationFrame(f) } }
  m.goal = (n) => P[n].to; return m }
const ramp9 = (v, a, b) => clamp((v - a) / (b - a), 0, 1)
const at9 = (el, t, o) => { el.style.transform = t; if (o !== undefined) el.style.opacity = o.toFixed(3) }
const x9 = (v) => `translateX(${v.toFixed(2)}px)`, y9 = (v) => `translateY(${v.toFixed(2)}px)`
const CP9 = (c = '') => `<span class="cp9 ${c}"><i></i><i></i><i></i></span>`
const cap9 = (el, h) => { const [a, m, b] = el.children, R = h / 2; return (x0, x1) => { const w = Math.max(0, x1 - x0), r = Math.min(R, w / 2), k = r / R; a.style.transform = `translateX(${(x0 + r - R).toFixed(2)}px) scale(${k.toFixed(4)})`; b.style.transform = `translateX(${(x1 - r - R).toFixed(2)}px) scale(${k.toFixed(4)})`; m.style.transform = `translateX(${(x0 + R).toFixed(2)}px) scaleX(${(Math.max(0, w - h) / 400).toFixed(5)})` } }
// it plays by itself until somebody touches it; left alone for a while and back where it began, it goes on
const play9 = (root, el, list, atRest) => { if (still) return; let i = 0, t0 = 0, off = 0; const mine = () => (off = performance.now()); root.addEventListener('pointerdown', mine, true); root.addEventListener('keydown', mine, true)
  loop7(el, (t) => { if (off) { if (performance.now() - off < 14000 || !atRest()) return; off = 0; i = 0; t0 = t } while (i < list.length && t - t0 >= list[i][0]) list[i++][1]?.(); if (i >= list.length) { i = 0; t0 = t } }) }
const press9 = (el) => { if (!el) return; el.classList.add('tch'); setTimeout(() => el.classList.remove('tch'), 170) }
const tap9 = (at, el, fn) => [[at, () => press9(el())], [at + .13, fn]]

/* ------------------------------------------------------------------ what is in it: real applications, their makers, the leaderboard as it stands in docs/leaderboard.json */
const L9 = { New: ['dead-west', 'mulholland', 'pluck', 'typewriter', 'sunslip', 'pixelstudio', 'night-shift', 'focus-timer'], Games: ['arrakis', 'sunslip', 'dead-west', 'mulholland', 'moonlander', 'marble-run', 'night-shift', 'hypernova', 'bastion', 'meld', 'orbit', 'dead-air', 'stack', 'sandwake', 'violetcity', 'chess'], Tools: ['typewriter', 'focus-timer', 'ladybird', 'pdfreader', 'share-clock', 'wifispeed'], Media: ['pluck', 'pixelstudio', 'music', 'recorder'], Other: ['community', 'compass', 'notes', 'pixels'] }
const KN9 = Object.keys(L9)
const HAVE9 = [['moonlander', 'moonlander'], ['meld', 'meld'], ['hypernova', 'hypernova'], ['chess', 'chess'], ['stack', 'stack'], ['orbit', 'orbit'], ['violetcity', 'violetcity']] // each with the sign it has on Home
const BOARD9 = [['wonderdawg', 27913], ['nskpaun', 26310], ['Leanderlorenzo', 4755], ['ConProgramming', 120]]
// a person without a picture has the five by five squares Missions draws for them
const id9 = (n) => { let h = 0; for (const x of n) h = (Math.imul(h, 31) + x.charCodeAt(0)) >>> 0; let r = ''; for (let y = 0; y < 5; y++) for (let x = 0; x < 3; x++) if ((h >>> ((y * 3 + x) % 24)) & 1) { r += `<rect x="${x}" y="${y}" width="1.020" height="1.020"/>`; if (x < 2) r += `<rect x="${4 - x}" y="${y}" width="1.020" height="1.020"/>` } return `<svg class="id9" viewBox="-1 -1 7 7" fill="hsl(${h % 360} 45% 62%)" aria-hidden="true">${r}</svg>` }
P7.del = '<path d="M9.200 5.500H18a2.500 2.500 0 0 1 2.500 2.500v8a2.500 2.500 0 0 1-2.500 2.500H9.200L3.500 12z"/><path d="M11.500 9.500l5 5M16.500 9.500l-5 5"/>'; P7.shift = '<path d="M12 4.500l7.500 8h-4v6h-7v-6h-4z"/>'
const kb9 = () => `<div class="kb">${['qwertyuiop', 'asdfghjkl'].map((r) => `<div>${[...r].map((c) => `<span data-k="${c}">${c}</span>`).join('')}</div>`).join('')}<div><span class="g">${I7('shift', 20)}</span>${[...'zxcvbnm'].map((c) => `<span data-k="${c}">${c}</span>`).join('')}<span class="g" data-k="del">${I7('del', 20)}</span></div><div><span class="n">123</span><span class="sp" data-k=" "></span><span class="go" data-k="go">search</span></div></div>`
const have9 = (head = true) => `<div class="scroll in77">${head ? '<h1 class="head">Installed</h1>' : ''}<div class="hv7">${HAVE9.map(([k, m]) => `<div class="tile">${M7(m, 34)}${w7(APPS[k].name, APPS[k].line)}<button class="rm7" data-rm aria-label="Remove ${APPS[k].name}">Remove</button></div>`).join('')}</div></div>`
const lead9 = (head = true) => `<div class="scroll ld9">${head ? '<h1 class="head">Leaderboard</h1>' : ''}<p class="big9">${count7(26310 - 4755 + 1)}<i>pt</i></p><p class="soft say9">points to pass @nskpaun</p><div class="lb9">${BOARD9.map(([n, p], i) => `<button class="lr9 ${i === 2 ? 'me' : ''}"><span class="rk">${i + 1}</span><span class="nm">@${n}${i === 2 ? ' · you' : ''}</span><span class="pt">${count7(p)} pt</span>${window.FACES?.[n.toLowerCase()] ? face7(n, 44) : id9(n)}</button>`).join('')}</div></div>`
// one letter: names that begin with it; from two on also the words in a name, and who made it
const found9 = (q) => { q = q.trim().toLowerCase(); if (!q) return []; const l = Object.values(APPS), a = l.filter((x) => x.name.toLowerCase().startsWith(q)); return [...a, ...(q.length < 2 ? [] : l.filter((x) => !a.includes(x) && `${x.name} ${x.by}`.toLowerCase().split(/[\s-]+/).some((w) => w.startsWith(q))))].slice(0, 8).map((x) => x.id) }
const none9 = (q) => `<p class="none9 soft">Nobody has made “${q.trim()}” yet.</p>`
const words9 = (c = '') => `<nav class="ct9 ${c}" aria-label="Categories">${KN9.map((n, i) => `<button ${i ? '' : 'aria-current="page"'}>${n}</button>`).join('')}</nav>`
const mark9 = (nav, i) => [...nav.children].forEach((b, n) => (n === i ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current')))
const rect9 = (nav, i) => { const b = nav.children[i], x = nav.offsetLeft + b.offsetLeft; return [x, x + b.offsetWidth] }
// the soft edge under a head is only there when something has gone under it
const edge9 = (sc, over) => { const f = () => (over.style.opacity = clamp(sc.scrollTop / 14, 0, 1).toFixed(2)); sc.addEventListener('scroll', f, { passive: true }); f() }
// Remove is one word; what is taken off can be got again right there
const wire9 = (root) => root.querySelectorAll('[data-rm]').forEach((b) => b.addEventListener('click', () => { const gone = b.classList.toggle('get'); b.textContent = gone ? 'Get' : 'Remove'; if (!still) b.animate([{ transform: 'scale(.9)', opacity: .4 }, { transform: 'none', opacity: 1 }], { duration: 260, easing: 'cubic-bezier(.2, 1, .3, 1)' }) }))
// what is typed: with the phone's keys, or with the Mac's while the search is open
const typing9 = (root, get) => { const s = root.querySelector('.s'); s.tabIndex = -1; s.style.outline = 'none'; root.querySelectorAll('[data-k]').forEach((k) => k.addEventListener('click', () => get(k.dataset.k)))
  root.addEventListener('keydown', (e) => { if (e.metaKey || e.ctrlKey || e.altKey) return; const k = e.key === 'Backspace' ? 'del' : e.key === 'Enter' ? (e.composedPath()[0].tagName === 'BUTTON' ? '' : 'go') : e.key === 'Escape' ? 'esc' : /^[a-z0-9 -]$/i.test(e.key) && !(e.key === ' ' && e.composedPath()[0].tagName === 'BUTTON') ? e.key.toLowerCase() : ''; if (k && get(k) !== false) { e.preventDefault(); e.stopPropagation() } }) }
const show9 = (el, q) => { el.innerHTML = q ? `<b>${q}</b><i class="car"></i>` : '<i class="car"></i>Search' }

/* ------------------------------------------------------------------ 159: the categories at the thumb. Behind the key at the top left lies what is on the phone */
const THUMB9 = () => `<div class="pg9" data-p="shop"><div class="scroll pg7" style="padding-bottom:104px"><div class="wall7"></div></div></div><div class="pg9" data-p="phone" inert><div class="pg9" data-p="have">${have9(false)}</div><div class="pg9" data-p="lead">${lead9(false)}</div></div><div class="over8"></div>
  <header class="hd9"><button class="disc l" data-a="phone" aria-label="On this phone"><span>${I7('screen', 20)}</span><span>${I7('left', 20)}</span></button><h1 class="head">App Store</h1><h1 class="head">Installed</h1><h1 class="head">Leaderboard</h1><button class="disc r" data-a="add" aria-label="Add yours">${I7('plus', 20)}</button></header>
  <div class="ft9"><div class="bl9"><i class="bk9"></i><div class="bb9">${CP9()}${CP9('wh')}${words9()}<nav class="ct9 tw9" aria-label="On this phone" inert><button aria-current="page">Installed</button><button>Leaderboard</button></nav></div><div class="aa9">${CP9()}<button class="gl9" aria-label="Search">${I7('search', 20)}</button><div class="tx9"></div><button class="xx9" aria-label="Close the search">${I7('x', 18, 1.7)}</button></div>${kb9()}</div></div>`
const thumb9 = ({ at = '', play = '' } = {}) => (root) => {
  const dev = mountDev(root, THUMB9()), q = (s) => root.querySelector(s), P = (n) => q(`[data-p="${n}"]`)
  const shop = P('shop'), phone = P('phone'), have = P('have'), lead = P('lead'), wall = q('.wall7'), sc = shop.querySelector('.scroll'), [h0, h1, h2] = root.querySelectorAll('.hd9 .head'), key = q('[data-a="phone"]'), [kp, kb] = key.children, add = q('[data-a="add"]')
  const block = q('.bl9'), bar = q('.bb9'), [grey, white] = bar.children, [cats, two] = bar.querySelectorAll('nav'), field = q('.aa9'), glass = q('.gl9'), txt = q('.tx9'), xx = q('.xx9'), setA = cap9(field.firstElementChild, 56), setB = cap9(grey, 56), setW = cap9(white, 48)
  let cat = 0, side = 0, open = false, behind = false, typed = '', shown = ''
  // s: how far the search is open, k: how far the keyboard is up, b: how far the page behind is there, t: Installed 0, Leaderboard 1, c0 and c1: the ends of the white tile
  const m = many9({ s: 0, k: 0, b: 0, t: 0, c0: 64, c1: 110 }, ({ s, k, b, t, c0, c1 }) => {
    at9(shop, x9(360 * b)); at9(phone, x9(-360 * (1 - b))); at9(have, x9(-360 * t)); at9(lead, x9(360 * (1 - t)))
    at9(h0, x9(44 * b), 1 - ramp9(b, .05, .5)); at9(h1, x9(-44 * (1 - b) - 44 * t), ramp9(b, .4, .9) * (1 - ramp9(t, .05, .5))); at9(h2, x9(-44 * (1 - b) + 44 * (1 - t)), ramp9(b, .4, .9) * ramp9(t, .4, .9))
    at9(kp, `scale(${(1 - .4 * b).toFixed(3)})`, 1 - ramp9(b, .1, .55)); at9(kb, x9(10 * (1 - b)), ramp9(b, .35, .85)); at9(add, `scale(${(1 - .3 * b).toFixed(3)})`, 1 - ramp9(b, 0, .6))
    // the foot: one gap that travels. To the right, and the glass becomes the field; to the left, and the categories make room for two words
    at9(block, y9(-215 * k)); at9(bar, x9(292 * s)); at9(field, x9(-44 * b), 1 - ramp9(b, 0, .5)); setA(0, 56 + 280 * s); setB(60 * (1 - b), 336)
    setW(mix(c0, 4 + 164 * t, b), mix(c1, 168 + 164 * t, b)); at9(cats, x9(30 * b), (1 - ramp9(b, .05, .5)) * (1 - ramp9(s, .1, .7))); at9(two, x9(-30 * (1 - b)), ramp9(b, .4, .85))
    at9(txt, x9(-12 * (1 - s)), ramp9(s, .4, .85)); at9(xx, `${x9(-280 * (1 - s))} rotate(${(-45 * (1 - s)).toFixed(1)}deg)`, ramp9(s, .55, .9)) })
  const fill = (ids, how) => { const tag = ids.join() || typed; if (tag === shown) return; shown = tag; wall.innerHTML = ids.length ? grid7(ids, 2, 150) : none9(typed); sc.scrollTop = 0; if (how) come(wall) }
  m.set({})
  const live = () => { shop.inert = behind; q('.over8').style.visibility = behind ? 'hidden' : ''; phone.inert = !behind; cats.inert = behind || open; two.inert = !behind; field.inert = behind; xx.inert = !open; have.inert = side === 1; lead.inert = side === 0; add.style.pointerEvents = behind ? 'none' : ''; key.setAttribute('aria-label', behind ? 'Back to the store' : 'On this phone'); sc.style.paddingBottom = open ? '319px' : '104px' }
  const go = { kind(i, quick) { cat = i; mark9(cats, i); const [a, b] = rect9(cats, i); quick ? m.set({ c0: a, c1: b }) : m.to({ c0: a, c1: b }); fill(L9[KN9[i]], !quick) },
    side(i, quick) { side = i; mark9(two, i); quick ? m.set({ t: i }) : m.to({ t: i }, .42); live() },
    phone(on, quick) { if (open) go.search(false); behind = on; quick ? m.set({ b: +on }) : m.to({ b: +on }, .42); live() },
    search(on, quick) { if (behind) return; open = on; if (!on) typed = ''; quick ? m.set({ s: +on, k: +on }) : m.to({ s: +on, k: +on }); if (on) { show9(txt, typed); if (root.activeElement) q('.s').focus({ preventScroll: true }) } else fill(L9[KN9[cat]], true); live() },
    key(k) { if (!open) return false; if (k === 'esc') return go.search(false); if (k === 'go') return m.to({ k: 0 }); m.to({ k: 1 }); typed = k === 'del' ? typed.slice(0, -1) : (typed + k).slice(0, 18).trimStart(); show9(txt, typed); fill(typed ? found9(typed) : L9[KN9[cat]], true) } }
  key.addEventListener('click', () => go.phone(!behind)); glass.addEventListener('click', () => (open ? m.to({ k: 1 }) : go.search(true))); txt.addEventListener('click', () => open && m.to({ k: 1 })); xx.addEventListener('click', () => go.search(false))
  ;[...cats.children].forEach((b, i) => b.addEventListener('click', () => go.kind(i))); [...two.children].forEach((b, i) => b.addEventListener('click', () => go.side(i))); typing9(root, go.key); wire9(root); show9(txt, ''); go.kind(0, true); live(); document.fonts.ready.then(() => { const [a, b] = rect9(cats, cat); m.set({ c0: a, c1: b }) })
  edge9(sc, q('.over8')); dev.go9 = { ...go, m, word: (w, quick) => { go.search(true, quick); for (const c of w) go.key(c) } }
  if (at === 'have' || at === 'lead') { go.side(+(at === 'lead'), true); go.phone(true, true) } if (still && play === 'search') dev.go9.word('dead', true)
  const kEl = (c) => () => q(`[data-k="${c}"]`), rest = () => !open && !behind && !cat
  if (play === 'phone') play9(root, block, [...tap9(1.8, () => key, () => go.phone(true)), ...tap9(4.6, () => null, () => go.side(1)), ...tap9(7.4, () => key, () => go.phone(false)), [7.9, () => go.side(0, true)], [9.4, () => go.kind(1)], [11.6, () => go.kind(0)], [12.6]], rest)
  if (play === 'search') play9(root, block, [...tap9(8.6, () => field, () => go.search(true)), ...[...'dead'].flatMap((c, i) => tap9(9.7 + i * .17, kEl(c), () => go.key(c))), ...tap9(13.2, () => null, () => go.search(false)), [15]], rest) } // (after the one beside it, which opens at the top)

/* ------------------------------------------------------------------ 160 with words only, and 161 with two in a row. At the foot: Store, Installed, Leaderboard */
const KT9 = () => `<div class="kt7">${KINDS7.map(([a, k], i) => `<button class="tile" data-to="${i + 1}"><span>${a}</span>${M7(k, 52)}</button>`).join('')}</div>`
const pairs9 = (ids) => ids.reduce((o, k, i) => (i % 2 ? o.at(-1).push(k) : o.push([k]), o), [])
const top9 = () => top_('App Store') + find7()
const PAGE9 = {
  // each with its two newest, large; the sign at the right leads to all of them
  twos: () => top9() + sec7('New') + grid7(['dead-west', 'mulholland'], 2, 150) + sec7('Categories', false) + KT9() + [['Games', ['arrakis', 'marble-run']], ['Tools', ['typewriter', 'pdfreader']], ['Media', ['pluck', 'pixelstudio']], ['Other', ['community', 'compass']]].map(([k, l]) => sec7(k) + grid7(l, 2, 150)).join(''),
  // each a row to push sideways: always two whole phones, the next two just out of sight
  rows: () => top9() + [['New', 8], ['Games', 12], ['Tools', 6], ['Media', 4], ['Other', 4]].map(([k, n]) => `${sec7(k)}<div class="rw9"><div class="tr9">${pairs9(L9[k].slice(0, n)).map((l) => grid7(l, 2, 150)).join('')}</div><div class="dt9">${'<i></i>'.repeat(n / 2)}</div></div>`).join(''),
  // each one phone, its newest: two categories side by side, all four on a page and a half, and New is not needed any more
  ones: () => top9() + `<div class="on9">${[['Games', 'mulholland'], ['Tools', 'pdfreader'], ['Media', 'pluck'], ['Other', 'community']].map(([k, a]) => `<section><button class="nm9">${k}${I7('right', 18, 1.7)}</button>${app7(a, 150)}</section>`).join('')}</div>`,
  // all of them on one page, one category after the other; the name of the one you are in stays at the top, and a tile goes there
  all: () => top9() + KT9().replace('kt7', 'kt7 kt9') + KN9.map((k) => `<section data-k9="${k}"><h2 class="st9">${k}<span class="soft">${L9[k].length}</span></h2>${grid7(L9[k], 2, 150)}</section>`).join(''),
}
const WORDS9 = { bar: [148, 156, () => `<div class="wb9">${CP9('wh')}${words9()}</div>`], free: [130, 140, () => `<div class="wf9">${words9()}</div>`] }
const THREE9 = (front) => { const w = WORDS9[front]
  return `<div class="pg9" data-p="0">${w ? `<div class="pg9" data-p="store"><div class="scroll pg7" style="padding-top:${w[0]}px;padding-bottom:104px"><div class="wall7"></div></div><div class="over8" style="--oh:${w[1]}px"></div>${w[2]()}</div><div class="pg9" data-p="find" inert><div class="scroll pg7" style="padding-top:98px;padding-bottom:240px"><div class="tl9">${KINDS7.map(([a, k], i) => `<button class="tile" data-to="${i + 1}">${M7(k, 32)}<span>${a}</span></button>`).join('')}</div><div class="rs9"></div></div><div class="over8" style="--oh:114px"></div></div>
    <header class="hd9"><div class="fl9">${CP9()}<button class="gl9" aria-label="Search">${I7('search', 20)}</button><div class="tx9"></div></div><h1 class="head">App Store</h1><button class="disc r" data-a="add" aria-label="Add yours"><span>${I7('plus', 20)}</span></button></header>` : `<div class="scroll pg7" style="padding-bottom:104px">${PAGE9[front]()}</div>`}</div>
  <div class="pg9" data-p="1" inert>${have9()}</div><div class="pg9" data-p="2" inert>${lead9()}</div>${STORE3(0)}${w ? kb9() : ''}` }
// a row under a finger: one to one, it runs on to the pair it was thrown at, and can be caught
const strip9 = (row, sc) => { const tr = row.querySelector('.tr9'), dots = [...row.querySelectorAll('.dt9 i')], n = tr.children.length; let g = null, at = -1
  const m = many9({ x: 0 }, ({ x }) => { tr.style.transform = x9(-360 * x); const k = clamp(Math.round(x), 0, n - 1); if (k !== at) { at = k; dots.forEach((d, i) => d.classList.toggle('on', i === k)); [...tr.children].forEach((c, i) => (c.inert = i !== k)) } }); m.set({ x: 0 }); row.style.touchAction = 'pan-y'
  row.addEventListener('pointerdown', (e) => { if (e.button) return; if (e.pointerType === 'mouse') e.stopPropagation(); g = { x: e.clientX, y: e.clientY, k: scaleOf(row), at: m.x, top: sc.scrollTop, t: performance.now(), p: 0, v: 0, ax: 0 }
    const mv = (o) => { const dx = (o.clientX - g.x) / g.k, dy = (o.clientY - g.y) / g.k, now = performance.now(); if (!g.ax) { if (Math.hypot(dx, dy) < 6) return; g.ax = Math.abs(dx) > Math.abs(dy) ? 1 : 2 } if (g.ax === 2) { if (e.pointerType === 'mouse') sc.scrollTop = g.top - dy; return } const x = g.at - dx / 360, over = x < 0 ? x : x > n - 1 ? x - n + 1 : 0; g.v = g.v * .5 + ((-(dx - g.p) / 360) / Math.max(.004, (now - g.t) / 1000)) * .5; g.p = dx; g.t = now; m.set({ x: x - over * .6 }) }
    const up = () => { removeEventListener('pointermove', mv, true); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', up, true); if (!g.ax) { if (m.x !== m.goal('x') || m.x % 1) m.to({ x: clamp(Math.round(m.x), 0, n - 1) }); return } const no = (c) => { c.stopPropagation(); c.preventDefault() }; row.addEventListener('click', no, { capture: true, once: true }); setTimeout(() => row.removeEventListener('click', no, true), 60); if (g.ax === 2) return; const v = performance.now() - g.t > 90 ? 0 : g.v, from = Math.round(g.at); m.to({ x: clamp(clamp(Math.round(m.x + v * .16), from - 1, from + 1), 0, n - 1) }, .4, v) }
    addEventListener('pointermove', mv, true); addEventListener('pointerup', up, true); addEventListener('pointercancel', up, true) })
  return { to: (x) => m.to({ x: clamp(x, 0, n - 1) }, .5), get x() { return m.goal('x') } } }
const three9 = ({ front = 'free', play = '' } = {}) => (root) => {
  const dev = mountDev(root, THREE9(front), { cls: 'bd9' }), q = (s) => root.querySelector(s), P = [0, 1, 2].map((i) => q(`[data-p="${i}"]`)), places = q('.sfoot .places'), foot = q('.sfoot'), w = WORDS9[front]
  let place = 0; const strip = many9({ v: 0 }, ({ v }) => P.forEach((p, i) => { p.style.transform = x9(360 * (i - v)); p.style.visibility = Math.abs(i - v) < .999 ? '' : 'hidden' })); strip.set({ v: 0 })
  const go = { place(i, quick) { place = i; P.forEach((p, n) => (p.inert = n !== i)); quick ? strip.set({ v: i }) : strip.to({ v: i }, .42) } }; slide7(places, (i) => go.place(i)); places._w = 1; wire9(root); dev.go9 = go
  if (!w) { const sc = P[0].querySelector('.scroll'), rows = [...root.querySelectorAll('.rw9')].map((r) => strip9(r, sc))
    const glide = many9({ y: 0 }, ({ y }) => (sc.scrollTop = y)), to = (y, r = .6) => { glide.set({ y: sc.scrollTop }); glide.to({ y }, r) }, sec = (i) => { const g = root.querySelectorAll('[data-k9] > .gr')[i]; if (g) to(g.offsetTop - 81) } // its name then stands right under the time
    for (const e of ['pointerdown', 'wheel']) sc.addEventListener(e, () => glide.goal('y') !== glide.y && glide.set({ y: sc.scrollTop }), { passive: true, capture: true })
    if (front === 'all') root.querySelectorAll('[data-to]').forEach((b) => b.addEventListener('click', () => sec(+b.dataset.to)))
    Object.assign(go, { sec, to, rows })
    // by itself each shows what lies further on, one of the four after the other, so that only one of them moves at a time
    const go4 = { twos: [2.6, () => to(root.querySelectorAll('.sec7')[2].offsetTop - 40)], rows: [7, () => rows[0].to(1)], ones: [11.2, () => to(sc.scrollHeight)], all: [15.4, () => { press9(q('[data-to="1"]')); setTimeout(() => sec(1), 130) }] }[front]
    if (play) play9(root, foot, [go4, [go4[0] + 2.8, () => (front === 'rows' ? rows[0].to(0) : to(0, .7))], [20.4]], () => !place && sc.scrollTop < 2 && !rows[0]?.x); return }
  /* the words, and the glass at the top left */
  const store = q('[data-p="store"]'), find = q('[data-p="find"]'), wall = q('.wall7'), sc = store.querySelector('.scroll'), nav = q('.ct9'), tile = q('.wb9 .cp9'), setW = tile && cap9(tile, 36), head = q('.hd9'), field = q('.fl9'), glass = q('.gl9'), txt = q('.tx9'), name = q('.hd9 .head'), add = q('[data-a="add"]'), cross = add.firstElementChild, tiles = q('.tl9'), hits = q('.rs9'), kb = q('.kb'), setF = cap9(field.firstElementChild, 44)
  let cat = 0, open = false, typed = '', shown = ''
  // the glass runs open to the right until it meets the plus, which has turned and is what closes it. 10 lower, clear of the drop
  const m = many9({ s: 0, k: 0, c0: 4, c1: 60 }, ({ s, k, c0, c1 }) => { at9(field, y9(10 * s)); setF(0, 44 + 292 * s); at9(add, y9(10 * s)); at9(cross, `rotate(${(45 * s).toFixed(1)}deg)`); at9(name, x9(20 * s), 1 - ramp9(s, .04, .34)); at9(txt, x9(-12 * (1 - s)), ramp9(s, .4, .85))
    store.style.opacity = (1 - ramp9(s, 0, .5)).toFixed(3); at9(find, y9(14 * (1 - s)), ramp9(s, .35, .95)); at9(kb, y9(236 * (1 - k))); at9(foot, '', 1 - ramp9(s, .3, .9)); if (setW) setW(c0, c1) }); m.set({})
  const live = () => { store.inert = open; find.inert = !open; foot.inert = open; add.setAttribute('aria-label', open ? 'Close the search' : 'Add yours'); glass.setAttribute('aria-label', open ? 'Search' : 'Open the search') }
  const list = (how) => { const ids = found9(typed), tag = typed ? ids.join() || typed : ''; tiles.style.display = typed ? 'none' : ''; if (tag === shown) return; shown = tag; hits.innerHTML = !typed ? '' : ids.length ? grid7(ids, 2, 150) : none9(typed); find.firstElementChild.scrollTop = 0; if (how && typed) come(hits); if (how && !typed && !still) tiles.animate([{ opacity: 0 }, { opacity: 1 }], 220) }
  Object.assign(go, { kind(i, quick) { cat = i; mark9(nav, i); if (tile) { const [a, b] = rect9(nav, i); quick ? m.set({ c0: a, c1: b }) : m.to({ c0: a, c1: b }) } wall.innerHTML = grid7(L9[KN9[i]], 2, 150); sc.scrollTop = 0; if (!quick) come(wall) },
    search(on, quick) { open = on; if (on) { typed = ''; list(false); show9(txt, '') } quick ? m.set({ s: +on, k: +on }) : m.to({ s: +on, k: +on }); if (on && root.activeElement) q('.s').focus({ preventScroll: true }); live() },
    key(k) { if (!open) return false; if (k === 'esc') return go.search(false); if (k === 'go') return m.to({ k: 0 }); m.to({ k: 1 }); typed = k === 'del' ? typed.slice(0, -1) : (typed + k).slice(0, 18).trimStart(); show9(txt, typed); list(true) }, word: (t, quick) => { go.search(true, quick); for (const c of t) go.key(c) } })
  glass.addEventListener('click', () => (open ? m.to({ k: 1 }) : go.search(true))); txt.addEventListener('click', () => open && m.to({ k: 1 })); add.addEventListener('click', () => open && go.search(false)); tiles.querySelectorAll('[data-to]').forEach((b) => b.addEventListener('click', () => { go.kind(+b.dataset.to, true); go.search(false) }))
  ;[...nav.children].forEach((b, i) => b.addEventListener('click', () => go.kind(i))); typing9(root, go.key); show9(txt, ''); go.kind(0, true); live(); if (tile) document.fonts.ready.then(() => { const [a, b] = rect9(nav, cat); m.set({ c0: a, c1: b }) })
  edge9(sc, store.querySelector('.over8')); edge9(find.firstElementChild, find.querySelector('.over8')); go.m = m; if (still && play === 'search') go.word('dead', true)
  if (play === 'search') play9(root, field, [...tap9(1.6, () => field, () => go.search(true)), ...[...'dead'].flatMap((c, i) => tap9(3 + i * .17, () => q(`[data-k="${c}"]`), () => go.key(c))), ...tap9(6.4, () => add, () => go.search(false)), [15]], () => !open && !place && !cat) }
