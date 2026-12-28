// The soft edges: what scrolls goes out of sight under what stands at the head and at the foot. Three ways, each over a light page and over hers.
const EDGE22 = {
  RUN: 40, //                                                             so far before a bar it begins
  SOFT: [[0, 0], [6, .005], [12, .02], [18, .055], [24, .11], [30, .175], [36, .25], [44, .36], [52, .47], [60, .57], [68, .66], [76, .74], [84, .81], [92, .86], [104, .92], [116, .96], [128, .98]],
  IOS: [[0, 0], [6, .005], [12, .02], [18, .05], [24, .1], [30, .15], [36, .22], [44, .31], [52, .4], [60, .46], [68, .51], [76, .56], [84, .6], [92, .64], [116, .7]], // as measured on iOS 27
  ONLY: [[0, 0], [12, .04], [24, .15], [36, .31], [48, .5], [60, .68], [72, .82], [84, .92], [96, .97], [108, 1]],
  /* four pictures of the page, each further out of focus than the last, each coming in over the one before it */
  FOCUS: [[.354, 0, 10.6], [1.11, 10.6, 27.3], [2.23, 27.3, 47.8], [3.87, 47.8, 80]],
}
/** side: 'head' (what stands there ends at bar) or 'foot' (it begins there); page: the element that scrolls. → lay(gone): so much of the page has gone under it */
const edge22 = (kind, host, side, bar, ground, page) => {
  const E = EDGE22, high = side === 'head' ? bar + E.RUN : 800 - bar + E.RUN, top = side === 'head' ? 0 : 800 - high, e = document.createElement('div'), dir = side === 'head' ? 'to top' : 'to bottom', pc = (u) => (100 * Math.min(1, u / high)).toFixed(2) + '%', again = []
  e.className = 'ed22'; e.style.cssText = `top:${top}px;height:${high}px`
  for (const [r, a, b] of kind === 'only' ? [] : E.FOCUS) {
    const i = document.createElement('i'), m = `linear-gradient(${dir}, transparent ${pc(a)}, #000 ${pc(b)})`, c = page.cloneNode(true); c.inert = true; again.push(c)
    i.style.cssText = `overflow:hidden;background:rgb(${ground});mask-image:${m};-webkit-mask-image:${m}`; i.innerHTML = `<i style="position:absolute;left:0;top:${-top}px;width:360px;height:800px;filter:blur(${r}px)"></i>`; i.firstChild.append(c); e.append(i)
  }
  const g = document.createElement('i'); g.style.background = `linear-gradient(${dir}, ${(kind === 'ios' ? E.IOS : kind === 'only' ? E.ONLY : E.SOFT).map(([u, s]) => `rgb(${ground} / ${s}) ${pc(u)}`).join(', ')})`; e.append(g); host.append(e)
  return (gone) => { const v = smooth19(0, 16, gone); for (const i of e.children) i.style.opacity = v.toFixed(3); for (const c of again) c.style.transform = page.style.transform }
}
const APPS22 = [['Moon Lander', 'moonlander'], ['Hypernova', 'hypernova'], ['Meld', 'meld'], ['Pixels', 'pixels'], ['Recorder', 'recorder'], ['Chess', 'chess'], ['Compass', 'compass'], ['Arcade', 'arcade']]
const light22 = () => APPS22.map(([n, f], i) => { const x = i % 2 ? 191 : 19, y = 112 + Math.floor(i / 2) * 417; return `<div class="ph22e" style="left:${x}px;top:${y}px"><img src="v7/looks/${f}.png" alt="" draggable="false" onerror="this.src='v7/looks/os-home.png'"></div><div class="nm22e" style="left:${x - 11}px;top:${y + 345}px">${n}<i>Installed</i></div>` }).join('')
const TALK22 = [['me', 'What is the best time to walk to the lighthouse tomorrow?'], ['her', 'Low water is at 11:42, so the sand is dry from about 10:15 to 13:10. Go at half past ten and you have the whole way out and back without getting wet.<br><br>Wind comes from the west, 14 km/h. Take something for the last part, it is open there.'], ['me', 'Make me an app that tells me that every morning'], ['her', 'I made Tide Table. It shows the next low water for your beach, how long the sand stays dry, and the wind. It is on your Home screen.<br><br>It asks for your place once, and it works without a connection for a week.'], ['me', 'Put the wind first'], ['her', 'Done. The wind stands at the top now, with an arrow that turns with it. The tide is right under it.'], ['me', 'And a bit larger'], ['her', 'Both are larger now. If it is still too small in the sun, I can make the page black at noon.']]
const soft22 = (kind) => (root) => {
  const [a, b] = beside22(root, 2), ends = []
  const make = (r, dark) => {
    const page = document.createElement('div'); page.className = 'pg22e'
    const p = phone22(r, { page: '<i hidden></i>', dark }); p.dev.classList.toggle('dk22', dark); p.s.insertBefore(page, p.s.firstChild); p.s.style.background = dark ? '#000' : '#fff'
    let high = 0
    if (dark) { let y = 112; page.innerHTML = TALK22.map(([w, t]) => `<div class="tk22 ${w}">${t}</div>`).join(''); setTimeout(() => { for (const e of page.children) { e.style.top = y + 'px'; y += e.offsetHeight + (e.classList.contains('me') ? 20 : 24) } high = y; edges() }, 30) } else { page.innerHTML = light22(); high = 112 + 4 * 417; setTimeout(() => edges(), 30) }
    const edges = () => { const g = dark ? '0 0 0' : '255 255 255'; head = edge22(kind, layer, 'head', 88, g, page); foot = edge22(kind, layer, 'foot', bar, g, page); s.set(s.off) }
    page.style.height = '2400px'; const bar = dark ? 680 : 732, layer = document.createElement('div'); layer.style.cssText = 'position:absolute;inset:0;pointer-events:none'; p.s.insertBefore(layer, page.nextSibling)
    let head = () => 0, foot = () => 0; const most = () => Math.max(0, high - bar + 24)
    const top = document.createElement('div'); top.style.cssText = 'position:absolute;inset:0;pointer-events:none;color:' + (dark ? '#fff' : '#000')
    top.innerHTML = `<span class="kd22" style="left:12px;top:44px">${sg12('left', 20)}</span><span class="kd22" style="left:304px;top:44px">${sg12('plus', 20)}</span>` + (dark ? `<div class="tl22" style="top:55px">Tide Table</div><div class="fd22e">Ask Violet<div class="r"><span>${sg12('plus', 20)}</span><em>6.2 Sol</em><em>Medium</em><span class="go">${sg12('up', 20)}</span></div></div>` : '<div class="ft22"><b class="on">Games</b><b>Tools</b><b>Media</b><b>Other</b></div>')
    p.s.insertBefore(top, layer.nextSibling); const s = scroll22(p, page, { max: most, move: (o) => { head(o); foot(most() - o) } })
    ends.push(loop22(r, async (t) => { await s.to(dark ? 210 : 300, 2.2); await t.wait(1); await s.to(dark ? 430 : 760, 2.4); await t.wait(1.2); await s.to(0, 1.6) }, { first: 1.6, again: 1.2 })); return p
  }
  make(a, false); make(b, true); return () => ends.forEach((f) => f())
}
