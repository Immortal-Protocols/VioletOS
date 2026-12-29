// Version 11: sliders one feels. Three of them: A is soft (it gives and swings), B is heavy (a fader: friction, a hard stop), C is springy
// (a comb: the teeth are bent down and ring out). First the numbers, then the maths without anything of a page in it, then the drawing.
// Lengths are points on the 360 × 800 screen, times seconds, speeds points a second. A spring is [response, damping ratio], as Apple writes it:
// the pull is (2π / response)², a damping of 1 does not swing.
'use strict'

/* ================================================================== THE NUMBERS */
const SL11 = {
  // the box: always the box of what stands beside it. h high, r its corner (as it looks), words begin at `at`, the number ends `end` before the right side
  BOX: { row: { h: 60, r: 23, at: 20, end: 20 }, card: { h: 66, r: 27, at: 33, end: 20 } }, // row: a page of Settings; card: in the liquid (at: the middle of its sign)
  LEAST: 20, //            the full part at 0: its left end with the grip on it
  STEPS: 15, //            the volume's own steps; the brightness has none
  A: {
    DIP: 2, //             the box gives this much under the finger …
    DIP_WIDE: 44, //       … as a bell, this far to each side
    SQUEEZE: .015, //      while it is held, all of it is this much smaller
    TOUCH: [.16, .86], //  how it gives when the finger lands (90 % of it after 90 ms), and how it comes back
    GRIP: [20, 28], //     the line on its end: how high, at rest and held (3 wide, 10 before the end)
    GRIP_FREE: [3, 7], //  nearer than 3 to the name or the number it is not to be seen, from 7 on it is all there: letters are never crossed
    END_ROUND: 6, //       the corners of the end that moves
    BOW: 9, //             the most its end bows out …
    BOW_SPEED: .013, //    … for each point a second it moves
    BOW_BACK: [.28, .45], // and how it swings back when the finger stops: over once, then still
    NOTCH: .82, //         a step holds it: 0 not at all, 1 altogether. At .82 a finger pulls 5 to 6 points before it goes over
    OVER: [.11, .72], //   how it goes over
    GIVE: 14, //           pulled past an end the box gets longer there, never more than this … (9 in the edge, so that 20 stay to the glass; 5 in a page)
    GIVE_THIN: .25, //     … and a quarter of that thinner
    GIVE_BACK: [.34, .4], // let go
    BUMP: 210, //          a key at the end: this fast it is thrown against it
    THROW: .13, //         let go while moving: it runs on as far as it would in this time
    SETTLE: [.36, .9], //  and comes to rest
  },
  B: {
    BLOCK: 44, //          the block: this wide, 4 smaller than the box on every side, so its corner is the box's less 4
    WAY: 6, //             the groove it runs in
    MASS: [.13, 1], //     it hangs on the finger by this: it follows a moment later and never overtakes
    LEAN: 5, //            the most it leans, in points at its upper side …
    LEAN_SPEED: .008, //   … for each point a second
    LEAN_BACK: [.2, .75],
    FRICTION: .16, //      let go it slides on and is slowed down: after this time a third of its speed is left. No spring, it just stops
    STOP: .011, //         thrown against an end the whole box is knocked this far for each point a second …
    STOP_MOST: 5, //       … at most
    STOP_BACK: [.16, .5],
    PRESS: [.14, .9], //   held: its three lines move together
  },
  C: {
    TEETH: 15, TOOTH: 5, HIGH: 30, // how many, how wide, how high
    REACH: 17, //          a finger bends the teeth this far to each side of it (a bell)
    DOWN: .62, //          right under it a tooth is this much shorter
    AWAY: 7, //            and pushed this far along
    RING: [.3, .2], //     let go of by the finger it rings out: three or four swings
    PLUCK: 9, //           a key plucks the tooth it reaches
  },
  // a choice (Light | Dark): the same box, and what is chosen is filled as in a slider. The end that goes ahead is quicker than the one behind
  CHOICE: { AHEAD: [.26, .86], BEHIND: [.4, .88], BOW: 7, BOW_SPEED: .011 },
  // what does not move for those who asked for less motion: nothing but the level
}

/* ================================================================== THE MATHS */
const clamp11 = (v, a, b) => Math.min(b, Math.max(a, v)), bell11 = (u) => Math.exp(-2 * u * u)
/** One value on a spring, solved exactly: v where it is, to where it goes, s how fast. */
const val11 = (v = 0) => ({ v, to: v, s: 0 })
const moving11 = (m) => m.v !== m.to || m.s !== 0
const swing11 = (m, [response, damping], dt, near = .003) => { const w = (2 * Math.PI) / response, a = w * damping, d = m.v - m.to, e = Math.exp(-a * dt); let x, v
  if (damping < 1) { const b = w * Math.sqrt(1 - damping * damping), c = (m.s + a * d) / b, S = Math.sin(b * dt), C = Math.cos(b * dt); x = d * C + c * S; v = (c * b - a * d) * C - (a * c + d * b) * S } else { const c = m.s + w * d; x = d + c * dt; v = c - w * x }
  m.v = m.to + x * e; m.s = v * e; if (Math.abs(m.v - m.to) < near && Math.abs(m.s) < near * 12) { m.v = m.to; m.s = 0 } }
/** Past an end: x points pulled become this many, never more than `room`. */
const give11 = (x, room) => (x * room * .55) / (room + .55 * Math.abs(x))
/** A step holds what passes it: `x` and the answer in points, `step` the way between two of them, `hold` from 0 to 1. */
const notch11 = (x, step, hold) => x - (hold * step / (2 * Math.PI)) * Math.sin((2 * Math.PI * x) / step)

/** What a slider is, whatever it looks like. way: how many points from 0 to 1. steps: 0 none. room: how far the box may give.
 *  down(x), pull(x), up(speed), key(±1), tap(x); step(dt) is one frame; click(kind) is called where the phone is to be felt: 'tick', 'end'. */
const weight11 = (kind, { way = 256, steps = 0, room = SL11.A.GIVE, level = 0, still = false, click = () => {} } = {}) => { const N = SL11[kind], gap = steps ? way / steps : 0
  const o = { kind, way, held: val11(0), end: val11(level * way), bow: val11(0), give: val11(0), lean: val11(0), knock: val11(0), at: 0, finger: null, teeth: kind === 'C' ? Array.from({ length: N.TEETH }, () => ({ down: val11(0), away: val11(0) })) : [], slide: 0 }
  let was = o.end.v, n = steps ? Math.round(level * steps) : -1, from = 0, x0 = 0
  const tick = (x) => { if (!steps) return; const k = clamp11(Math.round(x / gap), 0, steps); if (k !== n) { n = k; click(k === 0 || k === steps ? 'end' : 'tick') } }, rest = (x) => (steps ? clamp11(Math.round(x / gap), 0, steps) * gap : clamp11(x, 0, way))
  o.level = () => clamp11((steps ? n * gap : o.end.to) / way, 0, 1)
  o.down = (x) => { o.finger = x; o.at = x; x0 = x; from = o.end.to; o.held.to = 1; o.slide = 0 }
  o.pull = (x) => { const all = from + x - x0, in_ = clamp11(all, 0, way); o.finger = x; o.at = x; tick(in_)
    if (kind === 'A') { o.end.to = steps ? notch11(in_, gap, N.NOTCH) : in_; if (!steps) { o.end.v = in_; o.end.s = 0 } o.give.v = o.give.to = still ? 0 : give11(all - in_, room); o.give.s = 0 } else o.end.to = in_; o.goal = in_ }
  // let go: A runs on and settles, B slides until its friction stops it, C stays
  o.up = (speed = 0) => { const x = o.goal ?? o.end.to; o.finger = null; o.held.to = 0; o.goal = undefined
    if (kind === 'B') { o.end.to = o.end.v; o.slide = clamp11(speed, -2600, 2600) } else { const all = x + (kind === 'A' ? speed * N.THROW : 0), in_ = clamp11(all, 0, way); if (kind === 'A') { o.give.to = 0; if (all !== in_ && x > 0 && x < way && !still) o.give.s = clamp11(speed * .22, -260, 260) } o.end.to = rest(in_); tick(o.end.to) } }
  o.tap = (x) => { o.end.to = rest(clamp11(x, 0, way)); tick(o.end.to); if (kind === 'C') o.pluck(Math.round(o.end.to / way * (N.TEETH - 1))) }
  // a key goes one step; at the end there is none, and it is thrown against it
  o.key = (d) => { const by = steps ? gap : way / 16, x = rest(o.end.to) + d * by, out = x > way + .5 || x < -.5; o.at = d > 0 ? way : 0; o.slide = 0; if (!out) { o.end.to = clamp11(x, 0, way); tick(o.end.to); if (kind === 'C') o.pluck(Math.round(o.end.to / way * N.TEETH) - (d > 0 ? 1 : 0)) } else { click('end'); if (still) return false; if (kind === 'A') o.give.s = d * N.BUMP; if (kind === 'B') o.knock.s = d * 150; if (kind === 'C') o.teeth.forEach((t, i) => (t.away.s = d * 60 * (i / N.TEETH))) } return !out }
  o.pluck = (i) => { const t = o.teeth[clamp11(i, 0, o.teeth.length - 1)]; if (t && !still) t.down.s = N.PLUCK }
  o.set = (v) => { const x = v * way; if (Math.abs(x - o.end.to) > .5) { o.end.to = x; n = steps ? Math.round(v * steps) : -1; o.slide = 0 } }
  /** One frame. Returns whether anything still moves. */
  o.step = (dt) => { const S = SL11
    if (still) { for (const k of ['held', 'end']) { o[k].v = o[k].to; o[k].s = 0 } o.bow.v = o.give.v = o.lean.v = o.knock.v = 0; o.give.to = 0; if (o.slide) { o.slide = 0; o.end.to = rest(o.end.to); o.end.v = o.end.to } return false }
    if (kind === 'A') { swing11(o.held, N.TOUCH, dt); swing11(o.end, o.finger !== null ? N.OVER : N.SETTLE, dt, .02); if (o.finger === null) swing11(o.give, N.GIVE_BACK, dt, .04); const speed = (o.end.v - was) / dt; o.bow.to = Math.abs(speed) < 14 ? 0 : clamp11(speed * N.BOW_SPEED, -N.BOW, N.BOW); swing11(o.bow, N.BOW_BACK, dt, .03) }
    if (kind === 'B') { swing11(o.held, N.PRESS, dt)
      if (o.slide) { o.slide *= Math.exp(-dt / N.FRICTION); o.end.v += o.slide * dt; if (o.end.v <= 0 || o.end.v >= way) { o.knock.s += clamp11(o.slide * N.STOP, -N.STOP_MOST, N.STOP_MOST) * 40; o.end.v = clamp11(o.end.v, 0, way); o.slide = 0; click('end') } o.end.to = o.end.v; o.end.s = 0; tick(o.end.v); if (Math.abs(o.slide) < 24) { o.slide = 0; o.end.to = rest(o.end.v) } } else swing11(o.end, N.MASS, dt, .02)
      const speed = (o.end.v - was) / dt; o.lean.to = Math.abs(speed) < 10 ? 0 : clamp11(speed * N.LEAN_SPEED, -N.LEAN, N.LEAN); swing11(o.lean, N.LEAN_BACK, dt, .02); swing11(o.knock, N.STOP_BACK, dt, .03) }
    if (kind === 'C') { swing11(o.held, S.A.TOUCH, dt); swing11(o.end, [.1, 1], dt, .02); const speed = (o.end.v - was) / dt, dir = Math.abs(speed) < 8 ? 0 : Math.sign(speed); o.teeth.forEach((t, i) => { const x = (i + .5) / N.TEETH * way, near = o.finger !== null ? bell11((clamp11(o.end.v, 0, way) - x) / N.REACH) : 0; t.down.to = near * N.DOWN; t.away.to = near * dir * N.AWAY; const s = near > .05 ? [.09, .9] : N.RING; swing11(t.down, s, dt, .002); swing11(t.away, s, dt, .02) }) }
    was = o.end.v; return o.finger !== null || !!o.slide || [o.held, o.end, o.bow, o.give, o.lean, o.knock, ...o.teeth.flatMap((t) => [t.down, t.away])].some(moving11) }
  return o }

/** The outline of the box as points: corners as Apple bends them (a superellipse of 2.64), and it gives way under a finger: `dip` deep at `at`. */
const outline11 = (x, y, w, h, r, dip = 0, at = 0) => { const R = Math.min(r * 1.268, w / 2, h / 2), p = [], give = (px) => dip * bell11((px - at) / SL11.A.DIP_WIDE), add = (px, py) => p.push([px, py + give(px) * (1 - (py - y) / h)]), K = 9, q = (t) => Math.abs(t) ** (2 / 2.64)
  for (const [cx, cy, a] of [[x + R, y + R, 2], [x + w - R, y + R, 3], [x + w - R, y + h - R, 0], [x + R, y + h - R, 1]]) { for (let i = 0; i <= K; i++) { const t = (a + i / K) * Math.PI / 2, c = Math.cos(t), s = Math.sin(t); add(cx + R * Math.sign(c) * q(c), cy + R * Math.sign(s) * q(s)) } if (a === 2 && dip) for (let i = 1; i < 16; i++) add(x + R + (w - 2 * R) * i / 16, y) } return p }
/** The full part: from left of the box to `e`, its end upright, its corners round, bowed by `bow`. The box cuts the rest of it. */
const full11 = (y, h, e, bow, dip = 0, at = 0, round = SL11.A.END_ROUND) => { const p = [[-60, y - 20], [e - round, y - 20]], g = dip * bell11((e - at) / SL11.A.DIP_WIDE), top = y + g, H = h - g, add = (px, py) => { const u = (py - top) / H * 2 - 1; p.push([px + bow * (1 - u * u), py]) }
  for (let i = 0; i <= 5; i++) { const t = (i / 5) * Math.PI / 2; add(e - round + round * Math.sin(t), top + round - round * Math.cos(t)) } for (let i = 1; i < 10; i++) add(e, top + round + (H - 2 * round) * i / 10); for (let i = 0; i <= 5; i++) { const t = (i / 5) * Math.PI / 2; add(e - round + round * Math.cos(t), top + H - round + round * Math.sin(t)) } p.push([e - round, y + h + 20], [-60, y + h + 20]); return p }
const path11 = (p) => 'M' + p.map(([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`).join('L') + 'Z'

/* ================================================================== THE DRAWING. An svg: sharp at any size, two layers of ink, the full part cuts the second one */
let sl11n = 0
/** `el` becomes a slider. o: { kind: 'A'|'B'|'C', box: 'row'|'card', name, icon, get(), set(v), steps, room, give(x) (what it hangs in goes along) }. Values are 0 to 1 */
const slider11 = (el, o) => { const B = SL11.BOX[o.box || 'row'], kind = o.kind || 'A', id = 'sl' + ++sl11n, W = o.w || 344, H = B.h, mid = H / 2, icon = o.icon && I7(o.icon, 20, 1.7), left = o.name ? B.at : B.at - 10
  const words = `${icon ? `<svg x="${left}" y="${mid - 10}" width="20" height="20" viewBox="0 0 24 24" class="i11">${P7[o.icon]}</svg>` : `<text x="${left}" y="${mid + 5}">${o.name}</text>`}<text class="n11" x="${W - B.end}" y="${mid + 5}" text-anchor="end"></text>`, room11 = icon ? left + 20 : left + (o.nameW || 74), a = room11 + 18, b = W - B.end - 40
  el.classList.add('sl11', 'k' + kind); el.style.height = H + 'px'; el.setAttribute('role', 'slider'); el.setAttribute('aria-label', o.name || o.label || ''); el.tabIndex = 0
  el.innerHTML = `<svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" aria-hidden="true"><defs><clipPath id="${id}b"><path/></clipPath><clipPath id="${id}f"><path/></clipPath></defs><path class="box"/>${kind === 'A' ? `<g class="ink">${words}</g><g clip-path="url(#${id}b)"><g clip-path="url(#${id}f)"><rect class="ful" x="-40" y="-20" width="${W + 80}" height="${H + 40}"/><g class="inv">${words}</g><line class="grp" stroke-width="3" stroke-linecap="round"/></g></g>` : kind === 'B' ? `<g class="ink">${words}</g><line class="way" stroke-linecap="round" stroke-width="${SL11.B.WAY}"/><line class="wfl" stroke-linecap="round" stroke-width="${SL11.B.WAY}"/><g class="blk"><path/><line/><line/><line/></g>` : `<g class="ink">${words}</g>${'<line class="tth" stroke-linecap="round"/>'.repeat(SL11.C.TEETH)}`}</svg>`
  const $ = (q) => el.querySelector(q), svg = el.firstElementChild, box = $('.box'), cb = $(`#${id}b path`), cf = $(`#${id}f path`), nums = [...el.querySelectorAll('.n11')], calm = matchMedia('(prefers-reduced-motion: reduce)').matches, way = kind === 'A' ? W - SL11.LEAST : kind === 'B' ? b - a - SL11.B.BLOCK : b - a
  const m = weight11(kind, { way, steps: o.steps || 0, room: o.room ?? 14, level: o.get(), still: calm, click: (k) => o.click?.(k) }); let raf = 0, last = 0, told = '', seen = null
  const paint = () => { const lv = m.end.v / way, share = o.steps ? m.level() : clamp11(lv, 0, 1), num = String(o.show ? o.show(share) : Math.round(share * 100)); if (num !== told) { told = num; seen = null; nums.forEach((t) => (t.textContent = num)); el.setAttribute('aria-valuenow', num) } const N = SL11[kind], k = m.held.v
    if (kind === 'A') { const g = m.give.v, thin = Math.abs(g) * N.GIVE_THIN, s = 1 - N.SQUEEZE * k, w = W * s + Math.abs(g), x = (W - W * s) / 2 + Math.min(g, 0), h = H * s - thin, y = (H - h) / 2, dip = N.DIP * k, at = m.at, e = x + Math.min(w, (SL11.LEAST + m.end.v) * s + Math.max(g, 0) + (m.end.v >= way - .01 ? Math.abs(m.bow.v) + 9 : 0)), shape = path11(outline11(x, y, w, h, B.r, dip, at)); box.setAttribute('d', shape); cb.setAttribute('d', shape); cf.setAttribute('d', path11(full11(y, h, m.end.v >= way - .01 && !g && !k ? W + 30 : e, m.bow.v, dip, at)))
      const gh = N.GRIP[0] + (N.GRIP[1] - N.GRIP[0]) * k, gx = Math.min(e, x + w) - 10 + m.bow.v * .8, l = $('.grp'); l.setAttribute('x1', gx); l.setAttribute('x2', gx); l.setAttribute('y1', mid - gh / 2 + 1.5); l.setAttribute('y2', mid + gh / 2 - 1.5); if (!seen) seen = [...el.querySelectorAll('.inv text, .inv .i11')].map((e) => { const b = e.tagName === 'svg' ? { x: +e.getAttribute('x'), width: 20 } : e.getBBox(); return [b.x, b.x + b.width] }); const far = Math.min(...seen.map(([u, v]) => (gx < u ? u - gx : Math.max(0, gx - v)))); l.style.opacity = (.5 * clamp11((far - N.GRIP_FREE[0]) / (N.GRIP_FREE[1] - N.GRIP_FREE[0]), 0, 1)).toFixed(3); o.give?.(g) }
    if (kind === 'B') { const q = m.knock.v, bx = a + m.end.v + q, w = SL11.B.BLOCK, r = B.r - 4, L = m.lean.v; box.setAttribute('d', path11(outline11(q * .6, 0, W, H, B.r))); const y1 = $('.way'), y2 = $('.wfl'); for (const [l, u, v] of [[y1, a, b], [y2, a, Math.max(a, bx + 6)]]) { l.setAttribute('x1', u + 3); l.setAttribute('x2', Math.max(u + 3, v - 3)); l.setAttribute('y1', mid); l.setAttribute('y2', mid) }
      const c = $('.blk'); c.setAttribute('transform', `translate(${bx.toFixed(2)} 0)`); c.children[0].setAttribute('d', path11(outline11(0, 4, w, H - 8, r).map(([x, y]) => [x + L * (1 - 2 * (y - 4) / (H - 8)), y]))); [-1, 0, 1].forEach((i) => { const l = c.children[2 + i], x = w / 2 + i * (6 - 2 * k), hh = 7 + k * 2; l.setAttribute('x1', x + L * .24); l.setAttribute('x2', x - L * .24); l.setAttribute('y1', mid - hh); l.setAttribute('y2', mid + hh) }); o.give?.(q) }
    if (kind === 'C') { box.setAttribute('d', path11(outline11(0, 0, W, H, B.r))); const T = N.TEETH, on = o.steps ? m.level() * T : clamp11(lv, 0, 1) * T; el.querySelectorAll('.tth').forEach((l, i) => { const t = m.teeth[i], x = a + (i + .5) / T * way, foot = mid + N.HIGH / 2 - N.TOOTH / 2, high = (N.HIGH - N.TOOTH) * (1 - t.down.v); l.setAttribute('x1', x.toFixed(2)); l.setAttribute('x2', (x + t.away.v).toFixed(2)); l.setAttribute('y1', foot); l.setAttribute('y2', (foot - high).toFixed(2)); l.style.strokeWidth = N.TOOTH; l.classList.toggle('on', i < Math.round(on)) }) } }
  const tell = () => { const v = o.steps ? m.level() : clamp11(m.end.to / way, 0, 1); if (Math.abs(v - o.get()) > .0005) o.set(v) }
  const frame = (now) => { raf = 0; const dt = clamp11((now - last) / 1000, .001, .034); last = now; const go = m.step(dt); paint(); if (m.slide) tell(); if (go) raf = requestAnimationFrame(frame); else tell() }, wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  el.addEventListener('pointerdown', (e) => { if (e.button) return; e.stopPropagation(); const r = svg.getBoundingClientRect(), k = r.width / W || 1, lx = (c) => (c - r.left) / k, off = kind === 'A' ? SL11.LEAST - 10 : kind === 'B' ? a + SL11.B.BLOCK / 2 : a, x0 = lx(e.clientX); let on = false, v = 0, px = x0, t = performance.now(); try { el.setPointerCapture(e.pointerId) } catch {} m.down(x0); wake()
    const mv = (o_) => { const x = lx(o_.clientX), now = performance.now(); if (!on && Math.abs(x - x0) < 3) return; if (!on) { on = true; m.down(x0 + Math.sign(x - x0) * 3) } v = v * .55 + ((x - px) / Math.max(.004, (now - t) / 1000)) * .45; px = x; t = now; m.pull(x); tell(); wake() }
    const up = (o_) => { el.removeEventListener('pointermove', mv); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); if (performance.now() - t > 80) v = 0; if (on) m.up(v); else { m.up(0); m.tap(lx(o_.clientX) - off) } tell(); wake() }
    el.addEventListener('pointermove', mv); el.addEventListener('pointerup', up); el.addEventListener('pointercancel', up) })
  el.addEventListener('keydown', (e) => { const d = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); m.key(d); tell(); wake() } })
  document.fonts.ready.then(() => { seen = null; paint() }); paint(); const api = { m, wake, key: (d) => { const r = m.key(d); tell(); wake(); return r }, sync: () => { if (m.finger === null) { m.set(o.get()); wake() } }, down: (x) => { m.down(x); wake() }, pull: (x) => { m.pull(x); tell(); wake() }, up: (v) => { m.up(v); tell(); wake() } }; el._sl = api; return api }

/** A choice of two or three in one box. o: { list, get(), set(i), name }. A finger can push the filled part; it goes where it is nearest */
const choice11 = (el, o) => { const B = SL11.BOX.row, C = SL11.CHOICE, W = o.w || 344, H = B.h, n = o.list.length, cw = W / n, id = 'ch' + ++sl11n, shape = path11(outline11(0, 0, W, H, B.r)), words = o.list.map((t, i) => `<text x="${(i + .5) * cw}" y="${H / 2 + 5}" text-anchor="middle">${t}</text>`).join('')
  el.classList.add('sl11', 'ch11'); el.style.height = H + 'px'; el.setAttribute('role', 'radiogroup'); el.setAttribute('aria-label', o.name || ''); el.innerHTML = `<svg viewBox="0 0 ${W} ${H}" width="${W}" height="${H}" aria-hidden="true"><defs><clipPath id="${id}b"><path d="${shape}"/></clipPath><clipPath id="${id}f"><path/></clipPath></defs><path class="box" d="${shape}"/><g class="ink sft">${words}</g><g clip-path="url(#${id}b)"><g clip-path="url(#${id}f)"><rect class="ful" x="-40" y="-20" width="${W + 80}" height="${H + 40}"/><g class="inv">${words}</g></g></g></svg>${o.list.map((t, i) => `<button role="radio" aria-label="${t}" style="left:${i * cw}px;width:${cw}px"></button>`).join('')}`
  const cut = el.querySelector(`#${id}f path`), keys = [...el.querySelectorAll('button')], calm = matchMedia('(prefers-reduced-motion: reduce)').matches, a = val11(o.get() * cw), b = val11((o.get() + 1) * cw), ba = val11(0), bb = val11(0); let raf = 0, last = 0, pa = a.v, pb = b.v, at = o.get(), held = false
  const paint = () => { const L = a.v < .6 ? -60 : a.v, R = b.v > W - .6 ? W + 60 : b.v, r = SL11.A.END_ROUND, q = (x, bow, dir) => { const p = [], add = (dx, y) => { const u = y / H * 2 - 1; p.push([x + dir * dx + bow * (1 - u * u), y]) }; for (let i = 0; i <= 5; i++) { const t = i / 5 * Math.PI / 2; add(-r + r * Math.sin(t), r - r * Math.cos(t)) } for (let i = 1; i < 10; i++) add(0, r + (H - 2 * r) * i / 10); for (let i = 0; i <= 5; i++) { const t = i / 5 * Math.PI / 2; add(-r + r * Math.cos(t), H - r + r * Math.sin(t)) } return p }; cut.setAttribute('d', path11([...q(R, bb.v, 1), ...q(L, ba.v, -1).reverse()])) }
  const frame = (now) => { raf = 0; const dt = clamp11((now - last) / 1000, .001, .034); last = now; if (calm) { a.v = a.to; b.v = b.to; a.s = b.s = 0 } else { const right = b.to + a.to > a.v + b.v, [f, g] = right ? [b, a] : [a, b]; if (!held) { swing11(f, C.AHEAD, dt, .05); swing11(g, C.BEHIND, dt, .05) } const bow = (v) => (Math.abs(v) < 14 ? 0 : clamp11(v * C.BOW_SPEED, -C.BOW, C.BOW)); ba.to = bow((a.v - pa) / dt); bb.to = bow((b.v - pb) / dt); swing11(ba, SL11.A.BOW_BACK, dt, .03); swing11(bb, SL11.A.BOW_BACK, dt, .03) } pa = a.v; pb = b.v; paint(); if (held || [a, b, ba, bb].some(moving11)) raf = requestAnimationFrame(frame) }, wake = () => { if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame) } }
  const show = (i) => { at = i; a.to = i * cw; b.to = (i + 1) * cw; keys.forEach((k, j) => { k.setAttribute('aria-checked', j === i); k.tabIndex = j === i ? 0 : -1 }); wake() }, go = (i, e) => { show(i); if (o.get() !== i) o.set(i, e) }
  keys.forEach((k, i) => k.addEventListener('click', (e) => { if (el._was) return; go(i, e) })); el.addEventListener('keydown', (e) => { const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (d) { e.preventDefault(); e.stopPropagation(); const i = clamp11(at + d, 0, n - 1); go(i, { currentTarget: keys[i] }); keys[i].focus() } })
  el.addEventListener('pointerdown', (e) => { if (e.button) return; const r = el.getBoundingClientRect(), k = r.width / W || 1, x0 = e.clientX, from = at * cw; let on = false; if ((x0 - r.left) / k < from || (x0 - r.left) / k > from + cw) return; const mv = (q) => { const dx = (q.clientX - x0) / k; if (!on && Math.abs(dx) < 4) return; if (!on) { on = held = true; try { el.setPointerCapture(e.pointerId) } catch {} } const x = clamp11(from + dx, 0, W - cw); a.v = a.to = x; b.v = b.to = x + cw; a.s = b.s = 0; wake() }, up = () => { el.removeEventListener('pointermove', mv); removeEventListener('pointerup', up, true); removeEventListener('pointercancel', up, true); if (!on) return; held = false; el._was = 1; setTimeout(() => (el._was = 0), 50); const i = Math.round(a.v / cw); go(i, { currentTarget: keys[i] }) }; el.addEventListener('pointermove', mv); addEventListener('pointerup', up, true); addEventListener('pointercancel', up, true) })
  show(o.get()); paint(); const api = { sync: () => { if (o.get() !== at) show(o.get()) } }; el._sl = api; return api }
