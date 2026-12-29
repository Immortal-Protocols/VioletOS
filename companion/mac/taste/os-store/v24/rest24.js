// The canvas rests when nobody has touched it for a minute, or it is not to be seen: nothing on it is drawn and no film goes on, until a finger, a key or the wheel wakes it. (Its live pieces kept a laptop at full load.)
{ const own = { raf: window.requestAnimationFrame.bind(window), off: window.cancelAnimationFrame.bind(window) }, AFTER = 60000, wait = new Map(); let rests = false, timer = 0, id = 1e9
  window.requestAnimationFrame = (f) => { if (!rests) return own.raf(f); wait.set(++id, f); return id }
  window.cancelAnimationFrame = (i) => { if (!wait.delete(i)) own.off(i) }
  const roots = () => { const out = [document], walk = (r) => r.querySelectorAll('*').forEach((e) => { if (e.shadowRoot) { out.push(e.shadowRoot); walk(e.shadowRoot) } }); walk(document); return out }
  let held = []
  const sleep = () => { if (rests || new URLSearchParams(location.search).has('solo')) return; rests = true; held = roots().flatMap((r) => r.getAnimations()).filter((a) => a.playState === 'running'); held.forEach((a) => a.pause()) }
  const wake = () => { clearTimeout(timer); timer = setTimeout(sleep, AFTER); if (!rests || document.hidden) return; rests = false; held.forEach((a) => { try { a.play() } catch {} }); held = []; const l = [...wait.values()]; wait.clear(); l.forEach((f) => own.raf(f)) }
  for (const e of ['pointerdown', 'pointermove', 'wheel', 'keydown', 'touchstart']) addEventListener(e, wake, { capture: true, passive: true })
  document.addEventListener('visibilitychange', () => (document.hidden ? sleep() : wake())); addEventListener('focus', wake); timer = setTimeout(sleep, AFTER) }
