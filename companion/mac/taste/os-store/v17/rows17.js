// Version 17: what stands on the canvas, group by group. [number, id, name, mount, width]
'use strict'
window.ROWS17 = [() => {
  const LONG = { calm: [54, 170], pulled: [196, 176], belly: .12 }, WIDE = { calm: [54, 176], pulled: [98, 214], belly: .2 }
  group17('Violet from the top', [[445, 't17-flow', 'Liquid, with a full head', control17()], [446, 't17-long', 'Longer, more to hold', control17({ E: { ...TOP17, ...LONG } })], [447, 't17-wide', 'Soft and wide', control17({ E: { ...TOP17, ...WIDE } })]])
  group17('Violet from the side', [[448, 's17-flow', 'Liquid, with a full head', side17()], [449, 's17-long', 'Longer, more to hold', side17({ E: { ...SIDE17, calm: [70, 280], pulled: [164, 276], belly: .12 } })], [450, 's17-wide', 'Soft and wide', side17({ E: { ...SIDE17, calm: [70, 360], pulled: [92, 400], belly: .2 } })]])
  group17('Control center', [[451, 'c17-all', 'With the edge of 437', control17({ play: plays17.all })], [452, 'c17-side', 'Pulled at the side', control17({ play: plays17.side })], [453, 'c17-word', 'Her word flows open', control17({ word: 'Listening', play: plays17.word })]])
}]
