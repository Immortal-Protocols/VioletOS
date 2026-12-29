// Settings (670 to 699). One Settings that works, opened at the page a piece shows: set22('wifi', { s: { … }, dark, loop }).
// A page is a list of pieces, each with a key (PAGES22). What a touch changes goes over by itself: a box that opens gets higher and all under it goes along with its edge; what is new comes, what is not there any more goes.
// Measures: docs/design/os-store/v22.md; what is in Settings and why: docs/design/os-store/settings.md. On the phone the same is apps/open/settings (sheet.rs, leaf.rs, faceplate/places.rs).
'use strict'
const ST22 = {
  TOP: 112, ROW: 64, TWO: 80, KEY: 63, HEAD: 84, //  where a page begins; a row, one with two lines, a key; the head of a box that holds something
  OPEN: [.42, 1], COME: [.30, 1], KNOB: [.26, .84], PAGE: [.42, 1], TURN: [.62, 1], //   a box opens; something comes or goes; a switch; a page comes; light turns into dark
  UNDER: { gap: { box: 32, key: 32 }, label: { label: 32, box: 12, note: 12 }, box: { label: 32, box: 4, note: 12, key: 8, figure: 24 }, note: { label: 32, box: 24, note: 8, key: 24 }, figure: { label: 32, box: 32, note: 12, key: 32 }, scene: { label: 36, box: 36, key: 36 }, key: { key: 8, note: 12, label: 32, box: 4 } },
}
signs22({
  search22: '<circle cx="10.800" cy="10.800" r="6.300"/><path d="M15.600 15.600L20 20"/>', arrow22: '<path d="M6.500 9.700L12 15.200l5.500-5.500"/>', lock22: '<rect x="5.500" y="10.800" width="13" height="9.200" rx="2.600"/><path d="M8.600 10.600V8.200a3.400 3.400 0 0 1 6.800 0v2.400"/>',
})
/** How well a network is received, 1 to 3: a dot and two arcs, what is missing is pale */
const air22 = (n) => `<svg class="zsv" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.100" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="17.600" r="1.700" fill="currentColor" stroke="none"/><path opacity="${n > 1 ? 1 : .22}" d="M7.200 13.700a7 7 0 0 1 9.600 0"/><path opacity="${n > 2 ? 1 : .22}" d="M4 10.200a11.600 11.600 0 0 1 16 0"/></svg>`
const esc22 = (t) => String(t).replace(/[&<]/g, (c) => (c === '&' ? '&amp;' : '&lt;'))

/** What this phone is like when a piece begins */
const STATE22 = () => ({
  wifi: 1, net: 'VIOLET LAB', nets: [['VIOLET LAB', 3, 1, 1], ['VIOLET HOME', 3, 1, 1], ['GUEST WIFI', 3, 0, 0], ['STUDIO 4', 2, 1, 0], ['Harbour House', 1, 1, 0]], facts: 0, test: '', joining: '', looks: 0, typed: '', shown: 0,
  bt: 1, dev: [['Keyboard', 'keyboard'], ['Headphones', 'headphones']], near: [['Living room', 'loudspeaker'], ['Mouse', 'mouse']], pairing: '', dopen: '', data: 1, sim: 'ready', pin: '', cap: 1, relay: 0, vpn: 0,
  dark: 0, bright: .72, night: 0, warm: .45, when: 1, hours: [22, 7], calm: 0, sound: 6 / 15, shake: 1, home: 0, field: 0, key: 0,
  mac: 1, see: 0, hear: 1, cam: 1, side: 1, swipe: 1, model: 'GPT-6.2 Sol', think: 1, pass: 1, finger: 1, fp: ['Right thumb', 'Left thumb'], fopen: -1, felt: -1, cable: 0,
  uses: { Location: { Compass: 1, Maps: 1 }, Microphone: { Recorder: 1, Violet: 1 }, Camera: { Violet: 1 }, Internet: { Violet: 1, 'App Store': 1, Music: 1, Rounds: 1 } }, uopen: '', shield: 0, how: 1, stopped: '', away: { Maps: 1, Notes: 1 },
  charge: 62, plug: 0, part: 'Apps', gone: {}, update: 23, up: '', share: 0, city: 'San Francisco', all: 1, q: '', apn: 0, ip: 0, seam: .25, low: 0, open: '',
})
const APPS22s = [['Tide Table', 'tide', 21.3, ''], ['Rounds', 'myviolet', 12.1, 'Internet'], ['Arcade', 'arcade', .9, ''], ['Calculator', 'calculator', .7, ''], ['Chess', 'chess', .8, ''], ['Compass', 'compass', .8, 'Location'], ['Maps', 'maps', 1, 'Location'], ['Music', 'music', 1.6, 'Internet'], ['Notes', 'notes', .9, ''], ['Recorder', 'recorder', .7, 'Microphone']]

/* ------------------------------------------------------------------ springs, by name. One loop, which sleeps when all of them rest */
const springs22 = (draw) => {
  const P = new Map(); let raf = 0, last = 0, end = false
  const frame = (now) => { raf = 0; if (end) return; const t = clamp((now - last) / 1000, .001, .05) * (window.slow12 || 1), n = Math.ceil(t / .004), dt = t / n; let on = false; last = now
    for (const q of P.values()) { if (q.v === q.to && !q.s) continue; const w = 2 * Math.PI / q.k[0], z = q.k[1]; for (let i = 0; i < n; i++) { q.s += (-w * w * (q.v - q.to) - 2 * z * w * q.s) * dt; q.v += q.s * dt } if (Math.abs(q.v - q.to) < q.e && Math.abs(q.s) < q.e * 16) { q.v = q.to; q.s = 0 } else on = true }
    draw(); if (on) wake() }
  const wake = () => { if (!raf && !end) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const at = (id, from = 0, e = .05) => { let q = P.get(id); if (!q) P.set(id, (q = { v: from, to: from, s: 0, k: ST22.OPEN, e })); return q }
  return { at, v: (id, from) => at(id, from).v, to: (id, to, k = ST22.OPEN, v) => { const q = at(id, to); q.k = k; q.to = to; if (v !== undefined) q.s = v; if (still) { q.v = to; q.s = 0 } wake() }, set: (id, v) => { const q = at(id, v); q.v = q.to = v; q.s = 0; wake() }, drop: (id) => P.delete(id), wake, stop: () => { end = true; cancelAnimationFrame(raf) } }
}

/* ------------------------------------------------------------------ pieces */
const label22 = (text, end = '') => ({ k: 'l:' + text, t: 'label', h: 20, html: `<span>${text}</span>${end}` })
const gap22 = (k) => ({ k: 'g:' + k, t: 'gap', h: 0, html: '' })
const note22 = (k, text, lines = 1, c = '') => ({ k: 'n:' + k, t: 'note', h: 20 * lines, cls: c, html: `<span>${text}</span>` })
const sw22 = (key, a, name) => `<button class="sw22" data-sw="${key}" data-a="${a || 'tg:' + key}" role="switch" aria-label="${name || key}"><i></i></button>`
const ring22 = (s, mode = 'idle') => `<i class="rg22" data-mode="${mode}" style="width:${s}px;height:${s}px"></i>`
const mark22 = (n, s = 34) => (n === 'ring' ? ring22(s) : n ? M7(n, s) : '')
const pill22 = (word, a, more = '') => `<button class="pl22" data-a="${a}">${word}${more}</button>`
const check22 = (on) => `<i class="ck22" style="opacity:${on ? 1 : 0}">${sg12('check', 20)}</i>`
/** A row: its sign, its name, what it is now under it or at the right; end: what stands at its end. a: what a touch does; sw: it is a switch */
const row22 = (k, name, { sign, line, value, end = '', a, sw, on, cls = '', h } = {}) => { const two = line !== undefined, tag = a || sw ? 'button' : 'div'
  return { k: 'r:' + k, t: 'box', h: h || (two ? ST22.TWO : ST22.ROW), cls: cls, html: `<${tag} class="rw22${two ? ' tw22' : h === 80 ? ' ta22' : ''}" ${a || sw ? `data-a="${a || 'tg:' + sw}"` : ''} ${sw ? `role="switch" aria-checked="${!!on}"` : ''}>${sign ? `<span class="mk22">${mark22(sign)}</span>` : ''}<span class="wd22"><b>${esc22(name)}</b>${two ? `<em>${esc22(line)}</em>` : ''}</span>${value !== undefined ? `<span class="vl22">${esc22(value)}</span>` : ''}${sw ? `<i class="sw22" data-sw="${sw}"><i></i></i>` : end}</${tag}>` } }
/** The box of the one thing a page is about: its sign, its name large, what it is now, its switch; under it what can be done with it; and what opens under that */
const head22 = (k, { sign, name, line, sw, a, keys, more = '', high = 0, open }) => ({ k: 'h:' + k, t: 'box', h: ST22.HEAD + (keys ? 48 : 0) + (open ? high : 0), cls: 'hd22s', html: `<span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span>${sw ? sw22(sw, a, name) : ''}${keys ? `<span class="ks22">${keys}</span>` : ''}${more ? `<div class="mo22" style="top:${ST22.HEAD + (keys ? 48 : 0)}px">${more}</div>` : ''}` })
const slider22 = (key, name, o = {}) => ({ k: 's:' + key, t: 'box', h: 64, cls: 'sl22', slider: { key, steps: 0, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}><span>${name}</span><b></b>${c === 'b' ? '<i></i>' : ''}</div>`).join('') })
const choice22 = (key, words, o = {}) => ({ k: 'c:' + key, t: 'box', h: 64, cls: 'ch22', choice: { key, n: words.length, ...o }, html: ['a', 'b'].map((c) => `<div class="${c}" ${c === 'b' ? 'aria-hidden="true"' : ''}>${words.map((w) => `<span>${w}</span>`).join('')}</div>`).join('') })
const key22 = (word, a, { black, ring, half, k } = {}) => ({ k: 'k:' + (k || word), t: 'key', h: ST22.KEY, half, cls: `ky22 ${black ? 'bl22' : ''} ${half ? half + 'f22' : ''}`, html: `<button data-a="${a}">${ring ? ring22(26, 'hand') : ''}<span>${word}</span></button>` })
const fact22 = (l) => l.map(([a, b]) => `<p><span>${a}</span><b>${b}</b></p>`).join('')

/* ------------------------------------------------------------------ the pages. Each: (a) => { name, list, foot } */
const PAGES22 = {}
const says22 = {
  wifi: (s) => (!s.wifi ? 'Off' : s.net || 'Not connected'), bt: (s) => (s.bt === 2 ? 'Not built yet' : !s.bt ? 'Off' : s.dev.length ? many22(s.dev.length, 'device') : 'On'), data: (s) => (s.sim === 'none' ? 'No SIM card' : s.sim === 'pin' ? 'The SIM card asks for its PIN' : s.data ? 'Violet Mobile' : 'Off'),
  display: (s) => (s.dark ? 'Dark' : 'Light') + (s.night ? ', night light on' : s.when ? ', night light from 16:03' : ''), sound: (s) => (s.sound ? Math.round(s.sound * 100) + '%' : 'Silent'), home: (s) => (s.home ? 'List' : 'Tiles'), violet: (s) => (s.mac ? 'MacBook Pro, ' + s.model : 'No Mac'),
  lock: (s) => (!s.pass ? 'No passcode' : s.fp.length && s.finger ? `Passcode and ${many22(s.fp.length, 'finger')}` : 'Passcode'), apps: (s) => many22(APPS22s.filter((x) => !s.gone[x[0]]).length, 'app') + (away22(s).length ? `, ${away22(s).length} not on Home` : ''),
  battery: (s) => `${s.charge}%, ` + (s.plug ? 'charging' : 'about 12 hours'), storage: (s) => (s.low ? '62.8 GB of 64 GB' : '26 GB of 64 GB'), system: (s) => (s.update ? 'Violet 22' : 'Violet 23, up to date'),
}
const many22 = (n, what) => `${n} ${what}${n === 1 ? '' : 's'}`, away22 = (s) => APPS22s.filter((x) => s.away[x[0]] && !s.gone[x[0]])
const GROUPS22 = [
  ['Connections', [['wifi', 'Wi-Fi', 'wifi'], ['bt', 'Bluetooth', 'bluetooth'], ['data', 'Mobile data', 'bars']]],
  ['Display and sound', [['display', 'Display', 'sun'], ['sound', 'Sound', 'volume'], ['home', 'Home screen', 'home']]],
  ['Violet', [['violet', 'Violet', 'ring']]],
  ['Lock and privacy', [['lock', 'Lock', 'lock'], ['apps', 'Apps', 'four']]],
  ['Phone', [['battery', 'Battery', 'battery'], ['storage', 'Storage', 'drive'], ['system', 'System', 'info']]],
]
/** What matters now, the most urgent first, two at the most: [key, sign, name, line, word, what the word does] */
const now22 = (s) => [
  s.stopped && ['stopped', 'shield', `${s.stopped} was stopped`, 'It broke a rule', 'Look', 'go:apps'],
  s.low && ['low', 'drive', 'Only 1.2 GB left', 'Photos may not fit', 'Make room', 'go:storage'],
  !s.net && !(s.data && s.sim === 'ready') && ['offline', 'wifi', 'Not online', s.wifi ? 'No network is joined' : 'Wi-Fi is off', s.wifi ? 'Choose' : 'Turn on', s.wifi ? 'go:wifi' : 'do:online'],
  s.vpn && ['vpn', 'vpn', 'The VPN is on', 'All goes through it', 'Turn off', 'tg:vpn'],
  s.update && ['update', 'update', `Violet ${s.update} is ready`, 'It restarts once', 'Install', 'go:update'],
].filter(Boolean).slice(0, 2)
PAGES22.root = ({ s }) => ({ name: 'Settings', foot: 92, list: [
  ...now22(s).map(([k, sign, name, line, word, a]) => row22('now-' + k, name, { sign, line, a, cls: 'nw22', end: `<span class="pl22">${word}</span>` })),
  ...GROUPS22.flatMap(([g, l]) => [label22(g), ...l.map(([id, name, sign]) => row22(id, name, { sign, line: says22[id](s), a: 'go:' + id, cls: {}[id] || '' }))]),
] })

const busy22 = (on) => (on ? ring22(24, 'load') : '')
PAGES22.wifi = ({ s }) => { const near = s.nets.filter((n) => n[0] !== s.net)
  return { name: 'Wi-Fi', list: [
    !s.wifi ? head22('wifi', { sign: 'wifi', name: 'Wi-Fi', line: 'Off', sw: 'wifi' }) : s.net ? head22('wifi', { sign: 'wifi', name: s.net, line: s.test === 'run' ? 'Testing' : s.test || 'Connected, strong signal', sw: 'wifi', open: s.facts, high: 160, keys: pill22('Details', 'tg:facts', `<i class="ar22 ${s.facts ? 'tu22' : ''}">${sg12('arrow22', 16)}</i>`) + pill22(s.test === 'run' ? busy22(1) : 'Test', 'do:test') + pill22('Forget', 'ask:forget'), more: fact22([['IP address', '192.168.1.24'], ['Router', '192.168.1.1'], ['DNS', '192.168.1.1'], ['Wi-Fi address', '02:1A:2B:3C:4D:5E']]) }) : head22('wifi', { sign: 'wifi', name: 'Not connected', line: 'Choose a network', sw: 'wifi' }),
    ...(s.wifi ? [label22('Networks', busy22(s.looks)), ...near.map(([n, air, lock, known]) => row22('net-' + n, n, { a: lock && !known ? 'net:' + n : 'join:' + n, value: known && s.joining !== n ? 'Saved' : undefined, end: s.joining === n ? busy22(1) : `<span class="en22">${lock && !known ? sg12('lock22', 18, false, 1.7) : ''}${air22(air)}</span>` }))] : []),
    label22('Other ways to be online'), row22('relay', 'Your iPhone\u2019s internet', { value: s.relay ? 'Waiting' : 'Off', a: 'go:relay' }), row22('vpn', 'VPN', { value: s.vpn ? 'On' : 'Off', a: 'do:none' }),
  ] } }
PAGES22.join = ({ s, w }) => ({ name: w.net, keys: 'join', list: [label22('Password'), { k: 'f:pw', t: 'box', h: 64, cls: 'fd22', html: `<span class="ty22">${s.shown ? esc22(s.typed) : '\u2022'.repeat(s.typed.length)}<u></u></span>${pill22(s.shown ? 'Hide' : 'Show', 'tg:shown')}` }, note22('pw', s.typed.length < 8 ? 'At least 8 characters.' : '')] })

PAGES22.display = ({ s }) => ({ name: 'Display', list: [
  { k: 'day', t: 'box', h: 128, cls: 'dy22', html: [['Light', 'sun', 0], ['Dark', 'moon', 1]].map(([n, m, v]) => `<button class="${v ? 'dk' : ''}" data-a="turn:${v}" aria-pressed="${s.dark === v}">${M7(m, 34)}<span>${n}</span><i class="ck22" data-on="${v}">${sg12('check', 20)}</i></button>`).join('') },
  slider22('bright', 'Brightness'),
  gap22('n'), { k: 'sky', t: 'box', h: 236, cls: 'sk22', sky: 1, html: `<span class="wd22"><b>Night light</b><em>${s.night ? 'On until 8:12' : ['By hand', 'From 16:03 to 8:12', `From ${s.hours[0]}:00 to ${s.hours[1]}:00`][s.when]}</em></span>${sw22('night')}<svg viewBox="0 0 344 156" width="344" height="156" fill="none" stroke-linecap="round"><path class="f"/><path class="h" d="M0 0H344"/><path class="w"/><circle class="o" r="10"/><circle class="n" r="6"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/><rect class="e" x="-2" y="-15" width="4" height="30" rx="2"/></svg><u></u><u></u>` },
  slider22('warm', 'Warmth'), choice22('when', ['By hand', 'With the sun', 'Hours']),
  label22('Motion'), row22('calm', 'Reduce motion', { line: 'Things change without moving', sw: 'calm', on: s.calm }),
] })

const calls22 = (s) => [label22('Call her'), row22('side', 'Hold the side key', { sw: 'side', on: s.side }), row22('swipe', 'Swipe in from the right edge', { sw: 'swipe', on: s.swipe })]
PAGES22.violet = ({ s }) => ({ name: 'Violet', list: !s.mac ? [head22('mac', { sign: 'ring', name: 'No Mac', line: 'She works on your Mac' }), key22('Pair a Mac', 'tg:mac', { black: 1 }), ...calls22(s)] : [
  head22('mac', { sign: 'ring', name: 'MacBook Pro', line: 'Connected', keys: pill22('Pair another', 'do:none') + pill22('Unpair', 'ask:unpair') }),
  label22('She may'), row22('see', 'See the screen without asking', { sw: 'see', on: s.see }), row22('hear', 'Listen through the microphone', { sw: 'hear', on: s.hear }), row22('cam', 'Look through the camera', { sw: 'cam', on: s.cam }), ...calls22(s),
  label22('Who answers'), ...[['Violet', 'on your Mac'], ['GPT-6.2 Sol', ''], ['GPT-6.1 Terra', '']].map(([m, v]) => row22('m-' + m, m, { value: v, a: 'set:model:' + m, end: check22(s.model === m) })), ...(s.model === 'Violet' ? [] : [label22('How long she thinks'), choice22('think', ['Short', 'Medium', 'Long'])]),
] })

/** What the one that was touched is, in a box under them */
const under22 = (k, { sign, name, line, h, more }) => ({ k, t: 'box', h: 80 + h, cls: 'us22', html: `<div class="rw22 tw22"><span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span></div><div class="mo22" style="top:80px">${more}</div>` })
PAGES22.lock = ({ s }) => ({ name: 'Lock', list: [
  row22('pass', 'Passcode', { line: s.pass ? 'Asked for when the phone wakes' : 'Anyone can open this phone', sw: 'pass', on: s.pass }), ...(s.pass ? [row22('change', 'Change passcode', { a: 'do:none' })] : []),
  label22('Fingers'), { k: 'fp', t: 'box', h: s.fp.length > 2 ? 276 : 136, cls: 'fp22', html: [...s.fp.map((n, i) => `<button data-fp="${i}" data-a="finger:${i}" class="${s.felt === i ? 'fe22' : s.fopen === i ? 'on22' : ''}">${M7('finger', 56)}<span>${esc22(n)}</span></button>`), s.fp.length < 5 ? `<button data-fp="add" data-a="go:add">${sg12('plus', 24)}<span>Add</span></button>` : ''].join('') },
  ...(s.fopen >= 0 ? [under22('fo' + s.fopen, { sign: 'finger', name: s.fp[s.fopen], line: 'Opens the phone', h: 48, more: keys22(pill22('Rename', 'do:none'), pill22('Remove', 'do:unfinger')) })] : []),
  row22('finger', 'Open the phone with a finger', { sw: 'finger', on: s.finger && s.pass }), note22('fp', s.fp.length ? 'Touch the side key to see which one it is.' : 'Up to five fingers. They never leave this phone.'),
  label22('Cable'), row22('cable', 'A computer may use this phone', { line: s.cable ? 'While it is unlocked and on the cable' : 'Now the cable only charges', sw: 'cable', on: s.cable }),
] })

PAGES22.add = ({ s }) => ({ name: 'Add a finger', list: [
  { k: 'fin', t: 'scene', h: 168 + 32 + 44, cls: 'no22 ad22', html: `<span>${M7('finger', 168)}${M7('finger', 168)}</span><b>${s.share >= 100 ? 'Added' : s.share ? 'Again' : 'Touch the side key'}</b><em>${s.share >= 100 ? 'Which finger is it?' : s.share ? 'Lift your finger, then touch it once more.' : 'Rest your finger on it, do not press.'}</em>` },
  ...(s.share >= 100 ? [['Right thumb', 'l'], ['Right index', 'r'], ['Left thumb', 'l'], ['Left index', 'r']].map(([n, half]) => key22(n, 'called:' + n, { half })).concat(key22('Another name', 'do:none')) : []),
] })
const CAP22 = { Location: 'place', Microphone: 'mic', Camera: 'camera', Internet: 'globe' }, MAY22 = { Location: 'Know where you are', Microphone: 'Hear you', Camera: 'See through the camera', Internet: 'Go online' }
const HOW22 = [['Only tell my Mac', 'Nothing is stopped'], ['Stop it', 'If I added it, until I let it run again'], ['Stop any app', 'Also those that came with the phone']]
/** A row that opens in place: under it what `more` has, `high` more */
const opens22 = (k, name, line, { sign, on, a, more, high, value, pill }) => ({ k, t: 'box', h: 80 + (on ? high : 0), cls: 'us22', html: `<div class="rw22 tw22" data-a="${a}" role="button" tabindex="0" aria-expanded="${!!on}"><span class="mk22">${mark22(sign)}</span><span class="wd22"><b>${esc22(name)}</b><em>${esc22(line)}</em></span>${pill || `${value ? `<span class="vl22">${value}</span>` : ''}<i class="ar22 ${on ? 'tu22' : ''}">${sg12('arrow22', 20)}</i>`}</div><div class="mo22" style="top:80px">${more}</div>` })
const may22 = (cap, n, word, v) => `<button class="ap22" data-a="may:${cap}:${n}" role="switch" aria-checked="${!!v}"><span>${word}</span><i class="sw22" data-sw="may:${cap}:${n}"><i></i></i></button>`
const keys22 = (...l) => `<span class="ks22 in">${l.join('')}</span>`
const size22 = (mb) => (mb < 1 ? `${mb * 1000} KB` : `${mb} MB`), mine22 = (n) => n === 'Rounds' || n === 'Tide Table', onhome22 = (n, on) => `<button class="ap22" data-a="onhome:${n}" role="switch" aria-checked="${!!on}"><span>On Home</span><i class="sw22" data-sw="onhome:${n}"><i></i></i></button>`
const app22 = (s, [n, m, mb]) => { const caps = Object.entries(s.uses).filter(([, l]) => n in l), can = caps.filter(([, l]) => l[n]).map(([c]) => c.toLowerCase()).join(', '); return opens22('a:' + n, n, can.replace(/^./, (c) => c.toUpperCase()) || (caps.length ? 'May use nothing' : 'Needs nothing'), { sign: m, on: s.open === n, a: `tgl:open:${n}`, value: size22(mb), pill: s.away[n] ? pill22('Put on Home', 'onhome:' + n) : '', high: caps.length * 52 + 52 + 48, more: onhome22(n, !s.away[n]) + caps.map(([c, l]) => may22(c, n, MAY22[c], l[n])).join('') + keys22(pill22('Open', 'do:none'), mine22(n) ? pill22('Delete', 'ask:delete') : '') }) }
/** Everything somebody asked for, as half rows; and who it is under the one that is open */
const uses22 = (s) => [label22('What they may use'), { k: 'uses', t: 'box', h: 164, cls: 'ti22', html: Object.entries(s.uses).map(([cap, l]) => { const n = Object.values(l).filter(Boolean).length; return `<button data-a="tgl:uopen:${cap}" data-cap="${cap}" class="${s.uopen === cap ? 'on22' : ''}" aria-expanded="${s.uopen === cap}"><span class="mk22">${mark22(CAP22[cap])}</span><b>${cap}</b><em>${n ? many22(n, 'app') : 'None'}</em></button>` }).join('') },
  ...(s.uopen ? [under22('u:' + s.uopen, { sign: CAP22[s.uopen], name: s.uopen, line: s.uopen === 'Internet' ? 'May go online' : 'May use it', h: Object.keys(s.uses[s.uopen]).length * 52 + 8, more: Object.entries(s.uses[s.uopen]).map(([n, v]) => may22(s.uopen, n, n, v)).join('') })] : [])]
PAGES22.apps = ({ s }) => { const there = (l) => l.filter((x) => !s.gone[x[0]] && !s.away[x[0]]).map((x) => app22(s, x)), away = away22(s); return { name: 'Apps', list: [
  ...(s.stopped ? [label22('Stopped'), row22('st', s.stopped, { sign: 'myviolet', line: 'It broke a rule', end: pill22('Let it run', 'do:release') })] : []),
  ...(away.length ? [label22('Not on Home'), ...away.map((x) => app22(s, x))] : []), ...uses22(s),
  label22('Yours'), ...there(APPS22s.slice(0, 2)), label22('Came with the phone'), ...there(APPS22s.slice(2)),
  label22('Violet Shield'), row22('shield', 'My Mac watches what apps do', { sw: 'shield', on: s.shield }), ...(s.shield ? [label22('When an app breaks a rule'), ...HOW22.map(([n, l], i) => row22('how' + i, n, { line: l, a: 'set:how:' + i, end: check22(s.how === i) }))] : []),
] } }

/* ---- the other connections */
const dev22 = (s, [n, m]) => opens22('d:' + n, n, m === 'keyboard' || m === 'mouse' ? 'Connects by itself' : 'Paired', { sign: m, on: s.dopen === n, a: `tgl:dopen:${n}`, high: 48, more: keys22(pill22('Forget', 'undev:' + n)) })
PAGES22.bt = ({ s }) => ({ name: 'Bluetooth', list: [
  label22('Yours'), ...(s.dev.length ? s.dev.map((d) => dev22(s, d)) : [row22('nodev', 'Nothing yet', { line: 'Choose what is near, below' })]),
  label22('Near', busy22(1)), ...s.near.map(([n, m]) => row22('n:' + n, n, { sign: m, h: 80, end: s.pairing === n ? busy22(1) : pill22('Pair', 'pair:' + n) })),
] })
PAGES22.nobt = () => ({ name: 'Bluetooth', list: [{ k: 'none', t: 'scene', h: 72 + 16 + 44, cls: 'no22', html: `${ring22(72)}<b>Not built yet</b><em>Violet can build it for this phone.</em>` }, key22('Build with Violet', 'do:none', { black: 1, ring: 1 })] })
/** Figures to type on, three in a line */
const pad22 = (ok) => ({ k: 'pad', t: 'box', h: 268, cls: 'pd22', html: [...'123456789', 'back', '0', 'go'].map((c, i) => `<button data-a="key:${c}" class="${c === 'go' ? `go22 ${ok ? 'ok22' : ''}` : ''}" style="left:${i % 3 * 116}px;top:${Math.floor(i / 3) * 68}px" ${c === 'back' ? 'aria-label="Back"' : ''}>${c === 'back' ? sg12('left', 20) : c === 'go' ? 'Open' : c}</button>`).join('') })
PAGES22.data = ({ s }) => ({ name: 'Mobile data', list: [
  s.sim === 'none' ? head22('data', { sign: 'bars', name: 'No SIM card', line: 'Put one in to go online with it' }) : s.sim === 'pin' ? head22('data', { sign: 'bars', name: 'The SIM card is locked', line: 'Its PIN opens it' })
    : head22('data', { sign: 'bars', name: s.data ? 'Violet Mobile' : 'Mobile data', line: !s.data ? 'Off' : s.sim === 'away' ? 'Abroad: data can cost more' : `${s.net ? 'Ready' : 'In use'}, good signal`, sw: 'data' }),
  ...(s.sim === 'pin' ? [{ k: 'f:pin', t: 'box', h: 64, cls: 'fd22', html: `<span class="ty22">${s.pin ? '\u2022'.repeat(s.pin.length) : '<em style="margin:0">PIN</em>'}</span>` }, note22('pin', 'After three wrong ones the card is blocked.'), pad22(s.pin.length > 3)]
    : [...(s.data && s.sim === 'ready' ? [row22('test', 'Test the connection', { value: s.test === 'run' ? '' : s.test ? '48 Mbps, 22 ms' : '', a: 'do:test', end: s.test === 'run' ? busy22(1) : '' })] : []), row22('cap', 'Stop at 100 MB a day', { line: 'Then it waits until midnight', sw: 'cap', on: s.cap }), note22('call', 'Data only. This phone cannot call, text or reach 911.', 2)]),
] })
PAGES22.relay = ({ s }) => ({ name: 'Your iPhone\u2019s internet', list: [
  row22('on', 'Go online through my iPhone', { sw: 'relay', on: s.relay }),
  { k: 'code', t: 'box', h: 148, cls: 'cd22', html: `<b>3FA9 4C0B 17DE</b><em>${s.relay ? 'Waiting for your iPhone' : 'Open Violet Relay on your iPhone<br>and type this code there.'}</em>${s.relay ? busy22(1) : ''}` }, ...(s.relay ? [note22('how', 'Open Violet Relay on your iPhone and type this code there.', 2)] : [row22('new', 'New code', { a: 'do:none' })]),
] })

/* ---- sound, Home, the phone */
PAGES22.sound = ({ s }) => ({ name: 'Sound', list: [slider22('sound', 'Volume', { steps: 15 }), row22('shake', 'Vibration', { line: 'A small tap when you press', sw: 'shake', on: s.shake })] })
/** Home as it is with what is chosen: its tiles or its list, a field over them, her key at the foot */
const mini22 = (s, list) => { const f = s.field ? 18 : 0, h = Math.floor((124 - f - 8) / 3 * 2) / 2; return `<svg viewBox="0 0 122 124" width="122" height="124">${s.field ? '<rect class="q" width="122" height="14" rx="7"/>' : ''}${list ? [0, 1, 2, 3, 4, 5].slice(0, s.field ? 5 : 6).map((i) => `<rect class="t" y="${f + i * 21.5}" width="122" height="17.5" rx="6"/>`).join('') : [0, 1, 2, 3, 4, 5].map((i) => `<rect class="t" x="${i % 2 * 63}" y="${f + Math.floor(i / 2) * (h + 4)}" width="59" height="${h}" rx="8"/>`).join('')}${[, '<rect class="v" x="41" y="106" width="40" height="14" rx="7"/>', '<circle class="v" cx="109" cy="111" r="9"/>', '<rect class="v" x="4" y="104" width="114" height="16" rx="8"/>'][s.key] || ''}</svg>` }
PAGES22.home = ({ s }) => ({ name: 'Home screen', list: [
  { k: 'mini', t: 'box', h: 204, cls: 'mi22', html: ['Tiles', 'List'].map((n, i) => `<button data-a="set:home:${i}" aria-pressed="${s.home === i}">${mini22(s, i)}<span>${n}</span>${check22(s.home === i)}</button>`).join('') },
  row22('field', 'Search field', { sw: 'field', on: s.field }), label22('Violet\u2019s key'), choice22('key', ['None', 'Middle', 'Right', 'Wide']), label22('More'), row22('away', 'Apps on Home', { value: away22(s).length ? `${away22(s).length} not there` : 'All', a: 'go:apps' }), row22('looks', 'Icons and looks', { value: 'OS Store', a: 'do:none' }),
] })
PAGES22.battery = ({ s }) => ({ name: 'Battery', list: [
  { k: 'lvl', t: 'box', h: 148, cls: 'bt22', html: ['a', 'b'].map((c) => `<div class="${c}"><b>${s.charge}<i>%</i></b></div>`).join('') },
  { k: 'say', t: 'figure', h: 44, cls: 'sy22', html: `<b>${s.plug ? 'Full at 15:40' : 'About 12 hours left'}</b><em>${s.plug ? 'It charges' : 'Until about 2:00'}</em>` },
  row22('used', 'What used it', { value: 'My Violet', a: 'do:none' }),
] })
const PARTS22 = [['Files', 24.8, '24.8 GB', 'Photos, notes, recordings and what else your apps keep.'], ['System', 1.2, '1.2 GB', 'Violet twice: the one that runs, and the one it can go back to.'], ['Apps', .04, '41 MB', '']]
PAGES22.storage = ({ s }) => { const by = APPS22s.filter((x) => !s.gone[x[0]]).slice().sort((a, b) => b[2] - a[2]); return { name: 'Storage', list: [
  { k: 'used', t: 'figure', h: 114, cls: 'fg22', html: `<b>${s.low ? '62.8' : '26'}<i> GB</i></b><strong>used of 64 GB</strong><em>${s.low ? '1.2' : '38'} GB free</em>` },
  { k: 'bar', t: 'box', h: 64, cls: 'br22', html: PARTS22.map(([n, , mb]) => `<button data-part="${n}" data-a="set:part:${n}" aria-pressed="${s.part === n}"><span>${n}</span><b>${mb}</b></button>`).join('') },
  ...(s.part === 'Apps' ? by.map((x) => opens22('b:' + x[0], x[0], mine22(x[0]) ? 'You added it' : 'Came with the phone', { sign: x[1], value: size22(x[2]), on: s.dopen === x[0], a: `tgl:dopen:${x[0]}`, high: 48, more: keys22(pill22('Open', 'do:none'), mine22(x[0]) ? pill22('Delete', 'ask:delete') : '') })) : [note22('pt', PARTS22.find((x) => x[0] === s.part)[3], 2), ...(s.part === 'Files' ? [row22('whose', 'Whose they are', { value: 'My Violet', a: 'do:none' })] : [])]),
] } }
PAGES22.system = ({ s }) => ({ name: 'System', list: [
  { k: 'ver', t: 'figure', h: 88, cls: 'fg22 ve22', html: `<b>Violet ${s.update ? 22 : 23}</b><em>Moto G Play</em>` },
  ...(s.update ? [key22('Install Violet 23', 'go:update', { black: 1 }), gap22('t')] : [row22('update', 'Software update', { value: 'Up to date', a: 'do:none' })]), row22('time', 'Date and time', { value: s.city + ', ' + (s.all ? '18:02' : '6:02 pm'), a: 'go:time' }),
  gap22('k'), key22('Restart', 'ask:restart', { half: 'l' }), key22('Power off', 'ask:off', { half: 'r' }),
] })
/** Violet's dots put the phone together: pictures of the phone's own code (settings/made.webp), as far as it is */
PAGES22.update = ({ s }) => ({ name: 'Software update', list: [
  { k: 'made', t: 'scene', h: 168 + 32 + 64, cls: 'no22 up22', html: `<span><canvas width="360" height="360"></canvas></span><b>Installing Violet 23</b><em class="pc">${Math.round(s.share)}%</em><em style="margin:0">You can use the phone meanwhile.</em>` },
] })
const CITY22 = [['Berlin', 'Germany', 9], ['Berkeley', 'California', 0], ['Bergen', 'Norway', 9], ['Bern', 'Switzerland', 9], ['Beijing', 'China', 16], ['Beirut', 'Lebanon', 10], ['San Francisco', 'California', 0], ['London', 'United Kingdom', 8], ['New York', 'New York', 3], ['Tokyo', 'Japan', 17]]
const hour22 = (s, by) => { const h = (18 + by) % 24; return (s.all ? h : (h + 11) % 12 + 1) + ':02' }
PAGES22.time = ({ s }) => { const by = CITY22.find((c) => c[0] === s.city)?.[2] || 0; return { name: 'Date and time', list: [
  { k: 'now', t: 'figure', h: 88, cls: 'fg22', html: `<b>${hour22(s, by)}</b><em>${by > 5 ? 'Monday 28' : 'Sunday 27'} December</em>` },
  row22('all', '24-hour time', { sw: 'all', on: s.all }), label22('City'), row22('city', s.city, { value: CITY22.find((c) => c[0] === s.city)?.[1], a: 'go:city' }),
] } }
/** A city is typed: what begins so stands over the field, the best nearest to the thumb */
PAGES22.city = ({ s }) => ({ name: '', keys: 'done', low: 496, field: s.q || '', hint: 'Type a city', list: !s.q ? [] : CITY22.filter((c) => c[0].toLowerCase().startsWith(s.q.toLowerCase())).slice(0, 4).reverse().map(([n, l, h]) => row22('c:' + n, n, { line: l, value: hour22(s, h), a: 'city:' + n })) })
PAGES22.dev = ({ s }) => ({ name: 'For developers', list: [...[['System', [['Version', '22'], ['Kernel', 'seL4'], ['Phone', 'Moto G Play'], ['Relay', 'relay.violet']]], ['Wi-Fi', [['Signal', '-52 dBm'], ['Channel', '149, 5745 MHz'], ['Access point', 'F0:9F:C2:01:02:03'], ['Key exchange', 'PSK'], ['Link', 'Wi-Fi 5, 1 stream, 80 MHz']]], ['Mobile data', [['Signal', '-84 dBm'], ['SIM card', 'Ready, \u20261234'], ['Address', '192.0.0.4']]], ['Fingerprint', [['Sensor', '0x1520'], ['Stored', '2 of 5, 1 KB'], ['Secure storage', 'Ready']]], ['Battery', [['Current', '-182 mA'], ['Temperature', '29 \u00b0C']]]].flatMap(([g, l]) => [label22(g), { k: 'x:' + g, t: 'box', h: l.length * 36 + 16, cls: 'dv22', html: fact22(l) }]),
  label22('Access point'), ...['Automatic', 'fast.t-mobile.com', 'wholesale'].map((n, i) => row22('apn' + i, n, { a: 'set:apn:' + i, end: check22(s.apn === i) })), label22('IP version'), choice22('ip', ['IPv6', 'Both', 'IPv4']), label22('Look'), slider22('seam', 'Spacing in apps', { steps: 4 })] })
/** What is found stands over the field, the best nearest to the thumb */
const FIND22 = [['dark light appearance black theme', () => row22('q-dark', 'Dark', { line: 'Display', a: 'turnto', end: '<i class="sw22" data-sw="dark"><i></i></i>' })], ['notes write app home missing', (s) => row22('q-notes', 'Notes', { sign: 'notes', line: s.away.Notes ? 'Not on Home' : 'On Home', ...(s.away.Notes ? { end: pill22('Put on Home', 'onhome:Notes') } : {}), a: 'do:none' })], ['brightness light screen', () => slider22('bright', 'Brightness')], ['volume sound loud', () => slider22('sound', 'Volume', { steps: 15 })], ['night light warm evening', () => row22('q-night', 'Night light', { line: 'Display', sw: 'night' })], ['data mobile sim cellular', () => row22('q-data', 'Mobile data', { line: 'Connections', a: 'go:data' })], ['date time clock city', () => row22('q-time', 'Date and time', { line: 'System', a: 'go:time' })], ['wi-fi wifi internet network', () => row22('q-wifi', 'Wi-Fi', { line: 'Connections', a: 'go:wifi' })]]
PAGES22.search = ({ s }) => { const hits = s.q ? FIND22.filter(([w]) => w.split(' ').some((x) => x.startsWith(s.q.toLowerCase()))).slice(0, 4).reverse().map((h) => h[1](s)) : []; return { name: '', keys: 'search', low: 496, field: s.q || '', hint: 'Search settings', list: s.q && !hits.length ? [{ k: 'none', t: 'figure', h: 44, cls: 'no22', html: `<b>Nothing found for \u201c${esc22(s.q)}\u201d</b><em>Violet can add it.</em>` }, key22('Add it with Violet', 'do:none', { black: 1, ring: 1 })] : hits } }

/* ---- the first page in two other ways */
/** 671: five boxes, all of them on one glass; touched, a box opens and has its settings in it */
PAGES22.five = ({ s }) => ({ name: 'Settings', foot: 92, list: GROUPS22.map(([g, l]) => { const on = s.open === g, line = { Connections: `${says22.wifi(s)}, ${s.data ? 'mobile data on' : 'mobile data off'}`, 'Display and sound': `${s.dark ? 'Dark' : 'Light'}, ${Math.round(s.bright * 100)} bright, ${Math.round(s.sound * 100)} loud`, Violet: says22.violet(s), 'Lock and privacy': says22.lock(s), Phone: `${s.charge}%, ${says22.storage(s)}, Violet 22` }[g]
  return { k: 'g:' + g, t: 'box', h: 126 + (on ? l.length * 64 - 54 : 0), cls: 'gr22', html: `<button data-a="tgl:open:${g}" aria-expanded="${on}"><b>${g}</b><em class="${on ? 'of22' : ''}">${line}</em><span class="${on ? 'of22' : ''}">${l.map((x) => mark22(x[2], 28)).join('')}</span><i class="ar22 ${on ? 'tu22' : ''}">${sg12('arrow22', 20)}</i></button><div class="mo22" style="top:64px">${l.map(([id, n, m]) => `<button class="rw22" data-a="go:${id}"><span class="mk22">${mark22(m)}</span><span class="wd22"><b>${n}</b></span><span class="vl22">${esc22(says22[id](s))}</span></button>`).join('')}</div>` } }) })
/** 672: the phone tells how it is; every black word leads to what it says, light and dark turn right there */
PAGES22.told = ({ s }) => { const w = (t, a) => `<span role="button" tabindex="0" data-a="${a}">${t}</span>`; return { name: 'Settings', foot: 92, list: [
  { k: 'told', t: 'figure', h: 560, cls: 'td22', html: `<p>You are on ${w(s.net || 'no network', 'go:wifi')}, and ${w(s.data ? 'mobile data' : 'no mobile data', 'go:data')} is there when it ends.</p><p>The page is ${w(s.dark ? 'dark' : 'light', 'turnto')}, at ${w(Math.round(s.bright * 100), 'go:display')}. The sound is at ${w(Math.round(s.sound * 100), 'go:sound')}.</p><p>${w('Violet', 'go:violet')} thinks on your MacBook Pro.</p><p>It opens with your ${w('thumbs', 'go:lock')}. ${w('Two apps', 'go:apps')} know where you are.</p><p>${w(s.charge + '%', 'go:battery')} lasts until two in the morning, ${w('38 GB', 'go:storage')} are free, and ${w('Violet 23', 'go:system')} is ready.</p>` },
] } }

/* ------------------------------------------------------------------ what a touch does, beside going somewhere and throwing a switch */
const ACT22 = {
  tg: (a, k) => a.ch({ [k]: a.s[k] ? 0 : 1 }), tgl: (a, k, v) => a.ch({ [k]: a.s[k] === v ? '' : v }), set: (a, k, v) => a.ch({ [k]: isNaN(+v) ? v : +v }), go: (a, id) => a.go(id), net: (a, n) => { a.s.typed = ''; a.go('join', n) },
  may: (a, c, n) => { const u = structuredClone(a.s.uses); u[c][n] = u[c][n] ? 0 : 1; a.ch({ uses: u }) }, turn: (a, v, e) => a.turn(+v), finger: (a, i) => a.ch({ fopen: a.s.fopen === +i ? -1 : +i }), called: (a, n) => { a.s.fp = [...a.s.fp, n]; a.s.share = 0; a.back() },
  onhome: (a, n) => a.ch({ away: { ...a.s.away, [n]: a.s.away[n] ? 0 : 1 } }),
  join: (a, n) => { a.ch({ joining: n }); a.later(1.3, () => { if (a.s.joining === n) a.ch({ joining: '', net: n, facts: 0, test: '', nets: a.s.nets.map((q) => (q[0] === n ? [...q.slice(0, 3), 1] : q)) }) }) },
  undev: (a, n) => a.ch({ dev: a.s.dev.filter((d) => d[0] !== n), near: [...a.s.near, a.s.dev.find((d) => d[0] === n)], dopen: '' }), pair: (a, n) => { a.ch({ pairing: n }); a.later(1.4, () => a.ch({ pairing: '', dev: [...a.s.dev, a.s.near.find((d) => d[0] === n)], near: a.s.near.filter((d) => d[0] !== n) })) },
  city: (a, n) => { a.s.q = ''; a.ch({ city: n }); a.back() }, turnto: (a, _, e) => a.turn(a.s.dark ? 0 : 1, e), key: (a, c) => a.key(c),
  ask: (a, k) => a.ask(k), do: (a, k) => DO22[k]?.(a),
}
const DO22 = {
  online: (a) => a.ch({ wifi: 1, net: 'VIOLET LAB' }), release: (a) => a.ch({ stopped: '' }), unfinger: (a) => a.ch({ fp: a.s.fp.filter((_, i) => i !== a.s.fopen), fopen: -1 }),
  test: (a) => { a.ch({ test: 'run' }); a.later(1.6, () => a.ch({ test: '48 Mbps, 22 ms' })) },
}
const ASKS22 = { forget: ['Forget VIOLET LAB?', 'You need the password to join it again.', 'Forget', (a) => a.ch({ net: '', facts: 0, nets: a.s.nets.map((n) => (n[0] === a.s.net ? [...n.slice(0, 3), 0] : n)) })], unpair: ['Unpair this Mac?', 'Violet stops working until you pair one again.', 'Unpair', (a) => a.ch({ mac: 0 })], delete: ['Delete Rounds?', 'What you saved in it goes with it.', 'Delete', (a) => a.ch({ gone: { ...a.s.gone, Rounds: 1 }, open: '', dopen: '' })], restart: ['Restart?', 'It takes about a minute.', 'Restart', () => 0], off: ['Power off?', 'The side key turns it on again.', 'Power off', () => 0] }

/** The keyboard: only its keys */
const kbd22 = (go) => { const k = (c) => `<span data-a="key:${c}">${c}</span>`
  return `<div class="kb kb22">${['qwertyuiop', 'asdfghjkl'].map((r) => `<div>${[...r].map(k).join('')}</div>`).join('')}<div><span class="g">${I7('up', 20)}</span>${[...'zxcvbnm'].map(k).join('')}<span class="g" data-a="key:back">${I7('left', 20)}</span></div><div><span class="n">123</span><span class="sp" data-a="key:space"></span><span class="go" data-a="key:go">${go}</span></div></div>` }

/* ------------------------------------------------------------------ Settings on a phone */
const set22 = (at = 'root', o = {}) => (root) => {
  const p = phone22(root, { page: '<div class="st22"></div>', dark: !!o.dark }), host = p.s.querySelector('.st22'), s = Object.assign(STATE22(), { dark: o.dark ? 1 : 0 }, structuredClone(o.s || {})), views = [], timers = new Set()
  p.dev.classList.add('se22'); let n = 0, ends = false, hole = null, asked = null
  const near = (v) => Math.round(v * 2) / 2, sp = springs22(() => draw())
  const a = { s, p, root, get w() { return views.at(-1) },
    ch: (d) => { Object.assign(s, d); render(); return a }, later: (t, f) => { const i = setTimeout(() => { timers.delete(i); if (!ends) f() }, still ? 0 : t * 1000 / (window.slow12 || 1)); timers.add(i) },
    go: (id, net = '') => { if (!PAGES22[id]) return; const w = view(id, net); views.push(w); fill(w); sp.set('x' + w.id, 360); sp.to('x' + w.id, 0, ST22.PAGE) }, back: (v) => { const w = views.at(-1); if (views.length < 2 || w.gone) return; w.gone = true; w.el.inert = true; sp.to('x' + w.id, 360, ST22.PAGE, v); views.at(-2) && fill(views.at(-2)) },
    turn: (v, from) => { if (s.dark === v) return; const b = from || a.mid('day', v ? '.dk' : ':not(.dk)') || [180, 200]; const was = p.s.cloneNode(true), cs = [...p.s.querySelectorAll('canvas')]; [...was.querySelectorAll('canvas')].forEach((c, i) => { c.width = cs[i].width; c.height = cs[i].height; if (c.width && c.height) c.getContext('2d').drawImage(cs[i], 0, 0) }); hole?.el.remove(); was.inert = true; was.classList.add('was22'); p.s.after(was); hole = { el: was, at: b }; sp.set('hole', 0); s.dark = v; wear(); render(); sp.to('hole', 1, ST22.TURN) },
    key: (c) => { const w = a.w, f = w.page === 'join' ? 'typed' : w.page === 'data' ? 'pin' : 'q', was = s[f]; if (c === 'back') return a.ch({ [f]: was.slice(0, -1) }); if (c === 'go') return w.page === 'join' ? (s.typed.length > 7 && (a.back(), ACT22.join(a, w.net))) : w.page === 'data' ? s.pin.length > 3 && a.ch({ sim: 'ready', pin: '' }) : w.page === 'city' ? (a.ch({ q: '' }), a.back()) : 0; if (was.length < 24) a.ch({ [f]: was + (c === 'space' ? ' ' : c) }) },
    ask: (k) => { const [name, line, yes, then] = ASKS22[k], e = document.createElement('div'); e.className = 'as22'; e.innerHTML = `<i></i><div><h2>${name}</h2><p>${line}</p><span><button data-no>Cancel</button><button data-yes>${yes}</button></span></div>`; asked?.e.remove(); host.append(e); asked = { e }; sp.set('ask', 0); sp.to('ask', 1, [.38, .92]); const off = (did) => { sp.to('ask', 0, [.26, 1]); a.later(.22, () => { e.remove(); if (asked?.e === e) asked = null }); if (did) then(a) }; finger19(p, e.querySelector('[data-no]'), { up: () => off() }); finger19(p, e.querySelector('[data-yes]'), { up: () => off(true) }) },
    /** Where the middle of a piece, or of something in it, stands on the glass now */
    mid: (k, q) => { const w = views.findLast((v) => !v.gone), e = w?.kids.get(k)?.el; let t = null; if (e) t = q ? e.querySelector(q) : e; else if (k[0] === '[') t = host.querySelector(k); if (!t) return null; const b = p.s.getBoundingClientRect(), r = t.getBoundingClientRect(), z = b.width / 360; return [(r.left + r.width / 2 - b.left) / z, (r.top + r.height / 2 - b.top) / z] },
    scroll: (to, t = .9) => new Promise((r) => { const w = a.w, from = w.off, t0 = performance.now(), f = (now) => { const u = clamp((now - t0) / 1000 / t * (window.slow12 || 1), 0, 1); w.off = mix(from, clamp(to, 0, most(w)), u * u * (3 - 2 * u)); draw(); u < 1 && !ends ? requestAnimationFrame(f) : r() }; if (still) { w.off = to; draw(); return r() } requestAnimationFrame(f) }) }
  const wear = () => { p.dev.classList.remove('dk', 'zdk', 'zlight'); for (const [c, on] of [['dk', s.dark], ['zdk', s.dark], ['zlight', !s.dark]]) p.s.classList.toggle(c, !!on) } // (only the glass: a picture of how it was lies beside it)
  const most = (w) => Math.max(0, w.high - 800)

  /* a page: what scrolls, the soft edges over it, its keys over them */
  const view = (id, net) => { const el = document.createElement('div'), root_ = ['root', 'five', 'told'].includes(id), find = id === 'search' || id === 'city'; el.className = 'pg22'; el.innerHTML = `<div class="in22"><h1></h1></div>${['h', 'f'].map((c) => `<div class="eg22 ${c}">${'<i><i></i></i>'.repeat(3)}<i></i></div>`).join('')}${root_ ? `<button class="rd22 fs" data-a="go:search" aria-label="Search">${sg12('search22', 20)}</button><button class="add22" data-a="do:add">${ring22(26, 'hand')}<span>Add a setting</span></button>` : find ? `<div class="sf22">${sg12('search22', 20)}<span class="ty22"></span><button data-a="back" aria-label="Close">${sg12('x', 20)}</button></div>${id === 'city' ? `<button class="rd22 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>` : ''}` : `<button class="rd22 bk" data-a="back" aria-label="Back">${sg12('left', 20)}</button>`}`; el.style.setProperty('--bar', root_ ? '692px' : '760px')
    host.append(el); const w = { id: ++n, page: id, net, el, in: el.firstChild, kids: new Map(), order: [], twins: new Map(), off: 0, v: 0, high: 800, fresh: true }; touch(w); return w }
  const fill = (w) => { a.w_ = w; const spec = PAGES22[w.page]({ s, w }), was = w.order, seen = new Set(); w.in.firstChild.textContent = spec.name; w.foot = spec.foot ?? 48; w.low = spec.low; w.bar = w.page === 'root' || w.page === 'five' || w.page === 'told' ? 692 : 760; if ((w.kb?.dataset.k || '') !== (spec.keys || '')) { w.kb?.remove(); w.kb = null; if (spec.keys) { w.el.insertAdjacentHTML('beforeend', kbd22(spec.keys)); w.kb = w.el.lastElementChild; w.kb.dataset.k = spec.keys; sp.set('kb' + w.id, w.fresh ? 1 : 0); sp.to('kb' + w.id, 1, [.38, 1]) } } w.kb?.querySelector('.go').classList.toggle('pa22', (w.page === 'join' && s.typed.length < 8) ); if (spec.field !== undefined) w.el.querySelector('.sf22 .ty22').innerHTML = `${esc22(spec.field)}<u></u>${spec.field ? '' : `<em>${spec.hint}</em>`}`; let before = null
    const list = spec.list.filter(Boolean); list.forEach((q) => { const id = w.id + q.k; seen.add(q.k); let e = w.kids.get(q.k); const f = ST22.UNDER[before?.t]?.[q.t] ?? 0; q.gap = before?.half && q.half ? 0 : f
      if (!e) { const el = document.createElement('div'); el.className = 'pc22'; w.in.append(el); e = { el, html: '' }; w.kids.set(q.k, e); if (w.fresh) { sp.set('t' + id, 1); sp.set('h' + id, q.h) } else { sp.at('t' + id, 0, .002); sp.set('h' + id, q.h) } }
      Object.assign(e, { q, id, leaves: false }); if (e.html !== q.html) { e.html = q.html; e.el.innerHTML = q.html; marks7(e.el); rings(e.el) } e.el.className = `pc22 p-${q.t} ${q.cls || ''}`; sp.at('t' + id, 1, .002); sp.at('h' + id, q.h); if (w.fresh) return (before = q); sp.to('t' + id, 1, ST22.COME); sp.to('h' + id, q.h, ST22.OPEN); before = q })
    const order = list.map((q) => q.k); was.forEach((k, i) => { if (seen.has(k)) return; const e = w.kids.get(k); if (!e.leaves) { e.leaves = true; e.el.inert = true; sp.to('t' + e.id, 0, ST22.COME) } let j = i - 1; while (j >= 0 && !order.includes(was[j])) j--; order.splice(j < 0 ? 0 : order.indexOf(was[j]) + 1, 0, k) }); w.order = order
    for (const e of w.kids.values()) if (!e.leaves) state(w, e, w.fresh); w.fresh = false; draw() }
  const render = () => { for (const w of views) if (!w.gone) fill(w) }
  const val = (k) => { const [m, c, x] = k.split(':'); return m === 'may' ? s.uses[c][x] : m === 'onhome' ? !s.away[c] : k === 'finger' ? s.finger && s.pass : s[k] }
  const state = (w, e, now) => { const go = (id, v, k, eps) => { sp.at(id, v, eps); now ? sp.set(id, v) : sp.at(id).to !== v && sp.to(id, v, k) }
    e.el.querySelectorAll('[data-sw]').forEach((x) => { const k = x.dataset.sw; go('k' + k, val(k) ? 1 : 0, ST22.KNOB, .002); if (x.getAttribute('role') === 'switch') x.setAttribute('aria-checked', !!val(k)) })
    const { slider: r, choice: c } = e.q; if (r && !e.held) go('s' + r.key, s[r.key], [.34, .78], .0006); if (c && !e.held) { const v = s[c.key]; for (const [i, k] of [[0, 'l'], [1, 'r']]) { const id = k + c.key, to = v + i, ahead = (to > sp.v(id, to)) === !!i; go(id, to, ahead ? [.26, .86] : [.40, .88], .002) } }
    if (e.q.k === 'bar') PARTS22.forEach((x) => go('p' + x[0], s.part === x[0] ? 1 : 0, [.36, .92], .002)); if (e.q.k === 'fin') go('fill', s.share, [.5, 1], .05); if (e.q.k === 'made') go('made', s.share, [.5, 1], .05); if (e.q.k === 'lvl') go('lvl', s.charge, [.6, 1], .02); e.el.querySelectorAll('.lv').forEach(() => 0)
    if (e.q.sky) { const [f, t] = s.when === 2 ? s.hours : [16.05, 8.2], pl = (h) => ((h + 12) % 24) / 24; go('n0', pl(f), [.46, .82], .0004); go('n1', pl(t), [.46, .82], .0004); go('nt', s.when ? 1 : 0, ST22.COME, .002); go('no', s.when === 2 ? 1 : 0, ST22.COME, .002) } e.el.querySelectorAll('.dy22 [data-on], [data-on]').forEach((x) => (x.style.opacity = +x.dataset.on === s.dark ? 1 : 0)) }
  const rings = (el) => el.querySelectorAll('.rg22').forEach((e) => { if (e._r) return; const size = parseFloat(e.style.width), m = 24; e._r = ringIn16(e, size + m); e._r.size = size * .93; e._r.mode(e.dataset.mode); e.firstChild.style.margin = `${-m / 2}px` })

  /* ---- how it looks at this moment */
  const lay = (w) => { let y = ST22.TOP, k0 = false; if (w.low) { let all = 0, one = false; for (const k of w.order) { const e = w.kids.get(k), t = clamp(sp.v('t' + e.id), 0, 1); all += (sp.v('h' + e.id) + (one ? e.q.gap : 0)) * t; one = true } y = w.low - all } if (w.kb) w.kb.style.transform = `translateY(${((1 - sp.v('kb' + w.id, 1)) * 260).toFixed(1)}px)`; for (const k of w.order) { const e = w.kids.get(k), t = clamp(sp.v('t' + e.id), 0, 1); if (e.leaves && t < .01) { e.el.remove(); w.kids.delete(k); w.order = w.order.filter((x) => x !== k); sp.drop('t' + e.id); sp.drop('h' + e.id); continue }
      const h = sp.v('h' + e.id); if (e.q.half !== 'r') y += (k0 ? e.q.gap : e.q.t === 'scene' && !w.low ? (e.q.k === 'none' ? 172 : 88) : 0) * t; else y -= h; k0 = true; e.y = y; e.h = h; e.el.style.transform = `translateY(${near(y)}px)`; e.el.style.height = near(h * (e.q.t === 'box' ? t : 1)) + 'px'; e.el.style.opacity = t > .995 ? '' : smooth19(.15, 1, t).toFixed(3); y += h * t; look(e.el, e.q) }
    w.high = w.low ? 800 : y + w.foot; const M = most(w), off = w.off; w.in.style.transform = `translateY(${-near(off)}px)`
    for (const [i, c, gone, from, to] of [[1, 'h', off, 0, 128], [2, 'f', M - off, w.bar, 800]]) { const eg = w.el.children[i], v = smooth19(0, 16, gone); eg.style.opacity = v.toFixed(3); for (const k of w.kids.keys()) { const e = w.kids.get(k), id = c + k, there = v > 0 && e.y - off < to && e.y - off + e.h > from; let tw = w.twins.get(id); if (!there) { if (tw) { tw.el.forEach((x) => x.remove()); w.twins.delete(id) } continue }
        if (tw?.html !== e.html) { tw?.el.forEach((x) => x.remove()); tw = { html: e.html, el: [0, 1, 2].map((n_) => { const x = e.el.cloneNode(true), cs = e.el.querySelectorAll('canvas'); x.querySelectorAll('canvas').forEach((q, j) => { q.width = cs[j].width; q.height = cs[j].height; if (q.width) q.getContext('2d').drawImage(cs[j], 0, 0) }); eg.children[n_].firstChild.append(x); return x }) }; w.twins.set(id, tw) }
        for (const x of tw.el) { x.style.cssText = e.el.style.cssText; x.className = e.el.className; x.style.transform = `translateY(${near(e.y - off - (c === 'f' ? w.bar : 0))}px)`; look(x, e.q) } } } for (const [id, tw] of w.twins) if (!w.kids.has(id.slice(1))) { tw.el.forEach((x) => x.remove()); w.twins.delete(id) } }
  const look = (el, q) => { el.querySelectorAll('[data-sw]').forEach((x) => x.style.setProperty('--v', clamp(sp.v('k' + x.dataset.sw), -.1, 1.1).toFixed(3))); const { slider: r, choice: c, sky } = q
    if (r) { const v = sp.v('s' + r.key), way = 324, x = 20 + v * way, h = sp.v('g' + r.key), gl = sp.v('x0' + r.key), gr = sp.v('x1' + r.key), thin = (Math.abs(gl) + Math.abs(gr)) * .8; el.style.setProperty('--x', `${clamp(x, 6, 344).toFixed(2)}px`); el.style.left = 8 - h - Math.abs(gl) + 'px'; el.style.width = 344 + 2 * h + Math.abs(gl) + Math.abs(gr) + 'px'; el.style.setProperty('--t', `${(h - thin / 2).toFixed(2)}px`); el.style.setProperty('--gx', (h + Math.abs(gl)).toFixed(2) + 'px'); const say = Math.round(clamp(sp.at('s' + r.key).to, 0, 1) * 100); el.querySelectorAll('b').forEach((b) => (b.textContent = say)); el.querySelector('i').style.opacity = smooth19(3, 7, Math.min(x - 11 - (24 + el.querySelector('span').offsetWidth), v > .9 ? 344 - 24 - 24 - (x - 8) : 9)) * (x > 343 ? 0 : 1) }
    if (c) { const w = 344 / c.n, l = clamp(sp.v('l' + c.key), 0, c.n) * w, r1 = clamp(sp.v('r' + c.key), 0, c.n) * w; el.style.setProperty('--l', l.toFixed(2) + 'px'); el.style.setProperty('--r', (344 - r1).toFixed(2) + 'px') }
    if (sky) sky22(el, s, sp)
    if (q.k === 'fin') el.style.setProperty('--f', `${clamp(100 - sp.v('fill', s.share), 0, 100).toFixed(1)}%`)
    if (q.k === 'made') made22(el, sp.v('made', s.share) / 100)
    if (q.k === 'bar') { const all = PARTS22.reduce((n_, x) => n_ + x[1], 0), W = 336 - 0; let left = 0; const ws = PARTS22.map((x) => Math.max(mix({ System: 82 }[x[0]] || 66, { System: 138 }[x[0]] || 124, sp.v('p' + x[0], s.part === x[0] ? 1 : 0)), x[1] / all * W)), over = (ws.reduce((m, x) => m + x, 0) - W), big = ws.indexOf(Math.max(...ws)); ws[big] -= over; el.querySelectorAll('button').forEach((b, i) => { const on = clamp(sp.v('p' + PARTS22[i][0]), 0, 1); b.style.left = left.toFixed(1) + 'px'; b.style.width = ws[i].toFixed(1) + 'px'; b.style.setProperty('--v', on.toFixed(3)); b.style.setProperty('--w', smooth19(104, 122, ws[i]).toFixed(3)); left += ws[i] + 4 }) }
    if (q.cls?.startsWith('gr22')) el.style.setProperty('--o', smooth19(0, 60, parseFloat(el.style.height) - 126).toFixed(3))
    if (q.k === 'lvl') el.style.setProperty('--x', (sp.v('lvl', s.charge) * 3.44).toFixed(1) + 'px') }
  const draw = () => { const top = views.at(-1); for (const w of [...views]) { const x = sp.v('x' + w.id, 0); if (w.gone && x > 358) { w.el.remove(); views.splice(views.indexOf(w), 1); sp.drop('x' + w.id); continue } lay(w) }
    views.forEach((w, i) => { const x = sp.v('x' + w.id, 0), over = views[i + 1], ox = over ? clamp(sp.v('x' + over.id), 0, 360) : 360, u = 1 - ox / 360; w.el.style.transform = `translateX(${near(clamp(x, 0, 361) - 108 * u)}px)`; w.el.style.setProperty('--dim', (.1 * u).toFixed(3)); w.el.classList.toggle('wy22', x > .3); w.el.style.visibility = u > .999 ? 'hidden' : '' })
    if (hole) { const g = sp.v('hole'), [x, y] = hole.at, R = Math.hypot(Math.max(x, 360 - x), Math.max(y, 800 - y)) + 8, r = R * g; if (g > .998) { hole.el.remove(); hole = null } else hole.el.style.clipPath = `path(evenodd, "M0 0H360V800H0Z M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z")` }
    if (asked) { const u = sp.v('ask'); asked.e.firstChild.style.opacity = clamp(u, 0, 1); asked.e.lastChild.style.transform = `translateY(${((1 - u) * 240).toFixed(1)}px)` } }

  /* ---- a finger: it presses, pulls the page, pulls something on it, or takes the page back */
  const touch = (w) => { let raf = 0, last = 0; const P = (q) => { const b = p.s.getBoundingClientRect(), z = b.width / 360; return [(q.clientX - b.left) / z, (q.clientY - b.top) / z] }
    const glide = (now) => { raf = 0; const dt = clamp((now - last) / 1000, .001, .034) * (window.slow12 || 1), M = most(w), over = w.off < 0 ? w.off : w.off > M ? w.off - M : 0; last = now; if (over) { const q = 2 * Math.PI / .42; for (let i = 0; i < 8; i++) { const o_ = w.off < 0 ? w.off : Math.max(0, w.off - M); w.v += (-q * q * o_ - 2 * q * w.v) * dt / 8; w.off += w.v * dt / 8 } if (Math.abs(over) < .3 && Math.abs(w.v) < 8) { w.off = w.off < M / 2 ? 0 : M; w.v = 0 } } else { w.off += w.v * dt; w.v *= .998 ** (dt * 1000); if (Math.abs(w.v) < 6) w.v = 0 } draw(); if ((w.v || w.off < 0 || w.off > M) && !ends) raf = requestAnimationFrame(glide) }
    const roll = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(glide) } }
    w.el.addEventListener('pointerdown', (e) => { if (e.button || w.gone) return; const from = P(e), caught = Math.abs(w.v) > 40, off0 = w.off, b = caught ? null : e.target.closest('[data-a]'), kid = [...w.kids.values()].find((k) => k.el.contains(e.target)), pull = kid?.q.slider || kid?.q.choice; let way = '', lx = [[performance.now(), ...from]], start = 0; w.v = 0; cancelAnimationFrame(raf); raf = 0; try { w.el.setPointerCapture(e.pointerId) } catch {} b?.classList.add('dn22')
      const end = !caught && kid?.q.sky && s.when === 2 ? [0, 1].map((i) => [Math.abs(from[0] - 8 - sp.v('n' + i) * 344), i]).sort((x, y) => x[0] - y[0])[0] : null, night = end && end[0] < 30 && Math.abs(from[1] - (kid.y - w.off + 80 + 27)) < 34 ? end[1] : -1
      if (kid?.q.slider) { start = sp.at('s' + pull.key).to; sp.to('g' + pull.key, 1, [.3, .8]) }
      const mv = (q) => { const c = P(q), dx = c[0] - from[0], dy = c[1] - from[1]; lx.push([performance.now(), ...c]); if (lx.length > 6) lx.shift(); if (!way && Math.hypot(dx, dy) > 6) { way = night >= 0 && Math.abs(dx) > Math.abs(dy) ? 'night' : pull && Math.abs(dx) > Math.abs(dy) ? 'pull' : Math.abs(dy) >= Math.abs(dx) ? 'list' : views.length > 1 && dx > 0 ? 'back' : 'none'; b?.classList.remove('dn22'); if (way !== 'pull' && kid?.q.slider) sp.to('g' + pull.key, 0, [.3, .8]); if (way === 'pull') { kid.held = true; from[0] += Math.sign(dx) * 6; start = kid.q.slider ? sp.v('s' + pull.key) : s[pull.key] } }
        if (way === 'night') { const o_ = sp.at('n' + (1 - night)).to, v = clamp((c[0] - 8) / 344, night ? o_ + .1 : 0, night ? 1 : o_ - .1), h = Math.round(v * 24 + 12) % 24; sp.set('n' + night, v); if (s.hours[night] !== h) { s.hours = s.hours.map((x, i) => (i === night ? h : x)) } sky22(kid.el, s, sp) }
        if (way === 'list') { const M = most(w), o_ = off0 - dy; w.off = o_ < 0 ? -rubber22(-o_, 800) : o_ > M ? M + rubber22(o_ - M, 800) : o_; draw() }
        if (way === 'back') { sp.set('x' + w.id, Math.max(0, dx - 6)); draw() }
        if (way === 'pull' && kid.q.slider) { const all = start + (c[0] - from[0]) / 324, v = clamp(all, 0, 1), k = pull.steps ? Math.round(v * pull.steps) / pull.steps : v; pull.steps ? sp.to('s' + pull.key, k, [.12, 1]) : sp.set('s' + pull.key, v); sp.set('x0' + pull.key, all < 0 ? rubber22(-all * 324, 14, .3) : 0); sp.set('x1' + pull.key, all > 1 ? rubber22((all - 1) * 324, 14, .3) : 0); s[pull.key] = k }
        if (way === 'pull' && kid.q.choice) { const n_ = pull.n, l = clamp(start + (c[0] - from[0]) / (344 / n_), 0, n_ - 1); sp.set('l' + pull.key, l); sp.set('r' + pull.key, l + 1); s[pull.key] = Math.round(l) } }
      const up = (q) => { for (const [t, f] of [['pointermove', mv], ['pointerup', up], ['pointercancel', up]]) w.el.removeEventListener(t, f); setTimeout(() => b?.classList.remove('dn22'), 60); const z = lx[0], c = P(q), t = (performance.now() - z[0]) / 1000, v = t > .004 && performance.now() - lx.at(-1)[0] < 90 ? [(c[0] - z[1]) / t, (c[1] - z[2]) / t] : [0, 0]
        if (kid?.q.slider) { sp.to('g' + pull.key, 0, [.3, .8]); sp.to('x0' + pull.key, 0, [.38, .55]); sp.to('x1' + pull.key, 0, [.38, .55]) }
        if (way === 'list') { w.v = -v[1]; roll() } else if (way === 'back') { const x = sp.v('x' + w.id); x + lands22(v[0], .998) > 180 ? a.back(v[0]) : sp.to('x' + w.id, 0, ST22.PAGE, v[0]) }
        else if (way === 'night') { sp.to('n' + night, ((s.hours[night] + 12) % 24) / 24, [.18, .8]); render() }
        else if (way === 'pull') { kid.held = false; if (kid.q.slider) { const by = clamp(lands22(v[0], .99) / 324, -.12, .12), n_ = clamp(s[pull.key] + by, 0, 1), k = pull.steps ? Math.round(n_ * pull.steps) / pull.steps : n_; s[pull.key] = k; sp.to('s' + pull.key, k, [.34, .72], pull.steps ? undefined : clamp(v[0], -500, 500) / 324) } render() }
        else if (!way && q.type !== 'pointercancel') { if (kid?.q.slider) { const v_ = clamp((c[0] - 8 - 10) / 324, 0, 1), k = pull.steps ? Math.round(v_ * pull.steps) / pull.steps : v_; s[pull.key] = k; sp.to('s' + pull.key, k, [.34, .72]); render() } else if (kid?.q.choice) a.ch({ [pull.key]: Math.min(pull.n - 1, Math.floor((c[0] - 8) / (344 / pull.n))) }); else if (b) does(b.dataset.a, c) } }
      w.el.addEventListener('pointermove', mv); w.el.addEventListener('pointerup', up); w.el.addEventListener('pointercancel', up); e.stopPropagation() })
    w.el.addEventListener('click', (e) => { const b = e.detail === 0 && e.target.closest('[data-a]'); if (b) does(b.dataset.a) })
    w.el.addEventListener('wheel', (e) => { if (e.ctrlKey || e.metaKey) return; const M = most(w), n_ = clamp(w.off + e.deltaY / (p.s.getBoundingClientRect().width / 360), 0, M); if (n_ === w.off) return; e.preventDefault(); e.stopPropagation(); w.v = 0; w.off = n_; draw() }, { passive: false }) }
  const does = (what, from) => { const [f, ...l] = what.split(':'); if (f === 'back') return a.back(); if (f === 'turn') return a.turn(+l[0], from); if (f === 'turnto') return a.turn(s.dark ? 0 : 1, from); ACT22[f]?.(a, ...l) }

  views.push(view('root', '')); if (at !== 'root') { fill(views[0]); const w = view(at, o.net || ''); views.push(w) } render(); if (o.off) { views.at(-1).off = o.off; draw() } wear(); rings(host); marks7(host)
  const does_ = LOOP22[o.loop ?? at], stop = does_ ? loop22(root, async (t) => { t.on = async (k, q, s_) => { const m = a.mid(k, q); if (m) await t.tap(p, ...m, s_) }; await does_(t, a, p) }, o.pace) : null
  root.host._a22 = a; return () => { ends = true; stop?.(); sp.stop(); timers.forEach(clearTimeout) }
}
/* ------------------------------------------------------------------ what a piece shows by itself: t.on(key, part) touches a piece, t.wait, t.drag(p, way, s) */
const over22 = (a, k, q, dx, dy = 0) => { const m = a.mid(k, q); return m ? [m, [m[0] + dx, m[1] + dy]] : [[180, 400], [180, 400]] }
const leave22 = async (t, p) => { await t.drag(p, [[60, 420], [330, 428]], .42) }
const type22 = async (t, a, text, each = .16) => { for (const c of text) { await t.on(`[data-a="key:${c}"]`); await t.wait(each) } }
const LOOP22 = {
  root: async (t, a, p) => { await t.wait(.6); await a.scroll(420, 1.6); await t.wait(1.1); await a.scroll(0, 1.2); await t.wait(.5); await t.on('r:display'); await t.wait(1.6); await leave22(t, p); await t.wait(1) },
  five: async (t, a) => { await t.on('g:Connections', 'button'); await t.wait(1.8); await t.on('g:Display and sound', 'button'); await t.wait(1.8); await t.on('g:Display and sound', 'button'); await t.wait(.8) },
  told: async (t, a, p) => { await t.on('told', '[data-a="turnto"]'); await t.wait(1.8); await t.on('told', '[data-a="turnto"]'); await t.wait(1.4); await t.on('told', '[data-a="go:wifi"]'); await t.wait(1.5); await leave22(t, p); await t.wait(.6) },
  wifi: async (t, a) => { await t.on('h:wifi', '[data-a="tg:facts"]'); await t.wait(1.7); await t.on('h:wifi', '[data-a="tg:facts"]'); await t.wait(.7); await t.on('h:wifi', '[data-a="do:test"]'); await t.wait(3); await t.on('r:net-GUEST WIFI'); await t.wait(3.2); a.ch({ net: 'VIOLET LAB', test: '' }) },
  join: async (t, a) => { await type22(t, a, 'lab'); await t.wait(.4); await t.on('f:pw', '.pl22'); await t.wait(1.4); await t.on('f:pw', '.pl22'); await t.wait(.8); a.ch({ typed: 'violet' }) },
  bt: async (t, a) => { await t.on('n:Living room', '.pl22') ; await t.on('r:n:Living room', '.pl22'); await t.wait(3); await t.on('d:Keyboard'); await t.wait(1.8); await t.on('d:Keyboard', '.rw22'); await t.wait(.8); a.ch({ dev: a.s.dev.slice(0, 2), near: [['Living room', 'loudspeaker'], ['Mouse', 'mouse']] }) },
  data: async (t, a) => { await t.on('r:test'); await t.wait(3.4); await t.on('h:data', '.sw22'); await t.wait(1.6); await t.on('h:data', '.sw22'); await t.wait(1); a.ch({ test: '' }) },
  pin: async (t, a) => { await type22(t, a, '34'); await t.wait(.3); await t.on('[data-a="key:go"]'); await t.wait(2.6); a.ch({ sim: 'pin', pin: '12' }) },
  relay: async (t, a) => { await t.on('r:on'); await t.wait(2.8); await t.on('r:on'); await t.wait(1) },
  display: async (t, a, p) => { await t.on('day', '.dk'); await t.wait(1.7); await t.drag(p, over22(a, 's:bright', null, -96), .7); await t.wait(.7); await t.drag(p, over22(a, 's:bright', null, 60), .3); await t.wait(1); await t.on('day', 'button:not(.dk)'); await t.wait(1.6); await t.on('sky', '.sw22'); await t.wait(1.2); await t.on('sky', '.sw22'); a.ch({ bright: .72 }) },
  night: async (t, a, p) => { await t.drag(p, over22(a, 's:warm', null, 110), .8); await t.wait(1); const m = a.mid('sky'); await t.drag(p, [[8 + 10 / 24 * 344, m[1] + 6], [8 + 7 / 24 * 344, m[1] + 8]], .8); await t.wait(1.2); const c = a.mid('c:when'); await t.tap(p, 180, c[1]); await t.wait(1.8); await t.tap(p, 290, c[1]); await t.wait(1); a.ch({ warm: .45, hours: [22, 7] }) },
  sound: async (t, a, p) => { await t.drag(p, over22(a, 's:sound', null, 120), .7); await t.wait(1); await t.drag(p, over22(a, 's:sound', null, -90), .25); await t.wait(1.2); await t.on('r:shake'); await t.wait(1); await t.on('r:shake'); a.ch({ sound: 6 / 15 }) },
  home: async (t, a, p) => { await t.on('mini', 'button:last-child'); await t.wait(1.2); await t.on('r:field'); await t.wait(1.2); const c = a.mid('c:key'); for (const x of [222, 308, 52]) { await t.tap(p, x, c[1]); await t.wait(1) } await t.on('mini', 'button'); await t.wait(.6); await t.on('r:field'); await t.tap(p, 138, c[1]) },
  violet: async (t, a, p) => { await t.on('r:see'); await t.wait(1.2); await t.on('r:see'); await t.wait(.6); await a.scroll(300, 1.1); await t.wait(.6); await t.on('r:m-GPT-6.1 Terra'); await t.wait(1); await t.on('r:m-Violet'); await t.wait(1.4); await t.on('r:m-GPT-6.2 Sol'); await t.wait(1.2); await a.scroll(0, 1) },
  lock: async (t, a, p) => { await t.tap(p, 364, 300, .5); a.ch({ felt: 0 }); await t.wait(1.5); a.ch({ felt: -1 }); await t.wait(.7); await t.on('fp', '[data-fp="1"]'); await t.wait(1.8); await t.on('fp', '[data-fp="1"]'); await t.wait(1); await t.on('r:pass'); await t.wait(1.5); await t.on('r:pass'); await t.wait(.6) },
  apps: async (t, a) => { await t.on('a:Notes', '.pl22'); await t.wait(1.6); await t.on('uses', '[data-cap="Microphone"]'); await t.wait(1.2); await t.on('u:Microphone', '.ap22'); await t.wait(1.1); await t.on('u:Microphone', '.ap22'); await t.wait(.6); await t.on('uses', '[data-cap="Microphone"]'); await t.wait(.7); await a.scroll(260, .9); await t.on('a:Rounds', '.rw22'); await t.wait(2); await t.on('a:Rounds', '.rw22'); await t.wait(.6); await a.scroll(0, .9); a.ch({ away: { Maps: 1, Notes: 1 } }) },
  shield: async (t, a) => { await t.on('r:st', '.pl22'); await t.wait(1.2); await a.scroll(9999, 1.6); await t.wait(.6); await t.on('r:how2'); await t.wait(1.2); await t.on('r:how1'); await t.wait(1); await a.scroll(0, 1.2); a.ch({ stopped: 'Rounds' }) },
  battery: async (t, a) => { await t.wait(1); a.ch({ plug: 1, charge: 63 }); for (let i = 64; i < 74; i++) { await t.wait(.35); a.ch({ charge: i }) } await t.wait(1.2); a.ch({ plug: 0, charge: 62 }) },
  storage: async (t, a) => { await t.on('bar', '[data-part="Files"]'); await t.wait(1.6); await t.on('bar', '[data-part="System"]'); await t.wait(1.6); await t.on('bar', '[data-part="Apps"]'); await t.wait(1.2); await t.on('b:Rounds', '.rw22'); await t.wait(1); await t.on('b:Rounds', '.ks22 .pl22:last-child'); await t.wait(1.4); await t.on('[data-yes]'); await t.wait(1.8); a.ch({ gone: {} }) },
  system: async (t, a, p) => { a.s.share = 0; await t.on('k:Install Violet 23'); await t.wait(.8); for (let i = 1; i <= 25; i++) { a.ch({ share: i * 4 }); await t.wait(.12) } await t.wait(.7); a.ch({ update: 0 }); await leave22(t, p); await t.wait(1.8); a.ch({ update: 23 }) },
  update: async (t, a) => { for (let i = 0; i <= 50; i++) { a.ch({ share: i * 2 }); await t.wait(.14) } await t.wait(.8); a.ch({ share: 0 }) },
  time: async (t, a) => { await t.on('r:city'); await t.wait(.9); await type22(t, a, 'ber'); await t.wait(1); await t.on('r:c:Berlin'); await t.wait(2); await t.on('r:all'); await t.wait(1.2); await t.on('r:all'); await t.wait(.6); a.ch({ city: 'San Francisco' }) },
  city: async (t, a) => { await type22(t, a, 'l'); await t.wait(1); a.ch({ q: 'be' }); await t.wait(.8); await type22(t, a, 'r'); await t.wait(1.6) },
  add: async (t, a, p) => { a.ch({ share: 0 }); await t.wait(.6); for (let i = 1; i <= 8; i++) { await t.tap(p, 364, 300, .3); a.ch({ share: i * 12.5 }); await t.wait(.35) } await t.wait(1.6) },
  now: async (t, a) => { await t.on('r:now-offline', '.pl22'); await t.wait(1.2); a.ch({ net: '', wifi: 0 }); await t.wait(.4) },
  dev: async (t, a) => { await a.scroll(9999, 2.4); await t.wait(1.2); await a.scroll(0, 1.4) },
  search: async (t, a) => { await type22(t, a, 'rk'); await t.wait(.8); await t.on('r:q-dark'); await t.wait(1.8); await t.on('r:q-dark'); await t.wait(1.2); a.ch({ q: '' }); await t.wait(.8); await type22(t, a, 'note'); await t.wait(.8); await t.on('r:q-notes', '.pl22'); await t.wait(1.4); a.ch({ q: 'da', away: { Maps: 1, Notes: 1 } }) },
}
/** How far the phone is put together, 0 to 1: a picture of the phone's own for every hundredth (settings/made.webp, ten across) */
const MADE22 = new Image(); MADE22.src = HERE22 + 'made.webp'
const made22 = (el, share) => { const c = el.querySelector('canvas'), i = clamp(Math.round(share * 99), 0, 99); if (!c || c._i === i) return; const put = () => { const g = c.getContext('2d'); g.clearRect(0, 0, 360, 360); g.drawImage(MADE22, i % 10 * 360, Math.floor(i / 10) * 360, 360, 360, 0, 0, 360, 360) }; c._i = i; MADE22.complete ? put() : MADE22.addEventListener('load', put, { once: true }) }
/** The day from noon to noon: the way of the sun, the bowl of the night under the horizon, filled with the light where that is on */
const sky22 = (el, s, sp) => { const W = 344, noon = 12.12, line = 54, at = (x) => 8 + 44 * (1 - Math.cos(((x / W * 24 + 12 - noon) / 12) * Math.PI)), sky = at((16.05 - 12) / 24 * W), svg = el.querySelector('svg'), q = (c) => svg.querySelector(c), n0 = sp.v('n0') * W, n1 = sp.v('n1') * W, t = clamp(sp.v('nt'), 0, 1), own = clamp(sp.v('no'), 0, 1), warm = clamp(sp.v('swarm', s.warm), 0, 1)
  let d = ''; for (let i = 0; i <= 86; i++) d += `${i ? 'L' : 'M'}${i * 4} ${at(i * 4).toFixed(2)}`; if (!svg._d) { svg._d = 1; q('.w').setAttribute('d', d) } const pts = []; for (let x = n0; x <= n1 + .01; x += Math.min(4, Math.max(.5, n1 - x || 4))) { pts.push(`${x.toFixed(1)} ${Math.max(sky, at(x)).toFixed(2)}`); if (x === n1) break } q('.f').setAttribute('d', pts.length > 1 ? `M${n0.toFixed(1)} ${sky}L${pts.join('L')}L${n1.toFixed(1)} ${sky}Z` : ''); const L = [[255, 238, 226], [255, 210, 167], [255, 161, 72]], k = warm * 2, i = k < 1 ? 0 : 1, c = L[i].map((v, j) => Math.round(mix(v, L[i + 1][j], k - i))); q('.f').setAttribute('fill', `rgb(${c})`); q('.f').style.opacity = t.toFixed(3); q('.h').setAttribute('d', `M0 ${sky.toFixed(2)}H344`)
  const now = (14.03 - 12) / 24 * W; for (const e of ['.o', '.n']) { q(e).setAttribute('cx', now); q(e).setAttribute('cy', at(now)) } svg.querySelectorAll('.e').forEach((e, j) => { e.setAttribute('transform', `translate(${[n0, n1][j].toFixed(1)} ${sky.toFixed(1)}) scale(${own.toFixed(3)})`) }); const [f, u] = s.when === 2 ? [`${s.hours[0]}:00`, `${s.hours[1]}:00`] : ['16:03', '8:12']; el.querySelectorAll('u').forEach((e, j) => { e.textContent = [f, u][j]; e.style.opacity = t.toFixed(3); e.style.transform = `translateX(${clamp([n0, n1][j], j ? 94 : 40, j ? W - 40 : W - 96).toFixed(1)}px) translateX(-50%)` }) }
