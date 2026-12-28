// Version 12, law L2: words. They come one at a time, softly, each where it will stay. Every word that is said, heard, dictated or written goes through words12().
'use strict'

/* ================================================================== THE NUMBERS */
const WORDS12 = {
  BLUR: 6, LOW: 4, IN: 360, EASE: 'cubic-bezier(.2,.8,.2,1)', // one word: from nothing, 6 blurred and 4 lower, to its place (ms)
  EVERY: 55, MANY: 8, HURRY: 24, // the next one begins this much later; with more than 8 waiting, this much (ms)
  VOICE: 3.1, //                    said aloud: so many words a second, long ones longer
  LINE: [.42, 1], //                a new line pushes the ones before it up, all together
  OUT: 180, //                      they leave together (ms)
  UNSURE: .45, SURE: 200, //        heard, not yet sure; and how long it takes to get full (ms)
  SIZES: { talk: [28, 34, 300, -.02], chat: [16, 24, 400, -.008], name: [17, 22, 400, -.012], text: [14, 20, 400, -.006] }, // size, line, weight, tracking
}

/* ================================================================== THE MATHS: where each word stands, known before it is seen */
const ruler12 = document.createElement('canvas').getContext('2d')
const wide12 = (t, [size, , weight, track]) => { ruler12.font = `${weight} ${size}px Inter, system-ui, sans-serif`; ruler12.letterSpacing = (track * size).toFixed(3) + 'px'; return ruler12.measureText(t).width }
/** Words → lines no wider than w: [{ t, x, line, w }]. align 'mid': a line whose words are all known stands in the middle. at: where the first word may begin (after what was there before) */
const lay12 = (words, w, kind, align = 'left', at = { x: 0, line: 0 }) => { const K = WORDS12.SIZES[kind], gap = wide12('a b', K) - wide12('ab', K), out = []; let x = at.x, line = at.line; for (const t of words) { if (t === '\n') { x = 0; line++; continue } const ww = wide12(t, K); if (x > 0 && x + ww > w) { x = 0; line++ } out.push({ t, x, line, w: ww }); x += ww + gap }
  if (align === 'mid') { const L = {}; for (const o of out) (L[o.line] ||= []).push(o); for (const l of Object.values(L)) { const last = l.at(-1), all = last.x + last.w; for (const o of l) o.x += (w - all) / 2 } } return { words: out, end: { x: Math.max(0, x), line }, gap } }

/* ================================================================== THE WORDS */
/** A place for words. o: { w, kind: 'talk' | 'chat' | 'name' | 'text', align: 'left' | 'mid', rows: how many lines are to be seen (more push the first ones up), slow: 1 is the law, 4 four times as slow, onrows(n), onword(i) } */
const words12 = (host, o = {}) => { const N = WORDS12, kind = o.kind || 'chat', K = N.SIZES[kind], W = o.w || 304, slow = () => o.slow || 1, box = document.createElement('div'); box.className = 'zwords ' + kind; box.style.width = W + 'px'; host.append(box); let list = [], end = { x: 0, line: 0 }, rows = 0, run = 0
  const m = live12({ y: 0 }, ({ y }) => (box.style.transform = y ? `translateY(${y.toFixed(2)}px)` : '')), lines = () => (list.length ? Math.max(...list.filter((x) => x.el).map((x) => x.line), 0) + 1 : 0)
  const count = (quick) => { const n = lines(); if (n === rows) return; rows = n; o.onrows?.(n); if (o.rows) { const y = -Math.max(0, n - o.rows) * K[1]; quick ? m.set({ y }) : m.to({ y }, N.LINE); list.forEach((x) => { if (x.el) { const gone = x.line < n - o.rows; if (gone !== !!x.gone) { x.gone = gone; x.el.animate([{ opacity: gone ? 1 : 0, filter: `blur(${gone ? 0 : 4}px)` }, { opacity: gone ? 0 : 1, filter: `blur(${gone ? 4 : 0}px)` }], { duration: 260, fill: 'forwards' }) } } }) } }
  const show = (x, quick) => { const e = document.createElement('span'); e.textContent = x.t; e.style.left = x.x.toFixed(2) + 'px'; e.style.top = x.line * K[1] + 'px'; if (x.cls) e.className = x.cls; e.style.opacity = x.sure === false ? N.UNSURE : 1; x.el = e; box.append(e); if (!quick && !still) e.animate([{ opacity: 0, filter: `blur(${N.BLUR}px)`, transform: `translateY(${N.LOW}px)` }, { opacity: x.sure === false ? N.UNSURE : 1, filter: 'blur(0px)', transform: 'none' }], { duration: N.IN * slow(), easing: N.EASE }); count(quick); o.onword?.(x) }
  const api = { box, get list() { return list }, get end() { return end }, get rows() { return rows }, line: K[1], m,
    /** They come. every: ms from one to the next ('voice': as they are said); sure: false for what is only heard so far. Resolves with true when the last one is there, false when something stopped them */
    async say(text, { every, sure = true, quick = false, cls = '', wait = 0 } = {}) { if (!face12) await fonts12; const me = ++run, laid = lay12(text.trim().split(/\s+/), W, kind, o.align, { x: end.x, line: end.line }), more = laid.words.map((x) => ({ ...x, sure, cls })); end = laid.end; list.push(...more); if (quick || still) { more.forEach((x) => show(x, true)); return true } if (wait) await sleep12(wait); for (let i = 0; i < more.length; i++) { if (me !== run) return false; show(more[i]); const t = every === 'voice' ? 1000 / N.VOICE * (.55 + more[i].t.length / 9) + (/[.,?!]$/.test(more[i].t) ? 190 : 0) : every ?? (more.length - i > N.MANY ? N.HURRY : N.EVERY); await sleep12(t * slow()) } return me === run },
    /** What was unsure is sure now */
    sure(from = 0) { list.slice(from).forEach((x) => { if (x.sure === false && x.el) { x.sure = true; x.el.style.transition = `opacity ${N.SURE}ms ease-out`; x.el.style.opacity = 1 } }) },
    /** The word turns out to be another one: it changes in place; those after it, still unsure, make room */
    fix(i, t) { const x = list[i]; if (!x?.el) return; const old = x.el, d = wide12(t, K) - x.w; x.t = t; x.w += d; list.slice(i + 1).forEach((y) => { if (y.line === x.line) { y.x += d; if (y.el) y.el.style.left = y.x.toFixed(2) + 'px' } }); if (end.line === x.line) end = { ...end, x: end.x + d }; old.animate([{ filter: 'blur(0px)' }, { opacity: 0, filter: `blur(${N.BLUR}px)` }], { duration: 200, fill: 'forwards' }).finished.then(() => old.remove(), () => {}); show(x); o.onword?.(list.at(-1)) },
    /** Those not there yet do not come; those on their way go again */
    hush() { run++; const now = list.filter((x) => x.el); list.filter((x) => x.el && x.el.getAnimations().some((a) => a.currentTime < N.IN * .5)).forEach((x) => { x.out = 1; x.el.animate([{ opacity: 0, filter: `blur(${N.BLUR}px)` }], { duration: N.OUT, fill: 'forwards' }).finished.then(() => x.el.remove(), () => {}) }); list = now.filter((x) => !x.out); const l = list.at(-1); end = l ? { x: l.x + l.w + 6, line: l.line } : { x: 0, line: 0 } },
    /** They leave, all together, or only those from the i-th on */
    async leave(from = 0, ms = N.OUT) { run++; const l = list.splice(from), last = list.at(-1); end = last ? { x: last.x + last.w + (wide12('a b', K) - wide12('ab', K)), line: last.line } : { x: 0, line: 0 }; const a = l.filter((x) => x.el).map((x) => (still ? (x.el.remove(), 0) : x.el.animate([{ opacity: getComputedStyle(x.el).opacity, filter: 'blur(0px)' }, { opacity: 0, filter: `blur(${N.BLUR}px)` }], { duration: ms * slow(), easing: 'ease-in', fill: 'forwards' }).finished.then(() => x.el.remove(), () => x.el.remove()))); await Promise.all(a); if (!list.length) { rows = 0; if (o.rows) m.set({ y: 0 }); o.onrows?.(0) } else count() },
    clear() { run++; list.forEach((x) => x.el?.remove()); list = []; end = { x: 0, line: 0 }; rows = 0; m.set({ y: 0 }) }, text: () => list.filter((x) => x.el).map((x) => x.t).join(' ') }
  return api }
/** Waits as long as the piece is alive; a piece that rests does not go on in the dark */
const sleep12 = (ms) => new Promise((ok) => setTimeout(ok, ms / (window.slow12 || 1)))
