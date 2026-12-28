// Version 18: My Violet and the stores. [number, id, name, mount, width]
'use strict'
;(window.ROWS18 ||= []).push(() => {
  group18('My Violet', [
    [480, 'm18-open', 'The phone is the key: touched it opens, and back', mine18({ play: 'open' })],
    [481, 'm18-new', 'One of which little is known yet', mine18({ at: 'Mulholland Drive', play: 'known' })],
    [482, 'm18-figs', 'What is known, as large figures', mine18({ at: 'Sunslip', how: 'figures', play: 'known' })],
    [483, 'm18-week', 'What is known, the week as drops', mine18({ at: 'Sunslip', how: 'week', play: 'known' })],
    [484, 'm18-boxes', 'What is known, in boxes', mine18({ at: 'Sunslip', how: 'boxes', play: 'known' })],
    [485, 'm18-room1', 'Storage: one figure, then rows', mine18({ base: 'first', at: 'storage', room: 'figure', play: 'room' })],
    [486, 'm18-room2', 'Storage: tiles as large as what they hold', mine18({ base: 'first', at: 'storage', room: 'tiles', play: 'room' })],
    [487, 'm18-room3', 'Storage: in one sentence', mine18({ base: 'first', at: 'storage', room: 'words', play: 'room' })],
    [489, 'm18-list', 'Made by me: what is known of each', mine18({ play: 'list' })],
  ])
  group18('Stores and Home', [[488, 'm18-add', 'Make a new app, always at the foot', mine18({ base: 'store', at: 'add', play: 'add' })]])
})
