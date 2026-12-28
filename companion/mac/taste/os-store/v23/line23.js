// The time, the signal, Wi-Fi and the charge: three ways to say how full it is. What it says changes by itself, now and then.
const line23 = (how) => (root) => {
  const [a, b] = beside22(root, 2), all = []
  for (const [r, dark] of [[a, false], [b, true]]) {
    r.innerHTML = `<div class="lp23 ${dark ? 'b' : ''}"><div><span class="t">18:11</span><span class="r"></span></div></div><div class="tp23"></div>`
    const low = r.querySelector('.tp23'), host = document.createElement('div'); host.style.cssText = 'position:absolute;left:0;top:0;width:384px;height:824px'; low.append(host); const q = host.attachShadow({ mode: 'open' })
    const p = phone22(q, dark ? { page: '<div style="position:absolute;inset:0;background:#000"><div style="position:absolute;left:0;right:0;top:55px;text-align:center;color:#fff;font:400 17px/22px var(--taste-sans);letter-spacing:-.012em">Tide Table</div></div>', dark } : {})
    setTimeout(() => { q.adoptedStyleSheets = [...new Set([...q.adoptedStyleSheets, ...root.adoptedStyleSheets])]; say() }, 0); low.insertAdjacentHTML('beforeend', '<div class="fade"></div>')
    p.s.querySelectorAll('.b10 > :first-child').forEach((e) => (e.textContent = '18:11'))
    all.push([r.querySelector('.lp23 .r'), p, dark])
  }
  const steps = [[62, 4, 3], [62, 2, 3], [47, 4, 3], [12, 4, 3], [12, 4, 3, true], [100, 4, 3], [83, 4, 3]]; let n = 0, timer = 0, seen = false
  const say = () => { const [c, bars, , busy] = steps[n]; for (const [large, p, dark] of all) { large.style.setProperty('--ground23', dark ? '#000' : '#fff'); large.innerHTML = sign23(c, { how, bars, busy }); lines23(p.s, c, { how, bars, busy }) } }
  const io = new IntersectionObserver(([e]) => { seen = e.isIntersecting }); io.observe(root.host)
  if (!still) timer = setInterval(() => { if (seen) { n = (n + 1) % steps.length; say() } }, 1800)
  say(); return () => { clearInterval(timer); io.disconnect() }
}
