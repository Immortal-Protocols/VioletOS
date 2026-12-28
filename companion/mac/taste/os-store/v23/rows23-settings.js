// from: v22/settings/signs.js
;(window.ROWS23 ||= []).push(() => {
  group23('Settings', [
    [850, 'se23-wifi', 'Wi-Fi', set23('wifi')],
    [851, 'se23-net', 'A network', set23('net', { under: 'wifi' })],
    [852, 'se23-violet', 'Violet', set23('violet')],
    [853, 'se23-display', 'Display', set23('display')],
    [854, 'se23-night', 'Night light', set23('night', { under: 'display' })],
    [855, 'se23-time', 'Date and time', set23('time')],
    [856, 'se23-others', 'The other pages', sheet23(8, [['bluetooth', 'Bluetooth'], ['mobile', 'Mobile data'], ['pin', 'A SIM card that is locked'], ['iphone', 'Your iPhone\u2019s internet'], ['sound', 'Sound'], ['home', 'Home screen'], ['lock', 'Lock'], ['finger', 'A finger'],
      ['apps', 'Apps'], ['app', 'An app'], ['location', 'Location'], ['shield', 'Violet Shield'], ['battery', 'Battery'], ['storage', 'Storage'], ['system', 'System'], ['developers', 'For developers']]), 3240, 1672],
  ])
})
