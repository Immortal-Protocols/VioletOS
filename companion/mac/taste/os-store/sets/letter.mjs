// The letters of our marker: what an application has for a sign that has none of its own (27 December: "we won't have these dotted icons, so never use them"). A to Z, 0 to 9, and a star for a
// name nobody can take a letter from. Written as somebody writes capitals with a thick pen, in the order and the direction a hand goes, two or three strokes each; not a font: no two that are
// alike have the same bow, and a line goes a little too far where it can.
//
// They are of one hand with Home's signs: a line of 6.6 on the field of 100, and over it a second, thin one that does not quite follow it. That second one, and that no point stands exactly where
// it should, is worked out here (`strokes`); the torn edge is laid on where they are drawn (sets.rs `torn`, as v6.html's `paint` has it for the others).
//
//   node tools/build_sets.mjs letter      apps/lib/violet/marks/set-letter.bin
import { points } from './kit.mjs'

export const width = 6.6, torn = true, shakes = { by: 0, far: 24, moves: 0.9 }
const THIN = 2.2

export const LETTERS = {
  A: ['M18 88C28 63 38 38 50 11', 'M46 14C58 38 69 63 83 87', 'M27 63C43 61 59 61 76 58'],
  B: ['M30 11C28 37 29 62 27 88', 'M24 17C50 8 72 16 71 31C70 44 55 49 32 50C60 46 80 54 79 69C78 85 54 91 22 85'],
  C: ['M80 29C70 11 45 8 30 22C13 39 14 66 30 79C46 92 72 88 83 70'],
  D: ['M28 11C27 37 28 62 26 88', 'M21 16C58 8 84 23 84 49C84 75 62 91 20 85'],
  E: ['M77 14C60 17 45 17 30 18C29 40 28 63 29 85C45 86 61 84 79 82', 'M25 52C39 51 53 50 67 48'],
  F: ['M78 14C61 17 46 17 32 18C30 41 30 64 31 89', 'M26 53C40 52 54 51 69 49'],
  G: ['M79 28C69 11 43 8 29 22C13 40 14 67 30 80C46 92 69 87 80 74L79 55C71 54 63 55 54 56'],
  H: ['M24 11C22 37 24 62 22 88', 'M78 14C80 38 76 62 79 87', 'M18 53C39 51 60 50 81 47'],
  I: ['M33 16C44 15 56 14 68 13', 'M51 15C51 39 49 62 50 86', 'M31 88C44 86 57 86 70 85'],
  J: ['M40 17C53 16 66 15 80 13', 'M65 15C62 36 66 54 62 69C58 89 32 91 23 72'],
  K: ['M29 12C28 38 30 62 27 89', 'M79 12C63 28 46 43 25 58', 'M42 46C54 60 67 74 82 87'],
  L: ['M31 11C31 36 29 61 30 84C46 87 62 84 80 81'],
  M: ['M14 88C16 63 19 38 22 13C31 31 40 49 51 67C60 48 69 30 79 12C82 37 85 62 88 87'],
  N: ['M23 89C22 63 24 38 24 13C42 38 60 63 78 87C78 61 77 36 80 11'],
  O: ['M57 13C32 10 15 29 16 52C17 75 33 89 52 87C72 86 86 69 85 48C84 27 68 12 44 15'],
  P: ['M29 89C29 63 28 38 30 13', 'M22 17C54 7 79 17 78 34C77 52 55 58 31 55'],
  Q: ['M57 13C32 10 15 28 16 50C17 72 33 86 52 84C72 83 86 67 85 46C84 26 68 12 44 15', 'M56 63C66 71 76 81 87 92'],
  R: ['M29 89C29 63 28 38 30 13', 'M22 17C54 7 78 17 77 33C76 50 55 55 31 54', 'M45 55C56 65 68 76 82 88'],
  S: ['M77 28C70 11 44 8 32 20C20 32 30 45 50 49C73 54 82 65 73 77C62 92 32 89 22 70'],
  T: ['M13 19C38 17 63 16 89 14', 'M52 13C49 38 53 63 50 89'],
  U: ['M22 11C22 33 18 55 25 70C33 88 67 90 75 70C81 55 77 33 80 11'],
  V: ['M17 12C28 38 39 63 50 88C60 62 71 37 84 10'],
  W: ['M8 13C15 38 22 62 29 87C36 67 43 48 50 28C57 48 63 67 71 87C78 62 85 37 93 11'],
  X: ['M21 13C40 38 59 62 81 88', 'M80 11C60 37 40 62 18 86'],
  Y: ['M18 12C29 26 39 39 50 54', 'M83 10C72 25 61 39 50 53C49 64 48 76 49 89'],
  Z: ['M21 18C41 16 61 16 80 14C61 38 41 61 20 86C41 84 61 84 83 81'],
  0: ['M57 13C34 9 23 30 24 51C25 72 35 88 51 87C68 86 77 68 76 48C75 28 64 11 43 16'],
  1: ['M29 33C39 27 47 20 54 12C51 37 54 62 52 87', 'M32 88C45 87 59 86 73 85'],
  2: ['M25 33C28 11 60 6 71 22C81 40 58 57 22 86C42 84 61 84 82 81'],
  3: ['M26 24C40 8 70 10 70 29C70 42 59 48 41 48C63 47 78 55 76 69C74 90 38 92 22 74'],
  4: ['M60 11C47 28 33 45 17 63C40 61 63 61 87 58', 'M64 37C62 54 65 71 62 90'],
  5: ['M76 13C62 16 49 16 36 16C34 26 33 36 31 46C47 37 74 41 77 62C79 86 45 95 23 77'],
  6: ['M71 14C47 16 25 41 26 63C27 80 38 88 51 87C67 86 77 76 76 63C75 49 62 42 49 44C37 46 28 55 26 67'],
  7: ['M20 18C41 16 61 16 81 14C64 38 51 62 44 89', 'M37 54C49 52 60 51 72 49'],
  8: ['M71 23C65 8 31 9 32 29C32 46 74 49 75 69C75 91 25 92 25 69C25 50 73 46 68 22'],
  9: ['M75 34C73 20 62 13 49 13C34 14 25 24 26 38C27 51 38 58 51 57C63 55 74 46 75 31C77 57 67 78 45 90'],
  '*': ['M50 16C51 38 49 61 50 84', 'M19 33C40 43 60 55 81 68', 'M80 31C60 43 40 56 19 69'],
}

/** One letter as it is laid down: each stroke twice, [width, [[x, y] …]] */
export function strokes(name) {
  let seed = 7; for (const c of name + name) seed = (seed * 31 + c.charCodeAt(0)) % 2147483647
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647 - 0.5
  for (let i = 0; i < 5; i++) rnd()
  // (a hand goes beside its way for a while and comes back: a few numbers along it, and between them softly)
  const beside = (n, by) => { const k = Math.max(2, Math.ceil(n / 5)), a = Array.from({ length: k + 1 }, () => [rnd() * 2 * by, rnd() * 2 * by]); return (i) => { const u = (i / Math.max(1, n - 1)) * k, j = Math.min(k - 1, Math.floor(u)), t = u - j, e = t * t * (3 - 2 * t); return [0, 1].map((q) => a[j][q] + (a[j + 1][q] - a[j][q]) * e) } }
  const evenly = (d, step) => points(d, 0.05).flatMap(({ p }) => { const L = [0]; for (let i = 1; i < p.length; i++) L.push(L[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1])); const n = Math.max(2, Math.round(L.at(-1) / step) + 1); let j = 1; return [Array.from({ length: n }, (_, i) => { const at = (L.at(-1) * i) / (n - 1); while (j < p.length - 1 && L[j] < at) j++; const t = (at - L[j - 1]) / (L[j] - L[j - 1] || 1); return [p[j - 1][0] + (p[j][0] - p[j - 1][0]) * t, p[j - 1][1] + (p[j][1] - p[j - 1][1]) * t] })] })
  const line = (d, by) => evenly(d, 4.5).map((r) => { const go = beside(r.length, by); return r.map((q, i) => { const b = go(i); return [q[0] + b[0], q[1] + b[1]] }) })
  return [...LETTERS[name].flatMap((d) => line(d, 0.75).map((r) => [width, r])), ...LETTERS[name].flatMap((d) => line(d, 2.5).map((r) => [THIN, r]))]
}
const d = (r) => 'M' + r.map((q) => q.map((v) => +v.toFixed(2)).join(' ')).join('L')
export const signs = Object.fromEntries(Object.keys(LETTERS).map((n) => [n, strokes(n).map(([w, r]) => ({ k: 's', d: d(r), w }))]))
