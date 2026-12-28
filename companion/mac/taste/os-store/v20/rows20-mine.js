// Version 20. [number, id, name, mount, width]
'use strict'
;(window.ROWS20 ||= []).push(() => {
  group20('My Violet', [
    [570, 'mi20-store', 'As in a store', mine20({ at: 'Sunslip', how: 'store', play: 'store' })],
    [571, 'mi20-phone', 'One phone, large', mine20({ at: 'Sunslip', how: 'middle', play: 'middle' })],
    [572, 'mi20-each', 'Version by version', mine20({ at: 'Sunslip', how: 'each', play: 'each' })],
  ])
  group20('Storage and apps', [
    [573, 'mi20-used', 'What is used', mine20({ base: 'first', at: 'storage', how: 'room', play: 'room' })],
    [574, 'mi20-two', 'In two groups', mine20({ base: 'first', at: 'storage', how: 'two', play: 'room' })],
    [575, 'mi20-add', 'Add an app', mine20({ base: 'store', play: 'add' })],
  ])
  group20('Everywhere', [[576, 'mi20-taken', 'Taken, still there', taken20]])
})
