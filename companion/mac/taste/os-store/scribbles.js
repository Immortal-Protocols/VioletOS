// Violet's own marker style, for things the phone has no drawing of yet. Each drawing is a few strokes on the same 100 grid,
// 6.6 wide like marks.bin. film() samples them, shakes every point a little and makes the same film the phone plays:
// seven frames that draw it, then five that boil.
window.SCRIBBLES = {
  // the parts of the phone
  system: ['M30 14C30 11 32 9 36 9L65 10C69 10 71 12 71 15L70 86C70 90 68 92 64 92L35 91C31 91 29 89 29 86Z', 'M41 27L60 26.500L60 42L41 43Z', 'M41 56L46 56', 'M55 56L60 56', 'M44 78L57 78.500'],
  home: ['M12 50L50 15L89 51', 'M22 44L23 86L78 85L77 43', 'M42 85L42 62L58 61L58 85'],
  lock: ['M22 46L79 45L78 86L23 87Z', 'M33 45C32 22 38 12 50 12C63 12 69 23 67 45', 'M50 62L50 71'],
  keyboard: ['M8 29L92 28L91 75L9 76Z', 'M22 43L23 43', 'M36 43L37 43', 'M50 42L51 42', 'M64 43L65 43', 'M78 42L79 42', 'M34 61L67 60.500'],
  volume: ['M11 40L27 39L48 20L49 81L28 62L11 62Z', 'M61 38C67 45 67 56 61 63', 'M74 27C86 41 86 61 74 75'],
  bell: ['M22 71C29 62 27 52 28 43C29 26 38 18 50 18C63 18 71 27 72 43C73 54 71 62 79 71Z', 'M50 17L50 10', 'M42 81C44 89 56 89 58 81'],
  // changes
  drops: ['M42 12C54 31 66 44 65 61C64 77 55 86 42 86C28 86 19 76 19 62C19 45 31 31 42 12Z', 'M33 62C33 69 37 73 42 74', 'M80 16C84 22 87 26 87 31C87 36 84 39 80 39C76 39 73 36 73 31C73 26 76 22 80 16Z'],
  round: ['M31 36A12 12 0 1 1 7 36A12 12 0 1 1 31 35', 'M62 36A12 12 0 1 1 38 36A12 12 0 1 1 62 35', 'M93 36A12 12 0 1 1 69 36A12 12 0 1 1 93 35', 'M46 68A12 12 0 1 1 22 68A12 12 0 1 1 46 67', 'M78 68A12 12 0 1 1 54 68A12 12 0 1 1 78 67'],
  bigclock: ['M22 22L32 12L32 45', 'M74 45L73 12L55 36L83 35', 'M30 56C20 56 17 64 17 72C17 81 21 89 30 89C38 89 42 81 42 72C42 64 39 56 30 56Z', 'M58 64C59 57 66 55 71 57C79 60 79 67 74 73L57 89L82 88'],
  spring: ['M24 88L77 87', 'M27 78C44 84 73 81 73 74C73 67 28 72 28 64C28 56 73 62 73 54C73 46 28 52 28 44C28 36 73 42 73 34C73 27 45 27 30 31', 'M51 21L51 7', 'M42 14L51 6L60 14'],
  pill: ['M26 32L75 31C97 32 97 69 75 69L26 70C4 69 4 33 26 32Z', 'M36 51A9 9 0 1 1 18 51A9 9 0 1 1 36 50', 'M50 51L78 50.500'],
  bear: ['M50 26C73 26 82 41 82 57C82 75 69 88 50 88C31 88 18 75 18 57C18 41 28 26 50 26Z', 'M27 36C15 34 12 21 21 16C30 11 38 18 38 27', 'M73 36C85 34 88 21 79 16C70 11 62 18 62 27', 'M37 51L37.500 53', 'M63 51L63.500 53', 'M50 62C43 62 42 70 50 71C58 70 57 62 50 62Z', 'M42 78C46 81 54 81 58 78'],
  moon: ['M60 13C39 15 22 31 22 52C22 73 38 88 58 88C70 88 79 83 85 74C62 77 45 63 45 43C45 30 50 20 60 13Z', 'M75 22L75 38', 'M67 30L83 30'],
  thumb: ['M12 48L27 47L28 86L13 87Z', 'M28 50C38 44 46 32 47 14C58 10 65 20 62 32L59 43L81 42C89 43 89 53 82 55C88 58 87 66 80 67C85 71 82 78 76 78C79 83 75 87 69 87L41 87L28 82'],
  words: ['M9 80L29 22L50 80', 'M16 61L42 60', 'M86 47C76 38 60 44 60 62C60 79 76 85 86 74', 'M87 44L87 80'],
  nine: [22, 50, 78].flatMap((y) => [22, 50, 78].map((x) => `M${x + 6} ${y}A6.500 6.500 0 1 1 ${x - 7} ${y}A6.500 6.500 0 1 1 ${x + 6} ${y - 1}`)),
  split: ['M7 36L40 28L44 64L11 72Z', 'M60 28L93 36L89 72L56 64Z', 'M20 48L21 48', 'M31 45L32 45', 'M69 45L70 45', 'M80 48L81 48'],
  lens: ['M68 40A27 27 0 1 1 14 40A27 27 0 1 1 68 39', 'M60 61L88 89', 'M31 33L51 32', 'M41 33L41 52'],
  torch: ['M34 46L68 46L60 60L60 90L42 90L42 60Z', 'M51 34L51 14', 'M33 34L22 19', 'M69 34L80 19'],
  wake: ['M34 42L66 42L66 92L34 92Z', 'M50 32L50 8', 'M38 20L50 7L62 20'],
  // what you can do
  repo: ['M22 14L80 13L79 77L24 78C16 79 16 89 24 89L79 88', 'M22 15L20 82', 'M37 14L37 60'],
  fork: ['M34 20A10 10 0 1 1 14 20A10 10 0 1 1 34 19', 'M34 80A10 10 0 1 1 14 80A10 10 0 1 1 34 79', 'M86 20A10 10 0 1 1 66 20A10 10 0 1 1 86 19', 'M24 31L24 69', 'M76 31C76 48 25 42 24 58'],
  // (27 December 2026: a clock that is turned back, on Time Machine's key and wherever else that is named. Its thin second line is in AGAIN)
  time: ['M18 68C25 80.5 38.5 88.5 53.5 87.5C73.5 86 88.5 69.5 87.5 49C86.5 29 69.5 13.5 49.5 14.5C37.5 15.2 28 20.5 21.5 28.5', 'M15.5 11L18 33.5L39 31.5', 'M54.5 36L54 57L67.5 64'],
  photo: ['M11 19L89 18L88 81L12 82Z', 'M13 70L37 46L55 64L68 53L87 71', 'M71 36L72 36.500'],
  star: ['M50 11L61 37L90 40L68 59L75 88L50 72L25 88L32 59L10 41L39 37Z'],
  gone: ['M22 22L79 79', 'M78 21L21 80'],
  // the parts of an operating system you can change, and what you may want from it (version 5)
  look: ['M85 10C91 8 95 13 91 19L57 62L43 50Z', 'M42 51C31 50 25 58 25 68C25 77 19 82 10 84C21 94 42 94 52 82C57 76 58 69 56 63'],
  motion: ['M7 32C20 34 29 54 33 84C40 44 57 43 63 84C66 66 70 56 76 47', 'M92 32A11 11 0 1 1 70 32A11 11 0 1 1 92 31', 'M8 90L91 89'],
  gesture: ['M39 60L39 27C39 17 53 17 53 27L53 50C55 44 65 45 66 52C69 47 78 49 78 56C81 53 88 55 88 62L87 74C86 86 77 94 63 94C51 94 45 89 39 81L24 64C18 56 27 49 33 55L39 62', 'M22 30C24 17 34 9 46 9C58 9 67 16 70 26'],
  hush: ['M22 71C29 62 27 52 28 43C29 26 38 18 50 18C63 18 71 27 72 43C73 54 71 62 79 71Z', 'M50 17L50 10', 'M42 81C44 89 56 89 58 81', 'M14 12L88 90'],
  smile: ['M90 50A40 40 0 1 1 10 50A40 40 0 1 1 90 49', 'M36 38L36.500 43', 'M64 38L64.500 43', 'M30 60C38 75 62 75 70 60'],
  letters: ['M8 84L36 16L65 83', 'M19 60L54 59', 'M71 84L81 55L92 84', 'M75 74L89 73.500'],
  sheet: ['M20 10L60 9L82 31L81 90L21 91Z', 'M60 10L59 32L81 32', 'M34 50L66 49.500', 'M34 66L58 65.500'],
  plan: ['M10 14L90 13L89 87L11 88Z', 'M11 50L48 49', 'M48 14L47 66', 'M66 49L89 48.500', 'M66 49C66 62 76 68 89 68'],
  four: ['M12 13L44 12L45 44L13 45Z', 'M56 13L88 12L87 45L57 44Z', 'M12 57L45 56L44 88L13 87Z', 'M57 56L88 57L87 88L56 87Z'],
  // (28 December 2026: several kinds, one behind the other, the front one whole; until then four boxes said it, and "it looks like a Windows icon")
  kinds: ['M25 45.500L76 44.500C81 44.500 84.500 48 84.500 53L83.500 80C83.500 85 80 88.500 75 88.500L24 89.500C19 89.500 15.500 86 15.500 81L16.500 54C16.500 49 20 45.500 25 45.500Z', 'M25.500 29.500L75.500 28.500', 'M35 13.500L66 13'],
  turn: ['M14 16L50 26L50 92L14 82Z', 'M50 26C58 14 72 8 86 10L85 74C72 73 60 79 50 92', 'M62 42C67 37 72 35 76 34'],
  fall: ['M12 62L42 61L43 90L13 91Z', 'M56 40L85 47L78 76L50 69Z', 'M22 12L22 46', 'M12 36L22 47L33 35', 'M66 8L65 27'],
  ripple: ['M58 50A8 8 0 1 1 42 50A8 8 0 1 1 58 49', 'M74 50A24 24 0 1 1 26 50A24 24 0 1 1 74 49', 'M91 50A41 41 0 1 1 9 50A41 41 0 1 1 91 49'],
  letterc: ['M80 27C70 10 40 8 25 29C11 50 17 78 39 87C56 93 72 86 81 73'],
  edge: ['M10 8L10 92', 'M90 50L28 49.500', 'M48 28L26 50L49 71'],
  // version 6
  flake: ['M50 10L50 90', 'M15 30L85 70', 'M85 30L15 70', 'M40 16L50 26L60 16', 'M40 84L50 74L60 84', 'M17 43L30 39L27 26', 'M83 57L70 61L73 74', 'M83 43L70 39L73 26', 'M17 57L30 61L27 74'],
  eyes: ['M46 50A17 23 0 1 1 12 50A17 23 0 1 1 46 49', 'M88 50A17 23 0 1 1 54 50A17 23 0 1 1 88 49', 'M36 57A6 7 0 1 1 24 57A6 7 0 1 1 36 56', 'M78 57A6 7 0 1 1 66 57A6 7 0 1 1 78 56'],
  dots: ['M27 50A8 8 0 1 1 11 50A8 8 0 1 1 27 49', 'M58 50A8 8 0 1 1 42 50A8 8 0 1 1 58 49', 'M89 50A8 8 0 1 1 73 50A8 8 0 1 1 89 49'],
  // more applications
  book: ['M50 26C38 17 24 16 10 19L11 78C25 75 38 76 50 85C62 76 75 75 89 78L90 19C76 16 62 17 50 26Z', 'M50 27L50 84'],
}
window.film = (() => {
  // Some go over their drawing once more, as Home's own pictures do: a thin line, 2.2 wide, that does not quite lie on the first.
  const AGAIN = {
    time: ['M18.5 67.7L25.6 73.1L32.6 77.4L39.2 82.2L46.8 86.9L56 88.9L65.1 86.8L72.9 81.5L79.5 75.2L85.6 68L90 59.4L90.3 49.7L86.3 40.8L80.2 34L74.3 28.3L68.7 22.3L61.8 16.9L53.2 14.5L44.4 15.6L36.1 18.6L27.8 22.1L19.4 26.8', 'M17.3 10.8L16.5 19.7L14.7 28.7L22 35L30.7 34L39.1 32.8', 'M52.2 35.9L54.4 45.1L55.1 54.1L59.7 59.5L67.5 64'],
  }
  const made = {}, NS = 'http://www.w3.org/2000/svg'
  return (name) => {
    if (MARKS[name]) return MARKS[name]
    if (made[name]) return made[name]
    let seed = 11; for (const c of name) seed = (seed * 31 + c.charCodeAt(0)) % 2147483647
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647 - .5
    const points = (all) => all.map((d) => { const p = document.createElementNS(NS, 'path'); p.setAttribute('d', d); const len = p.getTotalLength(), n = Math.max(1, Math.round(len / 4.5)); return Array.from({ length: n + 1 }, (_, i) => { const q = p.getPointAtLength((len * i) / n); return [q.x, q.y] }) }), hands = [[6.6, points(SCRIBBLES[name])], ...(AGAIN[name] ? [[2.2, points(AGAIN[name])]] : [])]
    const drawn = (lines, upTo) => { let left = Math.ceil(lines.reduce((a, l) => a + l.length, 0) * upTo), d = ''; for (const l of lines) { const part = l.slice(0, left); left -= part.length; let sx = 0, sy = 0; if (part.length) d += 'M' + part.map(([x, y]) => { sx = sx * .55 + rnd() * 1.900; sy = sy * .55 + rnd() * 1.900; return (x + sx).toFixed(1) + ' ' + (y + sy).toFixed(1) }).join('L'); if (left <= 0) break } return d }, frame = (upTo) => hands.map(([w, lines]) => [w, drawn(lines, upTo)])
    return (made[name] = { fps: 9, draw: [.12, .28, .44, .6, .76, .9, 1].map(frame), loop: Array.from({ length: 5 }, () => frame(1)) })
  }
})()
