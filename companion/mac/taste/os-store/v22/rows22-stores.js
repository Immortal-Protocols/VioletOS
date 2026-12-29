// from: v12/icons.js v19/store19.js v20/store20.js v21/store21.js v22/edges22.js
// Version 22: both stores. [number, id, name, mount, width, height]
'use strict'
;(window.ROWS22 ||= []).push(() => {
  group22('App Store', [
    [650, 'sr22-box', 'One box that folds', appstore22('box', playApp22)],
    [651, 'sr22-row', 'One row', appstore22('row', playApp22)],
    [652, 'sr22-drop', 'A black drop', appstore22('drop', playApp22)],
  ])
  group22('OS Store', [
    [656, 'sr22-key', 'Time Machine at the foot', os22({ front: 'key', begin: 'front', play: playFront22 })],
    [657, 'sr22-tile', 'Time Machine as a tile', os22({ front: 'tile', begin: 'front', play: playFront22 })],
  ])
  group22('Time Machine', [
    [660, 'sr22-deep', 'Through the dark', os22({ play: playTime22 })],
    [661, 'sr22-thread', 'On a thread', thread22(playThread22)],
  ])
})
