// Version 21: the control center, and Violet at the thumb. [number, id, name, mount, width]
'use strict'
;(window.ROWS21 ||= []).push(() => {
  group21('Control center', [
    [590, 'tp21-hill', 'Into focus', control21({ play: plays20.hill })],
    [591, 'tp21-once', 'All at once', control21({ comes: 'once', play: plays20.hill })],
    [592, 'tp21-hang', 'Hanging', control21({ form: HANG21, play: plays20.card })],
    [593, 'tp21-wide', 'Wide keys', control21({ keys: 'wide', play: plays20.hill })],
  ])
  group21('Violet at your thumb', [
    [594, 'tp21-thumb', 'Always there', thumb21({ play: playsThumb21.home }), 400],
    [595, 'tp21-app', 'Over an app', thumb21({ at: 'app', play: playsThumb21.app }), 400],
  ])
})
