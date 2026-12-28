// Text one can take hold of, calmer (780 to 783): the menu is one black line and simply there, no drop joins it to the words; the lens shows one line; a light runs through what was copied, once; what is
// pasted is there, what is cut is gone. The numbers and the sums are the phone's own (apps/lib/violet/src/select/draw.rs, take.rs, faceplate/glass.rs, glint.rs). Points, seconds.
//
// The page is painted once. Over it lies one clear sheet with the film, the light, the handles and the caret; the menu is made of real keys, and what lies in the lens and in smoke is worked out from the page.
'use strict'
const TX23 = {
  SIZE: 16, LINE: 24, TRACK: -.008, OUT: 1.5, ROUND: 7, HEAD: 5, OFF: 4.5, //           the words, the film under them, the head of a handle and how far beyond the line its middle is
  HIGH: 44, END: 20, BETWEEN: 24, RING: 22, RING_END: 14, IN: 4, APART: 26, MARGIN: 8, SMALL: .96, TOP: 92, // the menu: 26 over the line it hides two whole ones and cuts none
  LENS: [124, 46], OVER: 15, LARGE: 1.25, SIDES: 6, LENS_SMALL: .9, RIM: 12, BENDS: 5, SIDEWAYS: .3, //  the lens
  COMES: .11, FLOWS: .13, MENU: .15, GOES: .1, LENS_COMES: .13, FOLLOWS: .16, GLIDES: .09, // springs without a swing, by their response
  AFTER: .12, ROOM: .35, LIGHT: .35, LETS_GO: .27, LIT: .33, REACH: [.45, 26, 60], HOLD: .4, TWICE: .34, WAITS: .28, NEAR: 26,
}
const PAPER23 = {
  light: { page: '#fff', ink: '#000', soft: 'rgb(0 0 0 / .56)', film: 'rgb(0 0 0 / .1523)', menu: '#000', down: '#232323', line: 'none', lens: [32, .6, .2, 0], smoke: [5, 44 / 256, .6, .22] },
  dark: { page: '#000', ink: '#fff', soft: 'rgb(255 255 255 / .56)', film: 'rgb(255 255 255 / .2266)', menu: '#232323', down: '#303030', line: 'inset 0 0 0 .5px rgb(255 255 255 / .09)', lens: [92, .62, .2, 13], smoke: [40, 51 / 256, .52, .17] },
}
const KIND23 = [TX23.SIZE, TX23.LINE, 400, TX23.TRACK], WORD23 = [14, 20, 400, -.006]
const type23 = (g, [size, , weight, track]) => { g.font = `${weight} ${size}px Inter, system-ui, sans-serif`; g.letterSpacing = (track * size).toFixed(3) + 'px'; g.textBaseline = 'alphabetic' }
/** The line letters stand on, in a line box that begins at y */
const foot23 = (y, [size, line]) => Math.round((y + (line - size * 1.21) / 2 + size * .969) * 2) / 2
/** How far a light has got at t of its time: it gathers speed, goes on evenly, slows down. And how much of it there is d of its reach from its middle */
const way23 = (t) => { const G = .22, s = (u) => u * u / (2 * G); return (t < G ? s(t) : t > 1 - G ? 1 - G - s(1 - t) : t - G / 2) / (1 - G) }, hill23 = (d) => .5 + .5 * Math.cos(Math.PI * clamp(d, -1, 1))
const canvas23 = (w, h, D, read) => { const c = document.createElement('canvas'); c.width = Math.round(w * D); c.height = Math.round(h * D); return [c, c.getContext('2d', read ? { willReadFrequently: true } : undefined)] }

/** What a pixel of something with round ends is: how far from its edge (inside less than nothing), and which way that is */
const edge23 = (px, py, w, h) => { const R = h / 2, x = px - w / 2, y = py - R, b = Math.max(Math.abs(x) - (w / 2 - R), 0) * Math.sign(x), far = Math.max(Math.hypot(b, y), 1e-4); return [far - R, b / far, y / far] }
/** The lens: `of`, a canvas with the part of the page it stands for, D pixels a point, and (mx, my) the place in it (pixels) that its middle shows */
const lens23 = (g, of, mx, my, [w, h], D, [rim, up, low, own]) => {
  const W = Math.round(w * D), H = Math.round(h * D), out = g.createImageData(W, H), a = out.data, sw = of.width, sh = of.height, s = of.getContext('2d').getImageData(0, 0, sw, sh).data, Z = TX23.LARGE, B = TX23.BENDS * D, E = TX23.RIM * D, line = 2 / D
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const [d, nx, ny] = edge23(x + .5, y + .5, W, H), cover = clamp(.5 - d, 0, 1); if (!cover) continue
    const e = clamp(1 + d / E, 0, 1), by = B * e * e, sx = clamp(mx + (x + .5 - W / 2 - nx * by * TX23.SIDEWAYS) / Z - .5, 0, sw - 1.001), sy = clamp(my + (y + .5 - H / 2 - ny * by) / Z - .5, 0, sh - 1.001), i = sx | 0, j = sy | 0, fx = sx - i, fy = sy - j, k = (j * sw + i) * 4, n = sw * 4
    const tone = .26 * e ** 2.5, q = (d * line) + 1.1, u = Math.max(-ny, 0), l = Math.max(ny, 0), lit = Math.min(1, Math.exp(-q * q) * (up * (.2 + .8 * u * u) + low * l * l)), to = (y * W + x) * 4
    for (let c = 0; c < 3; c++) { let v = (s[k + c] * (1 - fx) + s[k + 4 + c] * fx) * (1 - fy) + (s[k + n + c] * (1 - fx) + s[k + n + 4 + c] * fx) * fy; v += (255 - v) * own / 256; v += (rim - v) * tone; a[to + c] = v + (255 - v) * lit }
    a[to + 3] = 255 * cover
  }
  g.putImageData(out, 0, 0)
}
/** Smoke: `of`, a canvas with the page under it and M points more on every side */
const smoke23 = (g, of, M, [w, h], D, [own, keep, up, low]) => {
  // (out of focus: small, and between its dots)
  const k = 1 / 6, [small, q] = canvas23(of.width * k, of.height * k, 1, true); q.imageSmoothingQuality = 'high'; q.filter = 'blur(1px)'; q.drawImage(of, 0, 0, small.width, small.height)
  const s = q.getImageData(0, 0, small.width, small.height).data, sw = small.width, sh = small.height, W = Math.round(w * D), H = Math.round(h * D), out = g.createImageData(W, H), a = out.data, B = 9 * D, E = 11 * D, line = 2 / D
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const [d, nx, ny] = edge23(x + .5, y + .5, W, H), cover = clamp(.5 - d, 0, 1); if (!cover) continue
    const e = clamp(1 + d / E, 0, 1), by = B * e * e, sx = clamp((x + .5 + M * D - nx * by) * k - .5, 0, sw - 1.001), sy = clamp((y + .5 + M * D - ny * by) * k - .5, 0, sh - 1.001), i = sx | 0, j = sy | 0, fx = sx - i, fy = sy - j, n = (j * sw + i) * 4, m = sw * 4, at = (c) => (s[n + c] * (1 - fx) + s[n + 4 + c] * fx) * (1 - fy) + (s[n + m + c] * (1 - fx) + s[n + m + 4 + c] * fx) * fy
    const v = [at(0), at(1), at(2)], grey = .3 * v[0] + .59 * v[1] + .11 * v[2], z = d * line + 1.1, f = Math.exp(-z * z), lit = ny < 0 ? f * up * (.14 + .86 * ny * ny) - .1 * up * e ** 3 * ny : f * up * .14 + f * low * ny * ny + .16 * low * e * e * ny, to = (y * W + x) * 4
    for (let c = 0; c < 3; c++) { const u = own + keep * Math.max(0, grey + (v[c] - grey) * 1.6); a[to + c] = u + (255 - u) * clamp(lit, 0, 1) }
    a[to + 3] = 255 * cover
  }
  g.putImageData(out, 0, 0)
}

/** A text on a phone that can be taken hold of. o: { dark, smoke, text, x, y, w, kind: 'write' | 'read', paint(g, Q): what else is on the page, clip: what can be pasted, awake: one writes in it, ring: false } */
const text23 = (p, o) => {
  const T = TX23, D = Math.min(3, (window.devicePixelRatio || 1) * 1.5), Q = PAPER23[o.dark ? 'dark' : 'light'], X = o.x ?? 24, Y = o.y ?? 300, W = o.w ?? 312, H = T.LINE, PAD = 34
  const [page, gp] = canvas23(360, 800, D), [bare, gb] = canvas23(360, 800, D, true), [over, g] = canvas23(360, 800, D), [glass, gl] = canvas23(...T.LENS, D), [cut, gc] = canvas23(T.LENS[0] / T.LARGE + 24, H + 2 * PAD, D, true), lay = document.createElement('div')
  page.className = over.className = 'cv23t'; glass.className = 'ln23t'; glass.style.cssText = `width:${T.LENS[0]}px;height:${T.LENS[1]}px`; lay.className = 'ly23t'; for (const [k, v] of [['--ground', Q.menu], ['--down', o.smoke ? 'rgb(255 255 255 / .17)' : Q.down], ['--line', Q.line]]) lay.style.setProperty(k, v)
  p.s.prepend(page, over, lay); lay.append(glass)
  let text = o.text, rows = lay18(text, KIND23, W), a = o.at ?? 0, b = a, awake = !!o.awake, clip = o.clip ?? null, hand = null, menu = null, gone = null, comes = null, copied = null, last = { t: -9, x: 0, y: 0, n: 0 }, now = 0, t0 = 0, raf = 0, end = false, nap = 0, naps = 0, seen = true
  const sp = (v = 0) => ({ v, to: v, s: 0 }), set = (q, v) => { q.v = q.to = v; q.s = 0 }, go = (q, v) => { if (still) return set(q, v); q.to = v }, run = (q, dt, r) => { if (q.v === q.to && !q.s) return; const w = 2 * Math.PI / r, d = q.v - q.to, c = q.s + w * d, e = Math.exp(-w * dt); q.v = q.to + (d + c * dt) * e; q.s = (c - w * (d + c * dt)) * e; if (Math.abs(q.v - q.to) < .002 && Math.abs(q.s) < .02) set(q, q.to) }
  const fill = sp(), film = new Map(), ends = [0, 1].map(() => ({ x: sp(), y: sp() })), car = { x: sp(), y: 0, o: sp() }, lens = { x: sp(), y: sp(), k: sp() }
  const any = () => a !== b, lo = () => Math.min(a, b), hi = () => Math.max(a, b), slow = () => window.slow12 || 1, wake = () => { if (raf || end) return; if (nap) { clearTimeout(nap); nap = 0; now += (performance.now() - naps) / 1000 * slow() } t0 = performance.now(); raf = requestAnimationFrame(frame) }
  // (the caret is another picture only as it goes and as it comes: between the two everything sleeps, the clock too: whoever touches something wakes it first; and nothing is drawn that nobody sees)
  const sleeps = () => { const u = (now - (car.t || 0)) % 1, s = u < .5 ? .5 - u : u >= .65 && u < .85 ? .85 - u : 0; if (s < .02) return wake(); naps = performance.now(); nap = setTimeout(wake, s * 1000 / slow()) }, io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) wake() }); io.observe(p.s)
  /* ---- where things are */
  const lead = (i) => { const r = rows[i]; return r.xs.at(-1) - (text[r.b - 1] === ' ' && i < rows.length - 1 ? wide12(' ', KIND23) : 0) }
  const want = () => { const m = new Map(); if (!any()) return m; const [i, x] = place18(rows, lo()), [j, y] = place18(rows, hi(), true); for (let n = i; n <= j; n++) if (rows[n].a < rows[n].b) m.set(n, [(n === i ? x : 0) - T.OUT, (n === j ? y : lead(n)) + T.OUT]); if (!m.size) m.set(i, [-T.OUT, 6 + T.OUT]); return m }
  /** What is taken is where it is, and only gets its light; under a finger it goes there from where it was */
  const flow = (typed) => { const N = want(); if (!N.size) { typed ? set(fill, 0) : go(fill, 0) } else { if (fill.to < .5) { set(fill, 0); film.clear() } const pulled = !!hand && film.size > 0, to = (q, v) => { if (pulled) go(q, v); else if (q.to !== v) set(q, v) }, had = [...film.keys()], low = Math.min(...had), high = Math.max(...had)
      for (const n of had) if (!N.has(n)) film.delete(n)
      for (const [n, [l, r]] of N) { if (!film.has(n)) film.set(n, { l: sp(pulled && n < low ? r : l), r: sp(pulled && n > high ? l : r) }); const q = film.get(n); to(q.l, l); to(q.r, r) }
      [place18(rows, lo()), place18(rows, hi(), true)].forEach(([n, x], k) => { to(ends[k].x, x + (k ? T.OUT : -T.OUT)); to(ends[k].y, n * H) }); go(fill, 1) } caret(typed); wake() }
  const caret = (typed) => { const led = hand?.caret, on = !any() && o.kind === 'write' && (awake || led); if (on) { const [n, x0] = place18(rows, a), l = text[a - 1], r = text[a], sp_ = (c) => !c || /\s/.test(c), x = x0 + (sp_(l) === sp_(r) ? 0 : sp_(l) ? -1 : 1); if (car.o.to < .5 || typed || car.y !== n * H) set(car.x, x); else go(car.x, x); car.y = n * H; car.t = now } if (on && typed) set(car.o, 1); else go(car.o, on ? 1 : 0) }
  /* ---- the menu */
  const says = () => { const l = [], full = lo() === 0 && hi() === text.length; if (any()) l.push('Copy'); if (any() && o.kind === 'write') l.push('Cut'); if (o.kind === 'write' && clip) l.push('Paste'); if (!any() && text) l.push('Select'); if (!full && text) l.push('Select all'); if (any() && o.ring !== false) l.push(''); return l }
  const keys = (words) => { let x = T.IN; const l = words.map((w, i) => { const e = (w ? T.END : T.RING_END) - T.IN, own = w ? Math.ceil(wide12(w, WORD23)) : T.RING, before = i ? T.BETWEEN / 2 : e, wide = before + own + (i === words.length - 1 ? e : T.BETWEEN / 2); x += wide; return [w, x - wide, wide, before] }); return { l, w: x + T.IN } }
  const place = (w) => { const N = [...want()], c = N.length ? null : place18(rows, a), l = c ? c[1] : Math.min(...N.map((n) => n[1][0])), r = c ? c[1] : Math.max(...N.map((n) => n[1][1])), t = Y + (c ? c[0] : N[0][0]) * H, f = Y + ((c ? c[0] : N.at(-1)[0]) + 1) * H, up = t - T.APART - T.HIGH >= (o.top ?? T.TOP); return { x: Math.round(clamp(X + (l + r - w) / 2, T.MARGIN, 360 - T.MARGIN - w) * 2) / 2, y: up ? t - T.APART - T.HIGH : f + T.APART, up } }
  const show = () => { wake(); hide(); comes = null; const words = says(); if (!words.length) return; const K = keys(words), P = place(K.w), el = document.createElement('div'); el.className = 'mn23t'; el.style.cssText = `left:${P.x}px;top:${P.y}px;width:${K.w}px;transform-origin:50% ${P.up ? 100 : 0}%`
    el.innerHTML = K.l.map(([w, x, wide, before]) => `<button style="left:${x}px;width:${wide}px;padding-left:${before}px" ${w ? '' : 'aria-label="Ask Violet"'}>${w || ring16('hand')(T.RING)}</button>`).join('')
    if (o.smoke) { const M = 14, [c, q] = canvas23(K.w, T.HIGH, D), [of, h] = canvas23(K.w + 2 * M, T.HIGH + 2 * M, D, true); h.fillStyle = Q.page; h.fillRect(0, 0, of.width, of.height); h.drawImage(bare, -Math.round((P.x - M) * D), -Math.round((P.y - M) * D)); h.setTransform(D, 0, 0, D, -(P.x - M) * D, -(P.y - M) * D); veil(h); c.className = 'sm23t'; c.style.cssText = `width:${K.w}px;height:${T.HIGH}px`; smoke23(q, of, M, [K.w, T.HIGH], D, Q.smoke); el.classList.add('sm'); el.prepend(c) }
    lay.insertBefore(el, glass); rings16(el); menu = { el, K, P, k: sp() }; go(menu.k, 1); const me = menu
    el.querySelectorAll('button').forEach((e, i) => finger19(p, e, { down: () => e.classList.add('on'), move: ([x, y]) => e.classList.toggle('on', y > P.y - 6 && y < P.y + T.HIGH + 6 && x > P.x + K.l[i][1] && x < P.x + K.l[i][1] + K.l[i][2]), up: () => { const on = e.classList.contains('on'); e.classList.remove('on'); if (on && menu === me) does(words[i]) } })); wake() }
  const hide = () => { comes = null; if (!menu) return; gone?.el.remove(); gone = menu; menu = null; gone.el.inert = true; gone.size = T.SMALL + (1 - T.SMALL) * gone.k.v; go(gone.k, 0); wake() }
  /* ---- what a word does */
  const puts = (t, at) => { text = t; rows = lay18(text, KIND23, W); a = b = at; paint(); flow(true) }
  const does = (w) => { wake(); const x = lo(), y = hi(), part = text.slice(x, y); hide()
    if (w === 'Copy') { clip = part; copied = now; a = b = y; wake() } else if (w === 'Cut') { clip = part; const r = text.slice(y), l = text.slice(0, x), gap = r[0] === ' ' && (!l || /\s$/.test(l)) ? 1 : 0, back = !gap && l.endsWith(' ') && /^([.,;:!?\n)]|$)/.test(r) ? 1 : 0; puts(l.slice(0, x - back) + r.slice(gap), x - back) }
    else if (w === 'Paste') { const l = text[x - 1], r = text[y], word = (c) => !!c && /[\p{L}\p{N}]/u.test(c), t = (word(l) && word(clip[0]) ? ' ' : '') + clip + (word(clip.at(-1)) && word(r) ? ' ' : ''); puts(text.slice(0, x) + t + text.slice(y), x + t.length) }
    else if (w === 'Select') { [a, b] = word18(text, x); flow(); comes = now + T.AFTER } else if (w === 'Select all') { a = 0; b = text.length; flow(); comes = now + T.AFTER } else { a = b = y; flow() } }
  /* ---- the picture */
  const paint = () => { for (const q of [gb, gp]) { q.setTransform(D, 0, 0, D, 0, 0); q.fillStyle = Q.page; q.fillRect(0, 0, 360, 800); o.paint?.(q, Q); type23(q, KIND23); q.fillStyle = Q.ink; rows.forEach((r, i) => q.fillText(text.slice(r.a, r.b), X, foot23(Y + i * H, KIND23))) } }
  /** The film, and the light that runs through what was copied */
  const veil = (q) => { const f = clamp(fill.v, 0, 1), R = [...film].sort((m, n) => m[0] - n[0]).map(([n, r]) => ({ l: X + r.l.v, r: X + r.r.v, t: Y + n * H, b: Y + (n + 1) * H })).filter((r) => r.r - r.l > .5); if (!R.length || f <= 0) return; const d = new Path2D(shape18(R, T.ROUND)); q.globalAlpha = f; q.fillStyle = Q.film; q.fill(d); q.globalAlpha = 1; if (copied === null || still) return
    const l = Math.min(...R.map((r) => r.l)), r = Math.max(...R.map((n) => n.r)), reach = clamp((r - l) * T.REACH[0], T.REACH[1], T.REACH[2]), tall = R.at(-1).b - R[0].t, from = mix(l - 2 * reach, r + tall / 2, way23(clamp((now - copied) / T.LIGHT, 0, 1))), k = 2 * reach / 1.25, c = q.createLinearGradient(from, R[0].t, from + k, R[0].t + k / 2); for (let n = 0; n <= 16; n++) c.addColorStop(n / 16, `rgb(255 255 255 / ${(T.LIT * hill23(n / 8 - 1)).toFixed(3)})`); q.fillStyle = c; q.fill(d) }
  const tall = 21, mid = (y) => foot23(y, KIND23) - 5.8, stem = (q, x, y0, y1) => { q.beginPath(); q.roundRect(x - 1, y0, 2, y1 - y0, 1); q.fill() }
  const handles = (q, heads) => { q.globalAlpha = clamp(fill.v, 0, 1); q.fillStyle = Q.ink; if (fill.v > 0) ends.forEach((e, n) => { if (!heads && Math.abs(e.y.v - lens.y.v) >= H / 2) return; const x = Math.round((X + e.x.v) * D) / D, y = Y + e.y.v, m = mid(y), h = n ? y + H + T.OFF : y - T.OFF; stem(q, x, n || !heads ? m - tall / 2 : h, n && heads ? h : m + tall / 2); if (heads) { q.beginPath(); q.arc(x, h, T.HEAD, 0, 7); q.fill() } }); q.globalAlpha = 1 }
  const breath = (t) => { const u = t % 1; return hand?.caret || still ? 1 : u < .5 ? 1 : u < .85 ? Math.max(0, 1 - (u - .5) / .15) : (u - .85) / .15 }
  const draw = () => { g.setTransform(1, 0, 0, 1, 0, 0); g.clearRect(0, 0, over.width, over.height); g.setTransform(D, 0, 0, D, 0, 0); veil(g); handles(g, true)
    if (car.o.v > .02) { g.globalAlpha = car.o.v * (car.x.v === car.x.to ? breath(now - (car.t || 0)) : 1); g.fillStyle = Q.ink; const m = mid(Y + car.y); stem(g, Math.round((X + car.x.v) * D) / D, m - tall / 2, m + tall / 2); g.globalAlpha = 1 }
    for (const m of [menu, gone]) if (m) { m.el.style.opacity = clamp(m.k.v, 0, 1).toFixed(3); m.el.style.scale = m === gone ? m.size.toFixed(4) : (T.SMALL + (1 - T.SMALL) * m.k.v).toFixed(4) }
    const k = clamp(lens.k.v, 0, 1); glass.style.visibility = k > 0 ? 'visible' : 'hidden'; if (k <= 0) return; const x = X + lens.x.v, y = Y + lens.y.v, left = x - cut.width / D / 2, top = y - PAD, x0 = Math.round(left * D), y0 = Math.round(top * D)
    gc.setTransform(1, 0, 0, 1, 0, 0); gc.fillStyle = Q.page; gc.fillRect(0, 0, cut.width, cut.height); gc.drawImage(bare, -x0, -y0); gc.setTransform(D, 0, 0, D, -x0, -y0); veil(gc); handles(gc, false); if (car.o.v > .02) { gc.fillStyle = Q.ink; const m = mid(Y + car.y); stem(gc, Math.round((X + car.x.v) * D) / D, m - tall / 2, m + tall / 2) }
    lens23(gl, cut, x * D - x0, (y + H / 2) * D - y0, T.LENS, D, Q.lens); glass.style.translate = `${(clamp(x, T.SIDES + T.LENS[0] / 2, 360 - T.SIDES - T.LENS[0] / 2) - T.LENS[0] / 2).toFixed(2)}px ${(y - T.OVER - T.LENS[1]).toFixed(2)}px`; glass.style.opacity = k.toFixed(3); glass.style.scale = (T.LENS_SMALL + (1 - T.LENS_SMALL) * k).toFixed(4) }
  const frame = (n) => { raf = 0; if (end) return; const dt = clamp((n - t0) / 1000, .001, .034) * slow(); t0 = n; now += dt
    if (hand?.since !== undefined && now - hand.since >= T.HOLD) stays(); if (comes !== null && now >= comes) show()
    for (const r of film.values()) { run(r.l, dt, T.FLOWS); run(r.r, dt, T.FLOWS) } for (const e of ends) { run(e.x, dt, T.FLOWS); run(e.y, dt, T.FLOWS) } run(fill, dt, T.COMES); run(car.x, dt, T.GLIDES); run(car.o, dt, T.COMES); run(lens.x, dt, T.FOLLOWS); run(lens.y, dt, T.FLOWS); run(lens.k, dt, T.LENS_COMES)
    if (menu) run(menu.k, dt, T.MENU); if (gone) { run(gone.k, dt, T.GOES); if (gone.k.v <= .004) { gone.el.remove(); gone = null } }
    if (lens.wants && (!gone || gone.k.v < T.ROOM)) { lens.wants = false; go(lens.k, 1) }
    if (copied !== null && now - copied >= T.LETS_GO && fill.to > .5) flow(); if (copied !== null && now - copied >= T.LIGHT) copied = null
    draw(); const busy = hand?.since !== undefined || comes !== null || copied !== null || gone || lens.wants || [fill, car.x, car.o, lens.x, lens.y, lens.k, ...ends.flatMap((e) => [e.x, e.y]), ...[...film.values()].flatMap((r) => [r.l, r.r]), ...(menu ? [menu.k] : [])].some((q) => q.v !== q.to || q.s); if (busy) raf = requestAnimationFrame(frame); else if (car.o.v > 0 && !still && seen) sleeps() }
  /* ---- a finger */
  const at = (y) => clamp(Math.floor((y - Y) / H), 0, rows.length - 1), near = (x, y) => near18(rows, x - X, at(y)), word = (x, y) => word18(text, near(x, y)), on = (x, y) => y > Y - 12 && y < Y + rows.length * H + 12 && x > X - 14 && x < X + W + 14, inside = (x, y) => [...want()].some(([n, [l, r]]) => y >= Y + n * H && y < Y + (n + 1) * H && x >= X + l - 4 && x <= X + r + 4)
  const head = (n) => { const [i, x] = place18(rows, n ? hi() : lo(), !!n); return [X + x + (n ? T.OUT : -T.OUT), Y + i * H + (n ? H + T.OFF : -T.OFF)] }
  const looks = (x, i) => { if (lens.k.to < .5) { set(lens.x, x - X); set(lens.y, i * H); lens.wants = true } go(lens.x, x - X); go(lens.y, i * H) }, lifts = () => { lens.wants = false; go(lens.k, 0) }
  const stays = () => { const { x, y } = hand; hide(); if (o.kind === 'write') { a = b = near(x, y); hand = { caret: true, dx: 0, dy: 0, x, y }; awake = true; flow(); looks(clamp(x, X, X + rows[at(y)].xs.at(-1)), at(y)) } else { const [u, v] = word(x, y); if (u === v) { hand = null; return } a = u; b = v; hand = { word: [u, v], x, y }; flow(); looks(x, at(y)) } }
  finger19(p, over, { down: ([x, y]) => { wake(); copied = null; if (!any() && fill.to > .5) flow(); const n = now - last.t < T.TWICE && Math.hypot(x - last.x, y - last.y) < 24 ? last.n + 1 : 1; last = { t: now, x, y, n }; hand = null
      if (any() && n === 1) { const far = [0, 1].map((k) => { const q = head(k); return Math.hypot(q[0] - x, q[1] - y) }), k = far[0] < far[1] ? 0 : 1; if (far[k] < T.NEAR) { const q = head(k); [a, b] = k ? [lo(), hi()] : [hi(), lo()]; hand = { end: 1, dx: q[0] - x + (k ? -T.OUT : T.OUT), dy: (k ? -H / 2 - T.OFF : H / 2 + T.OFF) + q[1] - y }; return } }
      if (!on(x, y)) { hand = any() ? { beside: 1 } : null; return } if (n > 1) { hide(); const [u, v] = n > 2 ? para18(text, near(x, y)) : word(x, y); a = u; b = v; hand = null; flow(); hand = { word: [u, v], x, y }; return } comes = null; hand = { since: now, x, y }; wake() },
    move: ([x, y]) => { wake(); if (!hand || hand.beside) return; if (hand.since !== undefined) { hand = null; return } hand.moved = true; if (hand.caret) { const i = at(y + hand.dy), n = near18(rows, x + hand.dx - X, i); if (n !== a) { a = b = n; flow() } looks(clamp(x, X, X + rows[i].xs.at(-1)), i); return }
      hide(); if (hand.word) { const [u, v] = word(x, y), [q, r] = hand.word; if (u < q) { a = r; b = u } else { a = q; b = Math.max(v, r) } flow(); looks(x, at(y)); return }
      const i = at(y + hand.dy); let n = near18(rows, x + hand.dx - X, i); if (n === a) n = b > a ? Math.min(text.length, a + 1) : Math.max(0, a - 1); if (n !== b) { const was = b > a; b = n; if (was !== b > a) ends.reverse(); flow() } looks(X + place18(rows, b, b > a)[1], place18(rows, b, b > a)[0]) },
    up: ([x, y]) => { wake(); const h = hand; hand = null; lifts(); if (!h) return wake(); if (h.beside) { hide(); a = b = hi(); return flow() } if (h.end) { h.moved || !menu ? (comes = now + T.AFTER) : hide(); return wake() } if (h.word || h.caret) { comes = now + T.AFTER; return wake() }
      if (any() && inside(x, y)) { menu ? hide() : (comes = h.since + T.WAITS); return wake() } if (o.kind !== 'write') { if (any()) { hide(); a = b = hi(); flow() } return } const [u, v] = word(x, y), n = near(x, y), to = u === v ? n : n - u < 2 ? u : v; if (awake && !any() && to === a) { menu ? hide() : (comes = h.since + T.WAITS); return wake() } hide(); a = b = to; awake = true; flow() } })
  const api = { p, get text() { return text }, any, head, show, hide,
    /** The middle of a word on the glass, or k of its way along it */
    at: (w, k = .5) => { const i = text.indexOf(w), [n, x0] = place18(rows, i), [, x1] = place18(rows, i + w.length, true); return [X + mix(x0, x1, k), Y + n * H + H / 2] },
    /** Where a word of the menu stands; and the caret */
    key: (w) => { if (!menu) return [180, 700]; const q = menu.K.l.find((e) => e[0] === w) || menu.K.l[0]; return [menu.P.x + q[1] + q[2] / 2, menu.P.y + T.HIGH / 2] }, caret: () => [X + car.x.to, Y + car.y + H / 2],
    take: (w, m) => { wake(); a = text.indexOf(w); b = a + w.length; flow(); if (m) show() }, put: (n) => { wake(); a = b = n; awake = true; flow() },
    reset: () => { wake(); hide(); hand = copied = comes = null; text = o.text; rows = lay18(text, KIND23, W); a = b = o.at ?? 0; clip = o.clip ?? null; awake = !!o.awake; paint(); flow(true) }, stop: () => { end = true; io.disconnect(); clearTimeout(nap); cancelAnimationFrame(raf) } }
  document.fonts.load('400 16px Inter').then(() => { rows = lay18(text, KIND23, W); paint(); flow(!any()); if (menu) show() }); return api
}

/* ================================================================== THE PAGES: a note, white; her talk, black */
const NOTE23 = 'Saturday\nLow water is at 11:42, so the sand is dry from ten until one.\n\nAsk Mara for the key to the boathouse before you go, and bring the blue lamp back. The bus home leaves at 17:20 from the harbour.'
const TOLD23 = 'Low water is at 11:42, so the sand is dry from about 10:15 to 13:10. Go at half past ten and you have the whole way out and back without getting wet.\n\nThe wind comes from the west, 14 km/h. Take something for the last part, it is open there.'
const LETTER23 = 'Dear Mara,\n\nthe lamp is back on its hook and the key is where it was. We were out until , and nobody got wet.\n\nThank you for the boat.', GAP23 = LETTER23.indexOf(' , and') + 1
const keyAt23 = (p, side, sign, dark) => { const e = document.createElement('span'); e.className = 'hd23t' + (dark ? ' dk' : ''); e.style.cssText = `${side}:12px`; e.innerHTML = sg12(sign, 20); p.s.append(e) }
const note23 = (root, o = {}) => { const p = phone23(root, { page: '<i hidden></i>', dark: false }); p.s.style.background = '#fff'; keyAt23(p, 'left', 'left'); keyAt23(p, 'right', 'trash'); return text23(p, { kind: 'write', text: NOTE23, y: 112, clip: 'the harbour', ...o }) }
const told23 = (root, o = {}) => { const p = phone23(root, { page: '<i hidden></i>', dark: true }); p.s.style.background = '#000'; keyAt23(p, 'left', 'menu', true); keyAt23(p, 'right', 'new', true)
  const f = document.createElement('div'); f.className = 'fd23t'; f.innerHTML = `Ask Violet<div>${sg12('plus', 20)}<b>6.2 Sol</b><b>Medium</b><i>${sg12('mic', 20)}</i><i class="go">${sg12('voice', 20)}</i></div>`; p.s.append(f)
  return text23(p, { kind: 'read', dark: true, text: TOLD23, y: 232, paint: (g, Q) => { type23(g, KIND23); const l = ['When can I walk to the', 'lighthouse tomorrow?'], w = Math.max(...l.map((t) => wide12(t, KIND23))); g.fillStyle = '#262626'; g.beginPath(); g.roundRect(348 - w - 32, 112, w + 32, 68, 22); g.fill(); g.fillStyle = Q.ink; l.forEach((t, i) => g.fillText(t, 348 - w - 16, foot23(122 + i * 24, KIND23))); type23(g, [17, 22, 400, -.012]); g.textAlign = 'center'; g.fillText('Lighthouse', 180, foot23(55, [17, 22])); g.textAlign = 'left' }, ...o }) }

/* ================================================================== WHAT IS SHOWN: script(v, t, p), again and again; a real finger stops it */
const twice23 = async (v, t, w) => { const at = v.at(w); await t.tap(v.p, ...at); await t.wait(.09); await t.tap(v.p, at[0] + 1, at[1] + 1) }
/** Two taps take a word, its end is pulled into the next line and looked at there, then all of it is copied */
const plays23 = (w, to, lines = 1) => async (v, t, p) => { await twice23(v, t, w); await t.wait(1.2); const b = v.head(1), e = v.at(to, 1), y = b[1] + 8 + lines * TX23.LINE; await t.drag(p, [[b[0] + 2, b[1] + 8], [b[0], y], [e[0] + 8, y], [e[0] - 30, y], [e[0] + 3, y]], 2.6, .12); await t.wait(1.4); await t.tap(p, ...v.key('Copy')); await t.wait(1.2) }
/** Pasted at the caret, a word cut, all of it taken */
const puts23 = async (v, t, p) => { v.put(GAP23); await t.wait(.8); await t.tap(p, ...v.caret()); await t.wait(1); await t.tap(p, ...v.key('Paste')); await t.wait(1.5); await twice23(v, t, 'back'); await t.wait(1.1); await t.tap(p, ...v.key('Cut')); await t.wait(1.4); await twice23(v, t, 'hook'); await t.wait(1.1); await t.tap(p, ...v.key('Select all')); await t.wait(1.7); await t.tap(p, 180, 620); await t.wait(.5) }
const one23 = (page, o, word, script, first = .8) => (root) => { const v = page(root, o); if (still) v.take(word, true); const e = loop22(root, async (t) => { v.reset(); await t.wait(.6); await script(v, t, v.p) }, { first, again: 1.4 }); return () => { e(); v.stop() } }
const smoky23 = (root) => { const [A, B] = beside22(root, 2), l = [one23(note23, { smoke: true }, 'boathouse', plays23('boathouse', 'blue'))(A), one23(told23, { smoke: true }, 'whole way out and back', plays23('whole', 'back'), 2.4)(B)]; return () => l.forEach((f) => f()) }
