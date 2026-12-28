// from: v22/ring/field22.js v22/ring/liquid22.js v22/ring/scribble22.js v22/ring/ink22.js
;(window.ROWS22 ||= []).push(() => {
  group22("Violet's ring, anew", [
    [610, 'rg22-liquid', 'Liquid', large22(() => liquid22())],
    [611, 'rg22-scribble', 'Scribble', large22(() => scribble22({ ROLL: [3, 1.95, .9] }), { build: 5.6 })],
    [612, 'rg22-all-liquid', 'Liquid, every state', sheet22(() => liquid22()), 1512, 508],
    [613, 'rg22-all-scribble', 'Scribble, every state', sheet22(() => scribble22({ ROLL: [.8, 1.75, .62] }), { build: 5.6 }), 1512, 508],
    [614, 'rg22-small-liquid', 'Liquid, where it lives', places22('liquid'), 792],
    [615, 'rg22-small-scribble', 'Scribble, where it lives', places22('scribble'), 792],
    [616, 'rg22-ink', 'A drop that writes', large22(() => ink22(), { build: 5.8, think: 7.4 })],
    [617, 'rg22-all-ink', 'A drop that writes, every state', sheet22(() => ink22(), { build: 5.8 }), 1512, 508],
    [618, 'rg22-small-ink', 'A drop that writes, where it lives', places22('ink'), 792],
  ])
})
