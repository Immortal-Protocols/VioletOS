// Version 15: what stands on the canvas, group by group. [number, id, name, mount, width]
'use strict'
window.ROWS15 = [() => {
  group15('The way back', [[414, 'w15-top', 'From the top, and back up', violet15('top')], [415, 'w15-side', 'From the side, and back', violet15('side'), 464], [416, 'w15-tile', 'From its tile, and back', app15(false)], [417, 'w15-near', 'The same, Home comes closer', app15(true)]])
  group15('The top', [[418, 'e15-word', 'A light in her word', words15('light')], [419, 'e15-wave', 'Her voice lifts the letters', words15('wave')], [420, 'e15-two', 'Two things at once', two15], [421, 'e15-small', 'A sign and a figure', small15], [422, 'e15-undo', 'Undo', undo15], [423, 'e15-ask', 'A question', asks15], [424, 'e15-work', 'Violet works', work15], [425, 'e15-say', 'A message', message15]])
  group15('Looking and deleting', [[426, 'l15-down', 'Violet looks: from the top', look15('down')], [427, 'l15-up', 'Violet looks: up into her', look15('up')], [428, 'l15-breath', 'Violet looks: one breath', look15('breath')], [429, 'l15-del', 'Deleting an app', deletes15]])
  group15('App Store, while it is fetched', [[430, 's15-focus', 'It comes into focus', get15('focus')], [431, 's15-rise', 'It clears from its foot up', get15('rise')], [432, 's15-shade', 'A soft light fills the key', get15('shade')], [433, 's15-line', 'A fine line round it', get15('line')]])
  group15('Control center', [[434, 'c15-full', 'As wide as the glass', control15({ slider: firm15 })]])
}]
