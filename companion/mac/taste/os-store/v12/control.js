// Version 12: the control center (324 to 328). A sheet of the liquid (edge.js), black, under the finger while it is pulled. Violet stands first.
'use strict'

/* ================================================================== THE NUMBERS of 324 (points on the glass) */
const CC12 = { // as the phone has it (apps/open/topedge/src/panel.rs)
  X: 26, W: 308, //     all of it stands 26 in from the glass's sides
  RING: { SIZE: 164, Y: 106 }, // her ring's box; the ring itself has a radius of 54: from 52 to 160, 18 under the camera
  LINE: 173, SMALL: 197, // what she does, 17/22; the second line 14/20
  KEYS: { Y: 232, H: 52, GAP: 4 }, // Talk and Write, 152 wide each
  ROUND: { Y: 300, S: 56 }, // five of them, 7 apart
  SLIDERS: 372, SLIDER: 66, BETWEEN: 4, // light and sound; 4 between things of a kind
  ROW: 66, AFTER: 12, FOOT: 14, // under them what goes on: music, a timer
}
SL11.BOX.v12 = { h: 66, r: 27, at: 33, end: 20 } // the slider of version 11, as in the volume
const SWS12 = [['wifi', 'Wi-Fi'], ['bluetooth', 'Bluetooth'], ['night', 'Night light'], ['quiet', 'Quiet'], ['dark', 'Dark pages']]
/** A round key that is on (white, its sign filled) or off */
const sw12 = (b, on, name) => { b.setAttribute('aria-pressed', !!on); b.classList.toggle('w', !!on); swap12(b, sg12(name, 25, !!on), { from: .8 }) }
const slider12 = (el, { icon, get, set, steps = 0, w = 308 }) => { P7['z' + icon] = SG12[icon].s; return slider11(el, { kind: 'A', box: 'v12', w, icon: 'z' + icon, label: icon, steps, room: 9, get, set }) }
/** What the phone has: one state in each phone, wherever it is shown */
const state12 = (p) => (p.st ||= { wifi: 1, bluetooth: 0, night: 0, quiet: 0, dark: 0, sun: .72, sound: 6 / 15, play: 1, busy: .64 })

const CONTROL12 = {
  /* ------------------------------------------------------------------ 324: Violet first */
  first(p, o = {}) { const C = CC12, st = state12(p), W = C.W, x0 = C.X, music = o.music !== false, yS = C.SLIDERS, yR = yS + 2 * C.SLIDER + C.BETWEEN + C.AFTER, h = (music ? yR + C.ROW : yR - C.AFTER) + C.FOOT, kw = (W - C.KEYS.GAP) / 2
    return { size: 'sheet', h, html: `<div data-p="ring" style="left:98px;top:${C.RING.Y - 82}px;width:164px;height:164px"><button class="zcr" aria-label="Talk to Violet"></button></div><div data-p="words" style="left:${x0}px;width:${W}px;top:${C.LINE}px;text-align:center"><div class="z17" data-l1 style="display:grid"></div><div class="z2 zn" data-l2 style="margin-top:2px;height:20px;display:grid"></div></div>
      <div data-p="keys" style="left:${x0}px;width:${W}px;top:${C.KEYS.Y}px;height:52px"><button class="zk w h52" data-talk style="position:absolute;left:0;width:${kw}px"></button><button class="zk h52" data-write style="position:absolute;right:0;width:${kw}px"><span class="zf">${sg12('write', 21)}Write</span></button></div>
      <div data-p="round" class="zrow5" style="left:${x0}px;width:${W}px;top:${C.ROUND.Y}px">${SWS12.map(([k, n]) => `<button class="zk r56" data-sw="${k}" aria-label="${n}"></button>`).join('')}</div>
      ${music ? `<div data-p="music" class="zmus" style="left:${x0}px;width:${W}px;top:${yR}px">${M7('music', 30)}<span class="zw"><span>Tin roof</span><span>Side A</span></span><button class="zk r44 no" data-play aria-label="Pause"></button><button class="zk r44 no" data-next aria-label="Next">${sg12('next', 23)}</button></div>` : ''}
      <div data-p="s1" style="left:${x0}px;width:${W}px;top:${yS}px" data-sun></div><div data-p="s2" style="left:${x0}px;width:${W}px;top:${yS + C.SLIDER + C.BETWEEN}px" data-sound></div>`,
      // the ring comes out of the camera while the sheet comes down
      shape: (c, q) => { const r = c?.querySelector('[data-p="ring"]'); if (r) { const u = ramp12(q, .12, .9); r.style.transform = `translateY(${(-90 * (1 - u)).toFixed(1)}px) scale(${mix(.16, 1, u).toFixed(3)})` } },
      life: (c, e) => ccLife12(p, c, e, st) } },
}
/** Everything in the control center that can be touched does what it says */
const ccLife12 = (p, c, e, st) => { const $ = (q) => c.querySelector(q), n = night12(p), l1 = $('[data-l1]'), l2 = $('[data-l2]'), talk = $('[data-talk]'); let mode = st.busy ? 'work' : 'idle', run = 0
  const ring = ringIn12($('[data-p="ring"]'), 164), lines = (a, b) => { swap12(l1, a, { from: .96, ms: 260 }); swap12(l2, b, { from: .96, ms: 260 }) }, key = (on) => swap12(talk, `<span class="zf">${sg12(on ? 'stop' : 'voice', 22)}${on ? 'Stop' : 'Talk'}</span>`, { from: .9 })
  const show = () => { if (mode === 'work') { ring.mode('work'); lines('Making Tide Table', `${Math.round(st.busy * 100)} %, 2 minutes left`) } else if (mode === 'idle') { ring.mode('idle'); lines('What should we make?', '') } key(mode === 'listen' || mode === 'speak') }; show()
  // talking right here: what is heard comes word by word where her line stands
  const listen = async () => { const me = ++run; mode = 'listen'; ring.mode('listen'); ring.voice = VOICE12.you; key(true); await go12([l1, l2], 140); if (me !== run) return; l1.innerHTML = l2.innerHTML = ''; l1.style.opacity = l2.style.opacity = 1; for (const x of [l1, l2]) x.getAnimations().forEach((a) => a.cancel()); const w = words12(l1, { w: 308, kind: 'name', align: 'mid' }); await sleep12(500); if (me !== run) return; await w.say('How is my tide table coming along?', { every: 'voice' }); if (me !== run) return; await sleep12(500); if (me !== run) return; mode = 'speak'; ring.mode('speak'); ring.voice = VOICE12.her; await w.leave(); if (me !== run) return; await w.say('It draws the curve now. Two minutes.', { every: 'voice' }); await sleep12(900); if (me === run) rest() }
  const rest = () => { run++; ring.voice = null; mode = st.busy ? 'work' : 'idle'; l1.innerHTML = l2.innerHTML = ''; show() }
  press12(talk, { tap: () => (mode === 'listen' || mode === 'speak' ? rest() : listen()) }); press12($('.zcr'), { tap: () => talk.click?.() || (mode === 'listen' || mode === 'speak' ? rest() : listen()), ground: document.createElement('i'), down: () => ring.press(1), up: () => ring.press(0) }); press12($('[data-write]'), { tap: () => write12(p, $('[data-p="keys"]')) })
  switches12(c, p, st, () => $('[data-p="round"]'))
  if ($('[data-play]')) musicLife12(c, st)
  const dim = (p.dim12 ||= (() => { const i = document.createElement('i'); i.className = 'zdim'; p.s.append(i); return i })()), light = () => (dim.style.opacity = (.62 * (1 - st.sun) ** 1.5).toFixed(3)); slider12($('[data-sun]'), { icon: 'sun', get: () => st.sun, set: (v) => { st.sun = v; light() } }); slider12($('[data-sound]'), { icon: 'sound', steps: 15, get: () => st.sound, set: (v) => (st.sound = v) }) }
/** Violet's ring inside a box of s points; r.press(1) under a finger */
const ringIn12 = (host, s, { grow = 14 } = {}) => { const cv = document.createElement('canvas'), g = cv.getContext('2d'), e = ringOf11(9), B = s * 2; cv.className = 'zrin'; cv.style.cssText = `position:absolute;left:${-s / 2}px;top:${-s / 2}px;width:${B}px;height:${B}px;pointer-events:none`; host.prepend(cv); const m = live12({ p: 0 }, () => {}), r = { e, voice: null, mode: (k) => e.set(k), press: (v) => m.to({ p: v }, v ? TOUCH12.IN : TOUCH12.BACK), size: s, colour: null }; loop7(cv, (t, dt) => { if (r.voice) e.push(r.voice(t)); e.step(dt); const d = Math.min(3, devicePixelRatio || 1), px = Math.round(B * d); if (cv.width !== px) cv.width = cv.height = px; g.setTransform(d, 0, 0, d, 0, 0); g.clearRect(0, 0, B, B); paint11r(g, e, B / 2, B / 2, r.size + grow * m.p, r.colour || getComputedStyle(host).color) }); return r }
/** Write: the two keys become one field (L3); what is typed goes to Violet */
const write12 = (p, host) => { if (host._w) return; host._w = 1; const [a, b] = host.children, W = 308, f = document.createElement('div'); f.className = 'zwf'; f.innerHTML = `<div class="h"></div><i class="zcar"></i><button class="zk w r44" aria-label="Send"></button>`; host.append(f); const go = f.querySelector('button'), car = f.querySelector('.zcar'), w = words12(f.querySelector('.h'), { w: 224, kind: 'chat' }); go.innerHTML = ''; swap12(go, sg12('x', 21)); let t = '', open = 1; const m = live12({ x: 156, w: 152 }, (q) => { f.style.transform = `translateX(${q.x.toFixed(1)}px)`; f.style.width = q.w.toFixed(1) + 'px'; const u = clamp((q.w - 152) / 156, 0, 1); a.style.opacity = 1 - ramp12(u, 0, .4); b.style.opacity = 0; f.style.opacity = 1; go.style.opacity = ramp12(u, .5, 1).toFixed(3) }); m.draw(); m.to({ x: 0 }, SHAPE12.PLACE); m.to({ w: W }, SHAPE12.SIZE)
  const put = (v) => { t = v; w.clear(); if (t) w.say(t, { quick: true }); const l = w.list.at(-1); car.style.transform = `translateX(${l ? l.x + l.w + 1 : 0}px)`; swap12(go, sg12(t ? 'up' : 'x', 21)) }, shut = () => { if (!open) return; open = 0; p.s.removeEventListener('keydown', key); m.to({ x: 156 }, SHAPE12.PLACE); m.to({ w: 152 }, SHAPE12.SIZE); m.rest(() => { f.remove(); a.style.opacity = b.style.opacity = ''; host._w = 0 }) }, key = (e) => { if (e.metaKey || e.ctrlKey) return; if (e.key === 'Escape' || e.key === 'Enter') { e.preventDefault(); return shut() } if (e.key === 'Backspace') { e.preventDefault(); return put(t.slice(0, -1)) } if (e.key.length === 1) { e.preventDefault(); if (wide12(t + e.key, WORDS12.SIZES.chat) < 224) put(t + e.key) } }; p.s.addEventListener('keydown', key); p.s.focus({ preventScroll: true }); press12(go, { tap: shut }); put('') }

/** 324, in a phone: Home, and a hand that pulls the edge down */
const control12 = (what) => (root) => { const p = phone12(root, home12(), { dark: false, edge: { pull: () => CONTROL12[what](p) } }), e = p.edge, open = () => e.now && e.size === 'sheet'; homeOpens12(p); p.dev.go12 = { p, e, open: () => e.show(CONTROL12[what](p)) }
  play12(root, p.dev, async (w, h) => { await h.drag(e.grip, [180, 360], .55, { from: [180, 20] }); await w(1.5); await h.tap(p.$('[data-sw="bluetooth"]')); await w(.5); await h.tap(p.$('[data-sw="night"]')); await w(1.7); await h.tap(p.$('[data-sw="dark"]')); await w(1.4); await h.tap(p.$('[data-talk]')); await w(6.6); await h.tap(p.$('[data-sw="night"]')); await w(1.2); await h.drag(e.grip, [180, 250], .4, { from: [180, 500], thrown: true }); await w(1.4); const st = state12(p); st.bluetooth = 0; dark12(p, false); await w(1) }, { reset: () => { e.hide(); night12(p).set(false); Object.assign(state12(p), { bluetooth: 0, quiet: 0 }); dark12(p, false) } }) }
