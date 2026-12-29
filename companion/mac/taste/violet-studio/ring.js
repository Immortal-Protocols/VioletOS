// A copy of os/ring.js as a plain script, so the canvas opens from the disk (a module cannot). Remake: sed 's/^export //' ../../os/ring.js > ring.js
// The agent's ring, as the Mac companion draws it (round 40; the owner: "make the agent look like the agent in the Mac
// companion app on the phone too, but make the ring on mobile larger"). Ported line for line from RingEngine in
// companion/mac/VioletAgent/Ring.swift (VioletOS), itself from ring() in violet-site/src/osagent.js: the same seed and
// grains. Dust on a circle, dense on the line and thinning away from it, each grain on its own slow orbit; it breathes on
// two slow rhythms; a voice runs round both sides from the top; thinking, three comets chase round; loading, one arc
// sweeps and stretches. Modes blend over about 0.4 s, so nothing in it ever jumps.
//
// createRing(canvas, { points, colour }) → { set(mode), push(level), start(), stop() }
// modes: idle · listen · think · speak · build · load · hand
// hand (round 41, the owner: "the animation next to Hand to agent is too fast; do another custom animation for it"): the ring
// inside a key that hands work over. One soft, bright arc goes round once every 2.6 s, its ends fading over a third of
// a turn; the rest of the ring rests at a quarter of its light; it turns slowly and breathes. Nothing jumps or flickers.
const TAU = Math.PI * 2;

function ringEngine(points = 90) {
  let state = (points * 7 + 3) >>> 0;
  const rnd = () => { state = (state + 0x6d2b79f5) >>> 0; let x = Math.imul(state ^ (state >>> 15), 1 | state); x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x; return ((x ^ (x >>> 14)) >>> 0) / 4294967296; };
  const grains = [];
  for (let i = 0; i < Math.floor(points * 3.4); i++) {
    const stray = rnd() < 0.2;
    const o = stray ? (rnd() < 0.72 ? 1 : -0.7) * (0.07 + rnd() ** 2 * 0.3) : (rnd() + rnd() + rnd() - 1.5) * 0.085;
    const a = rnd() * TAU, s = 0.55 + rnd() ** 2 * 1.3, v = (0.35 + rnd() * 0.9) * (rnd() < 0.85 ? 1 : -0.5), ph = rnd() * TAU, k = 0.35 + rnd() * 0.9;
    grains.push({ a, o, s, v, ph, k, faint: stray ? 0.55 : 1, rate: 0.7 + 0.9 * Math.abs(ph % 1), extra: false });
  }
  // finer dust close to the line that gathers in while it thinks or listens
  for (let i = 0; i < Math.floor(points * 2.4); i++) {
    const o = (rnd() + rnd() + rnd() - 1.5) * 0.06, ph = rnd() * TAU;
    grains.push({ a: rnd() * TAU, o, s: 0.4 + rnd() ** 2 * 0.9, v: 0.3 + rnd() * 0.8, ph, k: 0.4 + rnd() * 0.9, faint: 1, rate: 0.7 + 0.9 * rnd(), extra: true });
  }
  let mode = 'idle', level = 0, eased = 0, spin = 0, acc = 0, t = 0, thinkMix = 0, idleMix = 1, spinRate = 0.2, joinMix = 0, loadMix = 0, handMix = 0, head = 0;
  const history = new Array(40).fill(0);
  const past = (u) => { const n = history.length, back = Math.min(n - 1, Math.max(0, Math.round(u * (n - 1)))); return history[(head - 1 - back + 2 * n) % n]; };
  return {
    set(m) { mode = m; }, get mode() { return mode; },
    push(l) { level = Math.max(level, Math.max(0, Math.min(1, l))); },
    step(dt) {
      dt = Math.min(0.05, Math.max(0, dt)); t += dt;
      eased += (level - eased) * (1 - Math.exp(-dt * (level > eased ? 14 : 4.5)));
      level *= Math.exp(-dt * 2.6);
      acc += dt; while (acc > 1 / 60) { history[head] = eased; head = (head + 1) % history.length; acc -= 1 / 60; }
      const blend = 1 - Math.exp(-dt * 5), thinking = mode === 'think' || mode === 'build';
      thinkMix += ((thinking ? 1 : 0) - thinkMix) * blend;
      idleMix += ((mode === 'idle' ? 1 : 0) - idleMix) * blend;
      loadMix += ((mode === 'load' ? 1 : 0) - loadMix) * blend;
      handMix += ((mode === 'hand' ? 1 : 0) - handMix) * blend;
      const wantJoin = mode === 'think' || mode === 'listen' || mode === 'build' || mode === 'load' ? 1 : 0;
      joinMix += (wantJoin - joinMix) * (1 - Math.exp(-dt * (wantJoin > joinMix ? 3 : 2)));
      const wantSpin = thinking ? 1.3 : mode === 'hand' ? 0.12 : mode === 'idle' || mode === 'load' ? 0.25 : 0.45 + eased * 1.2;
      spinRate += (wantSpin - spinRate) * blend; spin += dt * spinRate;
    },
    /** g: a 2D context; cx, cy, size in its pixels; grain scales the dots (the Mac draws 1.45); fine scales them all */
    draw(g, cx, cy, size, colour, { alpha = 1, grain = 1.45, fine = 1 } = {}) {
      const breathe = 1 + 0.028 * Math.sin(t * 0.82) + 0.011 * Math.sin(t * 1.93 + 1.3);
      const R = size * 0.33 * (1 + 0.08 * eased) * breathe, px = Math.max(1, (size / 170) * grain) * fine;
      const heads = [0, 1, 2].map((k) => t * 2.6 + (k * TAU) / 3), every = size < 48 ? 2 : 1;
      g.fillStyle = colour;
      for (let i = 0; i < grains.length; i++) {
        const d = grains[i];
        if (d.extra && (joinMix < 0.01 || i % every !== 0)) continue;
        const a = d.a + spin * d.v * 0.5, c = Math.cos(a), s = Math.sin(a), from = Math.abs(Math.atan2(c, -s)) / Math.PI;
        const L = past(from) * (1 - thinkMix) * (d.extra ? 0.45 : 1);
        let near = 0;
        if (thinkMix > 0.001) { for (const h of heads) { const behind = (((h - a) % TAU) + TAU) % TAU, n = behind < Math.PI ? Math.exp(-behind * 1.25) : Math.exp(-((TAU - behind) ** 2) * 22); near = Math.max(near, n); } near *= thinkMix; }
        const breath = 0.02 * Math.sin(t * 1.3 * d.rate + d.ph) + 0.008 * Math.sin(t * 0.6 + d.ph * 2), wave = 0.016 * Math.sin(3 * a - t * 2.2) * thinkMix;
        let gather = 1 - 0.6 * near + 0.2 * thinkMix * (1 - near), lit = 0;
        if (loadMix > 0.001) { const hd = t * 3.6 + 0.7 * Math.sin(t * 2.1), len = 1.25 + 0.95 * Math.sin(t * 2.1 + 1.4), behind = (((hd - a) % TAU) + TAU) % TAU; if (behind <= len) lit += Math.min(1, behind / 0.1) * Math.min(1, (len - behind) / 0.4) * loadMix; }
        if (handMix > 0.001) { // the calm arc of a key: once round every 2.6 s, ends fading over a third of a turn
          const hd = (t * TAU) / 2.6, behind = (((hd - a) % TAU) + TAU) % TAU, len = 2.1, edge = TAU / 3;
          if (behind <= len) { const u = behind / len, s1 = Math.min(1, behind / (edge * 0.35)), s2 = Math.min(1, (len - behind) / edge); lit += s1 * s2 * s2 * (3 - 2 * s2) * handMix * (0.85 + 0.15 * Math.cos(u * Math.PI)); }
        }
        const other = loadMix + handMix * 0.85, on = lit / Math.max(other, 0.001);
        gather = gather * (1 - other) + (1.3 - 1.05 * on) * other;
        const r = R * (1 + d.o * gather * (1 + 2.4 * L * d.k + 0.5 * eased) + 0.18 * L + breath + wave);
        const sz = Math.min(px * 2.6, px * d.s * (0.85 + 0.28 * L + 0.45 * near + 0.35 * on * other) * (1 + 0.06 * Math.sin(t * 1.1 * d.rate + d.ph)));
        const quiet = 0.8 + 0.2 * L - 0.08 * idleMix;
        let base = quiet * (1 - thinkMix) + (0.28 + (0.72 * near) / Math.max(thinkMix, 0.001)) * thinkMix;
        base = base * (1 - other) + (0.12 + 0.88 * on) * other;
        const shimmer = 0.94 + 0.06 * Math.sin(t * 0.9 * d.rate + d.ph * 3), join = d.extra ? joinMix * 0.85 : 1;
        const op = alpha * Math.min(1, base * shimmer * (d.faint < 1 ? 0.7 : 1) * (1 - Math.min(0.45, Math.abs(d.o) * 1.2))) * join;
        if (op <= 0.004) continue;
        g.globalAlpha = op; g.beginPath(); g.arc(cx + Math.cos(a) * r, cy + Math.sin(a) * r, sz / 2, 0, TAU); g.fill();
      }
      g.globalAlpha = 1;
    },
  };
}

/** The ring on a canvas, sized by its box (CSS), drawn in the canvas's own colour (currentColor). */
function createRing(canvas, { points = 90, engine = null } = {}) {
  const e = engine || ringEngine(points), g = canvas.getContext('2d');
  let raf = 0, last = 0, still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const frame = (now) => {
    const w = canvas.clientWidth, h = canvas.clientHeight, dpr = Math.min(3, devicePixelRatio || 1);
    if (!w || !h) { raf = requestAnimationFrame(frame); return; }
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) { canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr); }
    e.step(last ? (now - last) / 1000 : 1 / 60); last = now;
    const side = Math.min(w, h), fine = side <= 44 ? 0.8 : Math.min(1, 0.8 + (0.2 * (side - 44)) / 46);
    g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, w, h);
    e.draw(g, w / 2, h / 2, side, getComputedStyle(canvas).color, { fine, grain: side <= 48 ? 2.1 : 1.45 }); // (a small ring on a phone's pixels: heavier grains, so it weighs what the Mac's does)
    raf = still && e.mode === 'idle' ? 0 : requestAnimationFrame(frame);
  };
  return {
    engine: e,
    set(m) { e.set(m); if (!raf) { last = 0; raf = requestAnimationFrame(frame); } },
    push(l) { e.push(l); },
    start() { if (!raf) { last = 0; raf = requestAnimationFrame(frame); } },
    stop() { cancelAnimationFrame(raf); raf = 0; },
    form() {}, resize() {}, // (the figures of os/orb.js have a form and a size; the ring is always the ring and sizes by its box)
  };
}

/** <os-ring mode="idle|listen|think|speak|build|load">: the ring as a mark, e.g. beside "Hand to agent" (round 40: "there
 *  should be our ring icon we use for the companion app, and the agent that animates, next to it"). It draws in its
 *  currentColor and runs only while it is on the page. */
if (typeof customElements !== 'undefined' && !customElements.get('os-ring')) customElements.define('os-ring', class extends HTMLElement {
  static observedAttributes = ['mode'];
  connectedCallback() {
    if (!this.firstChild) { this.style.display ||= 'inline-block'; const c = document.createElement('canvas'); c.setAttribute('aria-hidden', 'true'); c.style.cssText = 'display:block;width:100%;height:100%;color:inherit'; this.append(c); this.r = createRing(c, { points: Number(this.getAttribute('points')) || 90 }); }
    this.r.set(this.getAttribute('mode') || 'idle'); this.r.start();
  }
  disconnectedCallback() { this.r?.stop(); }
  attributeChangedCallback() { this.r?.set(this.getAttribute('mode') || 'idle'); }
});
