// Version 23: the OS Store with its head that stands, Time Machine at its foot, and Smoke, a change one can put on. The phone has the same numbers: apps/open/osstore (app.rs, time/view.rs, ships.rs, seam.rs), apps/lib/violet/src/shop
// (depth.rs, page.rs). Its pictures (time/*.webp) are the phone's own drawings.
//   840  Time Machine: whole phones close behind each other, one value for them and for the wheel under them
//   841  its key at the foot of the store, whose page scrolls under a head that stands
//   842  the sign of that key, by itself
//   843  Smoke's page: a line that one pushes between the black menu and the smoky one
//   844  Time Machine once more, with nothing but the phones: the one in front is larger, and only its own name and time stand under it (not built)
'use strict'
signs22({
  ranks23: '<path d="M3.900 19.500h16.200M5.400 19.300v-4.600c0-.6.400-1 1-1h2.800M14.900 10.900h2.700c.6 0 1 .4 1 1v7.400M9.200 19.300V8.100c0-.6.400-1 1-1h3.700c.6 0 1 .4 1 1v11.200"/>',
  undo23: '<path d="M4.500 5v5h5M4.900 9.990A8 8 0 1 1 4.300 15.500"/>',
  get23: '<path d="M12 4.500v11M7 11l5 5 5-5M5 20h14"/>',
  check23: '<path d="M5 12.500l4.700 4.700L19 7.500"/>',
})
const shot23 = (n) => `${HERE23}${n}.webp`, img23 = (n) => `<img src="${shot23(n)}" alt="" draggable="false">`
const disc23 = (sign, x, more, name) => `<button class="rk23" style="left:${x}px" ${more} aria-label="${name}">${sg12(sign, 20, false, 1.8)}</button>`

/* ================================================================== THE SIGN: a clock that is turned back. The marker's line, and a thin one that does not quite lie on it (scribbles.js `time`, tools/render_signs.mjs) */
const PAST23 = [[6.6, 'M18.8 67.7L20.0 72.3L23.2 75.9L27.0 77.8L30.2 80.3L34.3 82.6L38.4 85.0L41.7 86.8L45.7 86.9L50.3 88.1L54.3 87.6L60.1 86.2L65.0 85.2L69.7 82.5L72.3 81.2L76.5 78.2L78.5 75.5L80.9 71.6L82.9 68.0L85.7 63.9L86.8 59.4L86.7 53.7L86.6 49.4L86.4 45.2L85.5 40.9L84.3 37.3L81.8 32.8L79.1 29.8L77.5 25.5L73.6 21.9L70.5 20.2L65.9 17.8L62.1 16.0L58.5 14.1L53.9 13.9L48.5 14.3L44.0 14.9L39.3 16.8L35.4 17.8L31.8 19.5L28.3 22.4L24.5 24.6L20.8 28.0M14.7 11.7L15.4 15.0L16.1 19.3L17.2 24.7L16.7 27.9L18.3 33.3L22.0 33.7L25.6 32.9L29.4 33.0L35.0 33.1L39.5 32.3M54.9 35.3L54.2 40.8L55.0 44.9L53.8 50.4L53.7 55.1L54.9 59.2L60.0 60.2L64.2 63.0L68.0 65.0'], [2.2, 'M17.6 66.9L21.6 69.6L25.6 73.5L29.4 76.2L34.1 79.2L38.0 80.7L41.4 84.0L45.8 86.6L49.4 88.9L53.9 88.5L58.5 89.4L62.0 87.7L65.7 86.0L69.9 84.4L73.0 80.8L76.0 78.4L79.8 75.5L83.4 71.3L86.4 68.0L88.2 63.2L90.2 58.7L90.1 53.9L89.6 50.9L88.1 46.1L86.1 42.6L83.4 39.2L80.0 36.0L76.8 32.2L73.8 29.7L72.0 25.6L69.7 21.5L66.6 18.7L62.6 15.5L58.5 14.4L54.0 14.7L50.0 15.7L44.0 16.9L40.3 18.1L36.6 19.6L31.9 20.9L28.2 22.3L24.8 23.9L20.4 25.8M17.6 10.5L17.4 14.7L16.8 18.8L16.7 24.6L15.6 28.6L19.0 30.9L22.5 34.0L27.1 33.7L31.7 34.2L35.2 33.6L40.0 32.5M51.4 35.7L52.4 39.6L53.7 43.6L54.6 47.8L54.7 52.5L57.5 55.5L60.9 58.6L63.9 60.5L67.5 62.8']]
const runs23 = (d) => d.split('M').slice(1).map((r) => r.split('L').map((q) => q.split(' ').map(Number))), path23 = (runs) => runs.filter((r) => r.length).map((r) => 'M' + r.map((q) => q.map((v) => v.toFixed(2)).join(' ')).join('L')).join('')
const hash23 = (x, y, s) => { let h = (Math.imul(x, 374761393) + Math.imul(y, 668265263) + Math.imul(s, 1274126177)) | 0; h = Math.imul(h ^ (h >>> 13), 1103515245); return ((h ^ (h >>> 16)) >>> 0) / 4294967296 }
const noise23 = (x, y, s) => { const X = Math.floor(x), Y = Math.floor(y), u = ez(x - X), v = ez(y - Y); return 2 * mix(mix(hash23(X, Y, s), hash23(X + 1, Y, s), u), mix(hash23(X, Y + 1, s), hash23(X + 1, Y + 1, s), u), v) - 1 }
/** All its pictures at that size: seven as it is drawn, then the whole one, and two in which every point has gone a little from its place, never as far as half a point */
const films23 = (size) => {
  const far = 31.5 / size, part = (share) => PAST23.map(([w, d]) => { const runs = runs23(d); let left = Math.ceil(runs.reduce((a, r) => a + r.length, 0) * share); return [w, path23(runs.map((r) => { const p = r.slice(0, Math.max(0, left)); left -= r.length; return p }))] })
  const moved = (k) => PAST23.map(([w, d]) => [w, path23(runs23(d).map((r) => r.map(([a, b]) => [a + far * noise23(a / 24 + 40, b / 24 + 40, 20 + 2 * k), b + far * noise23(a / 24 + 40, b / 24 + 40, 21 + 2 * k)])))])
  return [...[.12, .28, .44, .6, .76, .9, 1].map(part), PAST23, moved(1), moved(2)]
}
const clock23 = (size) => `<svg class="mk ck23" data-size="${size}" width="${size}" height="${size}" viewBox="0 0 100 100" aria-hidden="true"></svg>`
/** The clocks in `host` draw themselves, ten pictures a second, move a little for two seconds, and rest. → { play, stop } */
const draws23 = (host) => {
  const all = [...host.querySelectorAll('.ck23')].map((e) => ({ e, f: films23(+e.dataset.size) })), put = (i) => all.forEach((c) => { if (c.i !== i) { c.i = i; ink7(c.e, c.f[i]) } }); let t = 0
  const step = (n) => { if (n < 7) put(n); else if (n < 19) put(7 + (n - 7) % 3); else return put(7); t = setTimeout(() => step(n + 1), (n < 7 ? 100 : 1000 / 6) / (window.slow12 || 1)) }
  put(7); return { play: () => { clearTimeout(t); still ? put(7) : step(0) }, stop: () => clearTimeout(t) }
}

/* ================================================================== THE STORE'S PAGE */
const NEW23 = [['smoke', 'Smoke', '@Leanderlorenzo'], ['hill', 'Hill', '@Leanderlorenzo'], ['slim', 'Slim', 'On your phone'], ['thumb', 'At your thumb', 'On your phone']]
const KINDS23 = [['Looks', 'look'], ['Animations', 'motion'], ['Gestures', 'gesture'], ['Fun', 'smile'], ['Other', 'dots']]
/* the head ends at LOW; what scrolls begins 20 under it; the key at the foot begins at KEY */
/* what scrolls under the line of the time alone is out of sight from here on */
const TIME23 = 36
const PG23 = { LOW: 148, FIRST: 168, W: 154, UNDER: 358, NEXT: 434, KEY: 725 }
const front23 = () => {
  const P = PG23, kinds = P.FIRST + 56 + P.NEXT + 398 + 32
  return { high: kinds + 52 + 2 * 136 + 132 + 99, html: `<b class="pt23" style="top:${P.FIRST}px">New${sg12('right', 18, false, 1.8)}</b>
    ${NEW23.map(([p, n, by], i) => `<button class="ce23" data-ph="${p}" style="left:${i % 2 ? 190 : 16}px;top:${P.FIRST + 56 + Math.floor(i / 2) * P.NEXT}px"><span class="ph" style="--w:${P.W}px">${img23(p)}</span><span>${n}</span><span>${by}</span></button>`).join('')}
    <b class="pt23" style="top:${kinds}px">Categories</b>${KINDS23.map(([n, m], i) => `<div class="ct23" style="left:${i && !(i % 2) ? 182 : 8}px;top:${kinds + 52 + 136 * Math.ceil(i / 2)}px;width:${i ? 170 : 344}px"><span>${n}</span>${M7(m, 52)}</div>`).join('')}` }
}
const mark23 = ([set, name], size) => (set ? set12(set, name, size) : M7(name, size).replace('data-mk', 'data-still data-mk'))

/* ================================================================== WHAT THIS PHONE WAS, the newest first. p: its picture, m: the sign of what came with it, has: all that was on, home: Home as it was then, where p shows something else of that day */
const WAS23 = [
  { n: 'Without Thread', t: 'Now', p: 'home', m: ['', 'thumb'], has: ['Slim', 'At your thumb'] },
  { n: 'Thread', t: '13:41', p: 'thread', m: ['thread', 'home'], has: ['Slim', 'At your thumb', 'Thread'] },
  { n: 'At your thumb', t: 'Yesterday 21:07', p: 'thumb', home: 'pebble', m: ['', 'thumb'], has: ['Pebble', 'Slim', 'At your thumb'] },
  { n: 'Slim', t: 'Yesterday 15:33', p: 'slim', home: 'pebble', m: ['', 'pill'], has: ['Pebble', 'Slim'] },
  { n: 'Pebble', t: 'Yesterday 15:12', p: 'pebble', m: ['pebble', 'home'], has: ['Pebble'] },
  { n: 'Crayon', t: '24 Dec', p: 'crayon', m: ['crayon', 'home'], has: ['Crayon'] },
  { n: 'Loop', t: '23 Dec', p: 'loop', m: ['loop', 'home'], has: ['Loop'] },
  { n: 'Violet as it came', t: '21 Dec', p: 'home', m: ['', 'system'], has: [] },
]
/** What the question says of one: its day in a sentence; what goes, and what comes back */
const day23 = (t) => (/^\d/.test(t) && t.includes(':') ? 'today, ' + t : t.replace('Yesterday ', 'yesterday, ').replace('Dec', 'December'))
const means23 = (i) => {
  const [now, then] = [WAS23[0].has, WAS23[i].has], lost = (a, b) => a.filter((n) => !b.includes(n)).reverse(), list = (l) => (l.length < 3 ? l.join(' and ') : l.slice(0, -1).join(', ') + ' and ' + l.at(-1)), gone = lost(now, then), back = lost(then, now)
  return [gone.length ? `${list(gone)} ${gone.length > 1 ? 'go' : 'goes'}` : '', back.length ? `${list(back)} ${back.length > 1 ? 'come' : 'comes'} back` : ''].filter(Boolean).join(', ') + '. Photos, notes and apps stay.'
}

/* ================================================================== TIME MACHINE. W: how wide the screen of the phone in front is, TOP: where it begins; between FIELD the phones are seen; MID: the middle of the wheel. A state is PULL points of a finger on the phones, and STOP on the wheel;
   past the newest and the oldest it gives, never by more than GIVES. RISE: so far the phones come up out of the black; before TURNS of that way one sees the page that goes */
const TM23 = { W: 156, TOP: 160, FIELD: [98, 542], MID: 608, PULL: 388, STOP: 48, GIVES: 36, RISE: 14, TURNS: .42, RUNS: .26, FLICK: 300, LEVEL: 1.6 }
/* the phone d places behind the first: so far over it it begins, so large it is, so much light it has; under 0 it is on its way down */
const over23 = (d) => 21 * d - d * d, size23 = (d) => 1 - (38 * d - 2 * d * d) / 312, light23 = (d) => (d <= 0 ? 1 - smooth19(.74, .94, -d) : .62 ** d * (1 - smooth19(3, 4, d)))
/* the line d places from the middle of the wheel: how far under it, how large, how much of it is there */
const lies23 = (d) => { const far = Math.abs(d); return [Math.sin(d * .42) * TM23.STOP / .42, 1 - .06 * smooth19(0, 1, far), far < 1 ? 1 - .42 * smooth19(0, 1, far) : .58 * (1 - smooth19(1, 1.7, far))] }
/* let go of it runs on as a list does and rests on one; thrown it only gets slower, and it never goes past its place */
const rests23 = (at, v, flick) => { const to = Math.round(at + v * TM23.RUNS); return v > flick ? Math.max(to, Math.floor(at) + 1) : v < -flick ? Math.min(to, Math.ceil(at) - 1) : to }
const ride23 = (far, v) => { const late = Math.min(1, .5 + .12 * far); return [Math.max(.12, v > 0 ? Math.min(clamp(Math.PI * far / v, .44, late), 2 * Math.PI * far / v) : Math.min(.36 + .1 * far, late)), 1] }
/* a word that comes, or goes, in its place */
const there23 = (e, v) => { e.style.opacity = v.toFixed(3); e.style.visibility = v < .004 ? 'hidden' : ''; e.style.filter = v > .99 || v < .004 ? '' : `blur(${(5 * (1 - v)).toFixed(2)}px)`; e.style.scale = v > .99 ? '' : mix(.92, 1, v).toFixed(4) }

/** The OS Store, and Time Machine behind its key. begin: 'front' the store, 'time' Time Machine; only: no wheel, one name under a larger phone; play(t, p, G): what it shows by itself */
const os23 = ({ begin = 'front', only = false, play }) => (root) => {
  const T = only ? { ...TM23, W: 204, FIELD: [98, 632], PULL: 478 } : TM23, N = WAS23.length - 1, F = front23(), p = phone23(root, { page: '<i hidden></i>' }), os = document.createElement('div'); os.className = 'os23' + (only ? ' only23' : ''); p.s.insertBefore(os, p.s.firstChild)
  os.innerHTML = `<div class="of23"><div class="pp23" style="height:${F.high}px">${F.html}</div><div class="eg23"></div>${disc23('ranks23', 12, '', 'Leaderboard')}<span class="nm23">OS Store</span>${disc23('plus', 304, '', 'Add yours')}<div class="fd23">${sg12('search', 20, false, 1.8)}<span>Search</span></div>
      <button class="ky23" data-tm><span class="tk23">${clock23(28)}Time Machine</span></button></div>
    <div class="tm23"><div class="un23t"><div class="st23" aria-hidden="true">${WAS23.map((m) => `<div class="ph23"><span>${img23(m.p)}${m.home ? img23(m.home) : ''}</span><i></i></div>`).join('')}</div><span class="nm23">Time Machine</span>${disc23('left', 12, 'data-back', 'Back')}${disc23('screen', 304, 'data-had', 'On your phone')}
        <div class="wl23" tabindex="0" role="slider" aria-label="Time Machine"><i></i>${WAS23.map((m) => `<div><b>${m.n}</b><em>${m.t}</em></div>`).join('')}</div><button class="ky23 nt23" data-go><span>This is now</span><span>${sg12('undo23', 22, false, 1.8)}Go back to this</span></button><i class="hl23"></i></div>
      <div class="qu23"><div data-sign></div><h3></h3><p></p><button data-no>Not now</button><button data-yes>Go back</button></div></div>
    <div class="ah23"><span class="nm23">On your phone</span>${disc23('left', 12, 'data-out', 'Back')}<div data-rows></div></div>`
  marks7(root)
  const $ = (q) => os.querySelector(q), $$ = (q) => [...os.querySelectorAll(q)], [store, tm, had] = os.children, under = $('.un23t'), stage = $('.st23'), phones = $$('.ph23'), rows = $$('.wl23 > div'), wheel = $('.wl23'), go_ = $('[data-go]'), [off, on] = go_.children, ask = $('.qu23'), page = $('.pp23'), clock = draws23(store), floats = [...store.querySelectorAll('.rk23, .fd23')]
  const parts = [...under.querySelectorAll('.nm23, .rk23'), wheel, go_]
  let S = null, felt = 0, black = null, held = false
  /* y: which state is in front, in points of a finger on the phones (past the ends: points it gives); in hundredths: e Time Machine is there, w the key says "Go back to this", q the question, c the phone in front is the glass, g everything but that phone has gone, h the list of what is on; x: a finger that takes the page back has it so far across */
  S = moves22({ y: 0, e: begin === 'time' ? 100 : 0, w: 0, q: 0, c: 0, g: 0, h: 0, x: 0 }, () => draw())
  const place = () => { const m = clamp(S.y, 0, N * T.PULL); return [m / T.PULL, S.y - m] }
  function draw() {
    if (!S) return
    const [at, past] = place(), [e, w, q, c, g, h] = [S.e, S.w, S.q, S.c, S.g, S.h].map((v) => v / 100), seen = smooth19(T.TURNS, 1, e), rise = T.RISE * (1 - seen), rest = 1 - smooth19(0, 1, g)
    if (Math.abs(at - felt) > .53) { felt = Math.round(at); wheel.setAttribute('aria-valuetext', WAS23[felt].n) }
    /* the page goes into the black, and Time Machine comes out of it; a finger that goes across takes it off the page, as a card */
    store.style.opacity = S.x > 0 ? 1 : (1 - smooth19(0, T.TURNS, e)).toFixed(3); store.style.visibility = e >= T.TURNS && !(S.x > 0) ? 'hidden' : ''; store.style.filter = S.x > 0 ? `brightness(${(1 - .085 * (1 - S.x / 360)).toFixed(3)})` : ''; store.inert = e > .3
    tm.style.opacity = seen.toFixed(3); tm.style.visibility = seen <= 0 ? 'hidden' : ''; tm.style.transform = S.x > 0 ? `translateX(${S.x.toFixed(2)}px)` : ''; tm.classList.toggle('on23', S.x > 0)
    phones.forEach((el, i) => {
      const d = i - at, front = i === felt && g > 0, light = light23(d) * (front ? 1 : rest); if (d <= -1 || light <= .003) { el.style.visibility = 'hidden'; return }
      let k = d < 0 ? 1 : size23(d), y = T.TOP + rise + past + (d < 0 ? -d * T.PULL : -over23(d)), x = 180 - T.W * k / 2; if (front) { x *= 1 - c; y *= 1 - c; k = mix(k, 360 / T.W, c) }
      el.style.visibility = ''; el.style.zIndex = front ? 99 : 60 - i; el.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${k.toFixed(5)})`; el.style.filter = light > .997 ? '' : `brightness(${light.toFixed(3)})`; el.style.willChange = c > 0 ? 'auto' : ''; const home = el.firstChild.children[1]; if (home) home.style.opacity = front ? smooth19(0, .5, c).toFixed(3) : 0
      /* one that goes down goes into the dark at the foot of the field */
      const a = T.FIELD[1] - 26 - 32 * smooth19(0, .14, -d) - y, b = T.FIELD[1] - y; el.lastChild.style.background = d < 0 && !front ? `linear-gradient(transparent ${a.toFixed(1)}px, rgb(0 0 0 / .156) ${mix(a, b, .25).toFixed(1)}px, rgb(0 0 0 / .5) ${mix(a, b, .5).toFixed(1)}px, rgb(0 0 0 / .844) ${mix(a, b, .75).toFixed(1)}px, #000 ${b.toFixed(1)}px)` : 'none'
    })
    stage.style.clipPath = c > 0 ? 'none' : ''; stage.style.zIndex = c > 0 ? 9 : ''
    if (only) rows.forEach((r, i) => there23(r, 1 - smooth19(.1, .5, Math.abs(i - at)))); else rows.forEach((r, i) => { const [y, k, o] = lies23(i - at - past / T.STOP); r.style.visibility = o < .004 ? 'hidden' : ''; r.style.transform = `translateY(${y.toFixed(2)}px) scale(${k.toFixed(4)})`; r.style.opacity = o.toFixed(3) })
    there23(off, 1 - clamp(w / .4, 0, 1)); there23(on, clamp((w - .4) / .6, 0, 1)); const tone = Math.round(mix(35, 255, w)); go_.style.background = `rgb(${tone} ${tone} ${tone})`; go_.disabled = w < .5
    /* (what the box covers is not seen round it, out of focus) */
    for (const x of parts) { const o = rest * (x === wheel || x === go_ ? 1 - smooth19(.1, .7, q) : 1); x.style.opacity = o > .997 ? '' : o.toFixed(3) }
    under.style.filter = q > .002 ? `blur(${(12 * q).toFixed(2)}px) brightness(${(1 - .4 * q).toFixed(3)})` : ''; ask.style.transform = `translateY(${(296 * (1 - q)).toFixed(2)}px)`; ask.style.visibility = q < .002 ? 'hidden' : ''
    had.style.transform = `translateX(${(360 * (1 - h)).toFixed(2)}px)`; had.style.visibility = h < .002 ? 'hidden' : ''
    /* the line at the top: white over the black; the picture that fills the glass has its own */
    const dark = e > T.TURNS && !(S.x > 180); if (dark !== black) { black = dark; p.s.classList.toggle('dk', dark); lines23(p.s) } p.s.querySelectorAll('.b10').forEach((b) => (b.style.opacity = c > 0 ? (1 - smooth19(0, .35, c)).toFixed(3) : ''))
  }
  /* ------------------------------------------------ what it does */
  const says = () => S.to({ w: felt ? 100 : 0 }, [.3, 1]), rides = (to, v = 0) => { const at = S.y / T.PULL; to = clamp(to, 0, N); S.to({ y: to * T.PULL }, ride23(Math.abs(to - at), v * Math.sign(to - at)), { y: v * T.PULL }); S.to({ w: to ? 100 : 0 }, [.3, 1]) }
  const enters = () => { S.set({ y: 0, w: 0, c: 0, g: 0, q: 0, x: 0 }); return S.to({ e: 100 }, [.4, 1]).rests() }, leaves = () => S.to({ e: 0, q: 0 }, [.4, 1]).rests()
  const asks = () => { const m = WAS23[felt]; if (!felt) return; $('[data-sign]').innerHTML = mark23(m.m, 72); marks7(root); ask.querySelector('h3').textContent = `Go back to ${day23(m.t)}?`; ask.querySelector('p').textContent = means23(felt); S.to({ q: 100 }, [.32, 1]) }, not = () => S.to({ q: 0 }, [.26, 1])
  /* after its yes only the phone one goes back to comes out from behind the box, and grows to the glass */
  const back = async () => { not(); S.to({ g: 100 }, [.26, 1]); await rest19(.28); S.to({ c: 100 }, [.62, 1]) }
  /** Home stands there as it was; from it one comes to the store again */
  const home = () => { if (S.at.c !== 100 || S.c < 99) return; store.style.visibility = ''; const a = store.animate([{ opacity: 0 }, { opacity: 1 }], { duration: still ? 0 : 260, easing: 'ease-out' }); store.style.zIndex = 5; a.onfinish = () => { store.style.zIndex = ''; S.set({ e: 0, c: 0, g: 0, y: 0, w: 0 }) } }
  /* ------------------------------------------------ a finger. One to one from where it began to turn; caught on its way it stands */
  const turns = (el, unit, tap) => {
    let raw = 0, from = 0, way = ''
    finger19(p, el, {
      down: () => { if (S.at.c || S.at.g || S.at.q) return false; const [at, past] = place(); raw = at + past / Math.abs(unit); way = ''; held = true; S.set({ y: S.y }) },
      move: (_, [dx, dy]) => {
        if (!way) { way = Math.abs(dx) > T.LEVEL * Math.abs(dy) ? (dx > 0 ? 'back' : 'none') : 'turn'; from = way === 'back' ? dx : dy }
        if (way === 'back') return S.set({ x: Math.max(.01, dx - from) }); if (way === 'none') return
        const at = raw + (dy - from) / unit, m = clamp(at, 0, N), past = (at - m) * Math.abs(unit); S.set({ y: m * T.PULL + rubber22(past, T.GIVES) }); if (S.at.w !== (felt ? 100 : 0)) says()
      },
      up: (xy, { tap: t, v: [vx, vy] }) => {
        held = false; const at = Math.round(S.y / T.PULL)
        if (way === 'back') { if (S.x > 118 || vx > 420) return S.to({ x: 372 }, [.28, 1], { x: vx }).rests().then(() => { if (S.x > 360) S.set({ x: 0, e: 0 }) }); return S.to({ x: 0 }, [.3, 1], { x: vx }) }
        if (t || way === 'none') return rides(at + (t ? tap(xy) : 0)); const v = place()[1] ? 0 : clamp(vy / unit, -40, 40); rides(rests23(S.y / T.PULL, v, T.FLICK / Math.abs(unit)), v)
      },
    })
  }
  turns(stage, T.PULL, ([, y]) => (y < T.TOP - 6 ? 1 : 0)); if (!only) turns(wheel, -T.STOP, ([, y]) => Math.round((y - T.MID) / 46.6))
  wheel.addEventListener('keydown', (e) => { const d = { ArrowDown: 1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); rides(felt + d) } })
  const key = (q, f) => finger19(p, $(q), { up: (_, { tap }) => { if (tap) f() } })
  key('[data-tm]', enters); key('[data-back]', leaves); key('[data-go]', asks); key('[data-no]', not); key('[data-yes]', back)
  tm.addEventListener('click', home); key('[data-out]', () => S.to({ h: 0 }, [.36, 1]))
  key('[data-had]', () => {
    const list = $('[data-rows]'); list.innerHTML = [...WAS23[0].has].reverse().map((n) => { const m = WAS23.find((x) => x.n === n); return `<div class="rw23"><i>${mark23(m.m, 34)}</i><span>${n}</span><span>${m.t.includes('Yesterday') ? 'Yesterday' : 'Today'}</span><button>Remove</button></div>` }).join(''); marks7(root); S.to({ h: 100 }, [.4, 1])
    list.querySelectorAll('button').forEach((b) => finger19(p, b, { up: (_, { tap }) => { if (!tap) return; const r = b.parentNode, a = r.animate([{ height: '80px', marginBottom: '4px', opacity: 1 }, { opacity: 0, offset: .5 }, { height: '0px', marginBottom: '0px', opacity: 0 }], { duration: still ? 0 : 340, easing: 'cubic-bezier(.3,.1,.2,1)', fill: 'forwards' }); a.onfinish = () => r.remove() } }))
  })
  /* ------------------------------------------------ the store's page, under a head that stands */
  let eHead = () => 0, eFoot = () => 0; const most = F.high - 800, shade = (o) => { const g = Math.round(240 * (1 - .071 * clamp((o - 2) / 8, 0, 1))); floats.forEach((f) => (f.style.background = `rgb(${g} ${g} ${g})`)) }
  const list = scroll22(p, page, { max: most, move: (o) => { eHead(o); eFoot(most - o); shade(o) } })
  setTimeout(() => { const g = $('.eg23'); eHead = edge23('half', g, 'head', PG23.LOW, '255 255 255', page); eFoot = edge23('half', g, 'foot', PG23.KEY, '255 255 255', page); list.set(list.off) }, 60)
  draw(); if (begin === 'front') clock.play()
  const G = { S, list, clock, enters, leaves, rides, reset: () => { S.set({ y: 0, e: begin === 'time' ? 100 : 0, w: 0, q: 0, c: 0, g: 0, h: 0, x: 0 }) } }
  const end = loop22(root, (t) => play(t, p, G), { first: 1.2, again: 1.4 }); return () => { end(); clock.stop(); S.stop() }
}
/* three states back: one with a finger on the phones, two on the wheel; out through the black, and in again */
const plays840 = async (t, p, G) => { G.reset(); await t.drag(p, [[180, 262], [184, 506]], 1.5); await t.wait(1.5); await t.drag(p, [[150, 646], [153, 548]], .55); await t.wait(1.8); await t.tap(p, 34, 66); await t.wait(1.5); await t.tap(p, 180, 756); await t.wait(1.2) }
/* the same with the phones alone: one slowly, one thrown, and back up by one */
const plays844 = async (t, p, G) => { G.reset(); await t.drag(p, [[180, 262], [184, 566]], 1.6); await t.wait(1.5); await t.drag(p, [[180, 300], [183, 470]], .2); await t.wait(1.7); await t.drag(p, [[180, 540], [178, 360]], .2); await t.wait(1.8) }
const plays841 = async (t, p, G) => { G.reset(); G.clock.play(); await t.wait(1.6); await G.list.to(430, 1.9); await t.wait(1); await G.list.to(0, 1.6); await t.wait(.8); await t.tap(p, 180, 756); await t.wait(1.8); await t.drag(p, [[180, 270], [183, 430]], .2); await t.wait(1.6); await t.tap(p, 34, 66); await t.wait(1.2) }

/* ================================================================== 842: THE SIGN BY ITSELF, large and at 48, 28 and 24; and where it stands: in its key, and in My Violet's row */
const clocks23 = (root) => {
  root.innerHTML = `<div class="cl23" tabindex="0" role="img" aria-label="A clock that is turned back">${clock23(176)}<div>${[48, 28, 24].map(clock23).join('')}</div><div class="ky23"><span class="tk23">${clock23(28)}Time Machine</span></div><div class="mr23">${clock23(28)}<span>Time Machine</span><span>Today, 13:41</span></div></div>`
  const box = root.firstChild, all = draws23(box); let t = 0, seen = false; const again = () => { clearTimeout(t); if (!seen) return all.stop(); all.play(); if (!still) t = setTimeout(again, 5600 / (window.slow12 || 1)) }
  const io = new IntersectionObserver(([e]) => { if (e.isIntersecting !== seen) { seen = e.isIntersecting; again() } }); io.observe(root.host); box.addEventListener('click', again); return () => { io.disconnect(); clearTimeout(t); all.stop() }
}

/* ================================================================== 843: SMOKE'S PAGE. The phone as it is and with the change, two pictures of a note with a word chosen, and between them one straight line with a drop in it that one pushes. Its field is the phone's (seam.rs) */
const SEAM23 = { W: 234, H: 520, X: 63, Y: 128, DROP: 22, LINE: 2.6, NECK: 26, ROOT: 30, NEAR: 28, OUT: 4, REST: 30, GONE: 54 }
/** How far a point of the screen is from the outline of the line, its drop and the phone's body, which are one shape: with a soft root at the head and the foot; near a side the line goes ahead of its drop, into the body */
const seam23 = (at) => {
  const { W, H, DROP, LINE, NECK, ROOT } = SEAM23, ahead = (x) => 34 * smooth19(14, -4, x), line = at - ahead(at) + ahead(W - at), bend = .145 * W, n = 2.64
  const wall = (x, y) => { const a = Math.min(x, W - x), b = Math.min(y, H - y), qx = bend - a, qy = bend - b; return qx > 0 && qy > 0 ? bend - (qx ** n + qy ** n) ** (1 / n) : Math.min(a, b) }
  return (x, y) => { const l = Math.abs(x - line) - LINE, own = Math.abs(y - H / 2) > DROP + NECK + 1 ? l : smin19(l, Math.hypot(x - at, y - H / 2) - DROP, NECK); return smin19(own, Math.max(wall(x, y), 0) + 1.2, ROOT) }
}
const smoke23 = ({ play }) => (root) => {
  const M = SEAM23, p = phone23(root, { page: '<i hidden></i>' }), os = document.createElement('div'); os.className = 'os23 lf23'; p.s.insertBefore(os, p.s.firstChild)
  const key = (a, b, more) => `<button class="k23" ${more}><span>${a}</span><span>${b}</span></button>`, row = (a, b) => `<p><span>${a}</span><span>${b}</span></p>`
  os.innerHTML = `<div class="in23">${disc23('left', 12, '', 'Back')}<span class="nm23">Smoke</span><span class="sb23">The text menu, see-through</span>
      <div class="pc23" style="left:${M.X}px;top:${M.Y}px"><span class="ph" style="--w:${M.W}px">${img23('black')}${img23('smoke')}<svg viewBox="0 0 ${M.W} ${M.H}"><path/></svg></span><i class="dr23">${sg12('left', 17, false, 2)}${sg12('right', 17, false, 2)}</i><div class="gr23" role="slider" tabindex="0" aria-label="Black or smoke"></div></div>
      ${key('Try', 'Remove', 'data-try style="left:8px;width:116px"')}${key(sg12('get23', 22, false, 1.8) + 'Install', sg12('check23', 22, false, 1.8) + 'On your phone', 'data-do style="left:132px;width:220px"')}<div class="un23s"><span>No restart needed</span><span>Since today</span></div>
      <p class="tx23">The menu over a word is like dark glass:<br>what lies under it shows through. Touch<br>a word twice to see it.</p>
      <div class="mk23">${face11('Leanderlorenzo', 44)}<span>@Leanderlorenzo</span><span>Maker</span>${sg12('right', 18, false, 1.7)}</div>
      <div class="vi23">${ring16('idle')(22)}Mod with Violet</div><b class="gp23">Information</b><div class="ft23">${row('Category', 'Looks')}${row('Made', 'Today')}</div></div><div class="eg23"></div>
    <div class="fl23">${img23('smoke')}</div>`
  const $ = (q) => os.querySelector(q), page = $('.in23'), grip = $('.gr23'), [try_, do_] = os.querySelectorAll('.k23'), under_ = $('.un23s'), full = $('.fl23'), each = (q, f) => os.querySelectorAll(q).forEach(f); rings16(root) // (each: the page, and what is seen of it out of focus at its head)
  let S = null; S = moves22({ x: M.W / 2, on: 0, f: 0 }, () => draw())
  function draw() {
    if (!S) return; const { x } = S, on = S.on / 100, f = S.f / 100, there = x > -M.GONE + .5
    const line = there ? trace19(seam23(x), [-16, -16, M.W + 16, M.H + 16]) : '', near = smooth19(4 - M.DROP, -M.OUT - 2, x) * smooth19(4 - M.DROP, -M.OUT - 2, M.W - x)
    each('.pc23 .ph path', (e) => e.setAttribute('d', line)); each('.pc23 img + img', (e) => (e.style.clipPath = there ? `inset(0 0 0 ${clamp(x, 0, M.W).toFixed(2)}px)` : 'none'))
    each('.dr23', (e) => { e.style.transform = `translate(${(clamp(x, 2, M.W - 2) - 17).toFixed(2)}px, ${M.H / 2 - 8.5}px)`; e.children[0].style.opacity = (near * smooth19(6, 26, x)).toFixed(3); e.children[1].style.opacity = (near * smooth19(6, 26, M.W - x)).toFixed(3) }); grip.style.transform = `translateX(${(x - M.NEAR).toFixed(2)}px)`; grip.style.visibility = S.at.on ? 'hidden' : ''
    for (const e of [try_, do_, under_]) { there23(e.children[0], 1 - clamp(on / .4, 0, 1)); there23(e.children[1], clamp((on - .4) / .6, 0, 1)) } const g = Math.round(240 * on); do_.style.background = `rgb(${g} ${g} ${g})`; do_.children[1].style.color = '#8f8f8f'
    /* tried, it is there in Notes: the page goes, and that comes */
    $('.eg23').style.visibility = f > 0 ? 'hidden' : ''; const there_ = smooth19(.42, 1, f); page.style.opacity = f > 0 ? (1 - smooth19(0, .42, f)).toFixed(3) : ''; full.style.opacity = there_.toFixed(3); full.style.visibility = there_ <= 0 ? 'hidden' : ''
  }
  let head = () => 0; const list = scroll22(p, page, { max: 462, move: (o) => head(o) }), puts = (on) => { S.to({ on: on ? 100 : 0 }, [.3, 1]); S.to({ x: on ? -M.GONE : M.W / 2 }, on ? [.42, 1] : [.46, 1]) }, shut = () => S.to({ f: 0 }, [.4, 1])
  let by = 0; finger19(p, grip, { down: ([x]) => { by = S.x - x; S.set({ x: S.x }) }, move: ([x]) => S.set({ x: clamp(x + by, -M.OUT, M.W + M.OUT) }), up: (_, { tap, v: [v] }) => { if (tap) return; const to = S.x + v * .16, end = to < M.W * .16 ? -M.OUT : to > M.W * .84 ? M.W + M.OUT : 0; S.to({ x: end || clamp(to, M.REST, M.W - M.REST) }, end ? [.42, 1] : [.4, 1], { x: clamp(v, -3000, 3000) }) } })
  grip.addEventListener('keydown', (e) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); S.to({ x: clamp(S.at.x + d * M.W / 4, -M.OUT, M.W + M.OUT) }, [.4, 1]) } })
  finger19(p, try_, { up: (_, { tap }) => { if (tap) S.at.on ? puts(false) : S.to({ f: 100 }, [.4, 1]) } }); finger19(p, do_, { up: (_, { tap }) => { if (tap && !S.at.on) puts(true) } }); full.addEventListener('click', shut); draw(); setTimeout(() => { head = edge23('half', $('.eg23'), 'head', TIME23, '255 255 255', page); list.set(list.off) }, 60)
  const end = loop22(root, (t) => play(t, p, { S, list, puts, shut }), { first: 1.2, again: 1.4 }); return () => { end(); S.stop() }
}
const plays843 = async (t, p, G) => {
  const X = SEAM23.X, y = 388; G.puts(false); G.S.set({ x: 117, on: 0, f: 0 }); G.list.set(0)
  await t.drag(p, [[X + 117, y], [X + 190, y + 3]], 1.2); await t.wait(1); await t.drag(p, [[X + 190, y], [X + 42, y + 4]], 1.6); await t.wait(1.1); await t.drag(p, [[X + 42, y], [X + 117, y + 2]], .9); await t.wait(.9); await t.tap(p, 240, 711); await t.wait(2.6); await t.tap(p, 66, 711); await t.wait(1.2)
}
