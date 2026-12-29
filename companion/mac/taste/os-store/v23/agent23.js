/* Her field (version 23): how hard she thinks is a slider, and the key at the right turns its lines. All numbers are those of the phone: apps/open/agent/src/pages/hard.rs and lines.rs */
'use strict'

/* ================================================================== THE SIGN AS LINES THAT TURN
   Every sign is the same few lines and a body: left, middle, right (where the middle of each is, how it leans, half of its length), a short one on the foot of the left and of the right one (how far from it, half
   of its length), the square in the middle. What is aimed at less than nothing is gone before the rest is in its place */
const EIGHTH23 = Math.PI / 4, HALF23 = 3 * Math.SQRT2, NONE23 = [-3.2, -.6], KEYS23 = ['a0', 'a1', 'a2', 'a3', 'b0', 'b1', 'b2', 'b3', 'c0', 'c1', 'c2', 'c3', 'f', 's', 'q']
const LINES23 = {
  voice: [8.3, 12, 0, 4, 12, 12, 0, 7, 15.7, 12, 0, 4, Math.hypot(3.7, 4), 1.3, -1.8],
  up: [9, 8.2, EIGHTH23, HALF23, 12, 12.15, 0, 6.85, 15, 8.2, -EIGHTH23, HALF23, ...NONE23, -1.8],
  x: [12, 12, -EIGHTH23, 5.5 * Math.SQRT2, 12, 12, 0, -7, 12, 12, EIGHTH23, 5.5 * Math.SQRT2, ...NONE23, -1.8],
  stop: [12, 12, 0, -2.8, 12, 12, 0, -2.8, 12, 12, 0, -2.8, ...NONE23, 4.4],
}
const bare23 = (v) => v[3] <= -1 && v[7] <= -1 && v[11] <= -1
const leans23 = (v, of) => v.map((x, i) => (i === 2 || i === 6 || i === 10 ? of[i] : x))
/** The sign on a canvas `size` across, its box `box` of that, in `ink`: → { to(name), is } */
const turns23 = (host, { size, box = 22, width = 1.8, ink = '#000', name = 'voice' }) => {
  const c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.max(2, Math.min(3, window.devicePixelRatio || 1)) * (size > 100 ? 1 : 1.5); c.width = c.height = Math.round(size * D); c.style.cssText = `display:block;width:${size}px;height:${size}px;pointer-events:none`; host.append(c)
  const k = box / 24, r = width / 2
  const line = (x, y, lean, half) => { const w = r * clamp(1 + Math.min(half, 0), 0, 1); if (w <= 0) return; const h = Math.max(half, 0), s = Math.sin(lean) * h, t = -Math.cos(lean) * h; g.lineWidth = 2 * w / k; g.beginPath(); g.moveTo(x - s, y - t); g.lineTo(x + s + 1e-4, y + t); g.stroke() }
  const draw = (m) => { const v = KEYS23.map((n) => m[n]); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, size, size); g.translate(size / 2 - 12 * k, size / 2 - 12 * k); g.scale(k, k); g.strokeStyle = g.fillStyle = ink; g.lineCap = 'round'
    for (const [i, side] of [[0, -1], [4, 0], [8, 1]]) { const [x, y, a, h] = v.slice(i, i + 4); line(x, y, a, h); if (side && v[12] > 0) { const l = Math.max(h, 0), n = v[12] / Math.hypot(3.7, 4); line(x - Math.sin(a) * l + side * n * 3.7, y + Math.cos(a) * l - n * 4, 0, v[13]) } }
    const q = v[14] + r / k; if (q > 0) { g.beginPath(); g.roundRect(12 - q, 12 - q, 2 * q, 2 * q, Math.min(q, 2 + r / k)); g.fill() } }
  let is = name, aim = LINES23[name]; const of = (v) => Object.fromEntries(KEYS23.map((n, i) => [n, v[i]])), m = moves22(of(aim), draw).fine(...KEYS23)
  return { el: c, get is() { return is }, to(n) { if (n === is) return; let v = LINES23[n]; const now = KEYS23.map((q) => m[q]); if (bare23(now)) m.set(of(leans23(now, v))); if (bare23(v)) v = leans23(v, aim); is = n; aim = v; m.to(of(v), [.30, .86]) }, set(n) { is = n; aim = LINES23[n]; m.set(of(aim)) } }
}

/* ================================================================== HER RING, THAT SHOWS HOW HARD SHE THINKS
   One light with a short tail when she thinks a little, then two, then three that follow each other: violet::faceplate::ring `hard` */
const RING23 = (() => {
  let s = ringEngine.toString()
  for (const [a, b] of [['handMix = 0, head = 0;', 'handMix = 0, head = 0, hard = .5, hardTo = .5;'], ['get mode() { return mode; },', 'get mode() { return mode; }, hard(h) { hardTo = h; },'], ['t += dt;', 't += dt; hard += (hardTo - hard) * (1 - Math.exp(-dt * 6));'],
    ['heads = [0, 1, 2].map((k) => t * 2.6 + (k * TAU) / 3)', 'two = Math.min(hard, .5), three = Math.max(0, hard - .5), tail = 3.2 - 2.3 * hard, heads = [0, TAU * (two + three / 3), TAU * three * 2 / 3].map((b) => t * 2.6 - b)'], ['Math.exp(-behind * 1.25)', 'Math.exp(-behind * tail)']]) { if (!s.includes(a)) throw Error('ring.js is another one: ' + a); s = s.replace(a, b) }
  return (0, eval)('(' + s + ')')
})()
const her23 = (p, [x, y, s], ink = '#fff') => { const cv = document.createElement('canvas'), g = cv.getContext('2d'), e = RING23(120), B = Math.round(s * 1.5), D = Math.min(3, (window.devicePixelRatio || 1) * 1.5); cv.width = cv.height = B * D; cv.style.cssText = `position:absolute;left:${x - B / 2}px;top:${y - B / 2}px;width:${B}px;height:${B}px;pointer-events:none`; p.s.append(cv)
  loop7(cv, (t, dt) => { e.step(dt); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, B, B); drawn16(e, g, B / 2, B / 2, s, ink) }); e.el = cv; return e }

/* ================================================================== HOW HARD SHE THINKS: THE KEY IS A SLIDER */
const HARD23 = { FROM: 62, WIDE: 180, HIGH: 36, IN: 16, DOT: 4, DOT_IN: 18, ROUND: 6, OPENS: [.30, 1], SETTLES: [.34, .72], HELD: [.30, .80], GIVES: 5, GROWS: 1, HOLDS: .5, RUNS_ON: .08, STAYS: 1200, FILLS: .15, KEY: '#232323', INK: '#ececec', HINT: '#737373' }
const part23 = (k, a, b) => clamp((k - a) / (b - a), 0, 1)
/** o: { y, key: () => [x, w] where its key stands, or null for one that is always open; levels, at, from, wide, onhow(0..1), onopen(k), onset(n) } */
const hard23 = (p, o) => {
  const H = HARD23, X = o.from ?? H.FROM, W = o.wide ?? H.WIDE, L = o.levels, c = document.createElement('canvas'), g = c.getContext('2d'), D = Math.max(2, Math.min(3, window.devicePixelRatio || 1)) * 1.5, PX = 14, w = W + 2 * PX, h = H.HIGH + 16
  c.width = w * D; c.height = h * D; c.style.cssText = `position:absolute;left:${X - PX}px;top:${o.y - 8}px;width:${w}px;height:${h}px;pointer-events:none`; (o.host || p.s).append(c)
  let font = ''; const wide = (t) => { g.font = font; if ('letterSpacing' in g) g.letterSpacing = '-0.084px'; return g.measureText(t).width }
  let least = 58, way = 1, gap = 1; const sized = () => { font = `400 14px ${getComputedStyle(p.s).fontFamily}`; least = 2 * H.IN + Math.round(2 * wide(L[0])) / 2; way = W - least; gap = way / Math.max(1, L.length - 1) }; sized()
  let at = o.at, finger = null, timer = 0, opened = !o.key
  const line = (m) => { const grow = H.GROWS * m.h, l = Math.max(0, -m.e), r = Math.max(0, m.e - way), own = W + 2 * grow, all = own + l + r, high = (H.HIGH + 2 * grow) * own / all, x = -grow - l; return { x0: x, x1: W + grow + r, high, end: m.e < way - .01 ? x + (grow + least + Math.max(0, m.e)) * all / own : null, word: H.IN + grow + l / 2 } }
  const draw = (m) => {
    const k = clamp(m.o, 0, 1), b = line(m); g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, w, h); o.onopen?.(k); o.onhow?.(clamp(m.e / way, 0, 1), opened); if (k <= 0 && o.key) return
    const [kx, kw] = o.key ? o.key() : [X, W], x0 = mix(kx - X, b.x0, k), x1 = mix(kx - X + kw, b.x1, k), high = mix(H.HIGH, b.high, k), y = 8 + H.HIGH / 2, full = b.end === null && k >= 1, end = full ? 1e4 : x0 + ((b.end ?? b.x1) - b.x0) * part23(k, H.FILLS, 1), word = x0 + mix(H.IN, b.word, k)
    g.translate(PX, 0); g.save(); g.beginPath(); g.roundRect(x0, y - high / 2, x1 - x0, high, high / 2); g.clip(); g.fillStyle = H.KEY; g.fillRect(-PX, 0, w, h)
    g.globalAlpha = part23(k, .5, 1); g.fillStyle = H.HINT; for (let n = 1; n < L.length; n++) { g.beginPath(); g.arc(least + gap * n - H.DOT_IN, y, H.DOT / 2, 0, 7); g.fill() } g.globalAlpha = 1
    const words = (ink) => { g.font = font; if ('letterSpacing' in g) g.letterSpacing = '-0.084px'; g.textBaseline = 'alphabetic'; g.fillStyle = ink; L.forEach((t, n) => { const v = smooth19(0, 1, m['w' + n]); if (v < .01) return; g.save(); g.globalAlpha = v; if (v < .99) g.filter = `blur(${(3 * D * (1 - v)).toFixed(1)}px)`; g.fillText(t, word, y + 4.95); g.restore() }) }
    words(H.INK)
    if (end > x0) { const t = y - high / 2, r = Math.min(H.ROUND, high / 2); g.beginPath(); if (full) g.rect(x0 - 9, t, 1e4, high); else { g.moveTo(x0 - 9, t); g.lineTo(end - r, t); g.arcTo(end, t, end, t + r, r); g.lineTo(end, t + high - r); g.arcTo(end, t + high, end - r, t + high, r); g.lineTo(x0 - 9, t + high); g.closePath() } g.clip(); g.fillStyle = '#fff'; g.fillRect(-PX, 0, w, h); words('#000') }
    g.restore()
  }
  const m = moves22({ o: o.key ? 0 : 1, e: gap * at, h: 0, ...Object.fromEntries(L.map((_, n) => ['w' + n, n === at ? 1 : 0])) }, draw).fine('o', 'h', ...L.map((_, n) => 'w' + n))
  const says = (n) => { if (n === at) return false; m.to({ ['w' + at]: 0 }, [.12, 1]); at = n; m.to({ ['w' + n]: 1 }, [.24, 1]); return true }
  const held = (raw) => (raw < 0 ? -rubber22(-raw, H.GIVES) : raw > way ? way + rubber22(raw - way, H.GIVES) : raw - H.HOLDS * gap / 6.28319 * Math.sin(raw / gap * 6.28319))
  const free = (e) => { let a = 0, b = way; for (let i = 0; i < 24; i++) { const q = (a + b) / 2; if (held(q) < e) a = q; else b = q } return (a + b) / 2 }, near = (raw) => clamp(Math.round(raw / gap), 0, L.length - 1)
  const f = { m, el: c, get at() { return at }, get open() { return opened }, lay() { sized(); m.set({ e: gap * at }) },
    opens() { clearTimeout(timer); opened = true; m.to({ o: 1 }, H.OPENS) },
    shuts() { clearTimeout(timer); if (!o.key || !opened) return; opened = false; finger = null; m.to({ o: 0, h: 0 }, H.OPENS); m.draw() },
    leaves() { clearTimeout(timer); timer = setTimeout(() => f.shuts(), H.STAYS / (window.slow12 || 1)) },
    goes(n, v = 0) { says(n); m.to({ e: gap * n }, H.SETTLES, { e: clamp(v, -260, 260) }); o.onset?.(n) },
    down([x]) { const first = !opened; f.opens(); m.set({ e: m.e }); finger = { x0: x, from: free(clamp(m.e, 0, way)), first }; m.to({ h: 1 }, H.HELD) },
    move([x]) { if (!finger) return; const raw = finger.from + x - finger.x0; m.set({ e: held(raw) }); says(near(raw)) },
    up([x], { tap, v }) { if (!finger) return; const q = finger; finger = null; m.to({ h: 0 }, H.HELD); f.leaves(); const raw = q.from + x - q.x0; if (tap) { if (q.first) return m.to({ e: gap * at }, H.SETTLES); return f.goes(near(x - X - least + H.DOT_IN)) } f.goes(near(raw + clamp(v[0] * H.RUNS_ON, -gap / 2, gap / 2)), v[0] * .6) } }
  return f
}

/* ================================================================== HER PAGE WITH THE FIELD */
/** The field: its words, the plus, who answers, how hard, the microphone, the white key. o: { foot, levels, at, model, hint, one: only the first key } */
const field23 = (p, { foot = 788, levels = ['Low', 'Medium', 'High'], at = 1, model = '6.2 Sol', hint = 'Ask Violet', one = false, onhow, onset } = {}) => {
  const e = document.createElement('div'), y = foot - 46; e.className = 'fd23'; e.style.top = foot - 100 + 'px'
  e.innerHTML = `<div class="wr23"><em>${hint}</em><span></span><i></i></div><button class="pl23" aria-label="Add">${sg12('plus', 24, false, 1.75)}</button><button class="k23 who23" style="left:50px"><span>${model}</span><svg width="8" height="5" viewBox="0 0 8 5" fill="none" stroke="#9a9a9a" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M.8.900L4 4.100 7.200.900"/></svg></button><button class="k23 hw23"></button><button class="mi23" aria-label="Dictate">${sg12('mic', 22, false, 1.8)}</button><button class="go23" aria-label="Talk"></button>`
  p.s.append(e); const $ = (q) => e.querySelector(q), who = $('.who23'), how = $('.hw23'), f = { el: e, who, how, go: turns23($('.go23'), { size: 44 }), words: $('.wr23 span'), hint: $('.wr23 em'), caret: $('.wr23 i') }
  if (one) { how.remove(); return f }
  const says = (n) => { how.textContent = levels[n]; how.setAttribute('aria-label', 'How hard: ' + levels[n]) }; says(at); const X = () => 62 + who.offsetWidth + 4
  const s = f.slider = hard23(p, { y, levels, at, key: () => [X(), how.offsetWidth], onset: (n) => { says(n); onset?.(n) }, onhow, onopen: (k) => { who.style.opacity = (1 - part23(k, 0, .5)).toFixed(3); who.style.pointerEvents = k > .02 ? 'none' : ''; how.style.opacity = k > 0 ? 0 : 1 } })
  // (one place takes the finger for both: the key as long as it is one, all of the row while it is open)
  const hit = document.createElement('i'); hit.className = 'ht23'; p.s.append(hit); const lies = () => { hit.style.cssText = s.open ? `left:60px;width:188px;top:${y - 10}px` : `left:${X() - 2}px;width:${how.offsetWidth + 4}px;top:${y - 10}px` }; lies()
  finger19(p, hit, { slop: 4, down: (a) => { s.down(a); lies() }, move: (b) => s.move(b), up: (b, u) => s.up(b, u) })
  how.tabIndex = 0; how.addEventListener('keydown', (q) => { const d = { ArrowLeft: -1, ArrowRight: 1 }[q.key]; if (!d) return; q.preventDefault(); s.opens(); s.goes(clamp(s.at + d, 0, levels.length - 1)); s.leaves(); lies() })
  p.s.addEventListener('pointerdown', (q) => { if (q.composedPath()[0] !== hit && s.open) s.shuts() }, true)
  const was = s.shuts; s.shuts = () => { was(); lies() }
  // (its sheet and its letters come a moment after it)
  const lay = () => { s.lay(); how.style.left = X() - 12 + 'px'; lies() }; setTimeout(lay, 0); document.fonts.ready.then(() => setTimeout(lay, 0))
  return f
}
/** Her first page, as the phone draws it: the round keys, the question, what one can begin with; her ring and the field are alive */
const page23 = (root, src = 'home') => { const p = phone23(root, { page: `<div class="pg23"><img src="${HERE23}${src}.webp" alt="" draggable="false"></div>`, dark: true }); p.s.style.background = '#000'; return p }

/* 810 */
const slider23 = ({ levels, at = 1 } = {}) => (root) => {
  const p = page23(root), ring = her23(p, [180, 254, 180]); ring.set('idle')
  const f = field23(p, { levels, at, onhow: (h, open) => { ring.hard(h); ring.set(open ? 'think' : 'idle') } })
  return loop22(root, async (t) => { await t.drag(p, [[196, 762], [262, 763]], .62, .34); await t.wait(2.6); await t.tap(p, 200, 761); await t.wait(.8); await t.tap(p, 92, 761); await t.wait(2.6) }, { first: 1.4, again: 1.4 })
}

/* ================================================================== 812: THE KEY AT THE RIGHT, LARGE BESIDE ITS REAL SIZE
   One writes, sends, she thinks, she answers: the voice's bars, the arrow, the square, the bars. Both keys do the same thing */
const ROWS23 = [['qwertyuiop', 21, 35.33, 609], ['asdfghjkl', 38.500, 35.370, 657.500], ['zxcvbnm', 74, 35.330, 706]], BOARD23 = Object.fromEntries(ROWS23.flatMap(([l, x, d, y]) => [...l].map((c, i) => [c, [x + i * d, y, 30, 38]])))
Object.assign(BOARD23, { ' ': [180, 755, 171, 38], back: [333.500, 705, 40, 38], send: [312.500, 755, 83, 38] })
const key23 = (root) => {
  root.innerHTML = '<div class="two23"><div class="ph23"></div><div class="bg23"><button class="lg23" aria-label="The same key, large"></button></div></div>'
  const r = root.querySelector('.ph23').attachShadow({ mode: 'open' }), dress = () => { r.adoptedStyleSheets = [...new Set([...r.adoptedStyleSheets, ...root.adoptedStyleSheets])] }; setTimeout(dress, 0)
  const p = page23(r, 'type'), ring = her23(p, [180, 222, 116]), big = turns23(root.querySelector('.lg23'), { size: 220, box: 110, width: 9 }), f = field23(p, { foot: 578, hint: 'Ask Violet' }), q = p.$('.pg23'); ring.set('idle')
  const said = document.createElement('div'); said.className = 'tk23'; said.innerHTML = '<div class="me23"></div><div class="an23"></div>'; p.s.append(said); const me = said.firstChild, an = said.lastChild, small = her23(p, [48, 184, 52]); small.set('think')
  const cv = [...p.s.querySelectorAll('canvas')], large = cv.find((c) => c.style.width === '174px'), little = cv.find((c) => c.style.width === '78px'); for (const c of [large, little]) c.style.transition = 'opacity .16s'; little.style.opacity = 0
  let text = '', busy = 0, run = 0; const sign = () => (busy ? 'stop' : text ? 'up' : 'voice'), shows = () => { f.words.textContent = text; f.hint.style.opacity = text ? 0 : 1; f.caret.style.opacity = busy ? 0 : 1; const s = sign(); f.go.to(s); big.to(s); root.querySelector('.lg23').ariaLabel = { voice: 'Talk', up: 'Send', stop: 'Stop' }[s] }
  const fresh = () => { run++; busy = 0; text = ''; said.classList.remove('on', 'told'); q.classList.remove('gone'); large.style.opacity = 1; little.style.opacity = 0; f.hint.textContent = 'Ask Violet'; shows() }
  const types = (c) => { if (said.classList.contains('on') && !busy && !text) { said.classList.remove('on', 'told'); little.style.opacity = 0; q.classList.remove('gone'); large.style.opacity = 1 } if (c === 'back') text = text.slice(0, -1); else if (text.length < 34) text += text ? c : c.toUpperCase(); shows() }
  const sends = async () => { const n = ++run; me.textContent = text.trim(); an.textContent = 'It is dimmer now, and stays so until the morning.'; text = ''; busy = 1; q.classList.add('gone'); large.style.opacity = 0; said.classList.remove('told'); said.classList.add('on'); little.style.opacity = 1; small.set('think'); f.hint.textContent = 'Add something'; shows(); await rest19(2.4); if (n !== run) return; busy = 0; said.classList.add('told'); small.set('idle'); f.hint.textContent = 'Ask Violet'; shows() }
  const next = () => { if (busy) { run++; busy = 0; an.textContent = 'Stopped.'; said.classList.add('told'); small.set('idle'); f.hint.textContent = 'Ask Violet'; shows() } else if (text.trim()) sends(); else { text = 'Dim it'; shows() } }
  for (const [c, [x, y, w, h]] of Object.entries(BOARD23)) { const b = document.createElement('button'); b.className = 'kb23'; b.style.cssText = `left:${x - w / 2 - 2}px;top:${y - h / 2 - 4}px;width:${w + 4}px;height:${h + 8}px`; b.setAttribute('aria-label', c === ' ' ? 'space' : c); b.innerHTML = '<i></i>'; b.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); b.classList.add('dn'); setTimeout(() => b.classList.remove('dn'), 110); if (c === 'send') { if (text.trim()) sends() } else types(c) }); if (c.length > 1 || c === ' ') b.tabIndex = -1; else b.tabIndex = -1; p.s.append(b) }
  for (const b of [f.el.querySelector('.go23'), root.querySelector('.lg23')]) b.addEventListener('click', next)
  root.addEventListener('keydown', (e) => { if (e.metaKey || e.ctrlKey || e.altKey) return; if (/^[a-z ]$/i.test(e.key) && !(e.key === ' ' && e.target?.tagName === 'BUTTON')) { e.preventDefault(); types(e.key.toLowerCase()) } else if (e.key === 'Backspace') { e.preventDefault(); types('back') } }); shows()
  const at = (c) => BOARD23[c].slice(0, 2)
  if (still) { text = 'Dim it'; shows() }
  return loop22(r, async (t) => { fresh(); await t.wait(.7); await t.tap(p, ...at('d')); await t.wait(.9); await t.tap(p, ...at('back')); await t.wait(.9); for (const c of 'dim it') { await t.tap(p, ...at(c), .07); await t.wait(.1) } await t.wait(.8); await t.tap(p, 320, 550); sends(); await t.wait(5) }, { first: .8, again: 1 })
}

/* ================================================================== 811: ONE KEY SAYS BOTH; HOW HARD BELONGS TO THE MODEL, IN ITS LIST */
const LIST23 = [{ n: 'Violet', of: 'On your Mac', s: 'Violet' }, { n: 'GPT-6.2 Sol', of: 'ChatGPT', s: '6.2 Sol', levels: ['Low', 'Medium', 'High'], at: 1 }, { n: 'GPT-6.1 Terra', of: 'ChatGPT', s: '6.1 Terra', levels: ['Low', 'Medium', 'High'], at: 0 }, { n: 'Opus 5.6', of: 'Claude', s: 'Opus 5.6', levels: ['Low', 'Medium', 'High', 'Higher', 'Max'], at: 2 }]
const list23 = (root) => {
  const p = page23(root), ring = her23(p, [180, 254, 180]), f = field23(p, { one: true }), all = LIST23.map((x) => ({ ...x })), W = 250, ROW = 56, MORE = 48, X = 62, FOOT = 778, H = 16 + ROW * all.length + MORE; let is = 1
  const veil = document.createElement('i'), box = document.createElement('div'), lab = document.createElement('span'), behind = [p.$('.pg23'), f.el, [...p.s.querySelectorAll('canvas')].find((c) => c.style.width === '270px')]
  veil.className = 'vl23'; box.className = 'ls23'; box.style.cssText = `left:${X}px;top:${FOOT - H}px;width:${W}px;height:${H}px`; lab.className = 'lb23'; p.s.append(veil, box); box.append(lab)
  const says = () => { const x = all[is], t = x.s + (x.levels ? ` <em>${x.levels[x.at]}</em>` : ''); f.who.firstChild.innerHTML = t; lab.innerHTML = f.who.innerHTML }
  const lay = (m) => {
    const o = clamp(m.o, 0, 1), now = 16 + ROW * all.length + MORE * all.reduce((s, _, i) => s + m['h' + i], 0), kw = f.who.offsetWidth || 130, top = H - mix(36, now, o)
    box.style.clipPath = `inset(${top.toFixed(2)}px ${(W - mix(kw, W, o)).toFixed(2)}px 0 0 round ${mix(18, 28, o).toFixed(2)}px)`; box.style.backgroundColor = `color-mix(in srgb, #171717 ${(100 * part23(o, 0, .5)).toFixed(1)}%, #232323)`; box.style.visibility = o > .002 ? '' : 'hidden'; f.who.style.opacity = o > .002 ? 0 : 1; lab.style.opacity = (1 - part23(o, .1, .6)).toFixed(3)
    let y = H - now + 8; all.forEach((x, i) => { const q = m['h' + i]; x.row.style.transform = `translateY(${y.toFixed(2)}px)`; x.row.style.opacity = part23(o, .38, .92).toFixed(3); if (x.host) { x.host.style.opacity = part23(q, .4, 1).toFixed(3); x.host.style.visibility = q > .02 ? '' : 'hidden' } y += ROW + MORE * q })
    for (const e of behind) e.style.filter = o > .01 ? `blur(${(12 * o).toFixed(1)}px) brightness(${(1 - .35 * o).toFixed(3)})` : ''
  }
  all.forEach((x, i) => { const r = x.row = document.createElement('div'); r.className = 'rw23'; r.innerHTML = `<button><span>${x.n}</span><small>${x.of}</small><i>${sg12('check', 20)}</i></button>`; box.append(r); finger19(p, r.firstChild, { up: (_, { tap }) => tap && picks(i) }); if (!x.levels) return
    const host = x.host = document.createElement('div'); host.className = 'hs23'; r.append(host); const s = x.slider = hard23(p, { host, y: 8, from: 12, wide: W - 24, levels: x.levels, at: x.at, onset: (n) => { x.at = n; says() }, onhow: (h) => { if (i === is) ring.hard(h) } }), hit = document.createElement('i'), mine = (a) => [a[0] - X, a[1]]; hit.className = 'hi23'; host.append(hit)
    finger19(p, hit, { slop: 4, down: (a) => s.down(mine(a)), move: (b) => s.move(mine(b)), up: (b, u) => s.up(mine(b), u) }); setTimeout(() => s.lay(), 0); document.fonts.ready.then(() => setTimeout(() => s.lay(), 0)) })
  const m = moves22({ o: 0, ...Object.fromEntries(all.map((_, i) => ['h' + i, i === is ? 1 : 0])) }, lay).fine('o', ...all.map((_, i) => 'h' + i)); setTimeout(() => m.draw(), 0); document.fonts.ready.then(() => setTimeout(() => m.draw(), 0))
  const picks = (i) => { is = i; all.forEach((x, n) => { x.row.classList.toggle('on', n === i); m.to({ ['h' + n]: n === i && x.levels ? 1 : 0 }, [.34, 1]) }); says(); if (all[i].levels) ring.hard(all[i].at / (all[i].levels.length - 1)) }
  const shows = (on) => { veil.style.pointerEvents = on ? 'auto' : 'none'; box.style.pointerEvents = on ? '' : 'none'; ring.set(on ? 'think' : 'idle'); says(); m.to({ o: on ? 1 : 0 }, [on ? .32 : .28, 1]) }
  finger19(p, f.who, { up: (_, { tap }) => tap && shows(true) }); veil.addEventListener('pointerdown', () => shows(false)); picks(is); shows(false); ring.set('idle')
  const y = (e, by) => { const b = e.getBoundingClientRect(), s = p.s.getBoundingClientRect(); return (b.top - s.top) / (s.width / 360) + by }
  return loop22(root, async (t) => { if (is !== 1) picks(1); await t.tap(p, 110, 760); await t.wait(1); await t.drag(p, [[190, y(all[1].host, 26)], [258, y(all[1].host, 26)]], .6, .2); await t.wait(1.1); await t.tap(p, 180, 190); await t.wait(1.6); await t.tap(p, 110, 760); await t.wait(.9); await t.tap(p, 140, y(all[2].row, 28)); await t.wait(1.4); await t.tap(p, 180, 190); await t.wait(.8) }, { first: 1.2, again: 1.6 })
}

/* ================================================================== 813: THE CODE FOR A MAC, THERE WITH ITS PAGE
   Both pages as the phone draws them; her ring in the middle of the code is alive. One goes into the black (0.11 s), and then the other one is there with everything on it (0.25 s) */
const code23 = (root) => {
  const p = page23(root, 'first'), a = p.$('.pg23'), b = document.createElement('div'); b.className = 'pg23 co23'; b.innerHTML = `<img src="${HERE23}code.webp" alt="" draggable="false">`; p.s.insertBefore(b, a.nextSibling)
  const ring = her23(p, [180, 276, 40], '#000'); ring.set('idle'); b.append(ring.el); let there = false, run = 0
  const to = async (on) => { if (on === there) return; there = on; const n = ++run, [goes, comes] = on ? [a, b] : [b, a]; goes.style.transition = 'opacity .11s cubic-bezier(.3, 0, .7, 1)'; goes.style.opacity = 0; lay(); await rest19(.11); if (n !== run) return; comes.style.transition = still ? 'none' : 'opacity .25s cubic-bezier(.3, .1, .3, 1)'; comes.style.opacity = 1 }
  const key = (name, x, y, w, h, on, r) => { const e = document.createElement('button'); e.className = 'ky23'; e.setAttribute('aria-label', name); e.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px;border-radius:${r}px`; p.s.append(e); finger19(p, e, { down: () => { e.classList.add('dn') }, up: (_, { tap }) => { e.classList.remove('dn'); if (tap) to(on) } }); return e }
  const show = key('Show a code to your Mac', 12, 725, 336, 63, true, 27), back = key('Back', 12, 44, 44, 44, false, 22), lay = () => { show.style.display = there ? 'none' : ''; back.style.display = there ? '' : 'none' }; lay(); if (still) to(true)
  return loop22(root, async (t) => { await to(false); await t.wait(.5); await t.tap(p, 180, 757); await t.wait(3.4); await t.tap(p, 34, 66); await t.wait(1) }, { first: 1, again: .8 })
}
