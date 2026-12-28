// Settings, version 23 (850 to 855): a page is rows under quiet words, and what there is to know or to do about one thing is on its own page. One Settings that works, opened at the page a piece shows:
// set23('wifi', { s: { … }, dark, loop }).
// A page is a list of pieces, each with a key (PAGES23). Nothing unfolds: what is new gets its light where it will stand, what is gone gets pale where it stood, what stays is carried to its new place, over the others where
// it passes them. What says something else than before changes where it stands: first the old words go, then the new ones come. On the phone the same is apps/open/settings (sheet.rs, leaf.rs, carry.rs, faceplate/places.rs).
'use strict'
const ST23 = {
  TOP: 112, ROW: 64, TWO: 80, SEAM: 4, GAP: 32, UNDER: 12, //                                   where a page begins; a row, one with two lines; between rows, between groups, under a word over them
  GOES: [.40, 1], COMES: [.32, 1], LEAVES: [.18, 1], SAYS: [.20, 1], PAGE: [.42, 1], KNOB: [.26, .84], // a row goes to its place; comes; leaves; says something else; a page; a switch
  DARK: [12, 40], ROOM: [40, 58], //                                                           a row that passes others is dark from so far on, and until so near its place; words come into a box that is so high
}
signs22({ search23: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="M15.600 15.600L20 20"/>', lock23: '<rect x="5.500" y="10.800" width="13" height="9.200" rx="2.600"/><path d="M8.600 10.600V8.200a3.400 3.400 0 0 1 6.800 0v2.400"/>' })
/** How well a network is received, 1 to 3: a dot and two arcs, what is missing is pale */
const air23 = (n) => `<svg class="zsv" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.100" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="17.600" r="1.700" fill="currentColor" stroke="none"/><path opacity="${n > 1 ? 1 : .22}" d="M7.200 13.700a7 7 0 0 1 9.600 0"/><path opacity="${n > 2 ? 1 : .22}" d="M4 10.200a11.600 11.600 0 0 1 16 0"/></svg>`
const esc23 = (t) => String(t).replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;')), ring23 = (s, mode) => `<i class="rg23" data-mode="${mode}" style="width:${s}px;height:${s}px"></i>`
/** Cities: their land, and how many hours they are ahead of the phone's own */
const CITY23 = [['Berlin', 'Germany', 9], ['Berkeley', 'California', 0], ['Bergen', 'Norway', 9], ['Bern', 'Switzerland', 9], ['Beijing', 'China', 16], ['Beirut', 'Lebanon', 10], ['San Francisco', 'California', 0], ['London', 'United Kingdom', 8], ['New York', 'New York', 3], ['Tokyo', 'Japan', 17]]
/** The keyboard: only its keys */
const kbd23 = (go) => { const k = (c) => `<span data-a="key:${c}">${c}</span>`
  return `<div class="kb kb23">${['qwertyuiop', 'asdfghjkl'].map((r) => `<div>${[...r].map(k).join('')}</div>`).join('')}<div><span class="g">${I7('up', 20)}</span>${[...'zxcvbnm'].map(k).join('')}<span class="g" data-a="key:back">${I7('left', 20)}</span></div><div><span class="n">123</span><span class="sp" data-a="key:space"></span><span class="go" data-a="key:go">${go}</span></div></div>` }
/** Springs by name. One loop, which sleeps when all of them rest */
const springs23 = (draw) => {
  const P = new Map(); let raf = 0, last = 0, end = false
  const frame = (now) => { raf = 0; if (end) return; const t = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), n = Math.ceil(t / .004), dt = t / n; let on = false; last = now
    for (const q of P.values()) { if (q.v === q.to && !q.s) continue; const w = 2 * Math.PI / q.k[0], z = q.k[1]; for (let i = 0; i < n; i++) { q.s += (-w * w * (q.v - q.to) - 2 * z * w * q.s) * dt; q.v += q.s * dt } if (Math.abs(q.v - q.to) < q.e && Math.abs(q.s) < q.e * 16) { q.v = q.to; q.s = 0 } else on = true }
    draw(); if (on) wake() }
  const wake = () => { if (!raf && !end) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const at = (id, from = 0, e = .05) => { let q = P.get(id); if (!q) P.set(id, (q = { v: from, to: from, s: 0, k: ST23.GOES, e })); return q }
  return { at, v: (id, from) => at(id, from).v, to: (id, to, k = ST23.GOES, v) => { const q = at(id, to); q.k = k; q.to = to; if (v !== undefined) q.s = v; if (still) { q.v = to; q.s = 0 } wake() }, set: (id, v) => { const q = at(id, v); q.v = q.to = v; q.s = 0; wake() }, drop: (id) => P.delete(id), wake, stop: () => { end = true; cancelAnimationFrame(raf) } }
}
/** The day from noon to noon: the way of the sun, and the bowl of the night under the horizon, filled with the light where that is on */
const sky23 = (el, s, sp) => { const W = 344, noon = 12.12, line = 54, at = (x) => 8 + 44 * (1 - Math.cos(((x / W * 24 + 12 - noon) / 12) * Math.PI)), sky = at((16.05 - 12) / 24 * W), svg = el.querySelector('svg'), q = (c) => svg.querySelector(c), n0 = sp.v('n0') * W, n1 = sp.v('n1') * W, t = clamp(sp.v('nt'), 0, 1), own = clamp(sp.v('no'), 0, 1), warm = clamp(sp.v('swarm', s.warm), 0, 1)
  let d = ''; for (let i = 0; i <= 86; i++) d += `${i ? 'L' : 'M'}${i * 4} ${at(i * 4).toFixed(2)}`; if (!svg._d) { svg._d = 1; q('.w').setAttribute('d', d) } const pts = []; for (let x = n0; x <= n1 + .01; x += Math.min(4, Math.max(.5, n1 - x || 4))) { pts.push(`${x.toFixed(1)} ${Math.max(sky, at(x)).toFixed(2)}`); if (x === n1) break } q('.f').setAttribute('d', pts.length > 1 ? `M${n0.toFixed(1)} ${sky}L${pts.join('L')}L${n1.toFixed(1)} ${sky}Z` : ''); const L = [[255, 238, 226], [255, 210, 167], [255, 161, 72]], k = warm * 2, i = k < 1 ? 0 : 1, c = L[i].map((v, j) => Math.round(mix(v, L[i + 1][j], k - i))); q('.f').setAttribute('fill', `rgb(${c})`); q('.f').style.opacity = t.toFixed(3); q('.h').setAttribute('d', `M0 ${sky.toFixed(2)}H344`)
  const now = (14.03 - 12) / 24 * W; for (const e of ['.o', '.n']) { q(e).setAttribute('cx', now); q(e).setAttribute('cy', at(now)) } svg.querySelectorAll('.e').forEach((e, j) => { e.setAttribute('transform', `translate(${[n0, n1][j].toFixed(1)} ${sky.toFixed(1)}) scale(${own.toFixed(3)})`) }); const [f, u] = s.when === 2 ? [`${s.hours[0]}:00`, `${s.hours[1]}:00`] : ['16:03', '8:12']; el.querySelectorAll('u').forEach((e, j) => { e.textContent = [f, u][j]; e.style.opacity = t.toFixed(3); e.style.transform = `translateX(${clamp([n0, n1][j], j ? 94 : 40, j ? W - 40 : W - 96).toFixed(1)}px) translateX(-50%)` }) }
const ar23 = '<svg class="ar23" width="6" height="10" viewBox="0 0 6 10" fill="none" stroke="currentColor" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M.9 .8 5.100 5 .9 9.200"/></svg>'

/** What this phone is like when a piece begins. A network: its name, how well it is received (1 to 3), whether it needs a password, whether that is saved */
const STATE23 = () => ({
  wifi: 1, net: 'VIOLET LAB', joins: '', nets: [['VIOLET LAB', 3, 1, 1], ['VIOLET HOME', 3, 1, 1], ['GUEST WIFI', 2, 0, 0], ['STUDIO 4', 2, 1, 0]], test: '', typed: '', shown: 0, relay: 0, code: 0,
  mac: 1, see: 0, hear: 1, cam: 1, side: 1, swipe: 1, model: 'GPT-6.2 Sol', think: .5, dark: 0, bright: .72, night: 0, warm: .45, when: 1, hours: [22, 7], calm: 0, all: 1, city: 'San Francisco', q: '',
})

/* ------------------------------------------------------------------ pieces. says: what stands in it, part by part; what differs from before changes in its place */
const lb23 = (k, text, busy) => ({ k: 'l:' + k, t: 'label', h: 20, html: '<span data-p="name"></span>', says: { name: text }, busy })
const gap23 = (k) => ({ k: 'g:' + k, t: 'gap', h: 0, html: '', says: {} })
/** A row: its name; at its end what it is now (value), a sign (end), the small arrow if there is a page behind it (to). a: what a touch does; sw: a switch ends it, and where it also has a page the arrow is behind the name */
const row23 = (k, name, { line, value, end = '', to, a, sw, act } = {}) => { const does = to ? 'go:' + to : a || (sw && 'tg:' + sw), two = line !== undefined
  return { k: 'r:' + k, t: 'row', h: two ? ST23.TWO : ST23.ROW, does, html: `<${does ? 'button' : 'div'} class="rw23" ${does ? `data-a="${does}"` : ''}><span class="wd23"><b data-p="name"></b>${two ? '<em data-p="line"></em>' : ''}</span><span class="en23" data-p="end"></span></${does ? 'button' : 'div'}>${sw ? `<${to ? `button aria-label="${name}" data-a="tg:${sw}"` : 'i'} class="sw23" data-sw="${sw}"><i></i></${to ? 'button' : 'i'}>` : ''}`,
    says: { name: esc23(name) + (to && sw ? ar23 : ''), ...(two ? { line: esc23(line) } : {}), end: `${value !== undefined ? `<span class="vl23">${esc23(value)}</span>` : ''}${end}${to && !sw ? ar23 : ''}` } } }
const slide23 = (key, name, o = {}) => ({ k: 's:' + key, t: 'row', h: ST23.ROW, cls: 'sl23', slider: { key, steps: 0, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}><span>${name}</span><b></b>${c === 'b' ? '<i></i>' : ''}</div>`).join(''), says: {} })
const pick23 = (key, words) => ({ k: 'c:' + key, t: 'row', h: ST23.ROW, cls: 'ch23', choice: { key, n: words.length }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}>${words.map((w) => `<span>${w}</span>`).join('')}</div>`).join(''), says: {} })
const time23s = (s, by) => { const h = (18 + by) % 24; return `${s.all ? h : (h + 11) % 12 + 1}:02` }

/* ------------------------------------------------------------------ the pages: ({ s, w }) => { name, list } */
const PAGES23 = {
  wifi: ({ s }) => { const [n, on] = [s.joins || s.net, s.wifi], of = (x) => s.nets.find((q) => q[0] === x)
    return { name: 'Wi-Fi', list: [row23('wifi', 'Wi-Fi', { sw: 'wifi' }),
      ...(!on ? [] : [...(n ? [lb23('here', s.joins ? 'Connecting' : 'Connected'), row23('n:' + n, n, s.joins ? { end: `<i class="bz23">${ring23(24, 'load')}</i>` } : { end: air23(of(n)[1]), to: 'net' })] : []),
        lb23('near', 'Networks'), ...s.nets.filter((q) => q[0] !== n).map(([x, air, lock, saved]) => row23('n:' + x, x, { value: saved ? 'Saved' : undefined, end: (lock && !saved ? `<i class="lk23">${sg12('lock23', 20)}</i>` : '') + air23(air), a: lock && !saved ? 'go:join:' + x : 'join:' + x })),
        lb23('ways', 'Other ways to be online'), row23('iphone', 'Your iPhone\u2019s internet', { value: s.relay ? 'Waiting' : 'Off', to: 'iphone' })])] } },
  net: ({ s }) => ({ name: s.net, list: [row23('air', 'Signal', { value: 'Strong' }), ...[['IP address', '192.168.1.24'], ['Router', '192.168.1.1'], ['DNS', '192.168.1.1'], ['Wi-Fi address', '02:1A:2B:3C:4D:5E']].map(([n, v]) => row23(n, n, { value: v, a: 'copy:r:' + n })),
    row23('test', 'Test the connection', { a: 'test', ...(s.test === 'run' ? { end: `<i class="bz23">${ring23(24, 'load')}</i>` } : s.test ? { value: s.test } : {}) }), gap23('f'), row23('forget', 'Forget this network', { a: 'ask:forget' })] }),
  join: ({ s, w }) => ({ name: w.arg, keys: 'join', wait: s.typed.length < 8, list: [lb23('pw', 'Password'), { k: 'field', t: 'row', h: 64, cls: 'fd23', html: '<span class="ty23" data-p="typed"></span><button class="pl23" data-a="tg:shown" data-p="show"></button>', now: 1, says: { typed: `${s.shown ? esc23(s.typed) : '\u2022'.repeat(s.typed.length)}<u></u>`, show: s.shown ? 'Hide' : 'Show' } },
    ...(s.typed.length < 8 ? [{ k: 'n:8', t: 'note', h: 20, html: 'At least 8 characters.', says: {} }] : [])] }),
  iphone: ({ s }) => ({ name: 'Your iPhone\u2019s internet', list: [row23('relay', 'Go online through my iPhone', { sw: 'relay' }), { k: 'code', t: 'row', h: 148, cls: 'cd23', html: '<b data-p="code"></b><em>Open Violet Relay on your<br>iPhone and type this code there.</em>', says: { code: ['3FA9 4C0B 17DE', '8D21 E07A 5CF4'][s.code % 2] } }, ...(s.relay ? [] : [row23('new', 'New code', { a: 'code' })])] }),
  violet: ({ s }) => ({ name: 'Violet', list: [row23('mac', s.mac ? 'MacBook Pro' : 'Pair a Mac', s.mac ? { value: 'Connected', to: 'mac' } : { a: 'tg:mac' }), lb23('may', 'She may'), row23('see', 'See the screen without asking', { sw: 'see' }), row23('hear', 'Listen through the microphone', { sw: 'hear' }), row23('cam', 'Look through the camera', { sw: 'cam' }),
    lb23('call', 'Call her'), row23('side', 'Hold the side key', { sw: 'side' }), row23('swipe', 'Swipe in from the right edge', { sw: 'swipe' }), ...(s.mac ? [gap23('m'), row23('model', 'Model', { value: s.model, to: 'model' })] : [])] }),
  mac: () => ({ name: 'MacBook Pro', list: [row23('pair', 'Pair another Mac', { a: 'none' }), gap23('u'), row23('unpair', 'Unpair this Mac', { a: 'ask:unpair' })] }),
  model: ({ s }) => ({ name: 'Model', list: [...['Violet', 'GPT-6.2 Sol', 'GPT-6.1 Terra'].map((n) => row23(n, n, { a: 'set:model:' + n, end: s.model === n ? sg12('check', 20) : '' })), ...(s.model === 'Violet' ? [] : [gap23('t'), slide23('think', 'Thinking', { steps: 2, words: ['Low', 'Medium', 'High'] })])] }),
  display: ({ s }) => ({ name: 'Display', list: [{ k: 'day', t: 'row', h: 128, cls: 'dy23', html: [['Light', 'sun', 0], ['Dark', 'moon', 1]].map(([n, m, v]) => `<button class="${v ? 'dk' : ''}" data-a="turn:${v}">${M7(m, 34)}<span>${n}</span><i class="ck23" data-on="${v}">${sg12('check', 20)}</i></button>`).join(''), says: {} }, slide23('bright', 'Brightness'), gap23('n'),
    row23('night', 'Night light', { line: [undefined, 'From 16:03 to 8:12', `From ${s.hours[0]}:00 to ${s.hours[1]}:00`][s.when], sw: 'night', to: 'night' }), row23('calm', 'Reduce motion', { sw: 'calm' })] }),
  night: ({ s }) => ({ name: 'Night light', list: [row23('night', 'Night light', { sw: 'night' }), slide23('warm', 'Warmth'), lb23('when', 'When'), pick23('when', ['By hand', 'With the sun', 'Hours']),
    ...(s.when ? [{ k: 'sky', t: 'row', h: 176, cls: 'sk23', sky: 1, says: {}, html: '<svg viewBox="0 0 344 156" width="344" height="156" fill="none" stroke-linecap="round"><path class="f"/><path class="h" d="M0 0H344"/><path class="w"/><circle class="o" r="10"/><circle class="n" r="6"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/></svg><u></u><u></u>' }] : [])] }),
  time: ({ s }) => { const by = CITY23.find((c) => c[0] === s.city)?.[2] || 0
    return { name: 'Date and time', list: [{ k: 'now', t: 'figure', h: 88, html: '<b class="fig23" data-p="now"></b><em data-p="day"></em>', says: { now: time23(time23s(s, by)), day: `${by > 5 ? 'Monday 28' : 'Sunday 27'} December` } }, row23('all', '24-hour time', { sw: 'all' }), row23('city', 'City', { value: s.city, to: 'city' })] } },
  /** A city is typed: what begins so stands over the field, the best nearest to the thumb */
  city: ({ s }) => ({ name: '', keys: 'done', low: 496, field: s.q, hint: 'Type a city', list: !s.q ? [] : CITY23.filter((c) => c[0].toLowerCase().startsWith(s.q.toLowerCase())).slice(0, 4).reverse().map(([n, l, h]) => row23('c:' + n, n, { line: l, value: time23s(s, h), a: 'city:' + n })) }),
}
const ACT23 = {
  tg: (a, k) => a.ch({ [k]: a.s[k] ? 0 : 1 }), set: (a, k, v) => a.ch({ [k]: v }), go: (a, id, arg) => { a.s.typed = ''; a.s.q = ''; a.go(id, arg) }, code: (a) => a.ch({ code: a.s.code + 1 }), city: (a, n) => { a.ch({ city: n }); a.back() },
  join: (a, n) => { a.ch({ joins: n, test: '' }); a.later(1.5, () => a.s.joins === n && a.ch({ joins: '', net: n, nets: a.s.nets.map((q) => (q[0] === n ? [...q.slice(0, 3), q[2]] : q)) })) },
  test: (a) => { if (a.s.test === 'run') return; a.ch({ test: 'run' }); a.later(1.7, () => a.s.test === 'run' && a.ch({ test: '48 Mbps, 22 ms' })) },
}
const ASKS23 = {
  forget: ['Forget VIOLET LAB?', 'You need the password to join it again.', 'Forget', (a) => { a.back(); a.ch({ net: '', test: '', nets: a.s.nets.map((n) => (n[0] === a.s.net ? [...n.slice(0, 3), 0] : n)) }) }],
  unpair: ['Unpair this Mac?', 'Violet stops working until you pair one again.', 'Unpair', (a) => { a.back(); a.ch({ mac: 0 }) }],
}

/** Which of these places (in their new order) are passed by what else moves: all but the longest run that keeps its order. Those go over the others */
const past23 = (was) => { const n = was.length, best = Array(n).fill(1), from = Array(n).fill(-1); let end = 0; for (let i = 0; i < n; i++) { for (let j = 0; j < i; j++) if (was[j] < was[i] && best[j] + 1 >= best[i]) { best[i] = best[j] + 1; from[i] = j } if (best[i] >= best[end]) end = i } const keep = new Set(); for (let i = end; n && i >= 0; i = from[i]) keep.add(i); return was.map((_, i) => !keep.has(i)) }

/* ------------------------------------------------------------------ Settings on a phone */
const set23 = (at, o = {}) => (root) => {
  const p = phone23(root, { page: '<div class="st23"><div class="un23s"></div></div>', dark: !!o.dark }), host = p.s.querySelector('.st23'), pages = host.firstChild, s = Object.assign(STATE23(), { dark: o.dark ? 1 : 0 }, structuredClone(o.s || {})), views = [], timers = new Set()
  let n = 0, ends = false, hole = null, asked = null; const sp = springs23(() => draw())
  const a = { s, p, get w() { return views.findLast((w) => !w.gone) },
    ch: (d) => { Object.assign(s, d); render(); return a }, later: (t, f) => { const i = setTimeout(() => { timers.delete(i); if (!ends) f() }, still ? 0 : t * 1000 / (window.slow12 || 1)); timers.add(i) },
    go: (id, arg = '') => { const w = view(id, arg); views.push(w); fill(w); sp.set('x' + w.id, 360); sp.to('x' + w.id, 0, ST23.PAGE) },
    back: (v) => { const w = a.w; if (views.filter((q) => !q.gone).length < 2) return; w.gone = true; w.el.inert = true; sp.to('x' + w.id, 420, ST23.PAGE, v); render() },
    turn: (v, from) => { if (s.dark === v) return; const was = p.s.cloneNode(true), cs = [...p.s.querySelectorAll('canvas')]; [...was.querySelectorAll('canvas')].forEach((c, i) => { c.width = cs[i].width; c.height = cs[i].height; if (c.width && c.height) c.getContext('2d').drawImage(cs[i], 0, 0) }); hole?.el.remove(); was.inert = true; was.classList.add('was23'); p.s.after(was); hole = { el: was, at: from || [180, 200] }; sp.set('hole', 0); s.dark = v; wear(); render(); sp.to('hole', 1, [.62, 1]) },
    key: (c) => { const w = a.w, f = w.page === 'join' ? 'typed' : 'q', was = s[f]; if (c === 'back') return a.ch({ [f]: was.slice(0, -1) }); if (c === 'go') { if (w.page === 'join') { if (s.typed.length > 7) { a.back(); ACT23.join(a, w.arg) } } else a.back(); return } if (was.length < 22) a.ch({ [f]: was + (c === 'space' ? ' ' : c) }) },
    /** What is copied: a light runs through it, once */
    copy: (k) => { const e = a.w.kids.get(k)?.el.querySelector('.vl23'); if (!e || still) return; e.classList.remove('cp23'); void e.offsetWidth; e.classList.add('cp23') },
    ask: (k) => { const [name, line, yes, then] = ASKS23[k], e = document.createElement('div'); e.className = 'as23'; e.innerHTML = `<h2>${name}</h2><p>${line}</p><span><button data-no>Cancel</button><button data-yes>${yes}</button></span>`; asked?.remove(); host.append(e); asked = e; e.tabIndex = -1; sp.set('ask', 0); sp.to('ask', 1, [.36, 1]); const off = (did) => { if (asked !== e || e.inert) return; e.inert = true; sp.to('ask', 0, [.30, 1]); if (did) then(a) }
      for (const [q, f] of [['[data-no]', () => off()], ['[data-yes]', () => off(true)]]) { const b = e.querySelector(q); finger19(p, b, { down: () => b.classList.add('dn23'), up: () => { b.classList.remove('dn23'); f() } }); b.addEventListener('click', (x) => x.detail === 0 && f()) } a.no = () => off() },
    mid: (k, q) => { let e = k[0] === '[' ? host.querySelector(k) : a.w?.kids.get(k)?.el; if (e && q) e = e.querySelector(q); if (!e) return null; const b = p.s.getBoundingClientRect(), r = e.getBoundingClientRect(), z = b.width / 360; return [(r.left + r.width / 2 - b.left) / z, (r.top + r.height / 2 - b.top) / z] } }
  const wear = () => { p.dev.classList.remove('dk', 'zdk', 'zlight'); for (const [c, on] of [['dk', s.dark], ['zdk', s.dark], ['zlight', !s.dark]]) p.s.classList.toggle(c, !!on); lines23(p.s) } // (only the glass: a picture of how it was lies beside it)

  /* ---- a page, and what stands on it now */
  const view = (id, arg) => { const el = document.createElement('div'), find = id === 'city'; el.className = 'pg23'; el.innerHTML = `<div class="in23"><h1></h1></div>${find ? `<div class="sf23">${sg12('search23', 20)}<span class="ty23"></span><button data-a="none" aria-label="Clear">${sg12('x', 20)}</button></div>` : ''}<button class="rd23 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>`
    pages.append(el); const w = { id: ++n, page: id, arg, el, in: el.firstChild, kids: new Map(), order: [], fresh: true }; touch(w); return w }
  const places = (list, low) => { let y = ST23.TOP, was = ''; const at_ = new Map(); for (const q of list) { if (q.t === 'gap') { y += ST23.GAP - (was ? ST23.SEAM : 0); was = 'gap'; continue } if (was) y += q.t === 'label' ? ST23.GAP : was === 'gap' ? 0 : was === 'label' || q.t === 'note' ? ST23.UNDER : was === 'figure' ? ST23.GAP : ST23.SEAM; if (was === 'gap') y += ST23.SEAM; at_.set(q.k, y); y += q.h; was = q.t } if (low) for (const k of at_.keys()) at_.set(k, at_.get(k) + low - y); return at_ }
  const rings = (el) => el.querySelectorAll('.rg23').forEach((e) => { if (e._r) return; const size = parseFloat(e.style.width), m = 24; e._r = ringIn16(e, size + m); e._r.size = size * .93; e._r.mode(e.dataset.mode); e.firstChild.style.margin = `${-m / 2}px` })
  /* what a part says: the old words lie over the new ones until they are gone; what both begin with stays as it is */
  const say = (e, part, now, at_once) => { const box = e.el.querySelector(`[data-p="${part}"]`), was = e.says[part]; if (was === now || !box) return; e.says[part] = now; const id = 'y' + e.id + part
    if (at_once || still || was === undefined) { box.innerHTML = `<span class="on23">${now}</span>`; rings(box); return }
    let i = 0; if (!/[<&]/.test(was + now) && part !== 'end') while (i < was.length && was[i] === now[i]) i++
    const old = box.querySelector('.on23'), left = clamp(sp.v(id, 0), 0, 1), gone = box.querySelector('.ow23')
    if (left > .5 && gone) old.remove(); else { gone?.remove(); old.className = 'ow23'; if (i) old.innerHTML = `<s>${was.slice(0, i)}</s><u>${was.slice(i)}</u>`; sp.at(id, 1, .002); sp.set(id, 1 - left) }
    box.insertAdjacentHTML('afterbegin', `<span class="on23">${i ? `${now.slice(0, i)}<u>${now.slice(i)}</u>` : now}</span>`); rings(box); sp.to(id, 0, ST23.SAYS) }
  const fill = (w) => { const spec = PAGES23[w.page]({ s, w }), list = spec.list, at_ = places(list, spec.low), quiet = w.fresh || still || views.at(-1) !== w /* (what changes under a page that slides is so at once) */, put = list.filter((q) => q.t !== 'gap'), seen = new Set(put.map((q) => q.k)); w.in.firstChild.textContent = spec.name
    if (spec.keys && !w.kb) { w.el.insertAdjacentHTML('beforeend', kbd23(spec.keys)); w.kb = w.el.lastElementChild } w.kb?.querySelector('.go').classList.toggle('pa23', !!spec.wait); if (spec.field !== undefined) w.el.querySelector('.sf23 .ty23').innerHTML = `${esc23(spec.field)}<u></u>${spec.field ? '' : `<em>${spec.hint}</em>`}`
    const stay = put.filter((q) => w.kids.has(q.k) && !w.kids.get(q.k).leaves), over = past23(stay.map((q) => sp.at('y' + w.kids.get(q.k).id).v))
    for (const q of put) { let e = w.kids.get(q.k); const y = at_.get(q.k), again = e?.leaves, comes = !e || again
      if (!e) { const el = document.createElement('div'); e = { el, id: w.id + q.k, says: {} }; w.kids.set(q.k, e); w.in.append(el); el.innerHTML = q.html; e.html = q.html; el.className = `pc23 p-${q.t} ${q.cls || ''}`; el.style.height = q.h + 'px'; marks7(el); sp.set('y' + e.id, y); sp.at('t' + e.id, 0, .002); for (const k in q.says) say(e, k, q.says[k], true) }
      else { if (e.html !== q.html) { const b = e.el.querySelector('.rw23'), t = document.createElement('div'); t.innerHTML = q.html; const c = t.querySelector('.rw23'); if (b && c && t.children.length === e.el.children.length && !b.querySelector('em') === !c.querySelector('em')) { b.dataset.a = c.dataset.a || ''; if (!c.dataset.a) delete b.dataset.a } else { e.el.innerHTML = q.html; e.says = {}; marks7(e.el) } e.html = q.html } for (const k in q.says) say(e, k, q.says[k], q.now || quiet) }
      e.q = q; e.leaves = false; e.el.inert = false; if (over[stay.indexOf(q)] && q.t === 'row') e.past = sp.at('y' + e.id).v
      if (again || quiet) { sp.set('y' + e.id, y) } else sp.to('y' + e.id, y, ST23.GOES); quiet ? sp.set('t' + e.id, 1) : sp.to('t' + e.id, 1, ST23.COMES); state(e, quiet, comes) }
    for (const [k, e] of w.kids) if (!seen.has(k) && !e.leaves) { e.leaves = true; e.el.inert = true; sp.set('y' + e.id, sp.v('y' + e.id)); quiet ? sp.set('t' + e.id, 0) : sp.to('t' + e.id, 0, ST23.LEAVES) }
    w.fresh = false; draw() }
  const render = () => { for (const w of views) if (!w.gone) fill(w) }
  const state = (e, now, comes) => { const go = (id, v, k, eps) => { sp.at(id, v, eps); now ? sp.set(id, v) : sp.at(id).to !== v && sp.to(id, v, k) }, { slider: r, choice: c } = e.q
    e.el.querySelectorAll('[data-sw]').forEach((x) => { const k = x.dataset.sw; go('k' + k, s[k] ? 1 : 0, ST23.KNOB, .002); const b = x.closest('button') || x; b.setAttribute('role', 'switch'); b.setAttribute('aria-checked', !!s[k]) })
    if (r && !e.held) go('s' + r.key, s[r.key], [.34, .78], .0006); if (c && !e.held) for (const [i, k] of [[0, 'l'], [1, 'r']]) { const id = k + c.key, to = s[c.key] + i, ahead = (to > sp.v(id, to)) === !!i; go(id, to, ahead ? [.26, .86] : [.40, .88], .002) }
    if (e.q.sky) { const [f, t] = s.when === 2 ? s.hours : [16.05, 8.2], pl = (h) => ((h + 12) % 24) / 24; if (comes) now = true; go('n0', pl(f), [.46, .82], .0004); go('n1', pl(t), [.46, .82], .0004); sp.set('nt', 1); go('no', s.when === 2 ? 1 : 0, ST23.COMES, .002) } e.el.querySelectorAll('[data-on]').forEach((x) => (x.style.opacity = +x.dataset.on === s.dark ? 1 : 0)) }

  /* ---- how it looks at this moment */
  const lay = (w) => { const all = [...w.kids.values()], stays = all.filter((e) => !e.leaves && sp.v('t' + e.id) >= 1 && e.q.t !== 'note')
    w.in.style.transform = `translateY(${sp.v('o' + w.id, 0).toFixed(2)}px)`; if (w.kb) w.kb.style.transform = ''
    for (const [k, e] of w.kids) { const t = clamp(sp.v('t' + e.id), 0, 1), y = sp.v('y' + e.id), to = sp.at('y' + e.id).to, box = e.q.t === 'row', st = e.el.style
      if (e.leaves && t < .004) { e.el.remove(); w.kids.delete(k); for (const c of 'yt') sp.drop(c + e.id); continue }
      if (e.past !== undefined && y === to) e.past = undefined
      const d = e.past === undefined ? 0 : Math.min(1, Math.abs(y - e.past) / ST23.DARK[0], Math.abs(y - to) / ST23.DARK[1])
      /* a box that comes where others still are is as high as they leave it room, with its corners; its words come when there is some for them */
      const free = box && t < 1 && !e.leaves ? Math.min(e.q.h, ...stays.filter((q) => sp.at('y' + q.id).to > to).map((q) => sp.v('y' + q.id) - ST23.SEAM - y)) : e.q.h, tight = free < e.q.h - .01
      st.transform = `translateY(${y.toFixed(3)}px)`; st.height = Math.max(0, free).toFixed(2) + 'px'; st.opacity = (free < 2 ? 0 : tight ? Math.min(1, t * 2.5) : t).toFixed(3); st.zIndex = e.leaves ? 0 : t < 1 ? 1 : e.past === undefined ? 2 : 3; st.setProperty('--dark', d.toFixed(3)); e.tight = tight
      for (const c of e.el.children) c.style.opacity = tight ? (t * smooth19(...ST23.ROOM, free)).toFixed(3) : ''
      for (const part in e.says) { const id = 'y' + e.id + part, o_ = e.el.querySelector(`[data-p="${part}"] > .ow23`); if (!o_) continue; const left = clamp(sp.v(id, 0), 0, 1), on = o_.parentNode.querySelector('.on23'), i = on.querySelector('u'), [f, g] = [clamp(2 * left - 1, 0, 1).toFixed(3), clamp(1 - 2 * left, 0, 1).toFixed(3)]; o_.style.opacity = f; (i || on).style.opacity = g; if (!left) { o_.remove(); if (i) on.textContent = on.textContent; on.style.opacity = '' } }
      look(e.el, e.q) } }
  const look = (el, q) => { el.querySelectorAll('[data-sw]').forEach((x) => x.style.setProperty('--v', clamp(sp.v('k' + x.dataset.sw), -.1, 1.1).toFixed(3))); const { slider: r, choice: c } = q
    if (r) { const v = sp.v('s' + r.key), x = 20 + v * 324, h = sp.v('g' + r.key), gl = sp.v('x0' + r.key), gr = sp.v('x1' + r.key), thin = (Math.abs(gl) + Math.abs(gr)) * .8, to = clamp(sp.at('s' + r.key).to, 0, 1), say_ = r.words ? r.words[Math.round(clamp(v, 0, 1) * r.steps)] : Math.round(to * 100); el.style.setProperty('--x', `${clamp(x, 6, 344).toFixed(2)}px`); el.style.left = 8 - h - Math.abs(gl) + 'px'; el.style.width = 344 + 2 * h + Math.abs(gl) + Math.abs(gr) + 'px'; el.style.setProperty('--t', `${(h - thin / 2).toFixed(2)}px`); el.style.setProperty('--gx', (h + Math.abs(gl) / 2).toFixed(2) + 'px'); el.style.setProperty('--gy', (h + Math.abs(gr) / 2).toFixed(2) + 'px')
      const l = el.querySelectorAll('b'); l.forEach((b) => (b.textContent = say_)); el.querySelector('.b > i').style.opacity = smooth19(3, 7, Math.min(x - 11 - (24 + el.querySelector('span').offsetWidth), 344 - 24 - l[0].offsetWidth - (x - 8))) }
    if (c) { const w = 344 / c.n, l = clamp(sp.v('l' + c.key), 0, c.n) * w, r1 = clamp(sp.v('r' + c.key), 0, c.n) * w; el.style.setProperty('--l', l.toFixed(2) + 'px'); el.style.setProperty('--r', (344 - r1).toFixed(2) + 'px') }
    if (q.sky) sky23(el, s, { v: (k, f) => (k === 'swarm' ? sp.v('swarm', s.warm) : sp.v(k, f)) }) }
  const draw = () => { for (const w of [...views]) { if (w.gone && sp.v('x' + w.id) >= 360) { w.el.remove(); views.splice(views.indexOf(w), 1); sp.drop('x' + w.id); continue } lay(w) }
    views.forEach((w, i) => { const x = clamp(sp.v('x' + w.id, 0), 0, 361), over = views[i + 1], u = over ? 1 - clamp(sp.v('x' + over.id), 0, 360) / 360 : 0; w.el.style.transform = `translateX(${(x - 108 * u).toFixed(2)}px)`; w.el.style.setProperty('--dim', (.1 * u).toFixed(3)); w.el.classList.toggle('wy23', x > 0); w.el.style.visibility = u > .9999 ? 'hidden' : '' })
    if (hole) { const g = sp.v('hole'), [x, y] = hole.at, r = (Math.hypot(Math.max(x, 360 - x), Math.max(y, 800 - y)) + 8) * g; if (g > .998) { hole.el.remove(); hole = null } else hole.el.style.clipPath = `path(evenodd, "M0 0H360V800H0Z M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z")` }
    if (asked) { const k = clamp(sp.v('ask'), 0, 1); asked.style.transform = `translateY(${((1 - k) * 232).toFixed(2)}px)`; pages.style.filter = k > .002 ? `blur(${(14 * k).toFixed(2)}px) brightness(${(1 - .1 * k).toFixed(3)})` : ''; if (!k && asked.inert) { asked.remove(); asked = null } } }

  /* ---- a finger: it presses, pulls something on the page, or takes the page back */
  const touch = (w) => { const P = (q) => { const b = p.s.getBoundingClientRect(), z = b.width / 360; return [(q.clientX - b.left) / z, (q.clientY - b.top) / z] }
    w.el.addEventListener('pointerdown', (e) => { if (e.button || w.gone) return; e.stopPropagation(); if (asked) { if (!asked.inert) a.no(); return } const from = P(e), b = e.target.closest('[data-a]'), kid = [...w.kids.values()].find((k) => k.el.contains(e.target)), pull = kid?.q.slider || kid?.q.choice, r = kid?.q.slider; let way = '', lx = [[performance.now(), ...from]], start = 0; try { w.el.setPointerCapture(e.pointerId) } catch {} b?.classList.add('dn23')
      const end = kid?.q.sky && s.when === 2 ? [0, 1].map((i) => [Math.abs(from[0] - 8 - sp.v('n' + i) * 344), i]).sort((x, y) => x[0] - y[0])[0] : null, night = end && end[0] < 30 ? end[1] : -1, own = () => (r ? sp.v('s' + r.key) : s[pull.key])
      if (r) sp.to('g' + r.key, 1, [.3, .8])
      const mv = (q) => { const c = P(q), dx = c[0] - from[0], dy = c[1] - from[1]; lx.push([performance.now(), ...c]); if (lx.length > 6) lx.shift()
        if (!way && Math.hypot(dx, dy) > 6) { const across = Math.abs(dx) > Math.abs(dy); way = night >= 0 && across ? 'night' : pull && across ? 'pull' : !across ? 'list' : views.filter((v) => !v.gone).length > 1 && dx > 0 ? 'back' : 'none'; b?.classList.remove('dn23'); if (way !== 'pull' && r) sp.to('g' + r.key, 0, [.3, .8]); if (way === 'pull') { kid.held = true; from[0] += Math.sign(dx) * 6; start = own() } }
        if (way === 'night') { const o_ = sp.at('n' + (1 - night)).to, v = clamp((c[0] - 8) / 344, night ? o_ + .1 : 0, night ? 1 : o_ - .1), h = Math.round(v * 24 + 12) % 24; sp.set('n' + night, v); if (s.hours[night] !== h) s.hours = s.hours.map((x, i) => (i === night ? h : x)) }
        if (way === 'list') sp.set('o' + w.id, Math.sign(dy) * rubber22(Math.abs(dy), 800, .4))
        if (way === 'back') sp.set('x' + w.id, Math.max(0, dx - 6))
        if (way === 'pull' && r) { const all = start + (c[0] - from[0]) / 324, v = clamp(all, 0, 1); sp.set('s' + r.key, v); sp.set('x0' + r.key, all < 0 ? rubber22(-all * 324, 14, .3) : 0); sp.set('x1' + r.key, all > 1 ? rubber22((all - 1) * 324, 14, .3) : 0); if (r.key === 'warm') s.warm = v }
        if (way === 'pull' && !r) { const l = clamp(start + (c[0] - from[0]) / (344 / pull.n), 0, pull.n - 1); sp.set('l' + pull.key, l); sp.set('r' + pull.key, l + 1) } }
      const up = (q) => { for (const [t, f] of [['pointermove', mv], ['pointerup', up], ['pointercancel', up]]) w.el.removeEventListener(t, f); setTimeout(() => b?.classList.remove('dn23'), 60); const z = lx[0], c = P(q), t = (performance.now() - z[0]) / 1000, v = t > .004 && performance.now() - lx.at(-1)[0] < 90 ? [(c[0] - z[1]) / t, (c[1] - z[2]) / t] : [0, 0], step = (x) => (r.steps ? Math.round(x * r.steps) / r.steps : x)
        if (r) { sp.to('g' + r.key, 0, [.3, .8]); sp.to('x0' + r.key, 0, [.38, .55]); sp.to('x1' + r.key, 0, [.38, .55]) }
        if (way === 'list') sp.to('o' + w.id, 0, [.42, 1], v[1] * .3)
        else if (way === 'back') { const x = sp.v('x' + w.id); x + lands22(v[0], .998) > 180 ? a.back(v[0]) : sp.to('x' + w.id, 0, ST23.PAGE, v[0]) }
        else if (way === 'night') { sp.to('n' + night, ((s.hours[night] + 12) % 24) / 24, [.18, .8]); render() }
        else if (way === 'pull') { kid.held = false; if (r) { const k = step(clamp(sp.v('s' + r.key) + clamp(lands22(v[0], .99) / 324, -.12, .12), 0, 1)); s[r.key] = k; sp.to('s' + r.key, k, [.34, .72], clamp(v[0], -500, 500) / 324) } else s[pull.key] = Math.round(sp.v('l' + pull.key)); render() }
        else if (!way && q.type !== 'pointercancel') { if (r) { const k = step(clamp((c[0] - 18) / 324, 0, 1)); s[r.key] = k; sp.to('s' + r.key, k, [.34, .72]); render() } else if (kid?.q.choice) a.ch({ [pull.key]: Math.min(pull.n - 1, Math.floor((c[0] - 8) / (344 / pull.n))) }); else if (b) does(b.dataset.a, c) } }
      w.el.addEventListener('pointermove', mv); w.el.addEventListener('pointerup', up); w.el.addEventListener('pointercancel', up) })
    w.el.addEventListener('click', (e) => { const b = e.detail === 0 && e.target.closest('[data-a]'); if (b) does(b.dataset.a) }) }
  const does = (what, from) => { const [f, ...l] = what.split(':'); if (f === 'copy') return a.copy(l.join(':')); if (f === 'none') return a.ch({ q: '' }); if (f === 'turn') return a.turn(+l[0], from); if (f in a && f !== 'ch') return a[f](...l); ACT23[f]?.(a, ...l) }

  if (o.under) views.push(view(o.under, '')); views.push(view(at, o.arg || '')); wear(); render()
  const does_ = LOOP23[o.loop ?? at], stop = does_ ? loop22(root, async (t) => { t.on = async (k, q) => { const m = a.mid(k, q); if (m) await t.tap(p, ...m) }; t.slide = (k, from, to, s_ = .7) => { const y = a.mid(k)[1]; return t.drag(p, [[18 + 324 * from, y], [18 + 324 * to, y]], s_) }; await does_(t, a, p) }, o.pace) : null
  root.host._a23 = a; return () => { ends = true; stop?.(); sp.stop(); timers.forEach(clearTimeout) }
}

/* ------------------------------------------------------------------ what a piece shows by itself */
const home23 = (t, p) => t.drag(p, [[70, 700], [322, 706]], .40) // the page back, with a finger
const LOOP23 = {
  wifi: async (t, a, p) => { await t.on('r:n:VIOLET LAB'); await t.wait(1.7); await home23(t, p); await t.wait(1.1); await t.on('r:n:VIOLET HOME'); await t.wait(3); await t.on('r:wifi', '.sw23'); await t.wait(1.3); await t.on('r:wifi', '.sw23'); await t.wait(1.6); await t.on('r:n:VIOLET LAB'); await t.wait(2.4) },
  net: async (t, a, p) => { await t.on('r:IP address'); await t.wait(1.3); await t.on('r:test'); await t.wait(3); await t.on('r:forget'); await t.wait(1.7); await t.on('[data-no]'); await t.wait(1.2); a.ch({ test: '' }) },
  violet: async (t, a, p) => { await t.on('r:mac'); await t.wait(1.4); await home23(t, p); await t.wait(1); await t.on('r:model'); await t.wait(1.2); await t.slide('s:think', .5, 1.01, .7); await t.wait(1); await t.slide('s:think', 1, .5, .6); await t.wait(1); await home23(t, p); await t.wait(.9) },
  display: async (t, a, p) => { await t.on('day', '.dk'); await t.wait(1.8); await t.slide('s:bright', .72, .3, .8); await t.wait(.5); await t.slide('s:bright', .3, .72, .8); await t.wait(.8); await t.on('r:night', '.sw23'); await t.wait(1.1); await t.on('r:night', '.sw23'); await t.wait(1); await t.on('day', 'button:not(.dk)'); await t.wait(1) },
  night: async (t, a, p) => { await t.on('r:night', '.sw23'); await t.wait(1); await t.slide('s:warm', .45, .95, .9); await t.wait(.8); const y = a.mid('c:when')[1]; await t.tap(p, 295, y); await t.wait(1.7); await t.tap(p, 65, y); await t.wait(1.4); await t.tap(p, 180, y); await t.wait(1); await t.slide('s:warm', .95, .45, .8); await t.wait(.6); await t.on('r:night', '.sw23'); await t.wait(.6) },
  time: async (t, a, p) => { await t.on('r:all', '.sw23'); await t.wait(1.3); await t.on('r:all', '.sw23'); await t.wait(1.1); await t.on('r:city'); await t.wait(1.1); for (const c of 'ber') { await t.on(`[data-a="key:${c}"]`); await t.wait(.32) } await t.wait(.9); await t.on('r:c:Berlin'); await t.wait(2.4); a.ch({ city: 'San Francisco' }); await t.wait(.6) },
}
/** The other pages, each on a phone, `across` beside each other: pictures out of the phone's own code (settings/NAME.webp) */
const sheet23 = (across, all) => (root) => { const roots = beside22(root, all.length); root.firstChild.style.cssText = `display:flex;flex-wrap:wrap;gap:24px;width:${across * 384 + (across - 1) * 24}px`
  roots.forEach((r, i) => { const [file, name] = all[i]; phone23(r, { page: `<img src="${HERE23}${file}.webp" width="360" height="800" alt="${name}" draggable="false" style="position:absolute;inset:0;width:360px;height:800px">` }) }) }
