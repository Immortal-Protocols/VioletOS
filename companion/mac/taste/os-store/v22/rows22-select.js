// from: v18/text18.js
;(window.ROWS22 ||= []).push(() => {
  group22('Text one can take hold of, as glass', [
    [630, 'tx22-smoke', 'Smoke, one with the words', takes22('smoke'), 792],
    [631, 'tx22-clear', 'Clear, only bent', takes22('clear'), 792],
    [632, 'tx22-black', 'Black, as it is, refined', takes22('black'), 792],
    [633, 'tx22-pics', 'The smoke over pictures', over22, 792],
  ])
  group22('Text: what stands over the finger', [
    [634, 'tx22-wide', 'A lens, one line', one22(note22, { word: 'boathouse' }, pulls22('boathouse', 'blue', 1))],
    [635, 'tx22-round', 'A round lens, three lines', one22(note22, { word: 'boathouse', lens: 'round' }, pulls22('boathouse', 'blue', 1))],
    [636, 'tx22-swell', 'The line itself rises', one22(note22, { word: 'boathouse', lens: 'swell' }, pulls22('boathouse', 'blue', 1))],
  ])
  group22('Text: copied, put in, cut', [
    [637, 'tx22-lit', 'Copied: a light runs through', one22(told22, { word: 'half past' }, copies22('half'))],
    [638, 'tx22-lift', 'Copied: the words lift once', one22(note22, { word: 'boathouse', copied: 'lift' }, copies22('boathouse'))],
    [639, 'tx22-in', 'Pasted: they get clear', one22(note22, { word: 'lamp', text: LETTER22, clip: 'half past seven', awake: true }, pastes22(AT22))],
    [640, 'tx22-pour', 'Pasted: poured out of the caret', one22(note22, { word: 'lamp', text: LETTER22, clip: 'half past seven', awake: true, pasted: 'poured' }, pastes22(AT22))],
    [641, 'tx22-cut', 'Cut: the line closes', one22(note22, { word: 'back' }, cuts22)],
    [645, 'tx22-all', 'Select all: line after line', one22(told22, { word: 'ten and' }, alls22)],
  ])
  group22('Text: wherever it is', [
    [642, 'tx22-pass', 'A password: only Paste', pass22],
    [643, 'tx22-side', 'At the sides, under the head', one22(note22, { word: 'Saturday' }, sides22)],
    [644, 'tx22-slide', 'Hold, slide up, let go', one22(note22, { word: 'Mara', slide: true }, slides22)],
  ])
})
