// Version 16: what stands on the canvas, group by group. [number, id, name, mount, width]
'use strict'
window.ROWS16 = [() => {
  group16('Control center', [[435, 'c16-arc', 'One round curve', control16()], [436, 'c16-wave', 'A wide wave', control16({ form: wave16 })], [437, 'c16-corner', 'Round corners, as before', control16({ form: corner16 })], [438, 'c16-side', 'Pulled at the side', control16({ play: plays16.side })], [439, 'c16-tiles', 'With something going on', control16({ tiles: 2, begin: 1, play: plays16.rest })]])
  group16('Violet comes and goes', [[440, 'w16-top', 'From the top, and back up', control16({ play: plays16.hers })], [441, 'w16-word', 'Her word flows open', control16({ word: 'Listening', play: plays16.word })], [442, 'w16-side', 'From the side, and back', side16]])
  group16("Violet's ring", [[443, 'r16-keys', 'In keys', keys16], [444, 'r16-page', 'On her page', states16]])
}]
