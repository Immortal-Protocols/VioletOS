// The soft edges once more: half as far as they reached, and a third as strong before what stands there. And what a page looks like behind a box.
const EDGE23 = {
  half: { RUN: 20, SHARE: [[0, 0], [4, .004], [8, .018], [12, .04], [16, .07], [20, .11], [24, .165], [28, .24], [33, .355], [38, .48], [44, .62], [50, .735], [58, .835], [68, .9], [82, .94], [108, .965]], FOCUS: [[.354, 0, 9], [1.11, 9, 25], [2.23, 25, 38], [3.87, 38, 74]] },
  under: { RUN: 6, SHARE: [[0, 0], [6, .02], [14, .11], [22, .22], [32, .38], [44, .56], [56, .72], [68, .84], [80, .91], [94, .955]], FOCUS: [[.354, 0, 6], [1.11, 6, 18], [2.23, 18, 34], [3.87, 34, 66]] },
  paler: { RUN: 20, SHARE: [[0, 0], [6, .012], [12, .05], [20, .13], [30, .27], [40, .44], [52, .62], [64, .77], [78, .88], [92, .94], [108, .97]], FOCUS: [] },
}
const edge23 = (kind, host, side, bar, ground, page) => {
  const { RUN, SHARE, FOCUS } = EDGE23[kind], high = side === 'head' ? bar + RUN : 800 - bar + RUN, top = side === 'head' ? 0 : 800 - high, e = document.createElement('div'), dir = side === 'head' ? 'to top' : 'to bottom', pc = (u) => (100 * Math.min(1, u / high)).toFixed(2) + '%', again = []
  e.className = 'ed22'; e.style.cssText = `top:${top}px;height:${high}px`
  for (const [r, a, b] of FOCUS) {
    const i = document.createElement('i'), m = `linear-gradient(${dir}, transparent ${pc(a)}, #000 ${pc(b)})`, c = page.cloneNode(true); c.inert = true; again.push(c)
    i.style.cssText = `overflow:hidden;background:rgb(${ground});mask-image:${m};-webkit-mask-image:${m}`; i.innerHTML = `<i style="position:absolute;left:0;top:${-top}px;width:360px;height:800px;filter:blur(${r}px)"></i>`; i.firstChild.append(c); e.append(i)
  }
  const g = document.createElement('i'); g.style.background = `linear-gradient(${dir}, ${SHARE.map(([u, s]) => `rgb(${ground} / ${s}) ${pc(u)}`).join(', ')})`; e.append(g); host.append(e)
  return (gone) => { const v = smooth19(0, 16, gone); for (const i of e.children) i.style.opacity = v.toFixed(3); for (const c of again) c.style.transform = page.style.transform }
}
const soft23 = (kind) => (root) => {
  const [a, b] = beside22(root, 2), ends = []
  const make = (r, dark) => {
    const page = document.createElement('div'); page.className = 'pg22e'
    const p = phone23(r, { page: '<i hidden></i>', dark }); p.dev.classList.toggle('dk22', dark); p.s.insertBefore(page, p.s.firstChild); p.s.style.background = dark ? '#000' : '#fff'
    const under = dark ? 88 : 148, first = dark ? 112 : 168; let high = 0
    if (dark) { let y = first; page.innerHTML = TALK22.map(([w, t]) => `<div class="tk22 ${w}">${t}</div>`).join(''); setTimeout(() => { for (const e of page.children) { e.style.top = y + 'px'; y += e.offsetHeight + (e.classList.contains('me') ? 20 : 24) } high = y; edges() }, 30) } else { page.innerHTML = light22(); [...page.children].forEach((e) => (e.style.top = parseFloat(e.style.top) + first - 112 + 'px')); high = first + 4 * 417; setTimeout(() => edges(), 30) }
    const edges = () => { const g = dark ? '0 0 0' : '255 255 255'; head = edge23(kind, layer, 'head', under, g, page); foot = edge23(kind, layer, 'foot', bar, g, page); s.set(s.off) }
    page.style.height = '2400px'; const bar = dark ? 680 : 732, layer = document.createElement('div'); layer.style.cssText = 'position:absolute;inset:0;pointer-events:none'; p.s.insertBefore(layer, page.nextSibling)
    let head = () => 0, foot = () => 0; const most = () => Math.max(0, high - bar + 24)
    const top = document.createElement('div'); top.style.cssText = 'position:absolute;inset:0;pointer-events:none;color:' + (dark ? '#fff' : '#000')
    top.innerHTML = `<span class="kd22" style="left:12px;top:44px">${dark ? sg12('left', 20) : '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="6.5" y="3" width="11" height="18" rx="3"/><path d="M10.800 6h2.400"/></svg>'}</span><span class="kd22" style="left:304px;top:44px">${sg12('plus', 20)}</span><div class="tl22" style="top:55px">${dark ? 'Tide Table' : 'App Store'}</div>` + (dark ? `<div class="fd22e">Ask Violet<div class="r"><span>${sg12('plus', 20)}</span><em>6.2 Sol</em><em>Medium</em><span class="go">${sg12('up', 20)}</span></div></div>` : `<div class="hd23r"><span>${sg12('search', 20)}</span><b class="on">Games</b><b>Tools</b><b>Media</b><b>Other</b></div><div class="ft22" style="background:#000;color:#fff;justify-content:center">Make an app</div>`)
    p.s.insertBefore(top, layer.nextSibling); const s = scroll22(p, page, { max: most, move: (o) => { head(o); foot(most() - o) } })
    ends.push(loop22(r, async (t) => { await s.to(dark ? 210 : 260, 2.2); await t.wait(1); await s.to(dark ? 430 : 720, 2.4); await t.wait(1.2); await s.to(0, 1.6) }, { first: 1.6, again: 1.2 })); return p
  }
  make(a, false); make(b, true); return () => ends.forEach((f) => f())
}
/* a box that asks, over a page with a picture and a black key: the page goes out of focus as far as the box has come (its blur gets wider, it is never a sharp page with a soft one over it), and black on it gets calm */
const box23 = (how) => (root) => {
  const p = phone23(root, { page: `<div class="un23"><img src="${HERE23}page.webp" alt=""><i class="cv23"></i></div><div class="sd23"></div>` }), un = p.s.querySelector('.un23'), sd = p.s.querySelector('.sd23'), cover = p.s.querySelector('.cv23'); lines23(p.s)
  const ask = document.createElement('div'); ask.className = 'ak23'; ask.innerHTML = `<h3>Delete Arrakis?</h3><p>What you saved in it goes with it.</p><div class="k"><button>Keep</button><button>Delete</button></div>`; p.s.append(ask)
  const open = document.createElement('button'); open.className = 'op23'; open.setAttribute('aria-label', 'Delete it'); open.style.cssText = 'left:12px;top:600px;width:72px'; p.s.append(open)
  const m = moves22({ k: 0 }, (m) => { const k = clamp(m.k, 0, 1); ask.style.transform = `translateY(${((1 - m.k) * 232).toFixed(2)}px)`; cover.style.top = (576 + 24 + (1 - m.k) * 232).toFixed(1) + 'px'; ask.style.visibility = m.k > .002 ? 'visible' : 'hidden'; un.style.filter = how === 'soft' && k > .002 ? `blur(${(12 * k).toFixed(2)}px)` : 'none'; sd.style.background = how === 'soft' ? '#c0c0c0' : '#000'; sd.style.opacity = (how === 'soft' ? .406 * k : .2 * k).toFixed(3) }).fine('k')
  const up = () => m.to({ k: 1 }, [.36, 1]), down = () => m.to({ k: 0 }, [.3, 1]); open.addEventListener('click', up); ask.querySelectorAll('button').forEach((b) => b.addEventListener('click', down)); sd.style.pointerEvents = 'none'
  p.s.addEventListener('pointerdown', (e) => { if (m.at.k && !e.composedPath().includes(ask)) down() })
  if (still) up(); return loop22(root, async (t) => { await t.tap(p, 40, 630); up(); await t.wait(2.2); await t.tap(p, 98, 760); down() }, { first: 1, again: 1.4 })
}
