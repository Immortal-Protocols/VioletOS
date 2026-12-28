// Version 8: Time Machine. The phones of 108 (the front one drops away, whole, and the one behind it comes up) with the wheel
// of 111 under them. A stop for every change, not for every day. Both are one movement: turn the wheel or pull the phone.
'use strict'

/* ------------------------------------------------------------------ what this phone has been, the newest first. day: which group it stands in */
const PAST = [
  { p: 'os-night', n: 'Night', t: 'Now', day: 'Today', back: '' },
  { p: 'os-droplet-volume', n: 'Droplet volume', t: '13:05', day: 'Today', back: 'Before Night' },
  { p: 'os-snowfall', n: 'Snowfall', t: '09:12', day: 'Today', back: 'Before Droplet volume' },
  { p: 'os-springy-apps', n: 'Springy apps', t: '21:40', day: 'Yesterday', back: 'Before Snowfall' },
  { p: 'os-warm-paper', n: 'Warm paper', t: '18:03', day: 'Yesterday', back: 'Before Springy apps' },
  { p: 'os-easy-swipe-back', n: 'Easy swipe back', t: '17:51', day: 'Yesterday', back: 'Before Warm paper' },
  { p: 'os-calm-phone', n: 'Calm Phone', t: '11:20', day: '19 December', back: 'Before Easy swipe back' },
  { p: 'os-home', n: 'Violet as it came', t: '16:00', day: '14 December', back: 'Before Calm Phone' },
]
const N7 = PAST.length - 1
const DAYS7 = PAST.reduce((d, m, i) => { const l = d.at(-1); l && l.day === m.day ? l.at.push(i) : d.push({ day: m.day, at: [i] }); return d }, [])
const shade = '<i class="sh"></i>'
const goBack = `<div class="foot">${key7(`${I7('undo', 21)}<span data-go>Go back to this</span>`, 'dark', 'data-back7')}</div>`
const wrapT = (inner, title = 'Time Machine') => `${disc7('left', 'l', 'aria-label="Back"')}<h1 class="head">${title}</h1>${inner}${goBack}`
const keyOf = (r, i) => { const k = r.querySelector('[data-back7]'), now = i === 0; if (k._now === now) return; k._now = now; k.classList.toggle('dark', !now); k.classList.toggle('off', now); k.querySelector('[data-go]').textContent = now ? 'This is now' : 'Go back to this'; k.querySelector('.i').style.display = now ? 'none' : '' }
// one value for where we are, under a finger, a wheel or the keys
const ride = (r, zones, draw, start = 2, o = {}) => { const s = spring7(start, draw, o.resp || .46, o.damp || .84), soft = (v) => (v < 0 ? v * .32 : v > N7 ? N7 + (v - N7) * .32 : v)
  zones.forEach(([el, vert, unit, dir = 1]) => { let from = 0; finger7(el, { down: () => { from = s.v; return true }, move: (dx, dy) => s.hold(soft(from + (dir * (vert ? dy : dx)) / unit)), end: (vx, vy) => { const v = (dir * (vert ? vy : vx)) / unit; s.to(clamp(Math.round(s.v + v * .17), 0, N7), clamp(v, -14, 14)) }, tap: (x, y) => { const i = o.tap?.(el, x, y, s); if (i !== undefined && i !== null) s.to(clamp(i, 0, N7)) } }) })
  const f = r.querySelector('[data-focus]'); f?.addEventListener('keydown', (e) => { const d = { ArrowUp: -1, ArrowLeft: 1, ArrowDown: 1, ArrowRight: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); s.to(clamp(Math.round(s.goal) + d, 0, N7)) } }); r.host7 = s; draw(start, 0); return s }

const T7 = {
  wheel: () => ({ html: wrapT(`<div class="well7" aria-hidden="true">${PAST.map((m) => `<div class="tp7">${pic(m.p, 156)}${shade}</div>`).join('')}</div><div class="wh77" data-focus tabindex="0" role="slider" aria-label="Changes"><i class="sel77"></i>${PAST.map((m, i) => `<div class="wr77"><span>${m.n}</span><em>${i ? (m.day === 'Today' ? m.t : m.day === 'Yesterday' ? 'Yesterday ' + m.t : m.day.replace(' December', ' Dec')) : 'Now'}</em></div>`).join('')}</div>`),
    life: (r) => { const cards = [...r.querySelectorAll('.tp7')], rows = [...r.querySelectorAll('.wr77')]; let at = -1
      const draw = (v) => { cards.forEach((c, i) => { const d = i - v; if (d < -1.02 || d > 4.6) return (c.style.visibility = 'hidden'); c.style.visibility = ''; c.style.zIndex = 60 - i; const sh = c.lastElementChild; if (d < 0) { const q = -d; c.style.transform = `translateY(${(q * q * 190 + q * 220).toFixed(1)}px) scale(${(1 + q * .08).toFixed(4)})`; sh.style.opacity = 0 } else { const k = .885 ** d, y = -(1 - .8 ** d) * 104; c.style.transform = `translateY(${(y - (1 - k) * 12).toFixed(1)}px) scale(${k.toFixed(4)})`; sh.style.opacity = (1 - .62 ** d) * .9 } })
        rows.forEach((w, i) => { const d = i - v, a = Math.abs(d); if (a > 2.6) return (w.style.visibility = 'hidden'); w.style.visibility = ''; const th = d * .42; w.style.transform = `translateY(${(Math.sin(th) * 108).toFixed(1)}px) scale(${mix(1, .95, clamp(a, 0, 1)).toFixed(3)}, ${(mix(1, .95, clamp(a, 0, 1)) * Math.cos(th * .8)).toFixed(3)})`; w.style.opacity = clamp(1.05 - a * .4, 0, 1) }); const i = clamp(Math.round(v), 0, N7); if (i !== at) { at = i; keyOf(r, i) } }
      ride(r, [[r.querySelector('.wh77'), true, 45, -1], [r.querySelector('.well7'), true, 130, 1]], draw, 2, { tap: (el, x, y, s) => (el.className === 'wh77' ? Math.round(s.v + (y - 96) / 45) : Math.round(s.v) + (y < 58 ? 1 : 0)) }) } }),
}
/* ------------------------------------------------------------------ the question before it, floating: 8 from the left, the right and below */
const ASK7 = (o = {}) => `<div class="veil7"></div><div class="pop8 ${o.cls || ''}"><h2 class="h17">Go back to yesterday, 18:03?</h2><p>Four changes go: Night, Droplet volume, Snowfall and Springy apps. Photos, notes and apps stay, and you can come back to now.</p><div class="keys">${key7(`${I7('undo', 21)}Go back`, 'dark')}${key7('Not now')}</div></div>`
// a corner, enlarged four times: the glass, the pop-up, its key. What lies between them is the gap; it has to be even
const corner8 = (root) => { root.adoptedStyleSheets = [sheet7]; const K = 4.4, sup = (cx, cy, a, b, n, k = 90) => Array.from({ length: k + 1 }, (_, i) => { const t = (i / k) * Math.PI / 2, c = Math.max(0, Math.cos(t)), s = Math.max(0, Math.sin(t)); return [cx + a * c ** (2 / n), cy + b * s ** (2 / n)] })
  const draw = (shapes) => { const S = 74, W = S * K; let h = `<rect width="${W}" height="${W}" fill="#000"/>`; shapes.forEach(([inset, rx, ry, n, fill, top]) => { const e = S - inset, p = sup(e - rx, e - ry, rx, ry, n).map(([x, y]) => `${(x * K).toFixed(1)} ${(y * K).toFixed(1)}`).join('L'); h += `<path d="M0 ${top * K}L${(e * K).toFixed(1)} ${top * K}L${p}L0 ${(e * K).toFixed(1)}Z" fill="${fill}"/>` }); return `<svg viewBox="0 0 ${W} ${W}" width="${W}" height="${W}" aria-hidden="true">${h}</svg>` }
  root.innerHTML = `<div class="corn8"><div><h2>Before</h2>${draw([[2, 48, 48, 2.64, '#8d8d8d', 0], [2, 62, 62, 2.64, '#fff', 0], [14, 38, 30, 2.38, '#000', 14]])}<p>The gap round the key ran from 7 to 15.</p></div><div><h2>Now</h2>${draw([[2, 49.5, 49.5, 2.64, '#8d8d8d', 0], [10, 39.3, 39.3, 2.64, '#fff', 0], [18, 29.2, 29.2, 2.64, '#000', 14]])}<p>8 everywhere. Each corner is the one outside it less the gap, as in Apple’s sheets.</p></div></div>` }
const time7 = (k) => (root) => { const S = T7[k](); mountDev(root, S.html, { dark: true, top: true }); S.life(root) }
