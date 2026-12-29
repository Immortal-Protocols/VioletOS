// Version 18: the control center, the top edge and Home. [number, id, name, mount, width]
'use strict'
;(window.ROWS18 ||= []).push(() => {
  group18('Control center', [
    [454, 'cc18-line', 'Lines', control18({ begin: 1 })],
    [455, 'cc18-pill', 'The sign in the line', control18({ begin: 1, lines: 'pill' })],
    [456, 'cc18-two', 'Beside each other', control18({ begin: 1, lines: 'two' })],
    [457, 'cc18-hang', 'With round corners of its own', control18({ begin: 1, form: HANG18 })],
    [458, 'cc18-card', 'A card', control18({ begin: 1, form: CARD18 })],
  ])
  group18('Pulled down', [
    [459, 'pd18-hangs', 'It comes down with the edge', control18({ play: plays18.slow })],
    [460, 'pd18-lies', 'The edge uncovers it', control18({ play: plays18.slow, comes: 'lies' })],
    [461, 'pd18-hers', 'All the way to Violet', control18({ play: plays18.hers })],
    [462, 'pd18-find', 'Search', control18({ begin: 1, play: plays18.search })],
  ])
  group18('The top edge', [
    [463, 'te18-split', 'The word left, the ring right', split18],
    [464, 'te18-ring', 'Touched: her large ring comes where it stands', control18({ word: 'Listening', play: plays18.word })],
    [465, 'te18-stays', 'What stays, and what goes', stays18],
  ])
  group18('Stores and Home', [
    [466, 'hm18-soft', 'An app opens, softly', opens18('soft')],
    [467, 'hm18-was', 'As it was', opens18('was')],
  ])
})
