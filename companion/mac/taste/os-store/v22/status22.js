// The line at the top of the glass: the time, the signal, Wi-Fi and the charge, in the language of the rest: round ends, one weight, her dots, the lines of the control center. Three ways.
const S22 = { SIDE: 24, MID: 22, SOFT: .24, LOW: '#b04a3c' }
/** g: how strong the signal is (0 to 4), w: Wi-Fi (0 to 3), c: the charge (0 to 1), on: it charges; t: seconds, for what moves */
const line22 = {
  /* one weight for all of it, and the charge is the line of the control center */
  lines: ({ ink, g, w, c, on, t }) => { const y = S22.MID, col = c <= .15 && !on ? S22.LOW : ink, X = 360 - S22.SIDE, num = String(Math.round(c * 100)), nw = num.length * 8.6, L = X - nw - 7 - 26, W = L - 10 - 16, G = W - 8 - 15
    const bars = [4.4, 7.4, 10.4, 13.4].map((h, i) => `<rect x="${(G + i * 4.2).toFixed(2)}" y="${(y + 6.2 - h).toFixed(2)}" width="2.4" height="${h}" rx="1.2" fill="${ink}" opacity="${mix(S22.SOFT, 1, clamp(g - i, 0, 1)).toFixed(3)}"/>`).join('')
    const run = on ? `<rect x="${(L - 8 + 34 * ((t * .7) % 1)).toFixed(2)}" y="${y - 3}" width="8" height="6" fill="url(#gl)"/>` : ''
    return bars + fan22(W + 8, y + 5.4, ink, w, 1.75) + `<rect x="${L}" y="${y - 3}" width="26" height="6" rx="3" fill="${ink}" opacity="${S22.SOFT}"/><clipPath id="cl"><rect x="${L}" y="${y - 3}" width="${Math.max(6, 26 * c).toFixed(2)}" height="6" rx="3"/></clipPath><g clip-path="url(#cl)"><rect x="${L}" y="${y - 3}" width="26" height="6" fill="${col}"/>${run}</g>` + word22(num, X, y, col, 'end') },
  /* everything is dots, as she is */
  dots: ({ ink, g, w, c, on, t }) => { const y = S22.MID, X = 360 - S22.SIDE, num = String(Math.round(c * 100)), nw = num.length * 8.6, cx = X - nw - 6 - 8, col = c <= .15 && !on ? S22.LOW : ink, W = cx - 8 - 11 - 8, G = W - 8 - 8 - 17, N = 14
    const ring = Array.from({ length: N }, (_, i) => { const a = i / N * 2 * Math.PI, v = clamp(c * N - i, 0, 1), p = on ? .5 + .5 * Math.sin(t * 4 - i * .9) : 1; return `<circle cx="${(cx + 7 * Math.sin(a)).toFixed(2)}" cy="${(y - 7 * Math.cos(a)).toFixed(2)}" r="${(1.15 + .1 * v).toFixed(2)}" fill="${col}" opacity="${mix(S22.SOFT, on ? mix(.55, 1, p) : 1, v).toFixed(3)}"/>` }).join('')
    const bars = [1.1, 1.5, 1.9, 2.3].map((r, i) => `<circle cx="${(G + [1.2, 5, 9.6, 14.9][i]).toFixed(2)}" cy="${y}" r="${r}" fill="${ink}" opacity="${mix(S22.SOFT, 1, clamp(g - i, 0, 1)).toFixed(3)}"/>`).join('')
    const fan = [[0, 1], [5.2, 3], [10.2, 5]].map(([r, n], k) => Array.from({ length: n }, (_, i) => { const a = n === 1 ? 0 : (i / (n - 1) - .5) * (k === 1 ? 1.42 : 1.5); return `<circle cx="${(W + r * Math.sin(a)).toFixed(2)}" cy="${(y + 5.2 - r * Math.cos(a)).toFixed(2)}" r="1.25" fill="${ink}" opacity="${mix(S22.SOFT, 1, clamp(w - k, 0, 1)).toFixed(3)}"/>` }).join('')).join('')
    return bars + fan + ring + word22(num, X, y, col, 'end') },
  /* the charge is a drop with its level in it; what is strong runs together */
  drop: ({ ink, g, w, c, on, t }) => { const y = S22.MID, X = 360 - S22.SIDE, num = String(Math.round(c * 100)), nw = num.length * 8.6, cx = X - nw - 6 - 8, col = c <= .15 && !on ? S22.LOW : ink, W = cx - 8 - 9 - 16, G = W - 7 - 19, R = 7.6
    const lv = y + R - 2 * R * clamp(c, .06, .97), am = (on ? 1.1 : .5) * Math.sin(Math.PI * clamp(c, 0, 1)), wave = Array.from({ length: 17 }, (_, i) => { const x = cx - R - 1 + i * (2 * R + 2) / 16; return `${x.toFixed(2)},${(lv + am * Math.sin(x * .62 + t * (on ? 3.2 : 1.1))).toFixed(2)}` }).join(' ')
    const n = clamp(g, 0, 4), body = n > 0 ? `<path d="${neck22(G, y, n)}" fill="${ink}"/>` : ''
    const bars = [0, 1, 2, 3].map((i) => `<circle cx="${(G + 2.4 + i * 4.7).toFixed(2)}" cy="${y}" r="2.1" fill="${ink}" opacity="${S22.SOFT}"/>`).join('')
    return bars + body + fan22(W + 8, y + 5.4, ink, w, 1.75) + `<circle cx="${cx}" cy="${y}" r="${R}" fill="${col}" opacity="${S22.SOFT}"/><clipPath id="dc"><circle cx="${cx}" cy="${y}" r="${R}"/></clipPath><polygon clip-path="url(#dc)" points="${wave} ${cx + R + 1},${y + R + 1} ${cx - R - 1},${y + R + 1}" fill="${col}"/>` + word22(num, X, y, col, 'end') },
}
/** Wi-Fi: a dot and two bows, their middle at x, the dot at y */
const fan22 = (x, y, ink, w, line) => { const bow = (r, a) => `M${(x - r * Math.sin(a)).toFixed(2)} ${(y - r * Math.cos(a)).toFixed(2)}A${r} ${r} 0 0 1 ${(x + r * Math.sin(a)).toFixed(2)} ${(y - r * Math.cos(a)).toFixed(2)}`, o = (k) => mix(S22.SOFT, 1, clamp(w - k, 0, 1)).toFixed(3)
  return `<circle cx="${x}" cy="${y - .4}" r="1.5" fill="${ink}" opacity="${o(0)}"/><path d="${bow(5.5, .78)}" fill="none" stroke="${ink}" stroke-width="${line}" stroke-linecap="round" opacity="${o(1)}"/><path d="${bow(10.2, .8)}" fill="none" stroke="${ink}" stroke-width="${line}" stroke-linecap="round" opacity="${o(2)}"/>` }
/** So many drops in a row, run into one */
const neck22 = (x, y, n) => { const end = x + 2.4 + (n - 1) * 4.7, r = 2.3; if (n <= 1) { const q = r * Math.max(.01, n); return `M${x + 2.4 - q} ${y}a${q} ${q} 0 1 0 ${2 * q} 0a${q} ${q} 0 1 0 ${-2 * q} 0` } let up = `M${x + 2.4} ${y - r}`, dn = ''; const k = Math.ceil(n - 1), s = (end - x - 2.4) / k; for (let i = 0; i < k; i++) { const a = x + 2.4 + i * s; up += `C${a + s * .32} ${y - r} ${a + s * .3} ${y - 1.35} ${a + s * .5} ${y - 1.35}S${a + s * .68} ${y - r} ${a + s} ${y - r}` } for (let i = k; i > 0; i--) { const a = x + 2.4 + i * s; dn += `C${a - s * .32} ${y + r} ${a - s * .3} ${y + 1.35} ${a - s * .5} ${y + 1.35}S${a - s * .68} ${y + r} ${a - s} ${y + r}` } return up + `A${r} ${r} 0 0 1 ${end} ${y + r}` + dn + `A${r} ${r} 0 0 1 ${x + 2.4} ${y - r}Z` }
const word22 = (t, x, y, ink, at = 'start') => `<text x="${x}" y="${y + 5}" font-size="14" letter-spacing="-.13" fill="${ink}" text-anchor="${at}">${t}</text>`
const draw22 = (kind, o) => `<defs><linearGradient id="gl"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".5" stop-color="${o.ink === '#fff' ? '#000' : '#fff'}" stop-opacity=".5"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient></defs>${word22(o.time, S22.SIDE, S22.MID, o.ink)}${line22[kind](o)}`
const status22 = (kind) => (root) => {
  const [a, b] = beside22(root, 2), svgs = []
  for (const [r, dark] of [[a, false], [b, true]]) {
    r.innerHTML = `<div class="lp22 ${dark ? 'b' : 'w'}" style="top:0"><svg viewBox="196 4 164 36" width="384" height="84" style="top:14px"></svg><svg viewBox="0 4 164 36" width="384" height="84" style="top:86px"></svg></div><div class="tp22"></div>`
    const low = r.querySelector('.tp22'), host = document.createElement('div'); host.style.cssText = 'position:absolute;left:0;top:0;width:384px;height:824px'; low.append(host); const q = host.attachShadow({ mode: 'open' })
    const p = phone22(q, dark ? { page: '<div style="position:absolute;inset:0;background:#000"></div>', dark } : {}); setTimeout(() => { q.adoptedStyleSheets = [...new Set([...q.adoptedStyleSheets, ...root.adoptedStyleSheets])] }, 0)
    p.s.querySelectorAll('[class*=band]').forEach((e) => (e.style.display = 'none')); const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('class', 'sb22'); s.setAttribute('viewBox', '0 0 360 44'); s.style.zIndex = 9; p.s.append(s)
    if (dark) p.s.firstElementChild.insertAdjacentHTML('beforeend', '<div style="position:absolute;left:0;right:0;top:55px;text-align:center;color:#fff;font:400 17px/22px var(--taste-sans);letter-spacing:-.012em">Tide Table</div>')
    low.insertAdjacentHTML('beforeend', '<div class="fade"></div>'); svgs.push([r.querySelectorAll('.lp22 svg'), dark], [[s], dark])
  }
  const m = moves22({ g: 4, w: 3, c: .62 }, () => 0).fine('g', 'w', 'c'); let on = false, raf = 0, last = 0, seen = false, ended = false, step = 0, next = 2.4
  const says = [[{ g: 2 }], [{ w: 1 }], [{ g: 4, w: 3 }], [{ c: .12 }], [{ c: .12 }, true], [{ c: 1 }, true], [{ c: .62 }, false]]
  const frame = (now) => { raf = 0; if (ended || !seen) return; if (now - last > 30) { const t = now / 1000; last = now; if (!still && t > next) { next = t + (step === 4 ? 1.6 : 2.2); const [to, ch] = says[step++ % says.length]; if (ch !== undefined) on = ch; m.to(to, [to.c === 1 ? 2.6 : .5, 1]) } for (const [l, dark] of svgs) for (const s of l) s.innerHTML = draw22(kind, { ink: dark ? '#fff' : '#000', time: '14:02', g: m.g, w: m.w, c: clamp(m.c, 0, 1), on, t }) } raf = requestAnimationFrame(frame) }
  const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !raf) { next = performance.now() / 1000 + 2.4; raf = requestAnimationFrame(frame) } }); io.observe(root.host); return () => { ended = true; io.disconnect() }
}
